// SPDX-License-Identifier: GPL-3.0-or-later

use crate::contract::format::{BackendKind, DeviceFormat, device_frame_bytes, ring_frame_bytes};
use crate::contract::output::{AudioOutput, OpenFailure, OpenOptions, OutputError, SessionReport};
use crate::contract::output_shared::OutputShared;
use crate::rt::hash_tap::HashTap;
use crate::rt::rt_ring_reader::{RtRingReader, RtState};
use crate::session::null_output::{
    close_software_worker, is_supported_software_format, open_dump_writer,
    set_software_worker_running,
};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering::{Acquire, Relaxed, Release};
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub const DEFAULT_FILE_PERIOD_FRAMES: usize = 256;

/// Execution mode for `FileOutput`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum FileOutputMode {
    #[default]
    Lockstep,
    FreeRun {
        underrun_schedule: Vec<u64>,
    },
}

/// Deterministic `AudioOutput` backend driven by `RtRingReader` and `HashTap`.
pub struct FileOutput {
    mode: FileOutputMode,
    period_frames: usize,
    dump_path: Option<PathBuf>,
    dump_writer: Option<Box<dyn Write + Send>>,
    running: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    worker: Option<JoinHandle<Option<HashTap>>>,
}

impl FileOutput {
    #[must_use]
    pub fn new(mode: FileOutputMode) -> Self {
        Self {
            mode,
            period_frames: DEFAULT_FILE_PERIOD_FRAMES,
            dump_path: None,
            dump_writer: None,
            running: Arc::new(AtomicBool::new(false)),
            shutdown: Arc::new(AtomicBool::new(false)),
            worker: None,
        }
    }

    #[must_use]
    pub fn lockstep() -> Self {
        Self::new(FileOutputMode::Lockstep)
    }

    #[must_use]
    pub fn free_run(underrun_schedule: Vec<u64>) -> Self {
        Self::new(FileOutputMode::FreeRun { underrun_schedule })
    }

    #[must_use]
    pub fn with_period_frames(mut self, period_frames: usize) -> Self {
        self.period_frames = period_frames.max(1);
        self
    }

    #[must_use]
    pub fn with_dump_path(mut self, path: PathBuf) -> Self {
        self.dump_path = Some(path);
        self
    }

    #[must_use]
    pub fn with_dump_writer(mut self, writer: Box<dyn Write + Send>) -> Self {
        self.dump_writer = Some(writer);
        self
    }
}

impl AudioOutput for FileOutput {
    fn backend(&self) -> BackendKind {
        BackendKind::File
    }

    fn supports(&mut self, f: &DeviceFormat) -> Result<bool, OutputError> {
        Ok(is_supported_software_format(f))
    }

    fn open(
        &mut self,
        f: &DeviceFormat,
        mut src: rtrb::Consumer<u8>,
        shared: Arc<OutputShared>,
        opts: OpenOptions,
    ) -> Result<(), OpenFailure> {
        if self.worker.is_some() {
            return Err(OpenFailure {
                error: OutputError::InvalidState("FileOutput is already open"),
                consumer: src,
            });
        }
        if !matches!(self.supports(f), Ok(true)) {
            return Err(OpenFailure {
                error: OutputError::FormatNotSupported(*f),
                consumer: src,
            });
        }
        let mut writer = match open_dump_writer(self.dump_writer.take(), self.dump_path.as_deref())
        {
            Ok(w) => w,
            Err(e) => {
                return Err(OpenFailure {
                    error: OutputError::IoError(e.to_string()),
                    consumer: src,
                });
            }
        };

        shared.reset_for_open();
        self.running.store(false, Release);
        self.shutdown.store(false, Release);

        let (format, mode, period_frames) = (*f, self.mode.clone(), self.period_frames);
        let (running, shutdown) = (Arc::clone(&self.running), Arc::clone(&self.shutdown));
        let init_epoch = shared.flush_epoch_req.load(Acquire);
        let native_bits = opts.native_bits.unwrap_or(format.valid_bits);
        let mut tap = opts
            .hash_tap
            .then(|| HashTap::with_native_bits(format, native_bits));
        let mut reader = RtRingReader::new(format, 2, init_epoch);

        let handle = thread::Builder::new()
            .name("bitmusic-file-output".into())
            .spawn(move || {
                let (dev_fb, ring_fb) = (device_frame_bytes(&format), ring_frame_bytes(&format));
                let period_ring_bytes = period_frames * ring_fb;
                let mut buf = vec![0u8; period_frames * dev_fb];
                let mut cycle: u64 = 0;

                while !shutdown.load(Acquire) {
                    if reader.check_flush(&mut src, &shared, tap.as_mut()) {
                        cycle = 0;
                    }
                    if !running.load(Acquire) || shared.drained.load(Acquire) {
                        thread::park_timeout(Duration::from_millis(2));
                        continue;
                    }
                    let force = matches!(
                        &mode,
                        FileOutputMode::FreeRun { underrun_schedule }
                            if reader.state() == RtState::Streaming && underrun_schedule.contains(&cycle)
                    );
                    if !force && src.slots() < period_ring_bytes && !shared.eos.load(Acquire) {
                        thread::park_timeout(Duration::from_micros(500));
                        continue;
                    }
                    let s = reader.pull_period(&mut src, &shared, tap.as_mut(), &mut buf, force);
                    let write_err = writer
                        .as_mut()
                        .filter(|_| s.data_frames > 0)
                        .is_some_and(|w| w.write_all(&buf[..s.data_frames * dev_fb]).is_err());
                    if write_err {
                        shared.write_failures.fetch_add(1, Relaxed);
                    } else {
                        reader.commit_period(&buf, s, &shared, tap.as_mut());
                    }
                    if s.data_frames > 0 || s.was_streaming_underrun {
                        cycle = cycle.saturating_add(1);
                    }
                }
                if let Some(ref mut w) = writer {
                    let _ = w.flush();
                }
                tap
            })
            .expect("failed to spawn bitmusic-file-output thread");

        self.worker = Some(handle);
        Ok(())
    }

    fn start(&mut self) -> Result<(), OutputError> {
        set_software_worker_running(&self.running, &self.worker, true)
    }

    fn stop(&mut self) -> Result<(), OutputError> {
        set_software_worker_running(&self.running, &self.worker, false)
    }

    fn close(&mut self) -> Result<SessionReport, OutputError> {
        close_software_worker(&self.running, &self.shutdown, &mut self.worker)
    }
}

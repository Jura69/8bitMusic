// SPDX-License-Identifier: GPL-3.0-or-later

use crate::contract::format::{BackendKind, DeviceFormat, device_frame_bytes, ring_frame_bytes};
use crate::contract::output::{AudioOutput, OpenFailure, OpenOptions, OutputError, SessionReport};
use crate::contract::output_shared::OutputShared;
use crate::rt::hash_tap::HashTap;
use crate::rt::rt_ring_reader::RtRingReader;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Null `AudioOutput` backend that consumes frames from the ring buffer and discards them.
#[derive(Default)]
pub struct NullOutput {
    running: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    worker: Option<JoinHandle<Option<HashTap>>>,
}

impl NullOutput {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

pub(crate) const fn is_supported_software_format(f: &DeviceFormat) -> bool {
    let valid = matches!(
        (f.container_bytes, f.valid_bits),
        (1, 8) | (2, 16) | (3, 24) | (4, 32) | (4, 24)
    );
    valid && f.channels > 0 && f.rate > 0
}

pub(crate) fn open_dump_writer(
    custom_writer: Option<Box<dyn std::io::Write + Send>>,
    dump_path: Option<&std::path::Path>,
) -> std::io::Result<Option<Box<dyn std::io::Write + Send>>> {
    if let Some(w) = custom_writer {
        return Ok(Some(w));
    }
    match dump_path {
        Some(p) => Ok(Some(Box::new(std::io::BufWriter::new(
            std::fs::File::create(p)?,
        )))),
        None => Ok(None),
    }
}

pub(crate) fn set_software_worker_running(
    running: &AtomicBool,
    worker: &Option<JoinHandle<Option<HashTap>>>,
    val: bool,
) -> Result<(), OutputError> {
    let h = worker
        .as_ref()
        .ok_or(OutputError::InvalidState("not open"))?;
    running.store(val, Ordering::Release);
    h.thread().unpark();
    Ok(())
}

pub(crate) fn close_software_worker(
    running: &AtomicBool,
    shutdown: &AtomicBool,
    worker: &mut Option<JoinHandle<Option<HashTap>>>,
) -> Result<SessionReport, OutputError> {
    let h = worker.take().ok_or(OutputError::InvalidState("not open"))?;
    running.store(false, Ordering::Release);
    shutdown.store(true, Ordering::Release);
    h.thread().unpark();
    let tap = h
        .join()
        .map_err(|_| OutputError::BackendError("worker panicked".into()))?;
    Ok(SessionReport {
        tap: tap.map(|t| t.report()),
    })
}

impl AudioOutput for NullOutput {
    fn backend(&self) -> BackendKind {
        BackendKind::Null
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
                error: OutputError::InvalidState("NullOutput is already open"),
                consumer: src,
            });
        }
        if !matches!(self.supports(f), Ok(true)) {
            return Err(OpenFailure {
                error: OutputError::FormatNotSupported(*f),
                consumer: src,
            });
        }

        shared.reset_for_open();
        self.running.store(false, Ordering::Release);
        self.shutdown.store(false, Ordering::Release);

        let format = *f;
        let (running, shutdown) = (Arc::clone(&self.running), Arc::clone(&self.shutdown));
        let init_epoch = shared.flush_epoch_req.load(Ordering::Acquire);
        let mut tap = opts.hash_tap.then(|| {
            HashTap::with_native_bits(format, opts.native_bits.unwrap_or(format.valid_bits))
        });
        let mut reader = RtRingReader::new(format, 2, init_epoch);

        let handle = thread::Builder::new()
            .name("bitmusic-null-output".into())
            .spawn(move || {
                let period_frames = 256usize;
                let dev_fb = device_frame_bytes(&format);
                let ring_fb = ring_frame_bytes(&format);
                let mut buf = vec![0u8; period_frames * dev_fb];

                while !shutdown.load(Ordering::Acquire) {
                    reader.check_flush(&mut src, &shared, tap.as_mut());
                    if !running.load(Ordering::Acquire) || shared.drained.load(Ordering::Acquire) {
                        thread::park_timeout(Duration::from_millis(2));
                        continue;
                    }
                    if src.slots() < period_frames * ring_fb && !shared.eos.load(Ordering::Acquire)
                    {
                        thread::park_timeout(Duration::from_micros(500));
                        continue;
                    }
                    let s = reader.pull_period(&mut src, &shared, tap.as_mut(), &mut buf, false);
                    reader.commit_period(&buf, s, &shared, tap.as_mut());
                }
                tap
            })
            .expect("failed to spawn bitmusic-null-output thread");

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

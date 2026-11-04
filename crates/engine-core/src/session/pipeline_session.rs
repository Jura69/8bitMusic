// SPDX-License-Identifier: GPL-3.0-or-later

use crate::contract::format::{DeviceFormat, SourceFormat};
use crate::contract::negotiate::Candidate;
use crate::contract::output::{AudioOutput, OpenOptions, OutputError};
use crate::contract::output_shared::{OutputErrorFlags, OutputShared};
use crate::decode::pcm_decoder::{DecodeOutcome, PcmDecoder};
use crate::session::pipeline::{
    DecodeCmd, PipelineRunReport, create_session_ring, handle_decode_cmd,
    select_supported_candidate, wait_for_drain_and_close,
};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering::{AcqRel, Acquire, Release};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub const FLUSH_ACK_TIMEOUT: Duration = Duration::from_millis(500);

fn spawn_decode_worker(
    mut decoder: PcmDecoder,
    dev_fmt: DeviceFormat,
    mut producer: rtrb::Producer<u8>,
    shared: Arc<OutputShared>,
    stop_flag: Arc<AtomicBool>,
    cmd_rx: Receiver<DecodeCmd>,
    ack_tx: Sender<Result<(), OutputError>>,
) -> Result<JoinHandle<Result<(), OutputError>>, OutputError> {
    thread::Builder::new()
        .name("bitmusic-decode-session".into())
        .spawn(move || {
            let (mut at_eof, mut finishing) = (false, false);
            loop {
                while let Ok(cmd) = cmd_rx.try_recv() {
                    if !handle_decode_cmd(
                        cmd,
                        &mut decoder,
                        &cmd_rx,
                        &ack_tx,
                        &mut at_eof,
                        &mut finishing,
                    ) {
                        return Ok(());
                    }
                }
                if at_eof {
                    if finishing {
                        return Ok(());
                    }
                    thread::sleep(Duration::from_millis(1));
                    continue;
                }
                match decoder.decode_next_packet_to_ring(
                    &dev_fmt,
                    &mut producer,
                    &shared,
                    &stop_flag,
                ) {
                    Ok(DecodeOutcome::PacketWritten { .. }) => {}
                    Ok(DecodeOutcome::Stopped) => thread::sleep(Duration::from_micros(200)),
                    Ok(DecodeOutcome::Eof) => {
                        shared.eos.store(true, Release);
                        at_eof = true;
                    }
                    Err(e) => return Err(e),
                }
            }
        })
        .map_err(|e| OutputError::IoError(e.to_string()))
}

/// Interactive decode + output session supporting the 4-step seek/flush protocol.
pub struct PipelineSession<O: AudioOutput> {
    output: O,
    candidate: Candidate,
    source_format: SourceFormat,
    streaminfo_md5: Option<[u8; 16]>,
    shared: Arc<OutputShared>,
    stop_flag: Arc<AtomicBool>,
    cmd_tx: Sender<DecodeCmd>,
    ack_rx: Receiver<Result<(), OutputError>>,
    decode_worker: Option<JoinHandle<Result<(), OutputError>>>,
}

impl<O: AudioOutput> PipelineSession<O> {
    /// Opens `path`, negotiates format with `output`, starts `output`, and launches the decode thread.
    pub fn open(path: &Path, mut output: O, verify: bool) -> Result<Self, OutputError> {
        let decoder = PcmDecoder::open(path, verify)?;
        let (source_format, streaminfo_md5) = (decoder.source_format(), decoder.streaminfo_md5());
        let candidate = select_supported_candidate(&source_format, &mut output)?;

        let shared = Arc::new(OutputShared::new());
        let (producer, consumer) = create_session_ring(&candidate.format, None);
        let opts = OpenOptions {
            hash_tap: true,
            native_bits: source_format.native_pcm_bits(),
        };
        output
            .open(&candidate.format, consumer, Arc::clone(&shared), opts)
            .map_err(|f| f.error)?;
        output.start()?;

        let stop_flag = Arc::new(AtomicBool::new(false));
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (ack_tx, ack_rx) = mpsc::channel();
        let w = spawn_decode_worker(
            decoder,
            candidate.format,
            producer,
            Arc::clone(&shared),
            Arc::clone(&stop_flag),
            cmd_rx,
            ack_tx,
        )?;
        Ok(Self {
            output,
            candidate,
            source_format,
            streaminfo_md5,
            shared,
            stop_flag,
            cmd_tx,
            ack_rx,
            decode_worker: Some(w),
        })
    }

    #[must_use]
    pub fn shared(&self) -> &Arc<OutputShared> {
        &self.shared
    }

    pub fn start(&mut self) -> Result<(), OutputError> {
        self.output.start()
    }

    pub fn stop(&mut self) -> Result<(), OutputError> {
        self.output.stop()
    }

    /// Executes the 4-step Seek/Flush protocol and returns the time taken to receive `flush_epoch_ack`.
    pub fn seek(&mut self, target_frame: u64) -> Result<Duration, OutputError> {
        self.stop_flag.store(true, Release);
        if let Some(ref w) = self.decode_worker {
            w.thread().unpark();
        }
        self.cmd_tx
            .send(DecodeCmd::PauseForSeek)
            .map_err(|_| OutputError::InvalidState("worker exited"))?;
        self.ack_rx
            .recv()
            .map_err(|_| OutputError::InvalidState("pause ack failed"))??;
        self.shared.eos.store(false, Release);
        self.shared.drained.store(false, Release);

        let epoch = self.shared.flush_epoch_req.fetch_add(1, AcqRel) + 1;
        let t0 = Instant::now();
        while self.shared.flush_epoch_ack.load(Acquire) != epoch {
            if t0.elapsed() > FLUSH_ACK_TIMEOUT {
                self.shared.set_error(OutputErrorFlags::RtStalled);
                return Err(OutputError::RtStalled);
            }
            thread::sleep(Duration::from_micros(250));
        }
        let ack_elapsed = t0.elapsed();

        self.stop_flag.store(false, Release);
        self.cmd_tx
            .send(DecodeCmd::SeekAndResume(target_frame))
            .map_err(|_| OutputError::InvalidState("worker exited"))?;
        self.ack_rx
            .recv()
            .map_err(|_| OutputError::InvalidState("seek ack failed"))??;
        Ok(ack_elapsed)
    }

    /// Waits for decoding to reach EOF and the backend to drain, then closes the session.
    pub fn finish(mut self) -> Result<PipelineRunReport, OutputError> {
        let _ = self.cmd_tx.send(DecodeCmd::FinishToEof);
        if let Some(w) = self.decode_worker.take() {
            w.thread().unpark();
            w.join()
                .map_err(|_| OutputError::BackendError("decode worker panicked".into()))??;
        }
        let session = wait_for_drain_and_close(&mut self.output, &self.shared)?;
        Ok(PipelineRunReport {
            candidate: self.candidate,
            source_format: self.source_format,
            streaminfo_md5: self.streaminfo_md5,
            session,
            shared: self.shared,
        })
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later

use crate::contract::format::{
    BackendKind, DeviceFormat, DsdMode, SourceFormat, ring_capacity_one_second, ring_frame_bytes,
};
use crate::contract::negotiate::{Candidate, NegotiateCtx, negotiate};
use crate::contract::output::{AudioOutput, OpenOptions, OutputError, SessionReport};
use crate::contract::output_shared::{OutputErrorFlags, OutputShared};
use crate::decode::pcm_decoder::{DecodeOutcome, PcmDecoder};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

pub use crate::session::pipeline_session::PipelineSession;

pub(crate) enum DecodeCmd {
    PauseForSeek,
    SeekAndResume(u64),
    FinishToEof,
}

pub(crate) fn handle_decode_cmd(
    cmd: DecodeCmd,
    decoder: &mut PcmDecoder,
    cmd_rx: &Receiver<DecodeCmd>,
    ack_tx: &Sender<Result<(), OutputError>>,
    at_eof: &mut bool,
    finishing: &mut bool,
) -> bool {
    match cmd {
        DecodeCmd::PauseForSeek => {
            let _ = ack_tx.send(Ok(()));
            match cmd_rx.recv() {
                Ok(DecodeCmd::SeekAndResume(f)) => {
                    *at_eof = false;
                    let _ = ack_tx.send(decoder.seek_to_frame(f));
                }
                Ok(DecodeCmd::FinishToEof) => *finishing = true,
                Ok(DecodeCmd::PauseForSeek) => {}
                Err(_) => return false,
            }
        }
        DecodeCmd::SeekAndResume(f) => {
            *at_eof = false;
            let _ = ack_tx.send(decoder.seek_to_frame(f));
        }
        DecodeCmd::FinishToEof => *finishing = true,
    }
    true
}

/// Result of running an audio file through an `AudioOutput` backend.
#[derive(Debug)]
pub struct PipelineRunReport {
    pub candidate: Candidate,
    pub source_format: SourceFormat,
    pub streaminfo_md5: Option<[u8; 16]>,
    pub session: SessionReport,
    pub shared: Arc<OutputShared>,
}

/// Allocates a new SPSC ring buffer whose capacity is aligned to `ring_frame_bytes(format)`.
#[must_use]
pub fn create_session_ring(
    format: &DeviceFormat,
    custom_capacity_bytes: Option<usize>,
) -> (rtrb::Producer<u8>, rtrb::Consumer<u8>) {
    let fb = ring_frame_bytes(format).max(1);
    let raw = custom_capacity_bytes.unwrap_or_else(|| ring_capacity_one_second(format));
    let aligned = ((raw / fb).max(2)) * fb;
    rtrb::RingBuffer::new(aligned)
}

/// Negotiates the first supported candidate for `src_fmt` on `output`.
pub(crate) fn select_supported_candidate<O: AudioOutput>(
    src_fmt: &SourceFormat,
    output: &mut O,
) -> Result<Candidate, OutputError> {
    let backend = output.backend();
    let dsd_mode = if backend == BackendKind::Asio {
        DsdMode::Native
    } else {
        DsdMode::Dop
    };
    let ctx = NegotiateCtx {
        backend,
        dsd_mode,
        dop_enabled_for_device: true,
        device_is_wrapper: false,
    };
    negotiate(src_fmt, &ctx)
        .map_err(|e| OutputError::BackendError(e.to_string()))?
        .into_iter()
        .find(|c| matches!(output.supports(&c.format), Ok(true)))
        .ok_or_else(|| OutputError::BackendError("no supported candidate".into()))
}

/// Waits up to 10 seconds for `shared.drained` to become `true`, then stops and closes `output`.
pub(crate) fn wait_for_drain_and_close<O: AudioOutput>(
    output: &mut O,
    shared: &OutputShared,
) -> Result<SessionReport, OutputError> {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !shared.drained.load(Ordering::Acquire) {
        if shared.error_code.load(Ordering::Acquire) != 0 {
            break;
        }
        if Instant::now() >= deadline {
            shared.set_error(OutputErrorFlags::RtStalled);
            let _ = output.stop();
            let _ = output.close();
            return Err(OutputError::RtStalled);
        }
        thread::sleep(Duration::from_micros(500));
    }
    let _ = output.stop();
    output.close()
}

/// Negotiates the first supported candidate for `path` on `output` and runs it to completion.
pub fn run_file_to_completion<O: AudioOutput>(
    path: &Path,
    output: &mut O,
    verify: bool,
) -> Result<PipelineRunReport, OutputError> {
    let decoder = PcmDecoder::open(path, verify)?;
    let candidate = select_supported_candidate(&decoder.source_format(), output)?;
    run_decoder_with_candidate(decoder, candidate, output, None)
}

/// Runs `path` through `output` using an explicit `Candidate` and optional custom ring size.
pub fn run_file_with_candidate<O: AudioOutput>(
    path: &Path,
    candidate: Candidate,
    output: &mut O,
    verify: bool,
    custom_ring_bytes: Option<usize>,
) -> Result<PipelineRunReport, OutputError> {
    let decoder = PcmDecoder::open(path, verify)?;
    run_decoder_with_candidate(decoder, candidate, output, custom_ring_bytes)
}

fn run_decoder_with_candidate<O: AudioOutput>(
    mut decoder: PcmDecoder,
    candidate: Candidate,
    output: &mut O,
    custom_ring_bytes: Option<usize>,
) -> Result<PipelineRunReport, OutputError> {
    let (source_format, streaminfo_md5) = (decoder.source_format(), decoder.streaminfo_md5());
    let shared = Arc::new(OutputShared::new());
    let (mut producer, consumer) = create_session_ring(&candidate.format, custom_ring_bytes);
    output
        .open(
            &candidate.format,
            consumer,
            Arc::clone(&shared),
            OpenOptions {
                hash_tap: true,
                native_bits: source_format.native_pcm_bits(),
            },
        )
        .map_err(|f| f.error)?;
    if let Err(e) = output.start() {
        let _ = output.close();
        return Err(e);
    }

    let stop_flag = AtomicBool::new(false);
    let mut decode_err: Option<OutputError> = None;
    loop {
        match decoder.decode_next_packet_to_ring(
            &candidate.format,
            &mut producer,
            &shared,
            &stop_flag,
        ) {
            Ok(DecodeOutcome::PacketWritten { .. }) => {}
            Ok(DecodeOutcome::Eof | DecodeOutcome::Stopped) => break,
            Err(e) => {
                decode_err = Some(e);
                break;
            }
        }
    }
    shared.eos.store(true, Ordering::Release);
    let session = wait_for_drain_and_close(output, &shared)?;
    if let Some(err) = decode_err {
        return Err(err);
    }
    Ok(PipelineRunReport {
        candidate,
        source_format,
        streaminfo_md5,
        session,
        shared,
    })
}

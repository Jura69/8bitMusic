// SPDX-License-Identifier: GPL-3.0-or-later

use crate::contract::format::{DeviceFormat, Encoding};
use crate::contract::output::OutputError;
use crate::contract::output_shared::OutputShared;
use crate::decode::pcm_decoder::{DecodeOutcome, PcmDecoder};
use crate::playback::decoder_prefetch::DecoderPrefetch;
use crate::playback::play_queue::TrackId;
use crate::playback::player_snapshot::PlayerCommand;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Internal message delivered to the `Player` control thread.
pub(crate) enum CtrlMsg {
    UserCmd(PlayerCommand, Option<SyncSender<Result<(), OutputError>>>),
    WorkerNeedPrefetch {
        track_id: TrackId,
        remaining_frames: Option<u64>,
        rate: u32,
    },
    WorkerTrackEof {
        track_id: TrackId,
        frames_decoded: u64,
    },
    WorkerError(OutputError),
    DeviceRemoved(SyncSender<()>),
    OverrideEncoding(Encoding, SyncSender<()>),
    Shutdown,
}

/// Command sent from the `Player` control thread to the active session decode worker.
pub(crate) enum WorkerCmd {
    PauseForSeek,
    SeekAndResume {
        target_frame: u64,
        replacement: Option<(TrackId, PcmDecoder)>,
    },
    ContinueGapless {
        track_id: TrackId,
        decoder: PcmDecoder,
    },
    Shutdown,
}

/// Handle to the active session decode thread.
pub(crate) struct SessionDecodeWorker {
    pub stop_flag: Arc<AtomicBool>,
    pub cmd_tx: Sender<WorkerCmd>,
    pub ack_rx: Receiver<Result<(), OutputError>>,
    pub handle: JoinHandle<()>,
}

struct WorkerState {
    track_id: TrackId,
    decoder: PcmDecoder,
    waiting_for_next: bool,
    prefetch_sent: bool,
    track_frames: u64,
}

impl SessionDecodeWorker {
    pub fn spawn(
        initial_track_id: TrackId,
        initial_decoder: PcmDecoder,
        dev_fmt: DeviceFormat,
        producer: rtrb::Producer<u8>,
        shared: Arc<OutputShared>,
        ctrl_tx: Sender<CtrlMsg>,
    ) -> Result<Self, OutputError> {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (ack_tx, ack_rx) = mpsc::channel();
        let stop_clone = Arc::clone(&stop_flag);
        let st = WorkerState {
            track_id: initial_track_id,
            decoder: initial_decoder,
            waiting_for_next: false,
            prefetch_sent: false,
            track_frames: 0,
        };
        let handle = thread::Builder::new()
            .name("bitmusic-player-decode".into())
            .spawn(move || {
                run_worker_loop(
                    st, dev_fmt, producer, shared, stop_clone, cmd_rx, ack_tx, ctrl_tx,
                )
            })
            .map_err(|e| OutputError::IoError(e.to_string()))?;
        Ok(Self {
            stop_flag,
            cmd_tx,
            ack_rx,
            handle,
        })
    }
    pub fn shutdown(self) {
        self.stop_flag.store(true, Ordering::Release);
        let _ = self.cmd_tx.send(WorkerCmd::Shutdown);
        self.handle.thread().unpark();
        let _ = self.handle.join();
    }
}
#[expect(clippy::too_many_arguments, reason = "owns every channel it drives")]
fn run_worker_loop(
    mut st: WorkerState,
    dev_fmt: DeviceFormat,
    mut producer: rtrb::Producer<u8>,
    shared: Arc<OutputShared>,
    stop_flag: Arc<AtomicBool>,
    cmd_rx: Receiver<WorkerCmd>,
    ack_tx: Sender<Result<(), OutputError>>,
    ctrl_tx: Sender<CtrlMsg>,
) {
    loop {
        while let Ok(cmd) = cmd_rx.try_recv() {
            if !process_cmd(cmd, &mut st, dev_fmt.encoding, &cmd_rx, &ack_tx) {
                return;
            }
        }
        if st.waiting_for_next {
            let Ok(cmd) = cmd_rx.recv() else { return };
            if !process_cmd(cmd, &mut st, dev_fmt.encoding, &cmd_rx, &ack_tx) {
                return;
            }
            continue;
        }
        if !st.prefetch_sent {
            let df = st.decoder.decoded_frames();
            let rem = st.decoder.total_frames().map(|tf| tf.saturating_sub(df));
            let rate = st.decoder.source_format().rate;
            if DecoderPrefetch::should_prefetch(rem, rate) {
                st.prefetch_sent = true;
                let _ = ctrl_tx.send(CtrlMsg::WorkerNeedPrefetch {
                    track_id: st.track_id,
                    remaining_frames: rem,
                    rate,
                });
            }
        }
        let res =
            st.decoder
                .decode_next_packet_to_ring(&dev_fmt, &mut producer, &shared, &stop_flag);
        match res {
            Ok(DecodeOutcome::PacketWritten { frames }) => {
                st.track_frames = st.track_frames.saturating_add(frames as u64);
            }
            Ok(DecodeOutcome::Stopped) => thread::sleep(Duration::from_micros(250)),
            Ok(DecodeOutcome::Eof) => {
                st.waiting_for_next = true;
                let eof = CtrlMsg::WorkerTrackEof {
                    track_id: st.track_id,
                    frames_decoded: st.track_frames,
                };
                let _ = ctrl_tx.send(eof);
            }
            Err(e) => {
                let _ = ctrl_tx.send(CtrlMsg::WorkerError(e));
                return;
            }
        }
    }
}
fn process_cmd(
    cmd: WorkerCmd,
    st: &mut WorkerState,
    enc: Encoding,
    cmd_rx: &Receiver<WorkerCmd>,
    ack_tx: &Sender<Result<(), OutputError>>,
) -> bool {
    match cmd {
        WorkerCmd::PauseForSeek => {
            let _ = ack_tx.send(Ok(()));
            cmd_rx
                .recv()
                .is_ok_and(|next| process_cmd(next, st, enc, cmd_rx, ack_tx))
        }
        WorkerCmd::SeekAndResume {
            target_frame: tf,
            replacement,
        } => {
            if let Some((new_id, new_dec)) = replacement {
                (st.track_id, st.decoder) = (new_id, new_dec);
            }
            let is_dop = st.decoder.dsd_info().is_some() && enc == Encoding::Dop;
            let sf = if is_dop { tf / 2 } else { tf };
            (st.waiting_for_next, st.prefetch_sent, st.track_frames) = (false, false, sf);
            let _ = ack_tx.send(st.decoder.seek_to_frame(tf));
            true
        }
        WorkerCmd::ContinueGapless { track_id, decoder } => {
            (st.track_id, st.decoder) = (track_id, decoder);
            (st.waiting_for_next, st.prefetch_sent, st.track_frames) = (false, false, 0);
            true
        }
        WorkerCmd::Shutdown => false,
    }
}

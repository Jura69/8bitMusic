// SPDX-License-Identifier: GPL-3.0-or-later

use crate::contract::format::BackendKind;
use crate::contract::output_shared::OutputShared;
use crate::decode::bit_perfect_status::{
    BitPerfectInput, BitPerfectStatus, evaluate_bit_perfect_status,
};
use crate::decode::endpoint_volume_integrity::EndpointVolumeIntegrity;
use crate::playback::play_queue::TrackId;
use crate::playback::track_boundaries::TrackBoundaries;
use std::sync::atomic::Ordering::Relaxed;

impl TrackBoundaries {
    pub fn set_backend(&mut self, backend: BackendKind) {
        self.backend = backend;
    }

    pub fn set_device_flags(&mut self, lossy_transport: bool, unverified_asio_wrapper: bool) {
        self.lossy_transport = lossy_transport;
        self.unverified_asio_wrapper = unverified_asio_wrapper;
    }

    pub fn set_endpoint_volume(&mut self, state: EndpointVolumeIntegrity, sh: &OutputShared) {
        self.endpoint_volume = state;
        if !state.is_altered() {
            return;
        }
        let Some(tid) = self.active_boundary(sh).map(|b| b.track_id) else {
            return;
        };
        if let Some(l) = self.ledger.iter_mut().find(|x| x.track_id == tid) {
            l.endpoint_altered = true;
        }
    }

    #[must_use]
    pub fn track_underruns(&self, track_id: TrackId) -> u64 {
        self.ledger
            .iter()
            .find(|l| l.track_id == track_id)
            .map_or(0, |l| l.underruns)
    }

    #[must_use]
    pub fn track_bit_perfect(&self, tid: TrackId, sh: &OutputShared) -> Option<BitPerfectStatus> {
        let l = self.ledger.iter().find(|x| x.track_id == tid)?;
        let act = self.active_boundary(sh).is_some_and(|b| b.track_id == tid);
        let [sid, mut wf, mut pv, mut mv] = l.telemetry;
        if act {
            wf = wf.max(sh.write_failures.load(Relaxed));
            pv = pv.max(sh.padding_violations.load(Relaxed));
            mv = mv.max(sh.marker_violations.load(Relaxed));
        }
        Some(evaluate_bit_perfect_status(&BitPerfectInput {
            backend: self.backend,
            source_format: Some(l.source_format),
            device_format: Some(l.device_format),
            track_underruns: l.underruns,
            silence_inside_data: sid,
            write_failures: wf,
            padding_violations: pv,
            marker_violations: mv,
            lossy_transport: self.lossy_transport,
            unverified_asio_wrapper: self.unverified_asio_wrapper,
            endpoint_volume: self.endpoint_volume.for_track(l.endpoint_altered),
        }))
    }
}

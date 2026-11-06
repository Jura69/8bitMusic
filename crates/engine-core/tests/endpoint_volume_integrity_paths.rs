// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_engine_core::{
    BackendKind, BitPerfectInput, DeviceFormat, Encoding, EndpointVolumeIntegrity as Evi,
    FileOutput, NotBitPerfectReason as R, OutputShared, Player, PlayerEvent, SourceFormat,
    SourceKind, TrackBoundaries, TrackBoundary, TrackId, TrackRef, evaluate_bit_perfect_status,
};
use bitmusic_test_fixtures::committed_fixtures_dir;
use std::time::Duration;

const SRC: SourceFormat = SourceFormat {
    rate: 96_000,
    channels: 2,
    kind: SourceKind::Pcm { bits: 24 },
};
const DEV: DeviceFormat = DeviceFormat {
    rate: 96_000,
    channels: 2,
    container_bytes: 3,
    valid_bits: 24,
    encoding: Encoding::Pcm,
};

fn input(endpoint_volume: Evi) -> BitPerfectInput {
    BitPerfectInput {
        backend: BackendKind::Asio,
        source_format: Some(SRC),
        device_format: Some(DEV),
        track_underruns: 0,
        silence_inside_data: 0,
        write_failures: 0,
        padding_violations: 0,
        marker_violations: 0,
        lossy_transport: false,
        unverified_asio_wrapper: false,
        endpoint_volume,
    }
}

fn boundary(id: u64, start: u64) -> TrackBoundary {
    TrackBoundary {
        track_id: TrackId(id),
        queue_index: 0,
        stream_frame_start: start,
        track_frame_offset: 0,
        duration_frames: None,
        source_format: SRC,
        device_format: DEV,
        bit_perfect_possible: true,
        underruns: 0,
    }
}

fn reasons(b: &TrackBoundaries, id: u64, sh: &OutputShared) -> Vec<R> {
    b.track_bit_perfect(TrackId(id), sh).unwrap().reasons
}

#[test]
fn evaluate_maps_each_endpoint_state_to_its_reason() {
    for s in [Evi::NotMonitored, Evi::NotApplicable, Evi::Untouched] {
        assert!(evaluate_bit_perfect_status(&input(s)).ok, "{s:?}");
    }
    let unv = evaluate_bit_perfect_status(&input(Evi::Unverified));
    assert_eq!(unv.reasons, vec![R::EndpointVolumeUnverified]);
    assert_eq!(unv.reasons[0].code(), "ENDPOINT_VOLUME_UNVERIFIED");
    let alt = evaluate_bit_perfect_status(&input(Evi::Altered));
    assert_eq!(alt.reasons, vec![R::EndpointVolumeAltered]);
    assert_eq!(alt.reasons[0].code(), "ENDPOINT_VOLUME_ALTERED");
}

#[test]
fn altered_sticks_to_the_active_track_and_next_track_starts_clean() {
    let sh = OutputShared::new();
    let mut b = TrackBoundaries::default();
    b.set_backend(BackendKind::Asio);
    b.set_endpoint_volume(Evi::Untouched, &sh);
    b.record_boundary(boundary(1, 0));
    assert!(reasons(&b, 1, &sh).is_empty());
    b.set_endpoint_volume(Evi::Altered, &sh);
    assert_eq!(reasons(&b, 1, &sh), vec![R::EndpointVolumeAltered]);
    b.set_endpoint_volume(Evi::Untouched, &sh);
    assert_eq!(reasons(&b, 1, &sh), vec![R::EndpointVolumeAltered]);
    b.record_boundary(boundary(2, 0));
    assert!(reasons(&b, 2, &sh).is_empty());
}

#[test]
fn unverified_is_live_and_does_not_stick() {
    let sh = OutputShared::new();
    let mut b = TrackBoundaries::default();
    b.set_backend(BackendKind::WasapiExclusive);
    b.set_endpoint_volume(Evi::Unverified, &sh);
    b.record_boundary(boundary(1, 0));
    assert_eq!(reasons(&b, 1, &sh), vec![R::EndpointVolumeUnverified]);
    b.set_endpoint_volume(Evi::Untouched, &sh);
    assert!(reasons(&b, 1, &sh).is_empty());
}

#[test]
fn track_starting_while_altered_is_marked_even_after_unity_returns() {
    let sh = OutputShared::new();
    let mut b = TrackBoundaries::default();
    b.set_backend(BackendKind::Asio);
    b.set_endpoint_volume(Evi::Altered, &sh);
    b.record_boundary(boundary(5, 0));
    b.set_endpoint_volume(Evi::Untouched, &sh);
    assert_eq!(reasons(&b, 5, &sh), vec![R::EndpointVolumeAltered]);
}

#[test]
fn player_command_updates_snapshot_and_emits_once_per_change() {
    let f16 = committed_fixtures_dir().join("flac_16_44100.flac");
    let player = Player::new(FileOutput::lockstep()).unwrap();
    player.load(vec![TrackRef::new(1, &f16)], 0).unwrap();
    player.play().unwrap();
    assert!(player.wait_until_stopped(Duration::from_secs(10)));
    let has = |r: R| player.snapshot().bit_perfect.reasons.contains(&r);
    assert!(!has(R::EndpointVolumeAltered) && !has(R::EndpointVolumeUnverified));
    let _ = player.drain_events();
    player
        .set_endpoint_volume_integrity(Evi::Unverified)
        .unwrap();
    assert!(has(R::EndpointVolumeUnverified));
    player
        .set_endpoint_volume_integrity(Evi::Unverified)
        .unwrap();
    player.set_endpoint_volume_integrity(Evi::Altered).unwrap();
    player
        .set_endpoint_volume_integrity(Evi::Untouched)
        .unwrap();
    assert!(has(R::EndpointVolumeAltered) && !has(R::EndpointVolumeUnverified));
    let changes = player
        .drain_events()
        .into_iter()
        .filter(|e| matches!(e, PlayerEvent::BitPerfectChanged(_)))
        .count();
    assert_eq!(changes, 2);
}

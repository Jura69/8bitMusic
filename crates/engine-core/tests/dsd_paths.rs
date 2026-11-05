// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_engine_core::*;
use bitmusic_test_fixtures::{
    dff_writer::*, dsd_reference::*, dsf_writer::*, fixture_cache::fixture_cache_dir,
};
use std::sync::atomic::Ordering::{Acquire, Release};
use std::time::Duration;

const fn cand(rate: u32, cb: u8, vb: u8, encoding: Encoding) -> Candidate {
    let format = DeviceFormat {
        rate,
        channels: 2,
        container_bytes: cb,
        valid_bits: vb,
        encoding,
    };
    Candidate {
        format,
        bit_perfect_possible: true,
    }
}

fn build_handcrafted_dsf(lsb_first: bool, meta_ptr: u64) -> Vec<u8> {
    let total_sz: u64 = 92 + 8192 + if meta_ptr > 0 { 10 } else { 0 };
    let mut b = Vec::with_capacity(total_sz as usize);
    b.extend_from_slice(b"DSD ");
    for v in [28u64, total_sz, meta_ptr] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b.extend_from_slice(b"fmt ");
    b.extend_from_slice(&52u64.to_le_bytes());
    let bps = if lsb_first { 1 } else { 8 };
    for v in [1u32, 0, 2, 2, 2_822_400, bps, 16, 0, 4096, 0] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b.extend_from_slice(b"data");
    b.extend_from_slice(&(12u64 + 8192).to_le_bytes());
    let (mut ch0, mut ch1) = (vec![0xFFu8; 4096], vec![0xFFu8; 4096]);
    (ch0[0], ch0[1], ch1[0], ch1[1]) = (0x80, 0xF0, 0x40, 0xAA);
    b.extend_from_slice(&ch0);
    b.extend_from_slice(&ch1);
    if meta_ptr > 0 {
        b.extend_from_slice(b"ID3\x04\x00\x00\x00\x00\x00\x00");
    }
    b
}

#[test]
fn handcrafted_dsf_and_dff_byte_arrays_and_defensive_errors() {
    let (i_l, p_l) = parse_dsf_bytes(&build_handcrafted_dsf(true, 0)).unwrap();
    assert_eq!((i_l.dsd_rate_hz, i_l.channels), (2_822_400, 2));
    assert_eq!((i_l.byte_frames, p_l), (2, vec![0x01, 0x02, 0x0F, 0x55]));
    let (i_m, p_m) = parse_dsf_bytes(&build_handcrafted_dsf(false, 8284)).unwrap();
    assert!(p_m == vec![0x80, 0x40, 0xF0, 0xAA] && i_m.metadata_pointer == Some(8284));
    let dff = [
        &b"FRM8\x00\x00\x00\x00\x00\x00\x00\x70DSD PROP\x00\x00\x00\x00\x00\x00\x00\x3ESND "[..],
        b"FS  \x00\x00\x00\x00\x00\x00\x00\x04\x00\x2B\x11\x00",
        b"CHNL\x00\x00\x00\x00\x00\x00\x00\x0A\x00\x02SLFTSRGT",
        b"CMPR\x00\x00\x00\x00\x00\x00\x00\x08DSD \x03raw",
        b"DSD \x00\x00\x00\x00\x00\x00\x00\x04\x12\x34\x56\x78ID3 \x00\x00\x00\x00\x00\x00\x00\x06ID3tag",
    ]
    .concat();
    let (di, db) = parse_dff_bytes(&dff).unwrap();
    assert_eq!((di.dsd_rate_hz, di.channels), (2_822_400, 2));
    assert_eq!((di.byte_frames, db), (2, vec![0x12, 0x34, 0x56, 0x78]));
    assert_eq!(di.id3_offset_len, Some((118, 6)));
    let mut bad_trunc = build_handcrafted_dsf(true, 0);
    bad_trunc.truncate(200);
    let tr_res = parse_dsf_bytes(&bad_trunc);
    assert!(matches!(tr_res, Err(DsdError::TruncatedChunk { .. })));
    let dst_path = fixture_cache_dir().join("dsd_defensive/compressed_dst.dff");
    write_dff_dst_stub(&dst_path, 2_822_400, 2).unwrap();
    let dst_bytes = std::fs::read(&dst_path).unwrap();
    assert_eq!(parse_dff_bytes(&dst_bytes), Err(DsdError::UnsupportedDst));
    assert!(analyze_source(&dst_path).is_err());
}

#[test]
fn dsf_and_dff_dop_3b24_4b32_and_native_dsd_hash_parity() {
    let dir = fixture_cache_dir().join("dsd_parity");
    let prng_bytes = prng_dsd_stream(0xD5D0_0064_CAFE, 5_000, 2);
    let exp_nat = compute_dsd_md5(&prng_bytes);
    let exp_d3 = compute_reference_dop_md5(&prng_bytes, 2, 3);
    let exp_d4 = compute_reference_dop_md5(&prng_bytes, 2, 4);
    let (dsf_lsb, dsf_msb, dff_path) = (dir.join("l.dsf"), dir.join("m.dsf"), dir.join("t.dff"));
    write_dsf_file(&dsf_lsb, 2_822_400, 2, true, &prng_bytes).unwrap();
    write_dsf_file(&dsf_msb, 2_822_400, 2, false, &prng_bytes).unwrap();
    write_dff_file(&dff_path, 2_822_400, 2, &prng_bytes).unwrap();
    let cands = [
        (cand(176_400, 3, 24, Encoding::Dop), exp_d3),
        (cand(176_400, 4, 32, Encoding::Dop), exp_d4),
        (cand(2_822_400, 1, 8, Encoding::NativeDsd), exp_nat),
    ];
    for path in [&dsf_lsb, &dsf_msb, &dff_path] {
        let spec = analyze_source(path).unwrap();
        assert_eq!((spec.format.rate, spec.total_frames), (2_822_400, 5_000));
        for (c, exp_raw) in cands {
            let mut out = FileOutput::lockstep();
            let rep = run_file_with_candidate(path, c, &mut out, true, None).unwrap();
            let tap = rep.session.tap.unwrap();
            assert_eq!((tap.md5_native, tap.md5_device_raw), (exp_nat, exp_raw));
            assert_eq!(tap.marker_violations + tap.padding_violations, 0);
            assert_eq!(tap.silence_inside_data, 0);
        }
    }
}

#[test]
fn dop_seek_odd_k3_underrun_and_one_second_pause_preserve_markers() {
    let dir = fixture_cache_dir().join("dsd_rt_edge");
    let prng_bytes = prng_dsd_stream(0xD5D0_ED6E_0001, 8_820, 2);
    let dsf_path = dir.join("edge.dsf");
    write_dsf_file(&dsf_path, 2_822_400, 2, true, &prng_bytes).unwrap();
    let mut sess = PipelineSession::open(&dsf_path, PacedOutput::new(256), true).unwrap();
    std::thread::sleep(Duration::from_millis(5));
    sess.seek(4_200).unwrap();
    let tap = sess.finish().unwrap().session.tap.unwrap();
    assert_eq!(tap.marker_violations + tap.padding_violations, 0);
    assert_eq!(tap.md5_native, compute_dsd_md5(&prng_bytes[4_200 * 2..]));
    let fmt = cand(176_400, 3, 24, Encoding::Dop).format;
    let shared = OutputShared::new();
    let (mut prod, mut cons) = rtrb::RingBuffer::<u8>::new(64 * 1024);
    let mut tap = HashTap::with_native_bits(fmt, 24);
    let mut reader = RtRingReader::new(fmt, 2, 0);
    let mut ring_in = Vec::with_capacity(prng_bytes.len());
    for b in prng_bytes.as_chunks::<4>().0 {
        ring_in.extend_from_slice(&[b[0], b[2], b[1], b[3]]);
    }
    prod.push_entire_slice(&ring_in[..1200]).unwrap();
    let mut buf3 = [0u8; 3 * 6];
    while cons.slots() > 0 {
        let s = reader.pull_period(&mut cons, &shared, Some(&mut tap), &mut buf3, false);
        reader.commit_period(&buf3, s, &shared, Some(&mut tap));
    }
    let su = reader.pull_period(&mut cons, &shared, Some(&mut tap), &mut buf3, false);
    reader.commit_period(&buf3, su, &shared, Some(&mut tap));
    assert_eq!((su.silence_frames, su.was_streaming_underrun), (3, true));
    shared.dsd_pause_silence.store(true, Release);
    let mut buf100 = [0u8; 100 * 6];
    for _ in 0..1764 {
        let sp = reader.pull_period(&mut cons, &shared, Some(&mut tap), &mut buf100, false);
        assert!((sp.data_frames, sp.silence_frames) == (0, 100) && !sp.was_streaming_underrun);
        let chks = buf100.as_chunks::<3>().0;
        assert!(chks.iter().all(|s| s[0] == 0x69 && s[1] == 0x69));
        reader.commit_period(&buf100, sp, &shared, Some(&mut tap));
    }
    shared.dsd_pause_silence.store(false, Release);
    prod.push_entire_slice(&ring_in[1200..]).unwrap();
    shared.eos.store(true, Release);
    while !shared.drained.load(Acquire) {
        let s = reader.pull_period(&mut cons, &shared, Some(&mut tap), &mut buf3, false);
        reader.commit_period(&buf3, s, &shared, Some(&mut tap));
    }
    let r = tap.report();
    assert_eq!(r.marker_violations + r.padding_violations, 0);
    assert_eq!(r.md5_native, compute_dsd_md5(&prng_bytes));
}

#[test]
fn dsd_negotiation_opt_in_and_gapless_two_dsf_tracks() {
    let dsd = |r| SourceFormat {
        rate: r,
        channels: 2,
        kind: SourceKind::Dsd { dsd_rate_hz: r },
    };
    let mut ctx = NegotiateCtx {
        backend: BackendKind::WasapiExclusive,
        dsd_mode: DsdMode::Dop,
        dop_enabled_for_device: false,
        device_is_wrapper: false,
    };
    let e_off = negotiate(&dsd(2_822_400), &ctx);
    assert_eq!(e_off, Err(NegotiateError::DopNotEnabledForDevice));
    ctx.dop_enabled_for_device = true;
    let e_512 = negotiate(&dsd(22_579_200), &ctx);
    assert_eq!(e_512, Err(NegotiateError::DsdRateRequiresNativeAsio));
    assert!(is_known_dop_device("ONIX_XI1 ASIO"));
    let dir = fixture_cache_dir().join("dsd_gapless");
    let b1 = prng_dsd_stream(0x1111, 4_400, 2);
    let b2 = prng_dsd_stream(0x2222, 4_600, 2);
    let (p1, p2) = (dir.join("g1.dsf"), dir.join("g2.dsf"));
    write_dsf_file(&p1, 2_822_400, 2, true, &b1).unwrap();
    write_dsf_file(&p2, 2_822_400, 2, false, &b2).unwrap();
    let combined = [b1.as_slice(), b2.as_slice()].concat();
    let mut opts = PlayerOptions::default();
    (opts.backend, opts.dop_enabled_for_device) = (BackendKind::File, true);
    let player = Player::with_options(FileOutput::lockstep(), opts).unwrap();
    let q = vec![TrackRef::new(1, p1), TrackRef::new(2, p2)];
    player.load(q, 0).unwrap();
    player.play().unwrap();
    assert!(player.wait_until_stopped(Duration::from_secs(5)) && player.reopen_count() == 0);
    let tap = player.session_reports()[0].tap.unwrap();
    let exp_raw = compute_reference_dop_md5(&combined, 2, 3);
    assert_eq!(tap.md5_native, compute_dsd_md5(&combined));
    assert_eq!(tap.md5_device_raw, exp_raw);
    assert_eq!(tap.silence_inside_data + tap.marker_violations, 0);
}

// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_engine_core::*;
use bitmusic_output_asio::{
    fake_asio_driver::{FakeAsioDriver, FakeDriverConfig},
    ffi_iasio_vtable::*,
    rt_callbacks::in_callback_count,
    *,
};
use bitmusic_test_fixtures::{
    dsd_reference::{compute_dsd_md5, compute_reference_dop_md5, prng_dsd_stream},
    dsf_writer::write_dsf_file,
    fixture_cache::fixture_cache_dir,
    signal::prng_full_scale_signal,
    wav_writer::write_wav_pcm,
};
use core::mem::{offset_of, size_of};
use std::sync::{Arc, atomic::Ordering};
use std::time::{Duration, Instant};
use windows::Win32::System::Registry::*;
use windows::core::PCWSTR;

const fn dev_fmt(rate: u32, cb: u8, vb: u8, encoding: Encoding) -> DeviceFormat {
    DeviceFormat {
        rate,
        channels: 2,
        container_bytes: cb,
        valid_bits: vb,
        encoding,
    }
}
fn ring_and_shared(n: usize) -> (rtrb::Producer<u8>, rtrb::Consumer<u8>, Arc<OutputShared>) {
    let (p, c) = rtrb::RingBuffer::new(n);
    (p, c, Arc::new(OutputShared::new()))
}
fn fake_out(f: impl FnOnce(&mut FakeDriverConfig)) -> (AsioOutput, FakeDriverConfig) {
    let mut cfg = FakeDriverConfig::default();
    f(&mut cfg);
    let fac = FakeAsioDriver::into_factory(cfg.clone());
    (AsioOutput::with_driver_factory(fac), cfg)
}
#[test]
fn ffi_struct_and_vtable_layouts_match_steinberg_x64_abi() {
    assert!(size_of::<AsioBufferInfo>() == 24 && offset_of!(AsioBufferInfo, buffers) == 8);
    assert!(size_of::<AsioChannelInfo>() == 52 && offset_of!(AsioChannelInfo, sample_type) == 16);
    assert!(offset_of!(AsioChannelInfo, name) == 20 && size_of::<AsioCallbacks>() == 32);
    assert!(offset_of!(AsioCallbacks, buffer_switch_time_info) == 24);
    assert!(size_of::<AsioTime>() == 148 && offset_of!(AsioTime, time_code) == 64);
    assert!(size_of::<AsioIoFormat>() == 512 && offset_of!(AsioIoFormat, future) == 4);
    assert!(size_of::<IAsioVtable>() == 24 * 8 && offset_of!(IAsioVtable, init) == 3 * 8);
    assert!(offset_of!(IAsioVtable, create_buffers) == 19 * 8);
    assert!(offset_of!(IAsioVtable, future) == 22 * 8);
    assert!(offset_of!(IAsioVtable, output_ready) == 23 * 8);
    assert_eq!(read_bounded_cstr(&[b'X'; 32]).len(), 32);
    for cb in [1u8, 2, 3, 4] {
        let n = 16usize;
        let src: Vec<u8> = (0..(n * 2 * cb as usize)).map(|i| (i as u8) ^ 90).collect();
        let (mut c0, mut c1) = (vec![0u8; n * cb as usize], vec![0u8; n * cb as usize]);
        let mut dst = vec![0u8; src.len()];
        // SAFETY: `c0` and `c1` are sized for `n * cb` bytes.
        unsafe {
            deinterleave_stereo_to_asio_buffers(&src, c0.as_mut_ptr(), c1.as_mut_ptr(), n, cb);
            reinterleave_asio_buffers_to_scratch(c0.as_ptr(), c1.as_ptr(), &mut dst, n, cb);
        }
        assert_eq!(src, dst);
    }
}
struct HkcuKeyGuard(Vec<u16>);
impl Drop for HkcuKeyGuard {
    fn drop(&mut self) {
        // SAFETY: Deletes temporary test subkey under `HKCU\Software\Classes\CLSID`.
        let _ = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, PCWSTR(self.0.as_ptr())) };
    }
}
#[test]
fn hkcu_com_hijack_guard_blocks_overridden_clsid() {
    let clsid = "{D00DBEEF-1234-4567-89AB-CDEF01234567}";
    let key = format!("Software\\Classes\\CLSID\\{clsid}");
    let wide: Vec<u16> = key.encode_utf16().chain([0]).collect();
    let mut hkey = HKEY::default();
    // SAFETY: Creates and closes temporary test registry key in `HKCU` cleaned up by `HkcuKeyGuard`.
    unsafe {
        let rc = RegCreateKeyW(HKEY_CURRENT_USER, PCWSTR(wide.as_ptr()), &mut hkey);
        assert_eq!(rc.0, 0);
        let _ = RegCloseKey(hkey);
    }
    let guard = HkcuKeyGuard(wide);
    let err = verify_clsid_not_overridden(clsid).unwrap_err();
    assert!(err.to_string().contains("HKCU"));
    drop(guard);
    assert!(verify_clsid_not_overridden(clsid).is_ok());
}
fn verify_fake_driver_dsd_and_dop(dir: &std::path::Path) {
    let dsf = dir.join("fake_dsd64.dsf");
    let raw = prng_dsd_stream(0x55AA_1234, 4_096, 2);
    write_dsf_file(&dsf, 2_822_400, 2, false, &raw).unwrap();
    let (exp_nat, exp_dop) = (compute_dsd_md5(&raw), compute_reference_dop_md5(&raw, 2, 4));
    let dsd_fmt = dev_fmt(2_822_400, 1, 8, Encoding::NativeDsd);
    let (mut out_dsd, cfg_dsd) = fake_out(|c| c.preferred_buffer_size = 512);
    assert!(out_dsd.supports(&dsd_fmt).unwrap());
    let c_dsd = Candidate {
        format: dsd_fmt,
        bit_perfect_possible: true,
    };
    let r_dsd = run_file_with_candidate(&dsf, c_dsd, &mut out_dsd, true, None).unwrap();
    let tap_dsd = r_dsd.session.tap.unwrap();
    assert!(tap_dsd.md5_native == exp_nat && tap_dsd.md5_device_raw == exp_nat);
    let io_fmt = cfg_dsd.current_io_format.load(Ordering::Acquire);
    assert_eq!(io_fmt, kASIOPCMFormat);
    let ctx_dop = NegotiateCtx {
        backend: BackendKind::Asio,
        dsd_mode: DsdMode::Dop,
        dop_enabled_for_device: true,
        device_is_wrapper: false,
    };
    let spec = analyze_source(&dsf).unwrap();
    let cand_dop = negotiate(&spec.format, &ctx_dop).unwrap().remove(1);
    let (mut out_dop, _) = fake_out(|c| c.preferred_buffer_size = 512);
    let r_dop = run_file_with_candidate(&dsf, cand_dop, &mut out_dop, true, None).unwrap();
    let tap_dop = r_dop.session.tap.unwrap();
    assert!(tap_dop.md5_native == exp_nat && tap_dop.md5_device_raw == exp_dop);
    assert_eq!(tap_dop.marker_violations, 0);
    let (mut out_bad, cfg_bad) = fake_out(|c| {
        (c.dsd_sample_type_after_set, c.preferred_buffer_size) = (ASIOSTInt32LSB, 512);
    });
    let (mut p_b, c_b, sh_b) = ring_and_shared(1024);
    p_b.push(0x7E).unwrap();
    let opts = OpenOptions::default();
    let sh_b_cl = Arc::clone(&sh_b);
    let fail = out_bad.open(&dsd_fmt, c_b, sh_b_cl, opts).unwrap_err();
    assert!(fail.error.to_string().contains("DsdModeNotActive"));
    assert!(cfg_bad.buffers_disposed.load(Ordering::Acquire));
    let io_bad = cfg_bad.current_io_format.load(Ordering::Acquire);
    assert_eq!(io_bad, kASIOPCMFormat);
    assert_eq!(cfg_bad.total_callbacks.load(Ordering::Acquire), 0);
    assert_eq!(sh_b.frames_played.load(Ordering::Acquire), 0);
    assert_eq!(fail.consumer.slots(), 1);
}
#[test]
fn fake_driver_pcm_dsd_dop_error_paths_and_1000x_teardown() {
    let fmt = dev_fmt(48_000, 4, 32, Encoding::Pcm);
    let opts = OpenOptions::default();
    let (e19, e99) = (
        OutputError::AsioFloatOnly,
        OutputError::FormatNotSupported(fmt),
    );
    for (st, exp) in [(ASIOSTFloat32LSB, e19), (99, e99)] {
        assert!(asio_sample_type_to_pcm_container(st).is_err());
        let (mut o, _) = fake_out(|c| c.sample_type = st);
        assert_eq!(o.supports(&fmt), Err(exp));
    }
    let (_p, cons, sh0) = ring_and_shared(1024);
    let (mut out_sr, _) = fake_out(|c| c.sample_rate_mismatch_offset = 100.0);
    let sr_err = out_sr.open(&fmt, cons, sh0, opts).unwrap_err();
    assert!(sr_err.error.to_string().contains("SampleRateMismatch"));
    let (mut out1, _) = fake_out(|_| {});
    let (_p1, c1, shared1) = ring_and_shared(1024);
    out1.open(&fmt, c1, Arc::clone(&shared1), opts).unwrap();
    let (mut p2, c2, sh2) = ring_and_shared(256);
    p2.push(0xAB).unwrap();
    let (mut out2, _) = fake_out(|_| {});
    let fail_busy = out2.open(&fmt, c2, sh2, opts).unwrap_err();
    assert!(fail_busy.error.to_string().contains("AsioBusy") && fail_busy.consumer.slots() == 1);
    shared1.flush_epoch_req.store(19, Ordering::Release);
    let deadline = Instant::now() + Duration::from_millis(100);
    while shared1.flush_epoch_ack.load(Ordering::Acquire) != 19 {
        assert!(Instant::now() < deadline, "stopped flush ack > 100ms");
        std::thread::sleep(Duration::from_millis(2));
    }
    out1.close().unwrap();
    let dir = fixture_cache_dir().join("asio_fake_tests");
    std::fs::create_dir_all(&dir).unwrap();
    let wav = dir.join("fake_reset_48k.wav");
    let sig = prng_full_scale_signal(0x77, 4_800, 2, 16);
    write_wav_pcm(&wav, 48_000, 2, 16, &sig).unwrap();
    let (out_rst, _) = fake_out(|c| {
        (c.preferred_buffer_size, c.trigger_reset_at_cb) = (256, Some(4));
        c.callback_sleep = Some(Duration::from_millis(1));
    });
    let player = Player::new(out_rst).unwrap();
    player.load(vec![TrackRef::new(1, wav)], 0).unwrap();
    player.play().unwrap();
    assert!(player.wait_until_stopped(Duration::from_secs(10)) && player.reopen_count() >= 1);
    drop(player);
    verify_fake_driver_dsd_and_dop(&dir);
    let (_, fast_cfg) = fake_out(|c| (c.preferred_buffer_size, c.callback_sleep) = (32, None));
    let fac_fast = FakeAsioDriver::into_factory(fast_cfg);
    for _ in 0..1_000 {
        let mut out = AsioOutput::with_driver_factory(fac_fast.clone());
        let (_prod, cons, sh) = ring_and_shared(1024);
        out.open(&fmt, cons, Arc::clone(&sh), opts).unwrap();
        out.start().unwrap();
        while sh.frames_played.load(Ordering::Relaxed) == 0 {
            std::thread::yield_now();
        }
        out.close().unwrap();
        assert_eq!(in_callback_count(), 0);
    }
}

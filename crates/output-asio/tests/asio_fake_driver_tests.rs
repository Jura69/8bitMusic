// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_engine_core::{
    AudioOutput, DeviceFormat, Encoding, OpenOptions, OutputShared, Player, TrackRef,
};
use bitmusic_output_asio::{
    AsioOutput, AsioSpecificError, asio_sample_type_to_pcm_container,
    deinterleave_stereo_to_asio_buffers,
    fake_asio_driver::{FakeAsioDriver, FakeDriverConfig},
    ffi_iasio_vtable::{
        ASIOSTInt32LSB24, AsioBufferInfo, AsioCallbacks, AsioChannelInfo, AsioIoFormat, AsioTime,
        IAsioVtable, read_bounded_cstr,
    },
    reinterleave_asio_buffers_to_scratch,
    rt_callbacks::in_callback_count,
    verify_clsid_not_overridden,
};
use bitmusic_test_fixtures::{
    fixture_cache::fixture_cache_dir, signal::prng_full_scale_signal, wav_writer::write_wav_pcm,
};
use core::mem::{offset_of, size_of};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, RegCloseKey, RegCreateKeyW, RegDeleteKeyW,
};
use windows::core::PCWSTR;

const fn pcm_32(rate: u32) -> DeviceFormat {
    DeviceFormat {
        rate,
        channels: 2,
        container_bytes: 4,
        valid_bits: 32,
        encoding: Encoding::Pcm,
    }
}

fn ring_and_shared(n: usize) -> (rtrb::Producer<u8>, rtrb::Consumer<u8>, Arc<OutputShared>) {
    let (p, c) = rtrb::RingBuffer::new(n);
    (p, c, Arc::new(OutputShared::new()))
}

#[test]
fn ffi_struct_and_vtable_layouts_match_steinberg_x64_abi() {
    assert_eq!(size_of::<AsioBufferInfo>(), 24);
    assert_eq!(offset_of!(AsioBufferInfo, is_input), 0);
    assert_eq!(offset_of!(AsioBufferInfo, channel_num), 4);
    assert_eq!(offset_of!(AsioBufferInfo, buffers), 8);
    assert_eq!(size_of::<AsioChannelInfo>(), 52);
    assert_eq!(offset_of!(AsioChannelInfo, channel), 0);
    assert_eq!(offset_of!(AsioChannelInfo, is_input), 4);
    assert_eq!(offset_of!(AsioChannelInfo, is_active), 8);
    assert_eq!(offset_of!(AsioChannelInfo, channel_group), 12);
    assert_eq!(offset_of!(AsioChannelInfo, sample_type), 16);
    assert_eq!(offset_of!(AsioChannelInfo, name), 20);
    assert_eq!(size_of::<AsioCallbacks>(), 32);
    assert_eq!(offset_of!(AsioCallbacks, buffer_switch), 0);
    assert_eq!(offset_of!(AsioCallbacks, sample_rate_did_change), 8);
    assert_eq!(offset_of!(AsioCallbacks, asio_message), 16);
    assert_eq!(offset_of!(AsioCallbacks, buffer_switch_time_info), 24);
    assert_eq!(size_of::<AsioTime>(), 148);
    assert_eq!(offset_of!(AsioTime, reserved), 0);
    assert_eq!(offset_of!(AsioTime, time_info), 16);
    assert_eq!(offset_of!(AsioTime, time_code), 64);
    assert_eq!(size_of::<AsioIoFormat>(), 512);
    assert_eq!(offset_of!(AsioIoFormat, format_type), 0);
    assert_eq!(offset_of!(AsioIoFormat, future), 4);
    assert_eq!(size_of::<IAsioVtable>(), 24 * 8);
    assert_eq!(offset_of!(IAsioVtable, init), 3 * 8);
    assert_eq!(offset_of!(IAsioVtable, create_buffers), 19 * 8);
    assert_eq!(offset_of!(IAsioVtable, future), 22 * 8);
    assert_eq!(offset_of!(IAsioVtable, output_ready), 23 * 8);
    assert_eq!(read_bounded_cstr(&[b'X'; 32]).len(), 32);

    for cb in [2u8, 3, 4] {
        let n = 16usize;
        let src: Vec<u8> = (0..(n * 2 * cb as usize)).map(|i| (i as u8) ^ 90).collect();
        let mut c0 = vec![0u8; n * cb as usize];
        let (mut c1, mut dst) = (c0.clone(), vec![0u8; src.len()]);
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
    let subkey = format!("Software\\Classes\\CLSID\\{clsid}");
    let wide: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let mut hkey = HKEY::default();
    // SAFETY: Creates temporary test registry key in `HKCU` cleaned up by `HkcuKeyGuard`.
    let st = unsafe { RegCreateKeyW(HKEY_CURRENT_USER, PCWSTR(wide.as_ptr()), &mut hkey) };
    assert_eq!(st.0, 0);
    // SAFETY: Closes opened handle before guard deletes the key.
    let _ = unsafe { RegCloseKey(hkey) };
    let guard = HkcuKeyGuard(wide);
    let expected = Err(AsioSpecificError::DriverRegistrationOverridden {
        clsid: clsid.into(),
    });
    assert_eq!(verify_clsid_not_overridden(clsid), expected);
    drop(guard);
    assert!(verify_clsid_not_overridden(clsid).is_ok());
}

#[test]
fn fake_driver_error_paths_busy_guard_stopped_flush_reset_and_1000x_teardown() {
    let (fmt, opts) = (pcm_32(48_000), OpenOptions::default());
    assert_eq!(
        asio_sample_type_to_pcm_container(ASIOSTInt32LSB24),
        Err(AsioSpecificError::UnsupportedAsioSampleType(27))
    );
    let fac_27 = FakeAsioDriver::into_factory(FakeDriverConfig {
        sample_type: ASIOSTInt32LSB24,
        ..FakeDriverConfig::default()
    });
    let mut out_27 = AsioOutput::with_driver_factory(fac_27);
    let e27 = out_27.supports(&fmt).unwrap_err();
    assert!(e27.to_string().contains("27"));

    let fac_sr = FakeAsioDriver::into_factory(FakeDriverConfig {
        sample_rate_mismatch_offset: 100.0,
        ..FakeDriverConfig::default()
    });
    let mut out_sr = AsioOutput::with_driver_factory(fac_sr);
    let (_p, cons, sh0) = ring_and_shared(1024);
    let fail_sr = out_sr.open(&fmt, cons, sh0, opts).unwrap_err();
    assert!(fail_sr.error.to_string().contains("SampleRateMismatch"));

    let fac_ok = FakeAsioDriver::into_factory(FakeDriverConfig::default());
    let mut out1 = AsioOutput::with_driver_factory(fac_ok.clone());
    let (_p1, c1, shared1) = ring_and_shared(1024);
    out1.open(&fmt, c1, Arc::clone(&shared1), opts).unwrap();

    let (mut p2, c2, sh2) = ring_and_shared(256);
    p2.push(0xAB).unwrap();
    let mut out2 = AsioOutput::with_driver_factory(fac_ok);
    let fail_busy = out2.open(&fmt, c2, sh2, opts).unwrap_err();
    assert!(fail_busy.error.to_string().contains("AsioBusy"));
    assert_eq!(fail_busy.consumer.slots(), 1);

    shared1.flush_epoch_req.store(19, Ordering::Release);
    let deadline = Instant::now() + Duration::from_millis(100);
    while shared1.flush_epoch_ack.load(Ordering::Acquire) != 19 {
        assert!(Instant::now() < deadline, "stopped flush ack > 100ms");
        std::thread::sleep(Duration::from_millis(2));
    }
    out1.close().unwrap();

    let dir = fixture_cache_dir().join("asio_fake_tests");
    std::fs::create_dir_all(&dir).unwrap();
    let (wav, sig) = (
        dir.join("fake_reset_48k.wav"),
        prng_full_scale_signal(0x77, 4_800, 2, 16),
    );
    write_wav_pcm(&wav, 48_000, 2, 16, &sig).unwrap();
    let fac_rst = FakeAsioDriver::into_factory(FakeDriverConfig {
        preferred_buffer_size: 256,
        callback_sleep: Some(Duration::from_millis(1)),
        trigger_reset_at_cb: Some(4),
        ..FakeDriverConfig::default()
    });
    let player = Player::new(AsioOutput::with_driver_factory(fac_rst)).unwrap();
    player.load(vec![TrackRef::new(1, wav)], 0).unwrap();
    player.play().unwrap();
    assert!(player.wait_until_stopped(Duration::from_secs(10)));
    assert!(player.reopen_count() >= 1);
    drop(player);

    let fac_fast = FakeAsioDriver::into_factory(FakeDriverConfig {
        preferred_buffer_size: 32,
        callback_sleep: None,
        ..FakeDriverConfig::default()
    });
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

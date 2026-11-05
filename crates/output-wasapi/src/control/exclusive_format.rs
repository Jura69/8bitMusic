// SPDX-License-Identifier: GPL-3.0-or-later

use crate::control::device_enumeration::map_wasapi_error;
use crate::control::exclusive_endpoint_seam::{ExclusiveEndpoint, WasapiExclusiveEndpoint};
use bitmusic_engine_core::{DeviceFormat, Encoding, OutputError};
use wasapi::{
    SPEAKER_FRONT_CENTER, SPEAKER_FRONT_LEFT, SPEAKER_FRONT_RIGHT, SampleType, WasapiError,
    WaveFormat, make_channelmasks,
};
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Media::Audio::AUDCLNT_E_UNSUPPORTED_FORMAT;

/// Returns `true` if `err` is `AUDCLNT_E_UNSUPPORTED_FORMAT` or `E_INVALIDARG`.
#[must_use]
pub fn is_unsupported_format_error(err: &WasapiError) -> bool {
    match err {
        WasapiError::UnsupportedFormat | WasapiError::UnsupportedSubformat(_) => true,
        WasapiError::Windows(w) => matches!(w.code(), AUDCLNT_E_UNSUPPORTED_FORMAT | E_INVALIDARG),
        _ => false,
    }
}

/// Probes `wf` on `endpoint` in Exclusive mode, preserving non-format `HRESULT`s and only
/// running quirk fallbacks when the driver returns `AUDCLNT_E_UNSUPPORTED_FORMAT`.
pub fn probe_endpoint_exclusive_format(
    endpoint: &dyn ExclusiveEndpoint,
    f: Option<&DeviceFormat>,
    wf: &WaveFormat,
    with_quirks: bool,
) -> Result<Option<WaveFormat>, OutputError> {
    match endpoint.is_format_supported(wf) {
        Ok(()) => return Ok(Some(wf.clone())),
        Err(e) if !is_unsupported_format_error(&e) => return Err(map_wasapi_error(e, f)),
        Err(_) if !with_quirks => return Ok(None),
        Err(_) => {}
    }
    if wf.get_nchannels() <= 2
        && wf.get_bitspersample() == 16
        && wf.get_validbitspersample() == 16
        && let Ok(wfex) = wf.to_waveformatex()
    {
        match endpoint.is_format_supported(&wfex) {
            Ok(()) => return Ok(Some(wfex)),
            Err(e) if !is_unsupported_format_error(&e) => return Err(map_wasapi_error(e, f)),
            Err(_) => {}
        }
    }
    for mask in make_channelmasks(wf.get_nchannels() as usize) {
        let mut wf_mod = wf.clone();
        wf_mod.wave_fmt.dwChannelMask = mask;
        match endpoint.is_format_supported(&wf_mod) {
            Ok(()) => return Ok(Some(wf_mod)),
            Err(e) if !is_unsupported_format_error(&e) => return Err(map_wasapi_error(e, f)),
            Err(_) => {}
        }
    }
    Ok(None)
}

pub(crate) fn probe_exclusive_format(
    id: Option<&str>,
    f: Option<&DeviceFormat>,
    wf: &WaveFormat,
    with_quirks: bool,
) -> Result<bool, OutputError> {
    let ep = WasapiExclusiveEndpoint::open(id)?;
    probe_endpoint_exclusive_format(&ep, f, wf, with_quirks).map(|opt| opt.is_some())
}

/// Returns the preferred `WAVEFORMATEXTENSIBLE` channel mask for `channels` (`1..=8`).
#[must_use]
pub fn channel_mask_for_count(channels: u16) -> u32 {
    match channels {
        1 => SPEAKER_FRONT_CENTER,
        2 => SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT,
        n => make_channelmasks(n as usize).first().copied().unwrap_or(0),
    }
}

/// Maps an engine `DeviceFormat` into an exclusive-mode `WAVEFORMATEXTENSIBLE` (`WaveFormat`).
pub fn device_format_to_wave_format(f: &DeviceFormat) -> Result<WaveFormat, OutputError> {
    if f.rate == 0 || f.channels == 0 || f.channels > 8 {
        return Err(OutputError::FormatNotSupported(*f));
    }
    let valid_pair = match f.encoding {
        Encoding::Pcm => matches!(
            (f.container_bytes, f.valid_bits),
            (2, 16) | (3, 24) | (4, 32) | (4, 24)
        ),
        Encoding::Dop => matches!(
            (f.container_bytes, f.valid_bits),
            (3, 24) | (4, 32) | (4, 24)
        ),
        Encoding::NativeDsd => false,
    };
    if !valid_pair {
        return Err(OutputError::FormatNotSupported(*f));
    }
    let mask = channel_mask_for_count(f.channels);
    Ok(WaveFormat::new(
        (f.container_bytes as usize) * 8,
        f.valid_bits as usize,
        &SampleType::Int,
        f.rate as usize,
        f.channels as usize,
        Some(mask),
    ))
}

/// Builds an arbitrary `WAVEFORMATEXTENSIBLE` descriptor for `hw-probe` format matrix probing.
#[must_use]
pub fn build_probe_wave_format(
    rate: u32,
    channels: u16,
    store_bits: u16,
    valid_bits: u16,
    is_float: bool,
) -> WaveFormat {
    let st = if is_float {
        SampleType::Float
    } else {
        SampleType::Int
    };
    let mask = channel_mask_for_count(channels);
    WaveFormat::new(
        store_bits as usize,
        valid_bits as usize,
        &st,
        rate as usize,
        channels as usize,
        Some(mask),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Media::KernelStreaming::{
        KSDATAFORMAT_SUBTYPE_PCM, WAVE_FORMAT_EXTENSIBLE,
    };

    #[test]
    fn maps_valid_pcm_and_dop_formats_including_24_in_32_to_waveformatextensible() {
        for (cb, vb, enc) in [
            (2u8, 16u8, Encoding::Pcm),
            (3, 24, Encoding::Pcm),
            (4, 32, Encoding::Pcm),
            (4, 24, Encoding::Pcm),
            (3, 24, Encoding::Dop),
            (4, 32, Encoding::Dop),
            (4, 24, Encoding::Dop),
        ] {
            let df = DeviceFormat {
                rate: 96_000,
                channels: 2,
                container_bytes: cb,
                valid_bits: vb,
                encoding: enc,
            };
            let wf = device_format_to_wave_format(&df).expect("valid format must map");
            assert_eq!(wf.get_samplespersec(), 96_000);
            assert_eq!(wf.get_nchannels(), 2);
            assert_eq!(wf.get_bitspersample(), u16::from(cb) * 8);
            assert_eq!(wf.get_validbitspersample(), u16::from(vb));
            assert_eq!(wf.get_blockalign(), u32::from(cb) * 2);
            assert_eq!(wf.get_avgbytespersec(), 96_000 * u32::from(cb) * 2);
            let fl_fr = SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT;
            assert_eq!(wf.get_dwchannelmask(), fl_fr);
            let tag = u32::from(wf.wave_fmt.Format.wFormatTag);
            assert_eq!(tag, WAVE_FORMAT_EXTENSIBLE);
            assert_eq!({ wf.wave_fmt.SubFormat }, KSDATAFORMAT_SUBTYPE_PCM);
        }
    }

    #[test]
    fn rejects_native_dsd_and_invalid_containers() {
        let bad_dop_16 = DeviceFormat {
            rate: 176_400,
            channels: 2,
            container_bytes: 2,
            valid_bits: 16,
            encoding: Encoding::Dop,
        };
        let err_dop = device_format_to_wave_format(&bad_dop_16).unwrap_err();
        assert_eq!(err_dop, OutputError::FormatNotSupported(bad_dop_16));

        let bad_native_dsd = DeviceFormat {
            rate: 2_822_400,
            channels: 2,
            container_bytes: 1,
            valid_bits: 8,
            encoding: Encoding::NativeDsd,
        };
        let err_dsd = device_format_to_wave_format(&bad_native_dsd).unwrap_err();
        assert_eq!(err_dsd, OutputError::FormatNotSupported(bad_native_dsd));
    }
}

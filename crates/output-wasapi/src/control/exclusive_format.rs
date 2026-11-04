// SPDX-License-Identifier: GPL-3.0-or-later

use crate::control::device_enumeration::{ensure_mta, map_wasapi_error, open_render_device};
use bitmusic_engine_core::{DeviceFormat, Encoding, OutputError};
use wasapi::{
    AudioClient, Device, SPEAKER_FRONT_CENTER, SPEAKER_FRONT_LEFT, SPEAKER_FRONT_RIGHT, SampleType,
    ShareMode, WaveFormat, make_channelmasks,
};

pub(crate) fn open_client(
    id: Option<&str>,
    f: Option<&DeviceFormat>,
) -> Result<(Device, AudioClient), OutputError> {
    ensure_mta()?;
    let (dev, _) = open_render_device(id)?;
    let client = dev.get_iaudioclient().map_err(|e| map_wasapi_error(e, f))?;
    Ok((dev, client))
}

pub(crate) fn probe_exclusive_format(
    id: Option<&str>,
    f: Option<&DeviceFormat>,
    wf: &WaveFormat,
    with_quirks: bool,
) -> Result<bool, OutputError> {
    let (_, c) = open_client(id, f)?;
    Ok(if with_quirks {
        c.is_supported_exclusive_with_quirks(wf).is_ok()
    } else {
        c.is_supported(wf, &ShareMode::Exclusive).is_ok()
    })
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
///
/// Strictly rejects `24-in-32` (`container_bytes = 4, valid_bits = 24`), `Encoding::NativeDsd`,
/// and any non-integer or invalid container configuration.
pub fn device_format_to_wave_format(f: &DeviceFormat) -> Result<WaveFormat, OutputError> {
    if f.rate == 0 || f.channels == 0 || f.channels > 8 {
        return Err(OutputError::FormatNotSupported(*f));
    }
    let valid_pair = match f.encoding {
        Encoding::Pcm => matches!(
            (f.container_bytes, f.valid_bits),
            (2, 16) | (3, 24) | (4, 32)
        ),
        Encoding::Dop => matches!((f.container_bytes, f.valid_bits), (3, 24) | (4, 32)),
        Encoding::NativeDsd => false,
    };
    if !valid_pair {
        return Err(OutputError::FormatNotSupported(*f));
    }

    let store_bits = (f.container_bytes as usize) * 8;
    let valid_bits = f.valid_bits as usize;
    let mask = channel_mask_for_count(f.channels);
    Ok(WaveFormat::new(
        store_bits,
        valid_bits,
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
    let sample_type = if is_float {
        SampleType::Float
    } else {
        SampleType::Int
    };
    let mask = channel_mask_for_count(channels);
    WaveFormat::new(
        store_bits as usize,
        valid_bits as usize,
        &sample_type,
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
    fn maps_valid_pcm_and_dop_formats_to_waveformatextensible() {
        for (cb, vb, enc) in [
            (2u8, 16u8, Encoding::Pcm),
            (3, 24, Encoding::Pcm),
            (4, 32, Encoding::Pcm),
            (3, 24, Encoding::Dop),
            (4, 32, Encoding::Dop),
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
            assert_eq!(
                wf.get_dwchannelmask(),
                SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT
            );
            assert_eq!(
                u32::from(wf.wave_fmt.Format.wFormatTag),
                WAVE_FORMAT_EXTENSIBLE
            );
            assert_eq!({ wf.wave_fmt.SubFormat }, KSDATAFORMAT_SUBTYPE_PCM);
        }
    }

    #[test]
    fn rejects_24_in_32_and_native_dsd_and_invalid_containers() {
        let bad_24_in_32 = DeviceFormat {
            rate: 96_000,
            channels: 2,
            container_bytes: 4,
            valid_bits: 24,
            encoding: Encoding::Pcm,
        };
        assert_eq!(
            device_format_to_wave_format(&bad_24_in_32).unwrap_err(),
            OutputError::FormatNotSupported(bad_24_in_32)
        );

        let bad_dop_16 = DeviceFormat {
            rate: 176_400,
            channels: 2,
            container_bytes: 2,
            valid_bits: 16,
            encoding: Encoding::Dop,
        };
        assert!(device_format_to_wave_format(&bad_dop_16).is_err());

        let bad_native_dsd = DeviceFormat {
            rate: 2_822_400,
            channels: 2,
            container_bytes: 1,
            valid_bits: 8,
            encoding: Encoding::NativeDsd,
        };
        assert!(device_format_to_wave_format(&bad_native_dsd).is_err());
    }
}

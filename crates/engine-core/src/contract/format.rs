// SPDX-License-Identifier: GPL-3.0-or-later

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    Pcm { bits: u8 },
    Float { bits: u8 },
    Lossy,
    Dsd { dsd_rate_hz: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceFormat {
    pub rate: u32,
    pub channels: u16,
    pub kind: SourceKind,
}

impl SourceFormat {
    #[must_use]
    pub const fn lossless(&self) -> bool {
        matches!(self.kind, SourceKind::Pcm { .. } | SourceKind::Dsd { .. })
    }

    #[must_use]
    pub const fn native_pcm_bits(&self) -> Option<u8> {
        match self.kind {
            SourceKind::Pcm { bits } => Some(bits),
            SourceKind::Float { .. } | SourceKind::Lossy | SourceKind::Dsd { .. } => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Pcm,
    Dop,
    NativeDsd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceFormat {
    pub rate: u32,
    pub channels: u16,
    pub container_bytes: u8,
    pub valid_bits: u8,
    pub encoding: Encoding,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendKind {
    File,
    Null,
    WasapiExclusive,
    WasapiShared,
    Asio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DsdMode {
    Dop,
    Native,
}

#[must_use]
pub const fn ring_frame_bytes(f: &DeviceFormat) -> usize {
    let ch = f.channels as usize;
    match f.encoding {
        Encoding::Pcm => (f.container_bytes as usize) * ch,
        Encoding::Dop => 2 * ch,
        Encoding::NativeDsd => ch,
    }
}

#[must_use]
pub const fn device_frame_bytes(f: &DeviceFormat) -> usize {
    let ch = f.channels as usize;
    match f.encoding {
        Encoding::Pcm | Encoding::Dop => (f.container_bytes as usize) * ch,
        Encoding::NativeDsd => ch,
    }
}

#[must_use]
pub const fn ring_capacity_one_second(f: &DeviceFormat) -> usize {
    let fb = ring_frame_bytes(f);
    if fb == 0 {
        return 0;
    }
    let frames_per_sec = match f.encoding {
        Encoding::Pcm | Encoding::Dop => f.rate as usize,
        Encoding::NativeDsd => (f.rate as usize) / 8,
    };
    let raw = frames_per_sec.saturating_mul(fb);
    let aligned = (raw / fb) * fb;
    if aligned == 0 { fb } else { aligned }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_format_lossless_classification() {
        let pcm = SourceFormat {
            rate: 44_100,
            channels: 2,
            kind: SourceKind::Pcm { bits: 16 },
        };
        let dsd = SourceFormat {
            rate: 2_822_400,
            channels: 2,
            kind: SourceKind::Dsd {
                dsd_rate_hz: 2_822_400,
            },
        };
        let flt = SourceFormat {
            rate: 48_000,
            channels: 2,
            kind: SourceKind::Float { bits: 32 },
        };
        let lossy = SourceFormat {
            rate: 44_100,
            channels: 2,
            kind: SourceKind::Lossy,
        };
        assert!(pcm.lossless());
        assert!(dsd.lossless());
        assert!(!flt.lossless());
        assert!(!lossy.lossless());
    }

    #[test]
    fn ring_and_device_frame_bytes_match_encoding() {
        let pcm24 = DeviceFormat {
            rate: 96_000,
            channels: 2,
            container_bytes: 3,
            valid_bits: 24,
            encoding: Encoding::Pcm,
        };
        assert_eq!(ring_frame_bytes(&pcm24), 6);
        assert_eq!(device_frame_bytes(&pcm24), 6);

        let dop = DeviceFormat {
            rate: 176_400,
            channels: 2,
            container_bytes: 4,
            valid_bits: 32,
            encoding: Encoding::Dop,
        };
        assert_eq!(ring_frame_bytes(&dop), 4);
        assert_eq!(device_frame_bytes(&dop), 8);

        let dsd = DeviceFormat {
            rate: 2_822_400,
            channels: 2,
            container_bytes: 1,
            valid_bits: 8,
            encoding: Encoding::NativeDsd,
        };
        assert_eq!(ring_frame_bytes(&dsd), 2);
        assert_eq!(device_frame_bytes(&dsd), 2);
    }
}

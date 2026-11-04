// SPDX-License-Identifier: GPL-3.0-or-later

//! Zero-allocation DoP (DSD over PCM, Open Standard v1.1) packing, unpacking,
//! and known DoP-capable hardware identification.

pub const DOP_MARKER_EVEN: u8 = 0x05;
pub const DOP_MARKER_ODD: u8 = 0xFA;
pub const DSD_SILENCE_BYTE: u8 = 0x69;

pub use crate::codec::dop_frame_packing::{
    next_dop_marker, pack_dop_ring_slices, pack_dop_sample, pack_dop_silence_frames,
    unpack_dop_sample,
};

/// Returns `true` if `device_id` matches a hardware device pre-verified for DoP playback
/// (specifically the target DAC SHANLING ONIX Alpha XI1 across WASAPI Exclusive and ASIO).
#[must_use]
pub fn is_known_dop_device(device_id: &str) -> bool {
    let lower = device_id.trim().to_ascii_lowercase();
    lower.contains("ffd12cd5-6c5d-4efb-934d-3d5030359e99")
        || lower.contains("vid_26b6&pid_60c0")
        || lower.contains("onix_xi1")
        || lower.contains("76a83a33-c1e5-4105-959f-793b5b5d16d1")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dop_pack_and_unpack_roundtrip_3b24_and_4b32() {
        let (mut b3, mut b4) = ([0u8; 3], [0u8; 4]);
        pack_dop_sample(0x12, 0x34, DOP_MARKER_EVEN, 3, &mut b3);
        assert_eq!(b3, [0x34, 0x12, 0x05]);
        assert_eq!(
            unpack_dop_sample(&b3, 3, DOP_MARKER_EVEN),
            (0x12, 0x34, 0, 0)
        );

        pack_dop_sample(0xAB, 0xCD, DOP_MARKER_ODD, 4, &mut b4);
        assert_eq!(b4, [0x00, 0xCD, 0xAB, 0xFA]);
        assert_eq!(
            unpack_dop_sample(&b4, 4, DOP_MARKER_ODD),
            (0xAB, 0xCD, 0, 0)
        );

        assert_eq!(
            unpack_dop_sample(&[0x01, 0xCD, 0xAB, 0x05], 4, DOP_MARKER_ODD),
            (0xAB, 0xCD, 1, 1)
        );
    }

    #[test]
    fn known_dop_device_recognizes_shanling_onix_xi1() {
        assert!(is_known_dop_device(
            "{0.0.0.00000000}.{ffd12cd5-6c5d-4efb-934d-3d5030359e99}"
        ));
        assert!(is_known_dop_device("ONIX_XI1 ASIO"));
        assert!(is_known_dop_device("USB\\VID_26B6&PID_60C0"));
        assert!(!is_known_dop_device("Unknown Generic USB Audio"));
    }
}

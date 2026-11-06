// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_output_wasapi::EndpointVolumeState;

fn st(master: f32, ch: &[f32], muted: bool) -> EndpointVolumeState {
    EndpointVolumeState {
        master_scalar: master,
        channel_scalars: ch.to_vec(),
        muted,
    }
}

#[test]
fn unity_requires_full_master_every_channel_and_no_mute() {
    assert!(st(1.0, &[1.0, 1.0], false).is_unity());
    assert!(!st(0.48, &[1.0, 1.0], false).is_unity());
    assert!(!st(1.0, &[1.0, 0.8], false).is_unity());
    assert!(!st(1.0, &[1.0, 1.0], true).is_unity());
    assert!(st(1.0, &[], false).is_unity());
}

#[test]
fn master_percent_rounds_and_clamps() {
    assert_eq!(st(0.48, &[], false).master_percent(), 48);
    assert_eq!(st(0.995, &[], false).master_percent(), 100);
    assert_eq!(st(1.2, &[], false).master_percent(), 100);
    assert_eq!(st(-0.1, &[], false).master_percent(), 0);
}

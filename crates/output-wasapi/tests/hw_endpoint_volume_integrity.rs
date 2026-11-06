// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg(feature = "hw-tests")]

use bitmusic_output_wasapi::{pin_endpoint_to_unity, read_endpoint_volume_state};

const XI1_ENDPOINT: &str = "{0.0.0.00000000}.{ffd12cd5-6c5d-4efb-934d-3d5030359e99}";

#[test]
fn xi1_endpoint_volume_reads_unity_and_pin_is_a_no_op() {
    let before = read_endpoint_volume_state(XI1_ENDPOINT).expect("read XI1 endpoint volume");
    assert!(before.channel_scalars.len() >= 2, "{before:?}");
    assert!(
        before.is_unity(),
        "XI1 endpoint volume is not at 100%/unmuted ({before:?}); lower the DAC, set Windows volume to 100% by hand, then rerun"
    );
    let after = pin_endpoint_to_unity(XI1_ENDPOINT).expect("pin XI1 endpoint");
    assert_eq!(before, after);
    assert!(after.is_unity());
}

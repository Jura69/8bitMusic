// SPDX-License-Identifier: GPL-3.0-or-later

use crate::control::endpoint_volume_integrity::read_endpoint_volume_state;

pub const XI1_ENDPOINT_ID: &str = "{0.0.0.00000000}.{ffd12cd5-6c5d-4efb-934d-3d5030359e99}";

pub fn assert_xi1_endpoint_unity_for_hw() {
    let st = read_endpoint_volume_state(XI1_ENDPOINT_ID)
        .unwrap_or_else(|e| panic!("hw preflight: cannot read XI1 Windows volume: {e}"));
    assert!(
        st.is_unity(),
        "hw preflight: XI1 Windows volume must be 100% and unmuted (hearing calibration: DAC 15 at Windows 100%), got {st:?}. Lower the DAC, set Windows volume to 100% by hand, then rerun."
    );
}

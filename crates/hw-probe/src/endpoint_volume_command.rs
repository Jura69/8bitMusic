// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_output_wasapi::{
    ensure_mta, open_render_device, query_endpoint_volume, read_endpoint_volume_state,
};

pub fn cmd_endpoint_volume(device_id: Option<&str>) -> Result<(), String> {
    ensure_mta().map_err(|e| e.to_string())?;
    let (dev, info) = open_render_device(device_id).map_err(|e| e.to_string())?;
    let st = read_endpoint_volume_state(&info.id).map_err(|e| e.to_string())?;
    println!("Device: id={} name=\"{}\"", info.id, info.friendly_name);
    println!(
        "EndpointVolume: master={}% scalar={:.4} channels={:?} muted={} unity={}",
        st.master_percent(),
        st.master_scalar,
        st.channel_scalars,
        st.muted,
        st.is_unity()
    );
    if let Ok(v) = query_endpoint_volume(&dev) {
        println!(
            "Range(raw): mask=0x{:08x} min={:.6}dB max={:.6}dB step={:.6}dB; x256: min={:.2}dB step={:.3}dB",
            v.support_mask,
            v.min_db,
            v.max_db,
            v.step_db,
            v.min_db * 256.0,
            v.step_db * 256.0
        );
    }
    Ok(())
}

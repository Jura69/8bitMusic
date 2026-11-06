// SPDX-License-Identifier: GPL-3.0-or-later

use crate::control::device_enumeration::{ensure_mta, open_render_device};
use bitmusic_engine_core::OutputError;
use wasapi::Device;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Com::STGM_READ;
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PropVariantClear, PropVariantToStringAlloc,
};
use windows::core::GUID;

pub const PKEY_DEVICE_ENUMERATOR_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 24,
};

pub const PKEY_DEVICE_INSTANCE_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x78c34fc8_104a_4aca_9ea4_524d52996e57),
    pid: 256,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EndpointTransportKind {
    #[default]
    WiredOrUsb,
    BluetoothLossy,
}

impl EndpointTransportKind {
    #[must_use]
    pub const fn is_lossy_transport(self) -> bool {
        matches!(self, Self::BluetoothLossy)
    }
}

#[must_use]
pub fn classify_endpoint_transport(
    enumerator_name: Option<&str>,
    device_id_or_instance: Option<&str>,
) -> EndpointTransportKind {
    if let Some(en) = enumerator_name {
        let up = en.trim().to_ascii_uppercase();
        if up == "BTHENUM" || up == "BTHLEDEVICE" || up.starts_with("BTH") {
            return EndpointTransportKind::BluetoothLossy;
        }
    }
    if let Some(id) = device_id_or_instance {
        let up = id.trim().to_ascii_uppercase();
        if up.starts_with("BTHENUM\\")
            || up.starts_with("BTHLEDEVICE\\")
            || up.contains("\\BTHENUM\\")
            || up.contains("\\BTHLEDEVICE\\")
        {
            return EndpointTransportKind::BluetoothLossy;
        }
    }
    EndpointTransportKind::WiredOrUsb
}

fn read_prop_string(device: &Device, key: &PROPERTYKEY) -> Option<String> {
    let imm = device.as_immdevice();
    // SAFETY: `imm` is an active `IMMDevice` on the current MTA control thread.
    let store = unsafe { imm.OpenPropertyStore(STGM_READ) }.ok()?;
    // SAFETY: `store` is a valid `IPropertyStore` and `key` is a valid `PROPERTYKEY` reference.
    let mut prop: PROPVARIANT = unsafe { store.GetValue(key) }.ok()?;
    // SAFETY: `prop` is an initialized `PROPVARIANT` returned by `IPropertyStore::GetValue`.
    let pwstr_res = unsafe { PropVariantToStringAlloc(&prop) };
    // SAFETY: `prop` was initialized by `GetValue` and is cleared exactly once before dropping.
    let _ = unsafe { PropVariantClear(&mut prop) };
    let pwstr = pwstr_res.ok()?;
    // SAFETY: `PropVariantToStringAlloc` returns a valid NUL-terminated UTF-16 string allocated
    // on the COM task heap, which we copy into a Rust `String` and free via `CoTaskMemFree`.
    let value = unsafe { pwstr.to_string() }.ok();
    // SAFETY: `pwstr.0` was allocated by `PropVariantToStringAlloc` using `CoTaskMemAlloc`.
    unsafe { CoTaskMemFree(Some(pwstr.0.cast())) };
    value
}

#[must_use]
pub fn query_device_transport_kind(device: &Device) -> EndpointTransportKind {
    let enum_name = read_prop_string(device, &PKEY_DEVICE_ENUMERATOR_NAME);
    let instance_id = read_prop_string(device, &PKEY_DEVICE_INSTANCE_ID);
    let dev_id = device.get_id().ok();
    classify_endpoint_transport(
        enum_name.as_deref(),
        instance_id.as_deref().or(dev_id.as_deref()),
    )
}

pub fn query_endpoint_transport_kind(
    device_id: Option<&str>,
) -> Result<EndpointTransportKind, OutputError> {
    ensure_mta()?;
    let (dev, _) = open_render_device(device_id)?;
    Ok(query_device_transport_kind(&dev))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_bluetooth_and_wired_enumerators_accurately() {
        assert_eq!(
            classify_endpoint_transport(Some("BTHENUM"), None),
            EndpointTransportKind::BluetoothLossy
        );
        assert_eq!(
            classify_endpoint_transport(Some("BTHLEDevice"), None),
            EndpointTransportKind::BluetoothLossy
        );
        assert_eq!(
            classify_endpoint_transport(None, Some("BTHENUM\\Dev_AA11BB22CC33\\8&1234&0")),
            EndpointTransportKind::BluetoothLossy
        );
        assert_eq!(
            classify_endpoint_transport(Some("USB"), Some("USB\\VID_26B6&PID_60C0")),
            EndpointTransportKind::WiredOrUsb
        );
        assert_eq!(
            classify_endpoint_transport(Some("HDAUDIO"), None),
            EndpointTransportKind::WiredOrUsb
        );
        assert!(EndpointTransportKind::BluetoothLossy.is_lossy_transport());
        assert!(!EndpointTransportKind::WiredOrUsb.is_lossy_transport());
    }
}

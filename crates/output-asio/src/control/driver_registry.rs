// SPDX-License-Identifier: GPL-3.0-or-later

//! Windows Registry enumeration for ASIO drivers (`HKLM\SOFTWARE\ASIO`) and HKCU COM hijack guard.

pub use crate::control::asio_wrapper_detection::{
    KNOWN_ASIO_WRAPPER_PATTERNS, is_asio_wrapper_driver,
};
pub use crate::ffi::sample_type_mapping::AsioSpecificError;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RegCloseKey, RegEnumKeyExW,
    RegOpenKeyExW, RegQueryValueExW,
};
use windows::core::{GUID, PCWSTR, PWSTR};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AsioDriverInfo {
    pub name: String,
    pub clsid: String,
    pub guid: GUID,
    pub dll_path: String,
}

impl AsioDriverInfo {
    #[must_use]
    pub fn fake() -> Self {
        let (name, clsid, dll_path) = ("FakeAsioDriver".into(), String::new(), String::new());
        Self {
            name,
            clsid,
            guid: GUID::zeroed(),
            dll_path,
        }
    }

    #[must_use]
    pub fn is_wrapper(&self) -> bool {
        is_asio_wrapper_driver(&self.name)
    }
}

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Parses `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}` into `windows::core::GUID` and canonical string.
pub fn parse_braced_guid(s: &str) -> Option<(GUID, String)> {
    let inner = s.trim().strip_prefix('{')?.strip_suffix('}')?;
    let p: Vec<&str> = inner.split('-').collect();
    if p.len() != 5
        || [p[0].len(), p[1].len(), p[2].len(), p[3].len(), p[4].len()] != [8, 4, 4, 4, 12]
    {
        return None;
    }
    let d1 = u32::from_str_radix(p[0], 16).ok()?;
    let d2 = u16::from_str_radix(p[1], 16).ok()?;
    let d3 = u16::from_str_radix(p[2], 16).ok()?;
    let d4_hi = u16::from_str_radix(p[3], 16).ok()?;
    let d4_lo = u64::from_str_radix(p[4], 16).ok()?;
    let mut d4 = [(d4_hi >> 8) as u8, (d4_hi & 0xFF) as u8, 0, 0, 0, 0, 0, 0];
    for i in 0..6 {
        d4[2 + i] = ((d4_lo >> ((5 - i) * 8)) & 0xFF) as u8;
    }
    let guid = GUID::from_values(d1, d2, d3, d4);
    let canonical = format!(
        "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
        d1, d2, d3, d4[0], d4[1], d4[2], d4[3], d4[4], d4[5], d4[6], d4[7]
    );
    Some((guid, canonical))
}

fn open_reg_key(root: HKEY, subkey: &str) -> Option<HKEY> {
    let path_w = wide_null(subkey);
    let mut hkey = HKEY::default();
    // SAFETY: `path_w` is NUL-terminated UTF-16 and `hkey` is a valid out-pointer.
    let st = unsafe { RegOpenKeyExW(root, PCWSTR(path_w.as_ptr()), Some(0), KEY_READ, &mut hkey) };
    (st == ERROR_SUCCESS).then_some(hkey)
}

fn close_reg_key(hkey: HKEY) {
    // SAFETY: `hkey` was opened via `RegOpenKeyExW` and is closed once.
    let _ = unsafe { RegCloseKey(hkey) };
}

fn read_reg_string(hkey: HKEY, value_name: Option<&str>) -> Option<String> {
    let name_w = value_name.map(wide_null);
    let ptr = name_w
        .as_ref()
        .map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr()));
    let mut byte_len: u32 = 0;
    // SAFETY: Queries required buffer size for `ptr` value on valid `hkey`.
    if unsafe { RegQueryValueExW(hkey, ptr, None, None, None, Some(&mut byte_len)) }
        != ERROR_SUCCESS
        || byte_len < 2
    {
        return None;
    }
    let mut buf = vec![0u16; (byte_len as usize).div_ceil(2) + 1];
    let mut actual = (buf.len() * 2) as u32;
    let out_buf = Some(buf.as_mut_ptr().cast());
    // SAFETY: `buf` is sized for `actual` bytes; `RegQueryValueExW` writes UTF-16 data.
    if unsafe { RegQueryValueExW(hkey, ptr, None, None, out_buf, Some(&mut actual)) }
        != ERROR_SUCCESS
    {
        return None;
    }
    let words = (actual as usize) / 2;
    let end = buf[..words].iter().position(|&c| c == 0).unwrap_or(words);
    let s = String::from_utf16_lossy(&buf[..end]).trim().to_owned();
    (!s.is_empty()).then_some(s)
}

/// Rejects loading an ASIO CLSID if `HKCU\Software\Classes\CLSID\{clsid}` exists (per-user COM hijack).
pub fn verify_clsid_not_overridden(clsid: &str) -> Result<GUID, AsioSpecificError> {
    let (guid, canonical) = parse_braced_guid(clsid)
        .ok_or_else(|| AsioSpecificError::DriverError(format!("invalid CLSID: {clsid}")))?;
    let subkey = format!("Software\\Classes\\CLSID\\{canonical}");
    if let Some(k) = open_reg_key(HKEY_CURRENT_USER, &subkey) {
        close_reg_key(k);
        return Err(AsioSpecificError::DriverRegistrationOverridden { clsid: canonical });
    }
    Ok(guid)
}

/// Enumerates valid ASIO drivers registered under `HKLM\SOFTWARE\ASIO`, skipping broken entries.
#[must_use]
pub fn list_asio_drivers() -> Vec<AsioDriverInfo> {
    let Some(asio_key) = open_reg_key(HKEY_LOCAL_MACHINE, "SOFTWARE\\ASIO") else {
        return Vec::new();
    };
    let (mut drivers, mut idx) = (Vec::new(), 0u32);
    loop {
        let (mut name_buf, mut len) = ([0u16; 256], 256u32);
        let out_name = Some(PWSTR(name_buf.as_mut_ptr()));
        // SAFETY: `asio_key` is open and `name_buf` holds `len` UTF-16 code units.
        let st =
            unsafe { RegEnumKeyExW(asio_key, idx, out_name, &mut len, None, None, None, None) };
        if st != ERROR_SUCCESS {
            break;
        }
        idx += 1;
        let name = String::from_utf16_lossy(&name_buf[..len as usize]);
        let Some(sk) = open_reg_key(HKEY_LOCAL_MACHINE, &format!("SOFTWARE\\ASIO\\{name}")) else {
            continue;
        };
        let raw_clsid = read_reg_string(sk, Some("CLSID"));
        close_reg_key(sk);
        let Some((guid, clsid)) = raw_clsid.as_deref().and_then(parse_braced_guid) else {
            continue;
        };
        let inproc = format!("SOFTWARE\\Classes\\CLSID\\{clsid}\\InprocServer32");
        if let Some(ik) = open_reg_key(HKEY_LOCAL_MACHINE, &inproc) {
            let dll_path = read_reg_string(ik, None).unwrap_or_default();
            close_reg_key(ik);
            if !dll_path.is_empty() {
                drivers.push(AsioDriverInfo {
                    name,
                    clsid,
                    guid,
                    dll_path,
                });
            }
        }
    }
    close_reg_key(asio_key);
    drivers
}

/// Resolves a driver strictly from the enumerated `HKLM\SOFTWARE\ASIO` list and verifies HKCU guard.
pub fn resolve_registered_driver(
    driver_id: Option<&str>,
) -> Result<AsioDriverInfo, AsioSpecificError> {
    let list = list_asio_drivers();
    let info = match driver_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(t) => list
            .into_iter()
            .find(|d| d.name.eq_ignore_ascii_case(t) || d.clsid.eq_ignore_ascii_case(t))
            .ok_or_else(|| AsioSpecificError::DriverNotFound(t.to_owned()))?,
        None => list
            .into_iter()
            .next()
            .ok_or_else(|| AsioSpecificError::DriverNotFound("<default ASIO driver>".into()))?,
    };
    verify_clsid_not_overridden(&info.clsid)?;
    Ok(info)
}

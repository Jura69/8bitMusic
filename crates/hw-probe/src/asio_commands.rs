// SPDX-License-Identifier: GPL-3.0-or-later

//! CLI commands for inspecting registered ASIO drivers (`list`, `asio-info`, and `asio-dsd`).

use bitmusic_output_asio::{
    STANDARD_DSD_RATES, STANDARD_PCM_RATES,
    ffi_iasio_vtable::{
        ASE_NOT_PRESENT, ASE_OK, ASE_SUCCESS, ASIOSTDSDInt8LSB1, ASIOSTDSDInt8MSB1,
        ASIOSTDSDInt8NER8, ASIOSTFloat32LSB, ASIOSTFloat64LSB, ASIOSTInt16LSB, ASIOSTInt24LSB,
        ASIOSTInt32LSB, ASIOSTInt32LSB16, ASIOSTInt32LSB18, ASIOSTInt32LSB20, ASIOSTInt32LSB24,
        AsioSampleType,
    },
    list_asio_drivers, query_asio_driver_details, verify_clsid_not_overridden,
};

#[expect(
    non_upper_case_globals,
    reason = "match arms use ASIO SDK sample-type constant names verbatim"
)]
#[must_use]
pub fn format_asio_sample_type(st: AsioSampleType) -> String {
    let label = match st {
        ASIOSTInt16LSB => "ASIOSTInt16LSB",
        ASIOSTInt24LSB => "ASIOSTInt24LSB",
        ASIOSTInt32LSB => "ASIOSTInt32LSB",
        ASIOSTFloat32LSB => "ASIOSTFloat32LSB",
        ASIOSTFloat64LSB => "ASIOSTFloat64LSB",
        ASIOSTInt32LSB16 => "ASIOSTInt32LSB16",
        ASIOSTInt32LSB18 => "ASIOSTInt32LSB18",
        ASIOSTInt32LSB20 => "ASIOSTInt32LSB20",
        ASIOSTInt32LSB24 => "ASIOSTInt32LSB24",
        ASIOSTDSDInt8LSB1 => "ASIOSTDSDInt8LSB1",
        ASIOSTDSDInt8MSB1 => "ASIOSTDSDInt8MSB1",
        ASIOSTDSDInt8NER8 => "ASIOSTDSDInt8NER8",
        _ => "UnknownAsioSampleType",
    };
    format!("{label} ({st})")
}

#[must_use]
pub fn format_asio_status(st: i32) -> &'static str {
    match st {
        ASE_SUCCESS => "ASE_SUCCESS",
        ASE_OK => "ASE_OK",
        ASE_NOT_PRESENT => "ASE_NotPresent",
        _ => "ASE_Error",
    }
}

pub fn print_asio_driver_list() {
    let drivers = list_asio_drivers();
    println!("Registered ASIO Drivers ({}):", drivers.len());
    for d in &drivers {
        let hkcu_status = match verify_clsid_not_overridden(&d.clsid) {
            Ok(_) => "OK",
            Err(_) => "BLOCKED(HKCU override)",
        };
        println!(
            "  - name=\"{}\" clsid={} dll=\"{}\" status={}",
            d.name, d.clsid, d.dll_path, hkcu_status
        );
    }
}

pub fn cmd_asio_info(driver_id: Option<&str>) -> Result<(), String> {
    let details = query_asio_driver_details(driver_id).map_err(|e| e.to_string())?;
    println!(
        "ASIO Driver: name=\"{}\" reported_name=\"{}\" version={}",
        details.info.name, details.driver_name_reported, details.driver_version
    );
    println!("CLSID:       {}", details.info.clsid);
    println!("InprocDLL:   {}", details.info.dll_path);
    println!(
        "Channels:    in={} out={}",
        details.input_channels, details.output_channels
    );
    println!(
        "BufferSize:  min={} max={} preferred={} granularity={}",
        details.min_buffer_size,
        details.max_buffer_size,
        details.preferred_buffer_size,
        details.buffer_granularity
    );
    println!("CurrentRate: {:.0} Hz", details.current_sample_rate);
    println!(
        "OutputCh0:   name=\"{}\" sample_type={}",
        details.output_channel_0_name,
        format_asio_sample_type(details.output_sample_type)
    );
    println!("{:<12} {:<8}", "PCM Rate(Hz)", "Supported");
    for rate in STANDARD_PCM_RATES {
        let ok = details.supported_pcm_rates.contains(&rate);
        println!("{:<12} {:<8}", rate, if ok { "OK" } else { "NO" });
    }
    Ok(())
}

pub fn cmd_asio_dsd(driver_id: Option<&str>) -> Result<(), String> {
    let d = query_asio_driver_details(driver_id).map_err(|e| e.to_string())?;
    println!(
        "ASIO Driver: name=\"{}\" reported_name=\"{}\" version={}",
        d.info.name, d.driver_name_reported, d.driver_version
    );
    println!(
        "CanDo(DSD)  [0x23112004]: 0x{:08X} ({})",
        d.can_do_dsd_status as u32,
        format_asio_status(d.can_do_dsd_status)
    );
    println!(
        "Set(DSD)    [0x23111961]: 0x{:08X} ({})",
        d.set_dsd_status as u32,
        format_asio_status(d.set_dsd_status)
    );
    println!(
        "GetIoFormat [0x23111983]: 0x{:08X} ({})",
        d.get_io_format_status as u32,
        format_asio_status(d.get_io_format_status)
    );
    let st_str = d
        .dsd_output_sample_type
        .map_or_else(|| "None".into(), format_asio_sample_type);
    println!("DSD Ch0 sampleType:       {st_str}");
    println!("Native DSD Supported:     {}", d.dsd_supported);
    println!("{:<10} {:<14} {:<8}", "Tier", "Rate(Hz)", "Supported");
    let labels = ["DSD64", "DSD128", "DSD256", "DSD512", "DSD1024"];
    for (label, rate) in labels.into_iter().zip(STANDARD_DSD_RATES) {
        let ok = d.supported_dsd_rates.contains(&rate);
        println!(
            "{:<10} {:<14} {:<8}",
            label,
            rate,
            if ok { "OK" } else { "NO" }
        );
    }
    println!(
        "Restore PCM [0x23111961]: 0x{:08X} ({})",
        d.restored_pcm_status as u32,
        format_asio_status(d.restored_pcm_status)
    );
    Ok(())
}

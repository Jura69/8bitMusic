// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]

pub mod asio_commands;
pub mod loudness_guard;
pub mod wasapi_commands;

use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeCommand {
    List,
    WasapiFormats {
        device_id: Option<String>,
    },
    AsioInfo {
        driver: Option<String>,
    },
    AsioDsd {
        driver: Option<String>,
    },
    Play {
        device_id: Option<String>,
        file: PathBuf,
        container: Option<u8>,
        hash: bool,
        allow_loud: bool,
    },
}

fn next_val<'a>(args: &'a [String], i: &mut usize, flag: &str) -> Result<&'a String, String> {
    *i += 1;
    args.get(*i)
        .ok_or_else(|| format!("missing value for {flag}"))
}

fn parse_single_opt(args: &[String], flag: &str, cmd: &str) -> Result<Option<String>, String> {
    let (mut val, mut i) = (None, 1);
    while i < args.len() {
        if args[i] == flag {
            val = Some(next_val(args, &mut i, flag)?.clone());
        } else {
            return Err(format!("unknown argument for {cmd}: {}", args[i]));
        }
        i += 1;
    }
    Ok(val)
}

pub fn parse_args(args: &[String]) -> Result<ProbeCommand, String> {
    let Some(cmd) = args.first().map(String::as_str) else {
        return Err(
            "usage: bitmusic-hw-probe <list | wasapi-formats [--device ID] | asio-info [--driver NAME] | asio-dsd [--driver NAME] | play --file PATH [--device ID] [--container 24|32] [--hash] [--allow-loud]>".into(),
        );
    };
    match cmd {
        "list" => Ok(ProbeCommand::List),
        "wasapi-formats" => Ok(ProbeCommand::WasapiFormats {
            device_id: parse_single_opt(args, "--device", cmd)?,
        }),
        "asio-info" => Ok(ProbeCommand::AsioInfo {
            driver: parse_single_opt(args, "--driver", cmd)?,
        }),
        "asio-dsd" => Ok(ProbeCommand::AsioDsd {
            driver: parse_single_opt(args, "--driver", cmd)?,
        }),
        "play" => {
            let (mut device_id, mut file, mut container, mut hash, mut allow_loud) =
                (None, None, None, false, false);
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--device" => device_id = Some(next_val(args, &mut i, "--device")?.clone()),
                    "--file" => file = Some(PathBuf::from(next_val(args, &mut i, "--file")?)),
                    "--container" => {
                        let v = next_val(args, &mut i, "--container")?;
                        container = Some(v.parse().map_err(|_| format!("bad --container: {v}"))?);
                    }
                    "--hash" => hash = true,
                    "--allow-loud" => allow_loud = true,
                    other => return Err(format!("unknown argument for play: {other}")),
                }
                i += 1;
            }
            Ok(ProbeCommand::Play {
                device_id,
                file: file.ok_or("missing required --file <path> for play")?,
                container,
                hash,
                allow_loud,
            })
        }
        other => Err(format!("unknown subcommand: {other}")),
    }
}

pub fn run_cli(args: &[String]) -> Result<(), String> {
    match parse_args(args)? {
        ProbeCommand::List => {
            wasapi_commands::cmd_list()?;
            asio_commands::print_asio_driver_list();
            Ok(())
        }
        ProbeCommand::WasapiFormats { device_id } => {
            wasapi_commands::cmd_wasapi_formats(device_id.as_deref())
        }
        ProbeCommand::AsioInfo { driver } => asio_commands::cmd_asio_info(driver.as_deref()),
        ProbeCommand::AsioDsd { driver } => asio_commands::cmd_asio_dsd(driver.as_deref()),
        ProbeCommand::Play {
            device_id,
            file,
            container,
            hash,
            allow_loud,
        } => wasapi_commands::cmd_play(device_id.as_deref(), &file, container, hash, allow_loud),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run_cli(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitmusic_test_fixtures::{
        fixture_cache::fixture_cache_dir, signal::prng_full_scale_signal, wav_writer::write_wav_pcm,
    };

    #[test]
    fn cli_parses_list_formats_asio_info_asio_dsd_and_play_arguments() {
        assert_eq!(parse_args(&["list".into()]).unwrap(), ProbeCommand::List);
        let wf = ["wasapi-formats", "--device", "dev1"].map(String::from);
        assert_eq!(
            parse_args(&wf).unwrap(),
            ProbeCommand::WasapiFormats {
                device_id: Some("dev1".into())
            }
        );
        let ai = ["asio-info", "--driver", "ONIX_XI1 ASIO"].map(String::from);
        assert_eq!(
            parse_args(&ai).unwrap(),
            ProbeCommand::AsioInfo {
                driver: Some("ONIX_XI1 ASIO".into())
            }
        );
        let ad = ["asio-dsd", "--driver", "ONIX_XI1 ASIO"].map(String::from);
        assert_eq!(
            parse_args(&ad).unwrap(),
            ProbeCommand::AsioDsd {
                driver: Some("ONIX_XI1 ASIO".into())
            }
        );
        let pl = [
            "play",
            "--device",
            "dev1",
            "--file",
            "t.flac",
            "--container",
            "24",
            "--hash",
        ]
        .map(String::from);
        assert_eq!(
            parse_args(&pl).unwrap(),
            ProbeCommand::Play {
                device_id: Some("dev1".into()),
                file: PathBuf::from("t.flac"),
                container: Some(24),
                hash: true,
                allow_loud: false,
            }
        );
    }

    #[test]
    fn play_rejects_full_scale_file_before_opening_device() {
        let dir = fixture_cache_dir().join("hw_probe_cli_tests");
        std::fs::create_dir_all(&dir).expect("create dir");
        let loud = dir.join("loud_0dbfs.wav");
        let sig = prng_full_scale_signal(0x99, 4_410, 2, 16);
        write_wav_pcm(&loud, 44_100, 2, 16, &sig).unwrap();
        let p = loud.to_string_lossy().into_owned();
        let args = ["play", "--device", "none", "--file", &p, "--hash"].map(String::from);
        assert!(
            run_cli(&args)
                .unwrap_err()
                .contains("refusing hardware playback")
        );
    }
}

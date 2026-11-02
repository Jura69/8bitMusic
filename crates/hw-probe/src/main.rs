// SPDX-License-Identifier: GPL-3.0-or-later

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
    Play {
        device_id: Option<String>,
        file: PathBuf,
        container: Option<u8>,
        hash: bool,
        allow_loud: bool,
    },
}

pub fn parse_args(args: &[String]) -> Result<ProbeCommand, String> {
    let Some(cmd) = args.first().map(String::as_str) else {
        return Err(
            "usage: bitmusic-hw-probe <list | wasapi-formats [--device ID] | play --file PATH [--device ID] [--container 24|32] [--hash] [--allow-loud]>".into(),
        );
    };
    match cmd {
        "list" => Ok(ProbeCommand::List),
        "wasapi-formats" => {
            let mut device_id = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--device" => {
                        i += 1;
                        device_id = Some(args.get(i).ok_or("missing value for --device")?.clone());
                    }
                    other => return Err(format!("unknown argument for wasapi-formats: {other}")),
                }
                i += 1;
            }
            Ok(ProbeCommand::WasapiFormats { device_id })
        }
        "play" => {
            let mut device_id = None;
            let mut file = None;
            let mut container = None;
            let mut hash = false;
            let mut allow_loud = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--device" => {
                        i += 1;
                        device_id = Some(args.get(i).ok_or("missing value for --device")?.clone());
                    }
                    "--file" => {
                        i += 1;
                        file = Some(PathBuf::from(
                            args.get(i).ok_or("missing value for --file")?,
                        ));
                    }
                    "--container" => {
                        i += 1;
                        let val = args.get(i).ok_or("missing value for --container")?;
                        container = Some(
                            val.parse::<u8>()
                                .map_err(|_| format!("invalid --container value: {val}"))?,
                        );
                    }
                    "--hash" => hash = true,
                    "--allow-loud" => allow_loud = true,
                    other => return Err(format!("unknown argument for play: {other}")),
                }
                i += 1;
            }
            let file = file.ok_or("missing required --file <path> for play")?;
            Ok(ProbeCommand::Play {
                device_id,
                file,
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
        ProbeCommand::List => wasapi_commands::cmd_list(),
        ProbeCommand::WasapiFormats { device_id } => {
            wasapi_commands::cmd_wasapi_formats(device_id.as_deref())
        }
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
    fn cli_parses_list_formats_and_play_arguments() {
        let cmd = parse_args(&["list".into()]).expect("parse list");
        assert_eq!(cmd, ProbeCommand::List);

        let cmd2 = parse_args(&["wasapi-formats".into(), "--device".into(), "dev1".into()])
            .expect("parse wasapi-formats");
        assert_eq!(
            cmd2,
            ProbeCommand::WasapiFormats {
                device_id: Some("dev1".into())
            }
        );

        let cmd3 = parse_args(&[
            "play".into(),
            "--device".into(),
            "dev1".into(),
            "--file".into(),
            "track.flac".into(),
            "--container".into(),
            "24".into(),
            "--hash".into(),
        ])
        .expect("parse play");
        assert_eq!(
            cmd3,
            ProbeCommand::Play {
                device_id: Some("dev1".into()),
                file: PathBuf::from("track.flac"),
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
        let loud_wav = dir.join("loud_0dbfs.wav");
        let samples = prng_full_scale_signal(0x99, 4_410, 2, 16);
        write_wav_pcm(&loud_wav, 44_100, 2, 16, &samples).expect("write loud wav");

        let err = run_cli(&[
            "play".into(),
            "--device".into(),
            "non_existent_device".into(),
            "--file".into(),
            loud_wav.to_string_lossy().into_owned(),
            "--hash".into(),
        ])
        .expect_err("must reject full-scale file before touching device");
        assert!(err.contains("refusing hardware playback"));
    }
}

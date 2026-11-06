// SPDX-License-Identifier: GPL-3.0-or-later

use crate::{ProbeCommand, next_val};
use std::path::PathBuf;

pub fn parse_play(args: &[String]) -> Result<ProbeCommand, String> {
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

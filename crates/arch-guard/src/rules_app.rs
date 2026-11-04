// SPDX-License-Identifier: GPL-3.0-or-later

//! `product_name`: product identity never contains "asio" (Steinberg trademark terms).

use crate::Repo;
use crate::violation::Violation;

pub(crate) const APP_DIR: &str = "app/src-tauri";

pub fn product_name(repo: &Repo) -> Vec<Violation> {
    let banned = repo.manifest.token("product_name").forbidden.clone();
    let mut fields: Vec<(String, String)> = Vec::new();
    let conf_rel = format!("{APP_DIR}/tauri.conf.json");
    if let Some(conf) = read_json(repo, &conf_rel) {
        for key in ["productName", "identifier", "mainBinaryName"] {
            if let Some(s) = conf[key].as_str() {
                fields.push((format!("{conf_rel} {key}"), s.to_owned()));
            }
        }
        for w in conf["app"]["windows"].as_array().into_iter().flatten() {
            if let Some(t) = w["title"].as_str() {
                fields.push((format!("{conf_rel} app.windows.title"), t.to_owned()));
            }
        }
    }
    let cargo_rel = format!("{APP_DIR}/Cargo.toml");
    if let Some(t) = std::fs::read_to_string(repo.root.join(&cargo_rel))
        .ok()
        .and_then(|s| s.parse::<toml::Value>().ok())
    {
        if let Some(n) = t
            .get("package")
            .and_then(|p| p.get("name"))
            .and_then(|n| n.as_str())
        {
            fields.push((format!("{cargo_rel} package.name"), n.to_owned()));
        }
        for b in t
            .get("bin")
            .and_then(|b| b.as_array())
            .into_iter()
            .flatten()
        {
            if let Some(n) = b.get("name").and_then(|n| n.as_str()) {
                fields.push((format!("{cargo_rel} [[bin]].name"), n.to_owned()));
            }
        }
    }
    let mut out = Vec::new();
    for (field, value) in fields {
        for word in &banned {
            if value
                .to_ascii_lowercase()
                .contains(&word.to_ascii_lowercase())
            {
                let path = field.split(' ').next().unwrap_or(&field).to_owned();
                let what = format!("{field} = `{value}` chứa `{word}`");
                let fix =
                    "tên sản phẩm không được chứa \"ASIO\" (điều khoản thương hiệu Steinberg)";
                out.push(Violation::new("product_name", &path, 1, what, fix));
            }
        }
    }
    out
}

pub(crate) fn read_json(repo: &Repo, rel: &str) -> Option<serde_json::Value> {
    serde_json::from_str(&std::fs::read_to_string(repo.root.join(rel)).ok()?).ok()
}

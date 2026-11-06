// SPDX-License-Identifier: GPL-3.0-or-later

use crate::settings::app_settings::AppSettings;

const IGNORED_TOKENS: [&str; 3] = ["asio", "driver", "usb"];

fn normalize(raw: &str) -> String {
    raw.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(str::to_ascii_lowercase)
        .filter(|t| !IGNORED_TOKENS.contains(&t.as_str()))
        .collect()
}

fn endpoint_device_part(friendly: &str) -> &str {
    match (friendly.find('('), friendly.rfind(')')) {
        (Some(o), Some(c)) if c > o => &friendly[o + 1..c],
        _ => friendly,
    }
}

#[must_use]
pub fn match_asio_driver_to_endpoint<'a>(
    asio_name: &str,
    endpoints: &'a [(String, String)],
) -> Option<&'a str> {
    let want = normalize(asio_name);
    if want.is_empty() {
        return None;
    }
    let mut hits = endpoints
        .iter()
        .filter(|(_, name)| normalize(endpoint_device_part(name)) == want);
    let first = hits.next()?;
    hits.next().is_none().then_some(first.0.as_str())
}

#[must_use]
pub fn asio_endpoint_for(
    asio_name: &str,
    s: &AppSettings,
    endpoints: &[(String, String)],
) -> Option<String> {
    s.endpoint_link(asio_name)
        .map(str::to_owned)
        .or_else(|| match_asio_driver_to_endpoint(asio_name, endpoints).map(str::to_owned))
}

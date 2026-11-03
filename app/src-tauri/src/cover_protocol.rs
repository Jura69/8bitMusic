// SPDX-License-Identifier: GPL-3.0-or-later

//! Custom URI scheme `"cover"` (`http://cover.localhost/<32-hex>/<xs|s|l>` on WebView2)
//! serving cached JPEG cover thumbnails asynchronously from `CoverContext` state.

use bitmusic_library::{CoverContext, cover_file_path};
use std::path::{Path, PathBuf};
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};

/// Parses and validates a cover URI path of the exact form `/<32 lowercase hex>/<xs|s|l>`.
#[must_use]
pub fn parse_cover_uri_path(raw_path: &str) -> Option<(&str, &str)> {
    let rest = raw_path.strip_prefix('/')?;
    if rest.contains('%') || rest.contains('\\') || rest.contains("..") {
        return None;
    }
    let (id, size) = rest.split_once('/')?;
    if size.contains('/') {
        return None;
    }
    let valid_id = id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    let valid_size = matches!(size, "xs" | "s" | "l");
    if valid_id && valid_size {
        Some((id, size))
    } else {
        None
    }
}

/// Validates HTTP method, query, and path, then resolves the target file via `bitmusic_library::cover_file_path`.
#[must_use]
pub fn resolve_cover_request_path(
    covers_dir: &Path,
    method: &str,
    uri_path: &str,
    query: Option<&str>,
) -> Option<PathBuf> {
    if method != "GET" || query.is_some() {
        return None;
    }
    let (id, size) = parse_cover_uri_path(uri_path)?;
    cover_file_path(covers_dir, id, size)
}

#[must_use]
pub fn not_found_response() -> Response<Vec<u8>> {
    Response::builder()
        .status(StatusCode::NOT_FOUND)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .header("X-Content-Type-Options", "nosniff")
        .body(Vec::new())
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

#[must_use]
pub fn ok_jpeg_response(bytes: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "image/jpeg")
        .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
        .header("X-Content-Type-Options", "nosniff")
        .body(bytes)
        .unwrap_or_else(|_| not_found_response())
}

/// Pure testable handler logic for a `"cover"` URI scheme request.
#[must_use]
pub fn serve_cover_request(
    covers_dir: &Path,
    method: &str,
    uri_path: &str,
    query: Option<&str>,
) -> Response<Vec<u8>> {
    let Some(file_path) = resolve_cover_request_path(covers_dir, method, uri_path, query) else {
        return not_found_response();
    };
    match std::fs::read(&file_path) {
        Ok(bytes) => ok_jpeg_response(bytes),
        Err(_) => not_found_response(),
    }
}

/// Asynchronous Tauri URI scheme handler for `"cover"`.
pub fn handle_cover_uri_scheme<R: Runtime>(
    ctx: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let Some(cover_state) = ctx.app_handle().try_state::<CoverContext>() else {
        responder.respond(not_found_response());
        return;
    };
    let covers_dir = cover_state.covers_dir.clone();
    let method = request.method().as_str().to_string();
    let uri_path = request.uri().path().to_string();
    let query = request.uri().query().map(str::to_string);

    let Some(file_path) =
        resolve_cover_request_path(&covers_dir, &method, &uri_path, query.as_deref())
    else {
        responder.respond(not_found_response());
        return;
    };

    tauri::async_runtime::spawn_blocking(move || {
        let response = match std::fs::read(&file_path) {
            Ok(bytes) => ok_jpeg_response(bytes),
            Err(_) => not_found_response(),
        };
        responder.respond(response);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const VALID_ID: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn scenario_1_to_3_cover_protocol_serves_valid_jpeg_and_rejects_invalid_or_missing() {
        let dir = std::env::temp_dir().join("bitmusic_p2_cover_protocol_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create covers_dir");

        let jpeg_bytes = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46];
        let target = cover_file_path(&dir, VALID_ID, "s").expect("valid cover path");
        fs::write(&target, &jpeg_bytes).expect("write cached cover");

        // Scenario #1: GET /<valid id>/s with existing file -> 200, image/jpeg, cache & nosniff headers
        let ok_path = format!("/{VALID_ID}/s");
        let resp = serve_cover_request(&dir, "GET", &ok_path, None);
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(resp.body(), &jpeg_bytes);
        let h = resp.headers();
        assert_eq!(
            h.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()),
            Some("image/jpeg")
        );
        assert_eq!(
            h.get(header::CACHE_CONTROL).and_then(|v| v.to_str().ok()),
            Some("public, max-age=31536000, immutable")
        );
        assert_eq!(
            h.get("X-Content-Type-Options")
                .and_then(|v| v.to_str().ok()),
            Some("nosniff")
        );

        // Scenario #2: traversal, percent-encoding, uppercase, invalid size, missing size, POST -> 404 empty
        let upper_path = format!("/{}/s", VALID_ID.to_uppercase());
        let xl_path = format!("/{VALID_ID}/xl");
        let no_size_path = format!("/{VALID_ID}");
        for (method, path, query) in [
            ("GET", "/../library.sqlite3", None),
            ("GET", "/%2e%2e/x", None),
            ("GET", upper_path.as_str(), None),
            ("GET", xl_path.as_str(), None),
            ("GET", no_size_path.as_str(), None),
            ("POST", ok_path.as_str(), None),
            ("GET", ok_path.as_str(), Some("foo=1")),
        ] {
            let r = serve_cover_request(&dir, method, path, query);
            assert_eq!(
                r.status(),
                StatusCode::NOT_FOUND,
                "must 404 for {method} {path}"
            );
            assert!(
                r.body().is_empty(),
                "404 body must be empty without leaking paths"
            );
        }

        // Scenario #3: valid id without file on disk -> 404 empty
        let missing_id = "fedcba9876543210fedcba9876543210";
        let r_missing = serve_cover_request(&dir, "GET", &format!("/{missing_id}/s"), None);
        assert_eq!(r_missing.status(), StatusCode::NOT_FOUND);
        assert!(r_missing.body().is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}

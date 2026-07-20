//! Embedded web frontend assets per `serve-daemon` R4.
//!
//! Two `rust_embed` sources flow through the asset handlers:
//!
//! * [`WebDist`] embeds the production-built `web/dist/` directory. The
//!   `allow_missing = true` attribute makes the build succeed when the
//!   frontend has not been compiled yet (R4 `missing_dist_warning`); in
//!   that case `WebDist::get("index.html")` returns `None` and the
//!   handlers fall back to [`Placeholder::INDEX_HTML`].
//! * [`Placeholder`] carries the single in-tree fallback page checked in
//!   at `serve/assets/placeholder.html`. It is compiled into the binary
//!   unconditionally via `include_str!`.
//!
//! The SPA fallback contract (R4 `spa_fallback`) lives in
//! [`spa_fallback_html`]: any GET path that is not `/graphql`, is not a
//! known embedded asset under `/assets/`, and is not the literal `/`
//! still receives the index document so the client-side router can
//! resolve the deep link.

use axum::body::Body;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;

/// Embedded production build of the web frontend. `allow_missing = true`
/// keeps the workspace buildable when `web/` has not been scaffolded yet
/// (Wave 5 lands the build pipeline). When `web/dist/` is empty or
/// absent, [`WebDist::iter`] returns nothing and [`WebDist::get`] returns
/// `None` — both handlers fall through to [`Placeholder`].
#[derive(RustEmbed)]
#[folder = "../web/dist/"]
#[allow_missing = true]
pub struct WebDist;

/// Single placeholder page checked into the repo at
/// `serve/assets/placeholder.html`. Compiled into the binary via
/// `include_str!` so it is always present, even when `web/dist/` is
/// missing. R4 `missing_dist_warning` requires this fallback to ship a
/// reasonable HTML body explaining the state.
pub struct Placeholder;

impl Placeholder {
    /// In-tree placeholder body for the root path and SPA-fallback
    /// requests when no real frontend has been built.
    pub const INDEX_HTML: &'static str = include_str!("../assets/placeholder.html");
}

/// Return the embedded `index.html` if `web/dist/index.html` was
/// compiled into the binary, else the placeholder body. Used by both
/// `GET /` and the SPA-fallback handler.
pub fn index_or_placeholder() -> Response {
    if let Some(file) = WebDist::get("index.html") {
        html_response(file.data.into_owned())
    } else {
        html_response(Placeholder::INDEX_HTML.as_bytes().to_vec())
    }
}

/// SPA fallback per R4 `spa_fallback`. Always serves the index HTML so
/// the client-side router can interpret the path.
pub fn spa_fallback_html() -> Response {
    index_or_placeholder()
}

/// Serve a single asset from the embedded `web/dist/assets/` tree.
/// `relative_path` is the segment after `/assets/` (e.g.
/// `"main-abc.js"`). Returns 404 with `text/plain` when the asset is not
/// in the embed.
pub fn asset_response(relative_path: &str) -> Response {
    // Reconstruct the embed-key. `rust-embed` strips the `folder` prefix,
    // so the keys are relative to `web/dist/` — and assets live under
    // `assets/<file>`.
    let key = format!("assets/{relative_path}");
    match WebDist::get(&key) {
        Some(file) => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, content_type_for(&key))],
            file.data.into_owned(),
        )
            .into_response(),
        None => (
            StatusCode::NOT_FOUND,
            [(header::CONTENT_TYPE, "text/plain")],
            format!("asset not found: {relative_path}\n"),
        )
            .into_response(),
    }
}

/// Hand-rolled extension → MIME map. Kept narrow on purpose; the closed
/// set of file kinds the web build emits is small (R4 `static_assets`).
/// Anything not in the table falls back to `application/octet-stream`.
fn content_type_for(path: &str) -> &'static str {
    let ext = path
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "map" => "application/json",
        "txt" => "text/plain; charset=utf-8",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

fn html_response(body: Vec<u8>) -> Response {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .body(Body::from(body))
        .expect("static HTML response is always well-formed")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_is_non_empty() {
        // R4 `missing_dist_warning` requires a non-empty placeholder.
        assert!(Placeholder::INDEX_HTML.contains("mast serve"));
        assert!(Placeholder::INDEX_HTML.contains("web frontend"));
    }

    #[test]
    fn content_type_for_known_extensions() {
        assert_eq!(
            content_type_for("foo/bar.js"),
            "application/javascript; charset=utf-8"
        );
        assert_eq!(content_type_for("foo/bar.css"), "text/css; charset=utf-8");
        assert_eq!(content_type_for("foo/bar.svg"), "image/svg+xml");
        assert_eq!(content_type_for("foo/bar.woff2"), "font/woff2");
        assert_eq!(
            content_type_for("foo/bar.unknown"),
            "application/octet-stream"
        );
    }

    #[test]
    fn index_or_placeholder_returns_html() {
        let resp = index_or_placeholder();
        assert_eq!(resp.status(), StatusCode::OK);
        let ct = resp
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        assert!(ct.starts_with("text/html"), "expected text/html, got {ct}");
    }
}

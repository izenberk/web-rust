//! Embedded static Mission Control UI assets (`rust-embed`) with strict path & header guards.

use axum::body::Body;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use rust_embed::Embed;

use crate::MAX_ASSET_PATH_BYTES;

/// Strict Content-Security-Policy permitting only self-hosted scripts/styles and same-origin WS.
pub const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; connect-src 'self' ws: wss:; style-src 'self'; script-src 'self'; img-src 'self' data:; object-src 'none'; base-uri 'self'; frame-ancestors 'none'";

/// Relative asset prefix permitted to serve packaged bundle downloads (`.tar.gz`, `.sh`, `SHA256SUMS`).
pub const DOWNLOADS_PREFIX: &str = "downloads/";

/// Explicit allowlisted SPA HTML routes served by `server-control` (unknown paths fail closed with 404).
pub const SPA_ROUTE_PATHS: &[&str] = &[
    "/",
    "/arlog",
    "/arlog/",
    "/docs",
    "/docs/",
    "/docs/arlog",
    "/docs/skills",
    "/docs/mission-control",
];

/// Embedded Vite production bundle from `web-ui/dist/` (disk-backed in debug, static bytes in release).
#[derive(Embed)]
#[folder = "../../web-ui/dist"]
pub struct EmbeddedUiAssets;

/// Validates and normalizes an incoming relative static asset path.
///
/// Rejects empty paths, oversized paths (`> MAX_ASSET_PATH_BYTES`), backslashes,
/// ASCII control characters, empty/dot/dot-dot segments, and hidden dotfiles (such as `.gitkeep`).
#[must_use]
pub fn sanitize_asset_path(raw_path: &str) -> Option<&str> {
    let rel = raw_path.strip_prefix('/').unwrap_or(raw_path);
    if rel.is_empty() || rel.len() > MAX_ASSET_PATH_BYTES {
        return None;
    }

    if rel
        .bytes()
        .any(|b| b == b'\\' || b == b'%' || b < 0x20 || b == 0x7f)
    {
        return None;
    }

    for segment in rel.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." || segment.starts_with('.') {
            return None;
        }
    }

    Some(rel)
}

fn ends_with_ascii_ignore_case(haystack: &str, suffix: &str) -> bool {
    let Some(start) = haystack.len().checked_sub(suffix.len()) else {
        return false;
    };
    haystack
        .get(start..)
        .is_some_and(|tail| tail.eq_ignore_ascii_case(suffix))
}

fn is_safe_download_filename(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_')
}

/// Resolves a strict allowlisted `Content-Type` from the asset's relative path.
///
/// Packaged download types (`.tar.gz`, `.sh`, and `SHA256SUMS`) are permitted strictly
/// under the `downloads/` prefix and rejected everywhere else.
#[must_use]
pub fn content_type_for_path(path: &str) -> Option<&'static str> {
    let rel = path.strip_prefix('/').unwrap_or(path);
    let file_name = rel.rsplit('/').next()?;

    if let Some(download_rel) = rel.strip_prefix(DOWNLOADS_PREFIX)
        && !download_rel.contains('/')
        && is_safe_download_filename(download_rel)
    {
        if download_rel == "SHA256SUMS" {
            return Some("text/plain; charset=utf-8");
        }
        if ends_with_ascii_ignore_case(download_rel, ".tar.gz") {
            return Some("application/gzip");
        }
        if ends_with_ascii_ignore_case(download_rel, ".sh") {
            return Some("text/plain; charset=utf-8");
        }
    }

    let ext = file_name.rsplit_once('.')?.1;
    if ext.eq_ignore_ascii_case("html") {
        Some("text/html; charset=utf-8")
    } else if ext.eq_ignore_ascii_case("js") {
        Some("application/javascript; charset=utf-8")
    } else if ext.eq_ignore_ascii_case("css") {
        Some("text/css; charset=utf-8")
    } else if ext.eq_ignore_ascii_case("svg") {
        Some("image/svg+xml")
    } else if ext.eq_ignore_ascii_case("json") {
        Some("application/json")
    } else if ext.eq_ignore_ascii_case("ico") {
        Some("image/x-icon")
    } else if ext.eq_ignore_ascii_case("png") {
        Some("image/png")
    } else if ext.eq_ignore_ascii_case("woff2") {
        Some("font/woff2")
    } else {
        None
    }
}

/// Builds a safe `Content-Disposition: attachment` header strictly for downloadable
/// archives (`.tar.gz`) and installer scripts (`.sh`) under `downloads/`.
#[must_use]
pub fn content_disposition_for_path(path: &str) -> Option<String> {
    let rel = sanitize_asset_path(path)?;
    let file_name = rel.strip_prefix(DOWNLOADS_PREFIX)?;
    if file_name.contains('/') || !is_safe_download_filename(file_name) {
        return None;
    }
    if ends_with_ascii_ignore_case(file_name, ".tar.gz")
        || ends_with_ascii_ignore_case(file_name, ".sh")
    {
        Some(format!("attachment; filename=\"{file_name}\""))
    } else {
        None
    }
}

/// Selects `Cache-Control` policy: hashed `/assets/*` are immutable; versioned
/// `/downloads/*.tar.gz` bundles cache for 24 h; HTML, manifests, checksums, and scripts use `no-cache`.
#[must_use]
pub fn cache_control_for_path(path: &str) -> &'static str {
    let rel = path.strip_prefix('/').unwrap_or(path);
    if rel.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else if let Some(download_rel) = rel.strip_prefix(DOWNLOADS_PREFIX)
        && !download_rel.contains('/')
        && ends_with_ascii_ignore_case(download_rel, ".tar.gz")
    {
        "public, max-age=86400"
    } else {
        "no-cache"
    }
}

/// Builds the HTTP response for `index.html` given optional embedded bytes (`503` when absent).
#[must_use]
pub fn build_index_response(index_bytes: Option<std::borrow::Cow<'static, [u8]>>) -> Response {
    match index_bytes {
        Some(data) => build_asset_response(
            data,
            "text/html; charset=utf-8",
            cache_control_for_path("index.html"),
        ),
        None => {
            let mut resp = (
                StatusCode::SERVICE_UNAVAILABLE,
                "UI bundle not built; run npm run build in web-ui",
            )
                .into_response();
            apply_security_headers(resp.headers_mut());
            resp.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/plain; charset=utf-8"),
            );
            resp.headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            resp
        }
    }
}

/// Serves `index.html` from the embedded UI bundle, or `503` if the bundle has not been built.
#[must_use]
pub fn serve_embedded_index() -> Response {
    build_index_response(EmbeddedUiAssets::get("index.html").map(|f| f.data))
}

/// Serves a sanitized, allowlisted static asset from the embedded UI bundle, or `404`.
#[must_use]
pub fn serve_embedded_asset(raw_path: &str) -> Response {
    let Some(rel) = sanitize_asset_path(raw_path) else {
        return not_found_response();
    };
    let Some(content_type) = content_type_for_path(rel) else {
        return not_found_response();
    };
    let Some(file) = EmbeddedUiAssets::get(rel) else {
        return not_found_response();
    };

    let disposition = content_disposition_for_path(rel);
    build_asset_response_with_disposition(
        file.data,
        content_type,
        cache_control_for_path(rel),
        disposition.as_deref(),
    )
}

fn build_asset_response(
    data: std::borrow::Cow<'static, [u8]>,
    content_type: &'static str,
    cache_control: &'static str,
) -> Response {
    build_asset_response_with_disposition(data, content_type, cache_control, None)
}

fn build_asset_response_with_disposition(
    data: std::borrow::Cow<'static, [u8]>,
    content_type: &'static str,
    cache_control: &'static str,
    content_disposition: Option<&str>,
) -> Response {
    let mut resp = Response::new(Body::from(data));
    *resp.status_mut() = StatusCode::OK;
    let headers = resp.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(cache_control),
    );
    if let Some(disp) = content_disposition
        && let Ok(val) = HeaderValue::from_str(disp)
    {
        headers.insert(header::CONTENT_DISPOSITION, val);
    }
    apply_security_headers(headers);
    resp
}

fn not_found_response() -> Response {
    let mut resp = (StatusCode::NOT_FOUND, "not found").into_response();
    apply_security_headers(resp.headers_mut());
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    resp
}

fn apply_security_headers(headers: &mut axum::http::HeaderMap) {
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CONTENT_SECURITY_POLICY),
    );
}

//! Public SSR editorial route handlers, SEO feeds, embedded editorial assets, and 308 legacy redirects.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use content_store::ArticleLang;
use serde::Deserialize;
use web_ssr::{
    DownloadVariation, EDITORIAL_CSS, EDITORIAL_JS, STUDIO_JS, default_arlog_variations,
    render_about, render_article_detail, render_articles_index, render_home, render_not_found_page,
    render_robots_txt, render_rss_xml, render_sitemap_xml, render_tool_detail, render_tools_index,
};

use crate::assets::EmbeddedUiAssets;
use crate::hub::ControlHub;

/// Strict Content-Security-Policy for public editorial pages (no WebSockets, no forms, no inline code).
pub const EDITORIAL_CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'self'; frame-ancestors 'none'; form-action 'none'";

/// Strict Content-Security-Policy for owner `/admin/*` pages (`form-action 'self'`, no WebSockets).
pub const ADMIN_CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'self'; frame-ancestors 'none'; form-action 'self'";

/// Optional `?tag=` and `?lang=` filter query for `/articles`.
#[derive(Debug, Deserialize, Default)]
pub struct ArticlesQuery {
    pub tag: Option<String>,
    pub lang: Option<String>,
}

/// Applies global security headers + an explicit Content-Security-Policy to a response.
pub fn apply_route_security_headers(headers: &mut HeaderMap, csp: &'static str) {
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static("camera=(), microphone=(), geolocation=(), payment=()"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(csp),
    );
}

pub(crate) fn editorial_html_response(status: StatusCode, html: String) -> Response {
    let mut resp = (status, html).into_response();
    let headers = resp.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    apply_route_security_headers(headers, EDITORIAL_CSP);
    resp
}

fn editorial_text_response(content_type: &'static str, body: String) -> Response {
    let mut resp = (StatusCode::OK, body).into_response();
    let headers = resp.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    apply_route_security_headers(headers, EDITORIAL_CSP);
    resp
}

/// `GET /` — Clean Home editorial landing page.
pub async fn home_handler(State(hub): State<Arc<ControlHub>>) -> Response {
    let snap = hub.content_store().snapshot();
    let html = render_home(&snap, hub.site_origin());
    editorial_html_response(StatusCode::OK, html)
}

/// `GET /articles` — Published articles index with optional `?tag=` and `?lang=` filters.
pub async fn articles_index_handler(
    State(hub): State<Arc<ControlHub>>,
    Query(q): Query<ArticlesQuery>,
) -> Response {
    let snap = hub.content_store().snapshot();
    let active_tag = q
        .tag
        .as_deref()
        .and_then(|raw| content_store::validate_tag(raw).ok());
    let active_lang = q.lang.as_deref().and_then(ArticleLang::parse);
    let html = render_articles_index(&snap, active_tag.as_deref(), active_lang, hub.site_origin());
    editorial_html_response(StatusCode::OK, html)
}

/// `GET /articles/{slug}` — Published article detail (`404` for drafts or unknown slugs).
pub async fn article_detail_handler(
    State(hub): State<Arc<ControlHub>>,
    Path(slug): Path<String>,
) -> Response {
    let Ok(valid_slug) = content_store::validate_slug(&slug) else {
        return editorial_html_response(
            StatusCode::NOT_FOUND,
            render_not_found_page(hub.site_origin()),
        );
    };
    if valid_slug != slug {
        return editorial_html_response(
            StatusCode::NOT_FOUND,
            render_not_found_page(hub.site_origin()),
        );
    }
    let snap = hub.content_store().snapshot();
    match snap.find_published_article(&valid_slug) {
        Some(article) => {
            let html = render_article_detail(&snap, article, hub.site_origin());
            editorial_html_response(StatusCode::OK, html)
        }
        None => editorial_html_response(
            StatusCode::NOT_FOUND,
            render_not_found_page(hub.site_origin()),
        ),
    }
}

/// `GET /articles/{slug}/{lang}` — Published translation detail (`/th`) or `308` canonical redirect (`/en`).
pub async fn article_detail_lang_handler(
    State(hub): State<Arc<ControlHub>>,
    Path((slug, raw_lang)): Path<(String, String)>,
) -> Response {
    let Ok(valid_slug) = content_store::validate_slug(&slug) else {
        return editorial_html_response(
            StatusCode::NOT_FOUND,
            render_not_found_page(hub.site_origin()),
        );
    };
    if valid_slug != slug {
        return editorial_html_response(
            StatusCode::NOT_FOUND,
            render_not_found_page(hub.site_origin()),
        );
    }
    let lang = match raw_lang.as_str() {
        "en" => ArticleLang::En,
        "th" => ArticleLang::Th,
        _ => {
            return editorial_html_response(
                StatusCode::NOT_FOUND,
                render_not_found_page(hub.site_origin()),
            );
        }
    };
    let snap = hub.content_store().snapshot();
    match lang {
        ArticleLang::En => {
            if snap
                .find_published_article_lang(&valid_slug, ArticleLang::En)
                .is_some()
            {
                permanent_redirect_response(&format!("/articles/{valid_slug}"))
            } else {
                editorial_html_response(
                    StatusCode::NOT_FOUND,
                    render_not_found_page(hub.site_origin()),
                )
            }
        }
        ArticleLang::Th => match snap.find_published_article_lang(&valid_slug, ArticleLang::Th) {
            Some(article) => {
                let html = render_article_detail(&snap, article, hub.site_origin());
                editorial_html_response(StatusCode::OK, html)
            }
            None => editorial_html_response(
                StatusCode::NOT_FOUND,
                render_not_found_page(hub.site_origin()),
            ),
        },
    }
}

/// `GET /tools` — Custom tools & My Env showcase.
pub async fn tools_index_handler(State(hub): State<Arc<ControlHub>>) -> Response {
    let snap = hub.content_store().snapshot();
    let html = render_tools_index(&snap, hub.site_origin());
    editorial_html_response(StatusCode::OK, html)
}

/// `GET /tools/{slug}` — Tool specification page (DBeaver download hero on `/tools/arlog`).
pub async fn tool_detail_handler(
    State(hub): State<Arc<ControlHub>>,
    Path(slug): Path<String>,
) -> Response {
    let Ok(valid_slug) = content_store::validate_slug(&slug) else {
        return editorial_html_response(
            StatusCode::NOT_FOUND,
            render_not_found_page(hub.site_origin()),
        );
    };
    let snap = hub.content_store().snapshot();
    match snap.find_tool(&valid_slug) {
        Some(tool) => {
            let variations = if tool.slug == "arlog" {
                load_arlog_variations_from_embedded_manifest()
            } else {
                Vec::new()
            };
            let html = render_tool_detail(tool, &variations, hub.site_origin());
            editorial_html_response(StatusCode::OK, html)
        }
        None => editorial_html_response(
            StatusCode::NOT_FOUND,
            render_not_found_page(hub.site_origin()),
        ),
    }
}

/// `GET /about` — Biographical & systems philosophy page.
pub async fn about_handler(State(hub): State<Arc<ControlHub>>) -> Response {
    let snap = hub.content_store().snapshot();
    let html = render_about(&snap, hub.site_origin());
    editorial_html_response(StatusCode::OK, html)
}

/// `GET /robots.txt`
pub async fn robots_handler(State(hub): State<Arc<ControlHub>>) -> Response {
    editorial_text_response(
        "text/plain; charset=utf-8",
        render_robots_txt(hub.site_origin()),
    )
}

/// `GET /sitemap.xml`
pub async fn sitemap_handler(State(hub): State<Arc<ControlHub>>) -> Response {
    let snap = hub.content_store().snapshot();
    editorial_text_response(
        "application/xml; charset=utf-8",
        render_sitemap_xml(&snap, hub.site_origin()),
    )
}

/// `GET /rss.xml`
pub async fn rss_handler(State(hub): State<Arc<ControlHub>>) -> Response {
    let snap = hub.content_store().snapshot();
    editorial_text_response(
        "application/rss+xml; charset=utf-8",
        render_rss_xml(&snap, hub.site_origin()),
    )
}

/// `GET /assets/editorial-v8.css`
pub async fn editorial_css_handler() -> Response {
    let mut resp = (StatusCode::OK, EDITORIAL_CSS).into_response();
    let headers = resp.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/css; charset=utf-8"),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=31536000, immutable"),
    );
    apply_route_security_headers(headers, EDITORIAL_CSP);
    resp
}

/// `GET /assets/editorial-v4.js`
pub async fn editorial_js_handler() -> Response {
    let mut resp = (StatusCode::OK, EDITORIAL_JS).into_response();
    let headers = resp.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/javascript; charset=utf-8"),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=31536000, immutable"),
    );
    apply_route_security_headers(headers, EDITORIAL_CSP);
    resp
}

/// `GET /assets/studio-v2.js` (loaded strictly by the `/admin/articles` and `/admin/about` block editor)
pub async fn studio_js_handler() -> Response {
    let mut resp = (StatusCode::OK, STUDIO_JS).into_response();
    let headers = resp.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/javascript; charset=utf-8"),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-cache"),
    );
    apply_route_security_headers(headers, ADMIN_CSP);
    resp
}

/// Builds a `308 Permanent Redirect` response with full editorial security headers.
#[must_use]
pub fn permanent_redirect_response(location: &str) -> Response {
    let mut resp = (StatusCode::PERMANENT_REDIRECT, "").into_response();
    let headers = resp.headers_mut();
    if let Ok(val) = HeaderValue::from_str(location) {
        headers.insert(header::LOCATION, val);
    }
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    apply_route_security_headers(headers, EDITORIAL_CSP);
    resp
}

#[derive(Deserialize)]
struct ManifestFile {
    artifacts: Vec<ManifestArtifact>,
}

#[derive(Deserialize)]
struct ManifestArtifact {
    id: String,
    filename: String,
    url: String,
    kind: String,
    size_bytes: u64,
    sha256: String,
}

fn load_arlog_variations_from_embedded_manifest() -> Vec<DownloadVariation> {
    let Some(file) = EmbeddedUiAssets::get("downloads/manifest.json") else {
        return default_arlog_variations();
    };
    let Ok(manifest) = serde_json::from_slice::<ManifestFile>(&file.data) else {
        return default_arlog_variations();
    };

    // Always lead with the official GitHub Releases & Cargo v2.3.2 install cards,
    // followed by the locally hosted SHA-256-verified Global Agent Skills artifacts.
    let mut out: Vec<DownloadVariation> = default_arlog_variations()
        .into_iter()
        .filter(|v| !v.url.starts_with("/downloads/"))
        .collect();

    for art in manifest.artifacts {
        let size_label = format_human_bytes(art.size_bytes);
        let variation = match art.kind.as_str() {
            "skills_only" => DownloadVariation {
                id: art.id,
                platform_key: "portable".to_owned(),
                os_label: "Any OS (Linux / macOS / WSL)".to_owned(),
                badge: "AGENT SKILLS · 6 SKILLS".to_owned(),
                title: "Download Global Agent Skills v2.3.2".to_owned(),
                subtitle: "All 6 skills: 5 Sequential Phases (req-analyzer, jit-spec, spec-implement, redteam-review, session-handoff) + 1 Cross-Cutting arlog-ops v2.3 (SKILL.md + references/cli.md).".to_owned(),
                filename: art.filename,
                url: art.url,
                size_label,
                sha256: art.sha256,
                is_primary_default: false,
            },
            _ => DownloadVariation {
                id: art.id,
                platform_key: "installer".to_owned(),
                os_label: "Bash (Linux / macOS / WSL)".to_owned(),
                badge: "HTTPS SKILLS INSTALLER".to_owned(),
                title: "Download install.sh".to_owned(),
                subtitle: "Hardened Bash installer for Global Agent Skills v2.3.2: enforces --proto '=https' by default, checks flag values fail-closed, verifies SHA256SUMS, and supports custom --skills-dir.".to_owned(),
                filename: art.filename,
                url: art.url,
                size_label,
                sha256: art.sha256,
                is_primary_default: false,
            },
        };
        out.push(variation);
    }

    if out.is_empty() {
        default_arlog_variations()
    } else {
        out
    }
}

fn format_human_bytes(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        let mib = (bytes as f64) / 1_048_576.0;
        format!("{mib:.2} MiB")
    } else if bytes >= 1_024 {
        let kib = (bytes as f64) / 1_024.0;
        format!("{kib:.1} KiB")
    } else {
        format!("{bytes} B")
    }
}

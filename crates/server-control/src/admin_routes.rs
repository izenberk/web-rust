//! Owner-authenticated `/admin/*` Article Studio handlers (fail-closed when unconfigured).

use std::sync::Arc;

use axum::Form;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use content_store::{
    AboutDraftInput, ArticleDraftInput, ArticleLang, ContentError, frontmatter::parse_csv_tags,
    validate_slug,
};
use serde::Deserialize;
use web_ssr::{
    AdminEditorForm, AdminEditorMode, render_admin_dashboard, render_admin_editor,
    render_admin_login,
};

use crate::admin_auth::{AdminAuthConfig, AdminAuthVerdict, is_https_request};
use crate::editorial::{ADMIN_CSP, apply_route_security_headers};
use crate::hub::ControlHub;

#[derive(Debug, Deserialize)]
pub struct LoginForm {
    pub token: String,
}

#[derive(Debug, Deserialize)]
pub struct CsrfOnlyForm {
    pub csrf_token: String,
}

#[derive(Debug, Deserialize)]
pub struct PreviewForm {
    pub csrf_token: String,
    pub raw_markdown: String,
}

#[derive(Debug, Deserialize)]
pub struct ArticleSaveForm {
    pub csrf_token: String,
    pub slug: String,
    #[serde(default)]
    pub lang: Option<String>,
    pub title: String,
    pub summary: String,
    #[serde(default)]
    pub tags: String,
    #[serde(default)]
    pub lab_preset_url: String,
    #[serde(default)]
    pub published: Option<String>,
    pub raw_markdown: String,
}

#[derive(Debug, Deserialize, Default)]
pub struct NewArticleQuery {
    pub slug: Option<String>,
    pub lang: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct LangQuery {
    pub lang: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AboutSaveForm {
    pub csrf_token: String,
    pub title: String,
    pub summary: String,
    pub raw_markdown: String,
}

#[derive(Debug, Deserialize, Default)]
pub struct DashboardQuery {
    pub saved: Option<String>,
    pub deleted: Option<String>,
}

fn admin_disabled_response() -> Response {
    let mut resp = (StatusCode::NOT_FOUND, "not found").into_response();
    let headers = resp.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    apply_route_security_headers(headers, ADMIN_CSP);
    resp
}

fn admin_html_response(status: StatusCode, html: String) -> Response {
    let mut resp = (status, html).into_response();
    let headers = resp.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::HeaderName::from_static("x-robots-tag"),
        HeaderValue::from_static("noindex, nofollow"),
    );
    apply_route_security_headers(headers, ADMIN_CSP);
    resp
}

fn admin_redirect(location: &str, set_cookie: Option<&str>) -> Response {
    let mut resp = (StatusCode::SEE_OTHER, "").into_response();
    let headers = resp.headers_mut();
    if let Ok(loc) = HeaderValue::from_str(location) {
        headers.insert(header::LOCATION, loc);
    }
    if let Some(cookie) = set_cookie
        && let Ok(val) = HeaderValue::from_str(cookie)
    {
        headers.insert(header::SET_COOKIE, val);
    }
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    apply_route_security_headers(headers, ADMIN_CSP);
    resp
}

fn admin_plain_error(status: StatusCode, msg: &'static str) -> Response {
    let mut resp = (status, msg).into_response();
    let headers = resp.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    apply_route_security_headers(headers, ADMIN_CSP);
    resp
}

fn require_auth_get<'a>(
    hub: &'a ControlHub,
    headers: &HeaderMap,
) -> Result<&'a AdminAuthConfig, Box<Response>> {
    let Some(auth) = hub.admin_auth() else {
        return Err(Box::new(admin_disabled_response()));
    };
    match auth.authorize_request(headers) {
        AdminAuthVerdict::Authenticated => Ok(auth),
        AdminAuthVerdict::NeedsLogin => Err(Box::new(admin_redirect("/admin/login", None))),
        AdminAuthVerdict::ForbiddenIdentity => Err(Box::new(admin_plain_error(
            StatusCode::FORBIDDEN,
            "forbidden: cloudflare access identity mismatch",
        ))),
    }
}

fn require_auth_post<'a>(
    hub: &'a ControlHub,
    headers: &HeaderMap,
    csrf_token: &str,
) -> Result<&'a AdminAuthConfig, Box<Response>> {
    let Some(auth) = hub.admin_auth() else {
        return Err(Box::new(admin_disabled_response()));
    };
    match auth.authorize_request(headers) {
        AdminAuthVerdict::Authenticated => {}
        AdminAuthVerdict::NeedsLogin => {
            return Err(Box::new(admin_plain_error(
                StatusCode::UNAUTHORIZED,
                "unauthorized: valid admin session or bearer token required",
            )));
        }
        AdminAuthVerdict::ForbiddenIdentity => {
            return Err(Box::new(admin_plain_error(
                StatusCode::FORBIDDEN,
                "forbidden: cloudflare access identity mismatch",
            )));
        }
    }
    if !auth.verify_csrf(csrf_token) {
        return Err(Box::new(admin_plain_error(
            StatusCode::FORBIDDEN,
            "forbidden: invalid CSRF token",
        )));
    }
    Ok(auth)
}

/// `GET /admin/login`
pub async fn admin_login_get(State(hub): State<Arc<ControlHub>>, headers: HeaderMap) -> Response {
    let Some(auth) = hub.admin_auth() else {
        return admin_disabled_response();
    };
    match auth.authorize_request(&headers) {
        AdminAuthVerdict::Authenticated => admin_redirect("/admin", None),
        AdminAuthVerdict::ForbiddenIdentity => admin_plain_error(
            StatusCode::FORBIDDEN,
            "forbidden: cloudflare access identity mismatch",
        ),
        AdminAuthVerdict::NeedsLogin => {
            admin_html_response(StatusCode::OK, render_admin_login(None, hub.site_origin()))
        }
    }
}

/// `POST /admin/login`
pub async fn admin_login_post(
    State(hub): State<Arc<ControlHub>>,
    headers: HeaderMap,
    Form(form): Form<LoginForm>,
) -> Response {
    let Some(auth) = hub.admin_auth() else {
        return admin_disabled_response();
    };
    if matches!(
        auth.authorize_request(&headers),
        AdminAuthVerdict::ForbiddenIdentity
    ) {
        return admin_plain_error(
            StatusCode::FORBIDDEN,
            "forbidden: cloudflare access identity mismatch",
        );
    }
    if !auth.verify_raw_token(&form.token) {
        return admin_html_response(
            StatusCode::UNAUTHORIZED,
            render_admin_login(Some("Invalid admin token."), hub.site_origin()),
        );
    }
    let cookie = auth.build_set_cookie_header(is_https_request(&headers));
    admin_redirect("/admin", Some(&cookie))
}

/// `POST /admin/logout`
pub async fn admin_logout_post(
    State(hub): State<Arc<ControlHub>>,
    headers: HeaderMap,
    Form(form): Form<CsrfOnlyForm>,
) -> Response {
    if let Err(resp) = require_auth_post(&hub, &headers, &form.csrf_token) {
        return *resp;
    }
    let clear = AdminAuthConfig::build_clear_cookie_header(is_https_request(&headers));
    admin_redirect("/admin/login", Some(clear))
}

/// `GET /admin` — Owner Studio dashboard (articles + singleton About Me page).
pub async fn admin_dashboard_get(
    State(hub): State<Arc<ControlHub>>,
    headers: HeaderMap,
    Query(q): Query<DashboardQuery>,
) -> Response {
    let auth = match require_auth_get(&hub, &headers) {
        Ok(a) => a,
        Err(resp) => return *resp,
    };
    let snap = hub.content_store().snapshot();
    let flash = if let Some(slug) = q.saved {
        if slug == "about" {
            Some("Saved About Me (/about) atomically to disk.".to_owned())
        } else {
            Some(format!("Saved article '{slug}' atomically to disk."))
        }
    } else {
        q.deleted
            .map(|slug| format!("Deleted article '{slug}' from disk."))
    };
    let html = render_admin_dashboard(
        &snap,
        &auth.csrf_token(),
        flash.as_deref(),
        hub.site_origin(),
    );
    admin_html_response(StatusCode::OK, html)
}

/// `GET /admin/articles` — Redirects cleanly to `/admin` (fail-closed `404` when unconfigured).
pub async fn admin_articles_redirect_get(
    State(hub): State<Arc<ControlHub>>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = require_auth_get(&hub, &headers) {
        return *resp;
    }
    admin_redirect("/admin", None)
}

/// `GET /admin/articles/new` (supports optional `?slug=...&lang=en|th` prefill for adding a translation)
pub async fn admin_new_article_get(
    State(hub): State<Arc<ControlHub>>,
    headers: HeaderMap,
    Query(q): Query<NewArticleQuery>,
) -> Response {
    let auth = match require_auth_get(&hub, &headers) {
        Ok(a) => a,
        Err(resp) => return *resp,
    };
    let mut form = AdminEditorForm::default();
    if let Some(raw_lang) = q.lang.as_deref()
        && let Some(parsed_lang) = ArticleLang::parse(raw_lang)
    {
        form.lang = parsed_lang;
    }
    if let Some(raw_slug) = q.slug.as_deref()
        && let Ok(valid_slug) = validate_slug(raw_slug)
    {
        let snap = hub.content_store().snapshot();
        if let Some(sibling) = snap.find_any_article(&valid_slug) {
            form.tags_csv = sibling.tags.join(", ");
            form.lab_preset_url = sibling.lab_preset_url.clone().unwrap_or_default();
        }
        form.slug = valid_slug;
    }
    let html = render_admin_editor(
        &AdminEditorMode::Create,
        &form,
        &auth.csrf_token(),
        None,
        hub.site_origin(),
    );
    admin_html_response(StatusCode::OK, html)
}

/// `GET /admin/articles/{slug}/edit` (supports optional `?lang=en|th`)
pub async fn admin_edit_article_get(
    State(hub): State<Arc<ControlHub>>,
    headers: HeaderMap,
    Path(slug): Path<String>,
    Query(q): Query<LangQuery>,
) -> Response {
    let auth = match require_auth_get(&hub, &headers) {
        Ok(a) => a,
        Err(resp) => return *resp,
    };
    let Ok(valid_slug) = validate_slug(&slug) else {
        return admin_plain_error(StatusCode::BAD_REQUEST, "invalid slug");
    };
    if valid_slug != slug {
        return admin_plain_error(StatusCode::BAD_REQUEST, "invalid slug");
    }
    let snap = hub.content_store().snapshot();
    let article = if let Some(raw_lang) = q.lang.as_deref() {
        let Some(lang) = ArticleLang::parse(raw_lang) else {
            return admin_plain_error(StatusCode::BAD_REQUEST, "invalid language");
        };
        snap.find_any_article_lang(&valid_slug, lang)
    } else {
        snap.find_any_article(&valid_slug)
    };
    let Some(article) = article else {
        return admin_plain_error(StatusCode::NOT_FOUND, "article not found");
    };
    let form = AdminEditorForm::from_article(article);
    let html = render_admin_editor(
        &AdminEditorMode::Edit {
            existing_slug: article.slug.clone(),
            existing_lang: article.lang,
        },
        &form,
        &auth.csrf_token(),
        None,
        hub.site_origin(),
    );
    admin_html_response(StatusCode::OK, html)
}

/// `POST /admin/articles` — Creates a new `(slug, lang)` article atomically on disk + promotes `ArcSwap`.
pub async fn admin_create_article_post(
    State(hub): State<Arc<ControlHub>>,
    headers: HeaderMap,
    Form(form): Form<ArticleSaveForm>,
) -> Response {
    let auth = match require_auth_post(&hub, &headers, &form.csrf_token) {
        Ok(a) => a,
        Err(resp) => return *resp,
    };
    let (draft, ui_form) = match to_draft_and_form(form) {
        Ok(pair) => pair,
        Err(boxed) => {
            let (err, ui_form) = *boxed;
            let msg = err.to_string();
            let html = render_admin_editor(
                &AdminEditorMode::Create,
                &ui_form,
                &auth.csrf_token(),
                Some(&msg),
                hub.site_origin(),
            );
            return admin_html_response(StatusCode::BAD_REQUEST, html);
        }
    };
    match hub.content_store().create_article(draft) {
        Ok(saved) => admin_redirect(&format!("/admin?saved={}", saved.slug), None),
        Err(err) => {
            let status = status_for_content_error(&err);
            let msg = err.to_string();
            let html = render_admin_editor(
                &AdminEditorMode::Create,
                &ui_form,
                &auth.csrf_token(),
                Some(&msg),
                hub.site_origin(),
            );
            admin_html_response(status, html)
        }
    }
}

/// `POST /admin/articles/{slug}` — Updates an existing `(slug, lang)` article atomically on disk + promotes `ArcSwap`.
pub async fn admin_update_article_post(
    State(hub): State<Arc<ControlHub>>,
    headers: HeaderMap,
    Path(existing_slug): Path<String>,
    Query(q): Query<LangQuery>,
    Form(form): Form<ArticleSaveForm>,
) -> Response {
    let auth = match require_auth_post(&hub, &headers, &form.csrf_token) {
        Ok(a) => a,
        Err(resp) => return *resp,
    };
    let Ok(valid_existing_slug) = validate_slug(&existing_slug) else {
        return admin_plain_error(StatusCode::BAD_REQUEST, "invalid slug");
    };
    if valid_existing_slug != existing_slug {
        return admin_plain_error(StatusCode::BAD_REQUEST, "invalid slug");
    }
    let explicit_lang = match q.lang.as_deref() {
        Some(raw) => match ArticleLang::parse(raw) {
            Some(l) => Some(l),
            None => return admin_plain_error(StatusCode::BAD_REQUEST, "invalid language"),
        },
        None => None,
    };
    let (draft, ui_form) = match to_draft_and_form(form) {
        Ok(pair) => pair,
        Err(boxed) => {
            let (err, ui_form) = *boxed;
            let msg = err.to_string();
            let html = render_admin_editor(
                &AdminEditorMode::Edit {
                    existing_slug: valid_existing_slug,
                    existing_lang: explicit_lang.unwrap_or(ArticleLang::En),
                },
                &ui_form,
                &auth.csrf_token(),
                Some(&msg),
                hub.site_origin(),
            );
            return admin_html_response(StatusCode::BAD_REQUEST, html);
        }
    };
    let existing_lang = explicit_lang.unwrap_or(draft.lang);
    match hub
        .content_store()
        .update_article_lang(&valid_existing_slug, existing_lang, draft)
    {
        Ok(saved) => admin_redirect(&format!("/admin?saved={}", saved.slug), None),
        Err(err) => {
            let status = status_for_content_error(&err);
            let msg = err.to_string();
            let html = render_admin_editor(
                &AdminEditorMode::Edit {
                    existing_slug: valid_existing_slug,
                    existing_lang,
                },
                &ui_form,
                &auth.csrf_token(),
                Some(&msg),
                hub.site_origin(),
            );
            admin_html_response(status, html)
        }
    }
}

/// `POST /admin/articles/{slug}/delete` — Deletes a `(slug, lang)` article from disk + promotes `ArcSwap`.
pub async fn admin_delete_article_post(
    State(hub): State<Arc<ControlHub>>,
    headers: HeaderMap,
    Path(slug): Path<String>,
    Query(q): Query<LangQuery>,
    Form(form): Form<CsrfOnlyForm>,
) -> Response {
    if let Err(resp) = require_auth_post(&hub, &headers, &form.csrf_token) {
        return *resp;
    }
    let Ok(valid_slug) = validate_slug(&slug) else {
        return admin_plain_error(StatusCode::BAD_REQUEST, "invalid slug");
    };
    if valid_slug != slug {
        return admin_plain_error(StatusCode::BAD_REQUEST, "invalid slug");
    }
    let lang = match q.lang.as_deref() {
        Some(raw) => match ArticleLang::parse(raw) {
            Some(l) => l,
            None => return admin_plain_error(StatusCode::BAD_REQUEST, "invalid language"),
        },
        None => ArticleLang::En,
    };
    match hub.content_store().delete_article_lang(&valid_slug, lang) {
        Ok(()) => admin_redirect(&format!("/admin?deleted={valid_slug}"), None),
        Err(err) => admin_plain_error(status_for_content_error(&err), "failed to delete article"),
    }
}

/// `GET /admin/about/edit` — Opens the unique singleton About Me page in the block studio.
pub async fn admin_edit_about_get(
    State(hub): State<Arc<ControlHub>>,
    headers: HeaderMap,
) -> Response {
    let auth = match require_auth_get(&hub, &headers) {
        Ok(a) => a,
        Err(resp) => return *resp,
    };
    let snap = hub.content_store().snapshot();
    let form = AdminEditorForm::from_about(&snap.about);
    let html = render_admin_editor(
        &AdminEditorMode::About,
        &form,
        &auth.csrf_token(),
        None,
        hub.site_origin(),
    );
    admin_html_response(StatusCode::OK, html)
}

/// `POST /admin/about` — Saves the singleton About Me page atomically to `_about.md` + promotes `ArcSwap`.
pub async fn admin_update_about_post(
    State(hub): State<Arc<ControlHub>>,
    headers: HeaderMap,
    Form(form): Form<AboutSaveForm>,
) -> Response {
    let auth = match require_auth_post(&hub, &headers, &form.csrf_token) {
        Ok(a) => a,
        Err(resp) => return *resp,
    };
    let ui_form = AdminEditorForm {
        slug: "about".to_owned(),
        lang: ArticleLang::En,
        title: form.title.clone(),
        summary: form.summary.clone(),
        tags_csv: String::new(),
        lab_preset_url: String::new(),
        published: true,
        raw_markdown: form.raw_markdown.clone(),
    };
    let draft = AboutDraftInput {
        title: form.title,
        summary: form.summary,
        raw_markdown: form.raw_markdown,
    };
    match hub.content_store().update_about(draft) {
        Ok(_) => admin_redirect("/admin?saved=about", None),
        Err(err) => {
            let status = status_for_content_error(&err);
            let msg = err.to_string();
            let html = render_admin_editor(
                &AdminEditorMode::About,
                &ui_form,
                &auth.csrf_token(),
                Some(&msg),
                hub.site_origin(),
            );
            admin_html_response(status, html)
        }
    }
}

/// `POST /admin/articles/preview` — Compiles and sanitizes Markdown via the exact production pipeline.
pub async fn admin_preview_post(
    State(hub): State<Arc<ControlHub>>,
    headers: HeaderMap,
    Form(form): Form<PreviewForm>,
) -> Response {
    if let Err(resp) = require_auth_post(&hub, &headers, &form.csrf_token) {
        return *resp;
    }
    match hub.content_store().preview_markdown(&form.raw_markdown) {
        Ok(compiled) => admin_html_response(StatusCode::OK, compiled.html.as_str().to_owned()),
        Err(err) => admin_plain_error(status_for_content_error(&err), "preview compile rejected"),
    }
}

fn to_draft_and_form(
    form: ArticleSaveForm,
) -> Result<(ArticleDraftInput, AdminEditorForm), Box<(ContentError, AdminEditorForm)>> {
    let published = form.published.is_some();
    let tags = parse_csv_tags(&form.tags);
    let lab_preset_url = if form.lab_preset_url.trim().is_empty() {
        None
    } else {
        Some(form.lab_preset_url.clone())
    };
    let parsed_lang = match form.lang.as_deref() {
        Some(raw) if !raw.trim().is_empty() => ArticleLang::parse(raw),
        _ => Some(ArticleLang::En),
    };
    let ui_form = AdminEditorForm {
        slug: form.slug.clone(),
        lang: parsed_lang.unwrap_or(ArticleLang::En),
        title: form.title.clone(),
        summary: form.summary.clone(),
        tags_csv: form.tags,
        lab_preset_url: form.lab_preset_url,
        published,
        raw_markdown: form.raw_markdown.clone(),
    };
    let Some(lang) = parsed_lang else {
        return Err(Box::new((ContentError::InvalidLang, ui_form)));
    };
    let draft = ArticleDraftInput {
        slug: form.slug,
        lang,
        title: form.title,
        summary: form.summary,
        tags,
        lab_preset_url,
        published,
        raw_markdown: form.raw_markdown,
    };
    Ok((draft, ui_form))
}

fn status_for_content_error(err: &ContentError) -> StatusCode {
    match err {
        ContentError::SlugAlreadyExists { .. } => StatusCode::CONFLICT,
        ContentError::ArticleNotFound { .. } => StatusCode::NOT_FOUND,
        ContentError::PayloadTooLarge { .. } => StatusCode::PAYLOAD_TOO_LARGE,
        ContentError::IoFailure { .. } => StatusCode::INTERNAL_SERVER_ERROR,
        _ => StatusCode::BAD_REQUEST,
    }
}

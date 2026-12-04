//! Defense-in-depth owner authentication (Cloudflare Access + constant-time token + HMAC CSRF).

use axum::http::{HeaderMap, header};
use hmac::{Hmac, Mac};
use sha2::Sha256;
use subtle::ConstantTimeEq;

type HmacSha256 = Hmac<Sha256>;

/// Cookie name holding the signed owner session token scoped strictly to `/admin`.
pub const ADMIN_COOKIE_NAME: &str = "izenberk_admin";

/// Minimum recommended token length warning threshold (still accepts >= 16 chars in local dev).
pub const MIN_ADMIN_TOKEN_BYTES: usize = 16;

/// Maximum accepted token length to bound memory during header/form checks.
pub const MAX_ADMIN_TOKEN_BYTES: usize = 256;

const SESSION_CONTEXT: &[u8] = b"izenberk-admin-session-v1";
const CSRF_CONTEXT: &[u8] = b"izenberk-admin-csrf-v1";

/// Validated owner authentication configuration. When `None`, all `/admin/*` routes return `404`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminAuthConfig {
    token: String,
    cf_access_team_email: Option<String>,
}

/// Outcome of inspecting an incoming request's admin authentication headers/cookies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminAuthVerdict {
    Authenticated,
    NeedsLogin,
    ForbiddenIdentity,
}

impl AdminAuthConfig {
    /// Builds a validated admin auth config (`None` when `raw_token` is absent or empty).
    #[must_use]
    pub fn new(raw_token: Option<&str>, cf_email: Option<&str>) -> Option<Self> {
        let token = raw_token.map(str::trim).filter(|s| !s.is_empty())?;
        if token.len() > MAX_ADMIN_TOKEN_BYTES {
            return None;
        }
        let cf_access_team_email = cf_email
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_ascii_lowercase);
        Some(Self {
            token: token.to_owned(),
            cf_access_team_email,
        })
    }

    /// Checks a candidate raw admin token in constant time.
    #[must_use]
    pub fn verify_raw_token(&self, candidate: &str) -> bool {
        let trimmed = candidate.trim();
        if trimmed.len() > MAX_ADMIN_TOKEN_BYTES {
            return false;
        }
        constant_time_str_eq(&self.token, trimmed)
    }

    /// Derives the deterministic HMAC-SHA256 session cookie value bound to `ADMIN_AUTH_TOKEN`.
    #[must_use]
    pub fn session_cookie_value(&self) -> String {
        hmac_hex(self.token.as_bytes(), SESSION_CONTEXT)
    }

    /// Derives the deterministic HMAC-SHA256 CSRF token bound to `ADMIN_AUTH_TOKEN`.
    #[must_use]
    pub fn csrf_token(&self) -> String {
        hmac_hex(self.token.as_bytes(), CSRF_CONTEXT)
    }

    /// Verifies an incoming CSRF token in constant time.
    #[must_use]
    pub fn verify_csrf(&self, candidate: &str) -> bool {
        let expected = self.csrf_token();
        constant_time_str_eq(&expected, candidate.trim())
    }

    /// Checks Cloudflare Access identity (when configured) plus session cookie or Bearer token.
    #[must_use]
    pub fn authorize_request(&self, headers: &HeaderMap) -> AdminAuthVerdict {
        if let Some(expected_email) = &self.cf_access_team_email {
            let cf_email = headers
                .get("cf-access-authenticated-user-email")
                .and_then(|v| v.to_str().ok())
                .map(|s| s.trim().to_ascii_lowercase());
            let cf_jwt = headers
                .get("cf-access-jwt-assertion")
                .and_then(|v| v.to_str().ok())
                .map(str::trim)
                .filter(|s| !s.is_empty());

            if cf_email.as_deref() != Some(expected_email.as_str()) || cf_jwt.is_none() {
                return AdminAuthVerdict::ForbiddenIdentity;
            }
        }

        // Check Authorization: Bearer <token>
        if let Some(auth_val) = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            && let Some(bearer) = auth_val.strip_prefix("Bearer ")
            && self.verify_raw_token(bearer)
        {
            return AdminAuthVerdict::Authenticated;
        }

        // Check HttpOnly signed session cookie
        let expected_cookie = self.session_cookie_value();
        if let Some(cookie_header) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) {
            for part in cookie_header.split(';') {
                if let Some((name, val)) = part.trim().split_once('=')
                    && name.trim() == ADMIN_COOKIE_NAME
                    && constant_time_str_eq(&expected_cookie, val.trim())
                {
                    return AdminAuthVerdict::Authenticated;
                }
            }
        }

        AdminAuthVerdict::NeedsLogin
    }

    /// Formats the `Set-Cookie` header value for sign-in (marks `Secure` behind HTTPS proxies).
    #[must_use]
    pub fn build_set_cookie_header(&self, is_https: bool) -> String {
        let val = self.session_cookie_value();
        if is_https {
            format!(
                "{ADMIN_COOKIE_NAME}={val}; Path=/admin; HttpOnly; SameSite=Strict; Secure; Max-Age=43200"
            )
        } else {
            format!(
                "{ADMIN_COOKIE_NAME}={val}; Path=/admin; HttpOnly; SameSite=Strict; Max-Age=43200"
            )
        }
    }

    /// Formats the `Set-Cookie` header value to clear the admin session cookie on sign-out.
    #[must_use]
    pub fn build_clear_cookie_header(is_https: bool) -> &'static str {
        if is_https {
            "izenberk_admin=; Path=/admin; HttpOnly; SameSite=Strict; Secure; Max-Age=0"
        } else {
            "izenberk_admin=; Path=/admin; HttpOnly; SameSite=Strict; Max-Age=0"
        }
    }
}

/// Detects whether the client reached the server over HTTPS via `X-Forwarded-Proto`.
#[must_use]
pub fn is_https_request(headers: &HeaderMap) -> bool {
    headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("https"))
}

fn constant_time_str_eq(a: &str, b: &str) -> bool {
    a.len() == b.len() && bool::from(a.as_bytes().ct_eq(b.as_bytes()))
}

fn hmac_hex(key: &[u8], msg: &[u8]) -> String {
    let Ok(mut mac) = HmacSha256::new_from_slice(key) else {
        return String::new();
    };
    mac.update(msg);
    let bytes = mac.finalize().into_bytes();
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

//! Domain models, `SanitizedHtml` newtype, UTC timestamp helper, and strict input validators.

use std::collections::HashSet;
use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{
    ContentError, MAX_LAB_PRESET_URL_BYTES, MAX_SLUG_BYTES, MAX_SUMMARY_CHARS, MAX_TAG_CHARS,
    MAX_TAGS_PER_ARTICLE, MAX_TITLE_CHARS,
};

/// Opaque HTML string guaranteed to have passed `ammonia` allowlist sanitization.
///
/// Only constructors inside `content-store::compiler` can build this type, ensuring
/// `web-ssr` cannot accidentally emit unsanitized user/Markdown HTML.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SanitizedHtml(pub(crate) String);

impl SanitizedHtml {
    /// Returns the sanitized HTML slice for embedding into trusted template slots.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Extracted heading entry for article and tool tables of contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TocHeading {
    pub id: String,
    pub text: String,
    pub level: u8,
}

/// Closed allowlist of supported article languages (`EN` default, `TH` Thai translation).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum ArticleLang {
    #[default]
    En,
    Th,
}

impl ArticleLang {
    /// Returns the lowercase ISO 639-1 language code (`"en"` or `"th"`).
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Th => "th",
        }
    }

    /// Returns a compact human-readable badge label (`"EN"` or `"ไทย"`).
    #[must_use]
    pub const fn badge_label(self) -> &'static str {
        match self {
            Self::En => "EN",
            Self::Th => "ไทย",
        }
    }

    /// Parses a strict case-insensitive language code (`"en"` or `"th"`).
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "en" => Some(Self::En),
            "th" => Some(Self::Th),
            _ => None,
        }
    }

    /// Returns the canonical on-disk Markdown filename for `(slug, self)`.
    #[must_use]
    pub fn filename_for_slug(self, slug: &str) -> String {
        match self {
            Self::En => format!("{slug}.md"),
            Self::Th => format!("{slug}.th.md"),
        }
    }

    /// Returns the canonical public URL path for `(slug, self)`.
    #[must_use]
    pub fn url_for_slug(self, slug: &str) -> String {
        match self {
            Self::En => format!("/articles/{slug}"),
            Self::Th => format!("/articles/{slug}/th"),
        }
    }
}

impl fmt::Display for ArticleLang {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Validated owner input for creating or updating an article via `/admin/articles`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArticleDraftInput {
    pub slug: String,
    pub lang: ArticleLang,
    pub title: String,
    pub summary: String,
    pub tags: Vec<String>,
    pub lab_preset_url: Option<String>,
    pub published: bool,
    pub raw_markdown: String,
}

/// Full compiled article stored in `SiteCache`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArticleRecord {
    pub slug: String,
    pub lang: ArticleLang,
    pub title: String,
    pub summary: String,
    pub tags: Vec<String>,
    pub lab_preset_url: Option<String>,
    pub published: bool,
    pub published_at: String,
    pub updated_at: String,
    pub reading_mins: u16,
    pub raw_markdown: String,
    pub compiled_html: SanitizedHtml,
    pub toc: Vec<TocHeading>,
}

/// Compiled tool or engineering environment documentation page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolRecord {
    pub slug: String,
    pub category: String,
    pub name: String,
    pub tagline: String,
    pub version: String,
    pub summary: String,
    pub install_snippet: String,
    pub compiled_html: SanitizedHtml,
    pub toc: Vec<TocHeading>,
    pub sort_order: u16,
}

/// Validated owner input for updating the singleton About Me page (`/about`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AboutDraftInput {
    pub title: String,
    pub summary: String,
    pub raw_markdown: String,
}

/// Compiled About page record (singleton page persisted as `_about.md` when edited).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AboutRecord {
    pub title: String,
    pub summary: String,
    pub updated_at: String,
    pub raw_markdown: String,
    pub compiled_html: SanitizedHtml,
}

/// Immutable lock-free site content snapshot promoted via `ArcSwap`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteCache {
    /// Published articles only, sorted newest-first by `published_at` then `slug`.
    pub published_articles: Vec<ArticleRecord>,
    /// All articles (published + drafts) for owner-only `/admin/articles`, sorted newest-first by `updated_at`.
    pub all_articles: Vec<ArticleRecord>,
    /// Static Git-tracked tools sorted by `sort_order`.
    pub tools: Vec<ToolRecord>,
    /// Static Git-tracked About page.
    pub about: AboutRecord,
    /// Sorted deduplicated tags across published articles.
    pub all_tags: Vec<String>,
    /// UTC ISO-8601 timestamp when this cache snapshot was built.
    pub generated_at_iso: String,
}

impl SiteCache {
    /// Finds a **published** article by slug (`None` for drafts or unknown slugs).
    ///
    /// Prefers English (`En`) and falls back to Thai (`Th`) for Thai-only slugs.
    #[must_use]
    pub fn find_published_article(&self, slug: &str) -> Option<&ArticleRecord> {
        self.find_published_article_lang(slug, ArticleLang::En)
            .or_else(|| self.find_published_article_lang(slug, ArticleLang::Th))
    }

    /// Finds a **published** article for an exact `(slug, lang)` pair.
    #[must_use]
    pub fn find_published_article_lang(
        &self,
        slug: &str,
        lang: ArticleLang,
    ) -> Option<&ArticleRecord> {
        self.published_articles
            .iter()
            .find(|a| a.slug == slug && a.lang == lang)
    }

    /// Finds any article (published or draft) by slug for `/admin/articles` (preferring `En`).
    #[must_use]
    pub fn find_any_article(&self, slug: &str) -> Option<&ArticleRecord> {
        self.find_any_article_lang(slug, ArticleLang::En)
            .or_else(|| self.find_any_article_lang(slug, ArticleLang::Th))
    }

    /// Finds any article (published or draft) for an exact `(slug, lang)` pair.
    #[must_use]
    pub fn find_any_article_lang(&self, slug: &str, lang: ArticleLang) -> Option<&ArticleRecord> {
        self.all_articles
            .iter()
            .find(|a| a.slug == slug && a.lang == lang)
    }

    /// Returns `(has_en, has_th)` across **published** articles for `slug`.
    #[must_use]
    pub fn published_langs_for_slug(&self, slug: &str) -> (bool, bool) {
        let has_en = self
            .published_articles
            .iter()
            .any(|a| a.slug == slug && a.lang == ArticleLang::En);
        let has_th = self
            .published_articles
            .iter()
            .any(|a| a.slug == slug && a.lang == ArticleLang::Th);
        (has_en, has_th)
    }

    /// Returns `(has_en, has_th)` across **all** (published + draft) articles for `slug`.
    #[must_use]
    pub fn all_langs_for_slug(&self, slug: &str) -> (bool, bool) {
        let has_en = self
            .all_articles
            .iter()
            .any(|a| a.slug == slug && a.lang == ArticleLang::En);
        let has_th = self
            .all_articles
            .iter()
            .any(|a| a.slug == slug && a.lang == ArticleLang::Th);
        (has_en, has_th)
    }

    /// Returns deduplicated canonical published articles (one entry per slug when `lang_filter`
    /// is `None`, preferring `En` over `Th`; or all published articles matching `Some(lang)`).
    #[must_use]
    pub fn canonical_published_articles(
        &self,
        lang_filter: Option<ArticleLang>,
    ) -> Vec<&ArticleRecord> {
        if let Some(lang) = lang_filter {
            return self
                .published_articles
                .iter()
                .filter(|a| a.lang == lang)
                .collect();
        }

        let mut seen: HashSet<&str> = HashSet::with_capacity(self.published_articles.len());
        let mut out = Vec::with_capacity(self.published_articles.len());
        for article in &self.published_articles {
            if seen.insert(article.slug.as_str())
                && let Some(canonical) = self.find_published_article(&article.slug)
            {
                out.push(canonical);
            }
        }
        out
    }

    /// Finds a tool record by slug.
    #[must_use]
    pub fn find_tool(&self, slug: &str) -> Option<&ToolRecord> {
        self.tools.iter().find(|t| t.slug == slug)
    }
}

/// Validates a strict URL-safe lowercase ASCII slug (`1..=80` chars, no path separators or dots).
pub fn validate_slug(raw: &str) -> Result<String, ContentError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_SLUG_BYTES {
        return Err(ContentError::InvalidSlug);
    }

    let mut prev_hyphen = true;
    for b in trimmed.bytes() {
        if b.is_ascii_lowercase() || b.is_ascii_digit() {
            prev_hyphen = false;
        } else if b == b'-' {
            if prev_hyphen {
                return Err(ContentError::InvalidSlug);
            }
            prev_hyphen = true;
        } else {
            return Err(ContentError::InvalidSlug);
        }
    }

    if prev_hyphen {
        return Err(ContentError::InvalidSlug);
    }

    Ok(trimmed.to_owned())
}

/// Validates a single-line plain text field (title or summary) against character cap and control chars.
pub fn validate_single_line(
    raw: &str,
    max_chars: usize,
    err: ContentError,
) -> Result<String, ContentError> {
    let trimmed = raw.trim();
    let count = trimmed.chars().count();
    if count == 0 || count > max_chars {
        return Err(err);
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(err);
    }
    Ok(trimmed.to_owned())
}

/// Validates an article title (`1..=160` chars, single line).
pub fn validate_title(raw: &str) -> Result<String, ContentError> {
    validate_single_line(raw, MAX_TITLE_CHARS, ContentError::InvalidTitle)
}

/// Validates an article summary (`1..=320` chars, single line).
pub fn validate_summary(raw: &str) -> Result<String, ContentError> {
    validate_single_line(raw, MAX_SUMMARY_CHARS, ContentError::InvalidSummary)
}

/// Validates a single lowercase ASCII tag (`1..=32` chars).
pub fn validate_tag(raw: &str) -> Result<String, ContentError> {
    let lowered = raw.trim().to_ascii_lowercase();
    if lowered.is_empty() || lowered.len() > MAX_TAG_CHARS {
        return Err(ContentError::InvalidTag);
    }
    let mut prev_hyphen = true;
    for b in lowered.bytes() {
        if b.is_ascii_lowercase() || b.is_ascii_digit() {
            prev_hyphen = false;
        } else if b == b'-' {
            if prev_hyphen {
                return Err(ContentError::InvalidTag);
            }
            prev_hyphen = true;
        } else {
            return Err(ContentError::InvalidTag);
        }
    }
    if prev_hyphen {
        return Err(ContentError::InvalidTag);
    }
    Ok(lowered)
}

/// Normalizes and deduplicates a tag list, enforcing `MAX_TAGS_PER_ARTICLE`.
pub fn validate_tags(raw_tags: &[String]) -> Result<Vec<String>, ContentError> {
    let mut out = Vec::new();
    for raw in raw_tags {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let normalized = validate_tag(trimmed)?;
        if !out.contains(&normalized) {
            if out.len() >= MAX_TAGS_PER_ARTICLE {
                return Err(ContentError::TooManyTags {
                    actual: out.len().saturating_add(1),
                    max: MAX_TAGS_PER_ARTICLE,
                });
            }
            out.push(normalized);
        }
    }
    Ok(out)
}

/// Validates an optional `/lab` preset link (must begin with `/lab` and stay within safe ASCII).
pub fn validate_lab_preset_url(raw: Option<&str>) -> Result<Option<String>, ContentError> {
    let Some(val) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if val.len() > MAX_LAB_PRESET_URL_BYTES {
        return Err(ContentError::InvalidPresetUrl);
    }
    let valid_prefix = val == "/lab" || val.starts_with("/lab?");
    if !valid_prefix {
        return Err(ContentError::InvalidPresetUrl);
    }
    if val.bytes().any(|b| {
        !(b.is_ascii_alphanumeric() || matches!(b, b'/' | b'?' | b'&' | b'=' | b'_' | b'-' | b'.'))
    }) {
        return Err(ContentError::InvalidPresetUrl);
    }
    Ok(Some(val.to_owned()))
}

/// Formats the current wall-clock UTC time as `YYYY-MM-DDTHH:MM:SSZ` without external date crates.
#[must_use]
pub fn now_iso_utc() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_unix_secs_iso_utc(secs)
}

/// Formats Unix epoch seconds into an ISO-8601 UTC string (`YYYY-MM-DDTHH:MM:SSZ`).
#[must_use]
pub fn format_unix_secs_iso_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;

    // Howard Hinnant's civil-from-days algorithm (exact proleptic Gregorian calendar).
    let z = days.saturating_add(719_468);
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}Z")
}

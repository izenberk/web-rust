//! Typed error taxonomy for `content-store` validation, compilation, and atomic disk I/O.

use thiserror::Error;

/// Errors returned by `content-store` validation, parsing, compilation, or atomic persistence.
#[derive(Debug, Error)]
pub enum ContentError {
    /// Slug is empty, exceeds `MAX_SLUG_BYTES`, or contains disallowed characters/sequences.
    #[error("invalid slug: must be 1..=80 lowercase ASCII alphanumeric chars with single hyphens")]
    InvalidSlug,

    /// Language code is outside the supported closed allowlist (`en` | `th`).
    #[error("invalid article language: must be 'en' or 'th'")]
    InvalidLang,

    /// Title is empty or exceeds `MAX_TITLE_CHARS`.
    #[error("invalid title: must be 1..=160 characters without control characters")]
    InvalidTitle,

    /// Summary is empty or exceeds `MAX_SUMMARY_CHARS`.
    #[error("invalid summary: must be 1..=320 characters without control characters")]
    InvalidSummary,

    /// More than `MAX_TAGS_PER_ARTICLE` tags were supplied.
    #[error("too many tags: maximum is {max}, got {actual}")]
    TooManyTags { actual: usize, max: usize },

    /// A tag is empty, too long, or contains disallowed characters.
    #[error("invalid tag: must be 1..=32 lowercase ASCII alphanumeric/hyphen characters")]
    InvalidTag,

    /// Optional `lab_preset_url` does not start with `/lab` or contains unsafe characters.
    #[error("invalid lab preset URL: must start with '/lab' and be <= 256 safe ASCII bytes")]
    InvalidPresetUrl,

    /// Markdown body or serialized file exceeded its compile-time byte ceiling.
    #[error("payload too large: {actual} bytes exceeds maximum {max} bytes")]
    PayloadTooLarge { actual: usize, max: usize },

    /// Maximum stored article count (`MAX_ARTICLES`) has been reached.
    #[error("article storage limit reached (maximum {max} articles)")]
    ArticleLimitReached { max: usize },

    /// Target slug already exists on disk.
    #[error("an article with slug '{slug}' already exists")]
    SlugAlreadyExists { slug: String },

    /// Target article slug does not exist.
    #[error("article '{slug}' was not found")]
    ArticleNotFound { slug: String },

    /// Embedded or on-disk frontmatter could not be parsed.
    #[error("content frontmatter parse error: {detail}")]
    ParseFailure { detail: &'static str },

    /// Filesystem I/O failure during atomic write, delete, or directory scan.
    #[error("content storage I/O error: {context}")]
    IoFailure { context: &'static str },
}

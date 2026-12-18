//! Atomic Markdown disk store, server-side HTML compiler/sanitizer, and lock-free `SiteCache`.

#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

pub mod compiler;
pub mod error;
pub mod frontmatter;
pub mod highlight;
pub mod model;
pub mod store;

/// Hard upper bound on total articles persisted on disk.
pub const MAX_ARTICLES: usize = 500;

/// Maximum raw Markdown body size per article (`256 KiB`).
pub const MAX_ARTICLE_MARKDOWN_BYTES: usize = 262_144;

/// Maximum total on-disk Markdown file size including frontmatter (`300 KiB`).
pub const MAX_ARTICLE_FILE_BYTES: usize = 307_200;

/// Maximum admin form submission body size (`300 KiB`).
pub const MAX_ADMIN_FORM_BYTES: usize = 307_200;

/// Maximum ASCII byte length of a URL slug.
pub const MAX_SLUG_BYTES: usize = 80;

/// Maximum character count of an article title.
pub const MAX_TITLE_CHARS: usize = 160;

/// Maximum character count of an article summary.
pub const MAX_SUMMARY_CHARS: usize = 320;

/// Maximum number of tags attached to a single article.
pub const MAX_TAGS_PER_ARTICLE: usize = 8;

/// Maximum character count of a single tag.
pub const MAX_TAG_CHARS: usize = 32;

/// Maximum byte length of an optional `/lab?...` preset link.
pub const MAX_LAB_PRESET_URL_BYTES: usize = 256;

/// Maximum number of TOC headings extracted per document.
pub const MAX_TOC_HEADINGS: usize = 64;

/// Maximum on-disk byte size of the additive `.seeded-manifest` file (`16 KiB`).
pub const MAX_SEEDED_MANIFEST_BYTES: usize = 16 * 1024;

pub use compiler::{CompiledDocument, compile_markdown};
pub use error::ContentError;
pub use model::{
    AboutDraftInput, AboutRecord, ArticleDraftInput, ArticleLang, ArticleRecord, SanitizedHtml,
    SiteCache, TocHeading, ToolRecord, validate_lab_preset_url, validate_slug, validate_tag,
};
pub use store::ContentStore;

//! Server-side rendered editorial platform, DBeaver-style download hero, SEO feeds, and owner article studio.

#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

pub mod admin;
pub mod html;
pub mod layout;
pub mod pages;

/// Embedded handcrafted Precision Engineering Editorial stylesheet (includes external syntax classes).
pub const EDITORIAL_CSS: &str = include_str!("../assets/editorial.css");

/// Embedded tiny zero-dependency progressive enhancement script (OS download detection, copy buttons, admin confirm).
pub const EDITORIAL_JS: &str = include_str!("../assets/editorial.js");

/// Embedded zero-dependency Notion/Obsidian hybrid block studio script (loaded strictly on `/admin/articles/*` editor).
pub const STUDIO_JS: &str = include_str!("../assets/studio.js");

/// Public static asset path for the editorial stylesheet.
pub const EDITORIAL_CSS_PATH: &str = "/assets/editorial-v5.css";

/// Public static asset path for the editorial progressive enhancement script.
pub const EDITORIAL_JS_PATH: &str = "/assets/editorial-v3.js";

/// Admin-only static asset path for the Notion/Obsidian hybrid block studio script.
pub const STUDIO_JS_PATH: &str = "/assets/studio-v2.js";

/// Canonical production origin used for canonical links, OpenGraph, sitemap, and RSS.
pub const DEFAULT_SITE_ORIGIN: &str = "https://izenberk.com";

pub use admin::{
    AdminEditorForm, AdminEditorMode, render_admin_dashboard, render_admin_editor,
    render_admin_login,
};
pub use pages::{
    DownloadVariation, default_arlog_variations, render_about, render_article_detail,
    render_articles_index, render_home, render_not_found_page, render_robots_txt, render_rss_xml,
    render_sitemap_xml, render_tool_detail, render_tools_index,
};

//! Acceptance tests for `web-ssr`: strict `/lab` isolation on editorial pages,
//! DBeaver-style `/tools/arlog` download hero, SEO/RSS/Sitemap draft isolation, and XSS escaping.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use content_store::{ArticleDraftInput, ContentStore};
use web_ssr::{
    AdminEditorForm, AdminEditorMode, DEFAULT_SITE_ORIGIN, EDITORIAL_CSS, EDITORIAL_CSS_PATH,
    STUDIO_JS, STUDIO_JS_PATH, default_arlog_variations, render_about, render_admin_editor,
    render_article_detail, render_articles_index, render_home, render_robots_txt, render_rss_xml,
    render_sitemap_xml, render_tool_detail, render_tools_index,
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_store(label: &str) -> (PathBuf, ContentStore) {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "web-rust-web-ssr-{label}-{}-{n}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    let store = ContentStore::load_or_seed(dir.clone()).expect("seed store");
    (dir, store)
}

#[test]
fn editorial_pages_contain_zero_lab_hud_or_ws_and_valid_seo() {
    let (dir, store) = temp_store("seo");
    let snap = store.snapshot();

    let home = render_home(&snap, DEFAULT_SITE_ORIGIN);
    let articles = render_articles_index(&snap, None, DEFAULT_SITE_ORIGIN);
    let tools = render_tools_index(&snap, DEFAULT_SITE_ORIGIN);
    let about = render_about(&snap, DEFAULT_SITE_ORIGIN);

    assert!(
        !home.contains("Download arlog"),
        "Home must not display the tool download button"
    );
    assert!(
        tools.contains("Download arlog"),
        "Tools index must display the arlog download button"
    );

    for (name, html) in [
        ("home", &home),
        ("articles", &articles),
        ("tools", &tools),
        ("about", &about),
    ] {
        assert!(html.contains("<title>"), "{name}: missing title");
        assert!(html.contains("skip-link"), "{name}: missing skip link");
        assert!(
            html.contains("rel=\"canonical\""),
            "{name}: missing canonical"
        );
        assert!(html.contains("og:title"), "{name}: missing og:title");
        assert!(
            html.contains("og:description"),
            "{name}: missing og:description"
        );
        assert!(
            !html.contains("hud-bar"),
            "{name}: must not contain Runtime HUD"
        );
        assert!(
            !html.contains("trace-drawer"),
            "{name}: must not contain Trace Drawer"
        );
        assert!(
            !html.contains("/ws"),
            "{name}: must not reference WebSocket endpoint"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn arlog_tool_page_renders_dbeaver_download_hero_and_variations() {
    let (dir, store) = temp_store("arlog");
    let snap = store.snapshot();
    let arlog = snap.find_tool("arlog").expect("arlog tool exists");
    let variations = default_arlog_variations();

    let html = render_tool_detail(arlog, &variations, DEFAULT_SITE_ORIGIN);
    assert!(
        html.contains("id=\"dl-hero\""),
        "missing instant download hero"
    );
    assert!(
        html.contains("id=\"dl-primary-btn\""),
        "missing instant download CTA button"
    );
    assert!(html.contains("data-dl-platform=\"linux-x64\""));
    assert!(html.contains("data-dl-platform=\"portable\""));
    assert!(html.contains("/downloads/arlog-v2.1.0-linux-x86_64-bundle.tar.gz"));
    assert!(html.contains("/downloads/agent-skills-v2.1.0.tar.gz"));
    assert!(html.contains("/downloads/install.sh"));
    assert!(html.contains("/downloads/SHA256SUMS"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn drafts_excluded_from_public_feeds_and_titles_auto_escaped() {
    let (dir, store) = temp_store("feeds");
    store
        .create_article(ArticleDraftInput {
            slug: "hidden-draft".to_owned(),
            title: "Hidden <script>Draft</script>".to_owned(),
            summary: "Should never appear in sitemap or RSS.".to_owned(),
            tags: vec!["secret".to_owned()],
            lab_preset_url: None,
            published: false,
            raw_markdown: "Private content".to_owned(),
        })
        .expect("create draft");
    store
        .create_article(ArticleDraftInput {
            slug: "escaped-title".to_owned(),
            title: "Rust <T> & \"Zero-Copy\"".to_owned(),
            summary: "Safe escaping <check>.".to_owned(),
            tags: vec!["rust".to_owned()],
            lab_preset_url: Some("/lab?mode=serialization_rkyv".to_owned()),
            published: true,
            raw_markdown: "## Heading\n\nBody".to_owned(),
        })
        .expect("create published");

    let snap = store.snapshot();
    let sitemap = render_sitemap_xml(&snap, DEFAULT_SITE_ORIGIN);
    let rss = render_rss_xml(&snap, DEFAULT_SITE_ORIGIN);
    let robots = render_robots_txt(DEFAULT_SITE_ORIGIN);

    assert!(!sitemap.contains("hidden-draft"), "draft leaked to sitemap");
    assert!(!rss.contains("hidden-draft"), "draft leaked to rss");
    assert!(sitemap.contains("/articles/escaped-title"));
    assert!(sitemap.contains("/articles/arlog-v2-1-zero-knowledge-e2ee-ledger-sync"));
    assert!(rss.contains("/articles/escaped-title"));
    assert!(rss.contains("/articles/arlog-v2-1-zero-knowledge-e2ee-ledger-sync"));
    assert!(robots.contains("Disallow: /admin/"));

    let art = snap
        .find_published_article("escaped-title")
        .expect("published article exists");
    let detail = render_article_detail(art, DEFAULT_SITE_ORIGIN);
    assert!(detail.contains("Rust &lt;T&gt; &amp; &quot;Zero-Copy&quot;"));
    assert!(detail.contains("Launch Preset in Lab"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn admin_studio_blocks_implicit_enter_submit_and_supports_notion_obsidian_enter_ux() {
    let html = render_admin_editor(
        &AdminEditorMode::Create,
        &AdminEditorForm::default(),
        "test-csrf",
        None,
        DEFAULT_SITE_ORIGIN,
    );
    assert!(html.contains(STUDIO_JS_PATH));
    assert!(STUDIO_JS.contains("function isImeEnter"));
    assert!(STUDIO_JS.contains("function focusFirstBodyLine"));
    assert!(STUDIO_JS.contains("function focusAdjacentBlock"));
    assert!(STUDIO_JS.contains("addBtn.tabIndex = -1"));
    assert!(STUDIO_JS.contains("dragHandle.tabIndex = -1"));
    assert!(STUDIO_JS.contains("val.startsWith(\"# \")"));
    assert!(STUDIO_JS.contains("type: \"h1\""));
    assert!(STUDIO_JS.contains("tag === \"INPUT\" || tag === \"SELECT\""));
    assert!(STUDIO_JS.contains("outdentCurrentLine"));
}

#[test]
fn editorial_css_implements_responsive_pc_tablet_mobile_article_layout() {
    assert_eq!(EDITORIAL_CSS_PATH, "/assets/editorial-v6.css");
    assert!(
        !EDITORIAL_CSS.contains("68ch"),
        "legacy 68ch narrow prose cap must be removed"
    );
    assert!(
        EDITORIAL_CSS.contains("grid-template-columns: minmax(0, 1fr) 240px;"),
        "PC article layout must expand prose column alongside 240px TOC"
    );
    assert!(
        EDITORIAL_CSS.contains(".article-layout:not(:has(.toc-rail))"),
        "TOC-less articles must stay aligned at 860px without reserving an empty rail"
    );
    assert!(
        EDITORIAL_CSS.contains("max-width: 860px;"),
        "prose column and studio must use 860px max width"
    );
    assert!(
        EDITORIAL_CSS.contains("overflow-wrap: break-word;"),
        "prose must wrap long unbreakable tokens cleanly on narrow mobile screens"
    );
    assert!(
        EDITORIAL_CSS.contains("@media (max-width: 960px)")
            && EDITORIAL_CSS.contains("max-width: 100%;"),
        "tablet breakpoint must expand prose-column to full container width"
    );
    assert!(
        EDITORIAL_CSS.contains("@media (max-width: 640px)")
            && EDITORIAL_CSS.contains("@media (max-width: 480px)"),
        "mobile breakpoints must tighten editorial container padding to match /lab"
    );
}

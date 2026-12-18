//! Shared Precision Engineering Editorial document shell and persistent clean navigation.

use crate::html::HtmlBuf;
use crate::{EDITORIAL_CSS_PATH, EDITORIAL_JS_PATH};

/// Active top-level navigation section for highlighting `aria-current="page"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavSection {
    Home,
    Lab,
    Articles,
    Tools,
    About,
    Admin,
    None,
}

/// SEO, OpenGraph, and document metadata for a server-rendered page.
#[derive(Debug, Clone)]
pub struct PageMeta<'a> {
    pub title: &'a str,
    pub description: &'a str,
    pub canonical_url: &'a str,
    pub og_type: &'a str,
    pub active_nav: NavSection,
    pub json_ld: Option<String>,
    pub noindex: bool,
    pub lang: &'a str,
    pub alternates: Vec<(&'static str, String)>,
}

/// Renders a complete HTML5 editorial document with strict CSP external assets and zero telemetry HUD.
pub fn render_document(meta: &PageMeta<'_>, render_main: impl FnOnce(&mut HtmlBuf)) -> String {
    let mut h = HtmlBuf::with_capacity(12_288);
    let doc_lang = if meta.lang.is_empty() {
        "en"
    } else {
        meta.lang
    };
    h.raw("<!doctype html>\n<html");
    h.attr("lang", doc_lang);
    h.raw(">\n<head>\n");
    h.raw("  <meta charset=\"UTF-8\">\n");
    h.raw("  <meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0, viewport-fit=cover\">\n");
    h.raw("  <meta name=\"color-scheme\" content=\"dark\">\n");
    h.raw("  <meta name=\"theme-color\" content=\"#121926\">\n");
    h.raw("  <title>");
    h.text(meta.title);
    h.raw("</title>\n");

    h.raw("  <link rel=\"icon\" type=\"image/svg+xml\" href=\"/favicon.svg\">\n");
    h.raw("  <link rel=\"icon\" type=\"image/x-icon\" href=\"/favicon.ico\" sizes=\"32x32\">\n");
    h.raw("  <link rel=\"apple-touch-icon\" sizes=\"180x180\" href=\"/apple-touch-icon.png\">\n");
    h.raw("  <link rel=\"manifest\" href=\"/manifest.json\">\n");

    h.raw("  <meta name=\"description\"");
    h.attr("content", meta.description);
    h.raw(">\n");

    if meta.noindex {
        h.raw("  <meta name=\"robots\" content=\"noindex, nofollow\">\n");
    }

    h.raw("  <link rel=\"canonical\"");
    h.attr("href", meta.canonical_url);
    h.raw(">\n");
    for (hreflang, href) in &meta.alternates {
        h.raw("  <link rel=\"alternate\"");
        h.attr("hreflang", hreflang);
        h.attr("href", href);
        h.raw(">\n");
    }
    h.raw("  <link rel=\"alternate\" type=\"application/rss+xml\" title=\"izenberk.com Articles RSS\" href=\"/rss.xml\">\n");

    // OpenGraph & Twitter Cards
    h.raw("  <meta property=\"og:site_name\" content=\"izenberk.com\">\n");
    h.raw("  <meta property=\"og:type\"");
    h.attr("content", meta.og_type);
    h.raw(">\n");
    h.raw("  <meta property=\"og:title\"");
    h.attr("content", meta.title);
    h.raw(">\n");
    h.raw("  <meta property=\"og:description\"");
    h.attr("content", meta.description);
    h.raw(">\n");
    let og_image = og_image_url_from_canonical(meta.canonical_url);
    h.raw("  <meta property=\"og:url\"");
    h.attr("content", meta.canonical_url);
    h.raw(">\n");
    h.raw("  <meta property=\"og:image\"");
    h.attr("content", &og_image);
    h.raw(">\n");
    h.raw("  <meta property=\"og:image:width\" content=\"1200\">\n");
    h.raw("  <meta property=\"og:image:height\" content=\"630\">\n");
    h.raw("  <meta property=\"og:image:alt\" content=\"izenberk.com — Rust Systems Engineering &amp; Live Lab\">\n");
    h.raw("  <meta name=\"twitter:card\" content=\"summary_large_image\">\n");
    h.raw("  <meta name=\"twitter:title\"");
    h.attr("content", meta.title);
    h.raw(">\n");
    h.raw("  <meta name=\"twitter:description\"");
    h.attr("content", meta.description);
    h.raw(">\n");
    h.raw("  <meta name=\"twitter:image\"");
    h.attr("content", &og_image);
    h.raw(">\n");

    h.raw("  <link rel=\"stylesheet\"");
    h.attr("href", EDITORIAL_CSS_PATH);
    h.raw(">\n");

    if let Some(json_ld) = &meta.json_ld {
        h.raw("  <script type=\"application/ld+json\">");
        h.json_ld(json_ld);
        h.raw("</script>\n");
    }

    h.raw("</head>\n<body class=\"ed-body\">\n");
    h.raw("<a class=\"skip-link\" href=\"#main-content\">Skip to main content</a>\n");
    render_top_nav(&mut h, meta.active_nav);

    h.raw("<main class=\"ed-main\" id=\"main-content\" tabindex=\"-1\">\n");
    render_main(&mut h);
    h.raw("</main>\n");

    render_footer(&mut h);

    h.raw("<script defer");
    h.attr("src", EDITORIAL_JS_PATH);
    h.raw("></script>\n</body>\n</html>\n");
    h.into_string()
}

fn og_image_url_from_canonical(canonical_url: &str) -> String {
    if let Some((scheme, rest)) = canonical_url.split_once("://") {
        let authority = rest.split('/').next().unwrap_or("");
        if !authority.is_empty() {
            return format!("{scheme}://{authority}/og-image.png");
        }
    }
    "/og-image.png".to_owned()
}

/// Renders the handcrafted geometric 5-tooth gear + split Berk mountain mark as an inline SVG.
pub(crate) fn render_brand_mark(h: &mut HtmlBuf, class: &str, size: u16) {
    h.raw("<svg");
    h.attr("class", class);
    h.raw(" viewBox=\"0 0 128 128\"");
    let size_s = size.to_string();
    h.attr("width", &size_s);
    h.attr("height", &size_s);
    h.raw(" fill=\"none\" aria-hidden=\"true\" focusable=\"false\">");
    h.raw("<path d=\"M 64.00,17.50 L 56.65,18.03 L 56.27,29.24 A 40.50,40.50 0 0 0 41.94,35.03 L 33.87,27.23 L 23.31,37.44 L 30.82,45.77 A 40.50,40.50 0 0 0 24.54,59.89 L 13.31,59.88 L 12.80,74.56 L 24.00,75.34 L 36.34,73.38 A 28.00,28.00 0 0 1 64.00,41.00 Z\" fill=\"#C5A880\"/>");
    h.raw("<path d=\"M 64.00,17.50 L 71.35,18.03 L 71.73,29.24 A 40.50,40.50 0 0 1 86.06,35.03 L 94.13,27.23 L 104.69,37.44 L 97.18,45.77 A 40.50,40.50 0 0 1 103.46,59.89 L 114.69,59.88 L 115.20,74.56 L 104.00,75.34 L 91.66,73.38 A 28.00,28.00 0 0 0 64.00,41.00 Z\" fill=\"#2A4B7C\"/>");
    h.raw("<polygon points=\"18.0,109.0 49.5,63.0 53.0,67.5 64.0,48.0 64.0,69.0 36.0,109.0\" fill=\"#C5A880\"/>");
    h.raw("<polygon points=\"64.0,48.0 73.5,62.5 77.0,58.0 110.0,109.0 56.0,109.0 75.5,81.0 75.5,64.5 64.0,81.0\" fill=\"#2A4B7C\"/>");
    h.raw("<polygon points=\"44.5,109.0 75.5,64.5 75.5,81.0 56.0,109.0\" fill=\"#C5A880\"/>");
    h.raw("</svg>");
}

fn render_top_nav(h: &mut HtmlBuf, active: NavSection) {
    h.raw("<header class=\"site-header\">\n");
    h.raw("  <div class=\"site-header-inner\">\n");
    h.raw("    <a class=\"site-brand\" href=\"/\">\n");
    h.raw("      ");
    render_brand_mark(h, "brand-mark", 28);
    h.raw("\n");
    h.raw("      <span class=\"brand-name\">izenberk</span>\n");
    h.raw("    </a>\n");
    h.raw("    <nav class=\"site-nav\" aria-label=\"Primary\">\n");
    render_nav_link(h, "/", "Home", active == NavSection::Home, false);
    render_nav_link(h, "/lab", "Lab", active == NavSection::Lab, true);
    render_nav_link(
        h,
        "/articles",
        "Articles",
        active == NavSection::Articles,
        false,
    );
    render_nav_link(h, "/tools", "Tools", active == NavSection::Tools, false);
    render_nav_link(h, "/about", "About", active == NavSection::About, false);
    h.raw("    </nav>\n");
    h.raw("  </div>\n");
    h.raw("</header>\n");
}

fn render_nav_link(
    h: &mut HtmlBuf,
    href: &'static str,
    label: &'static str,
    is_active: bool,
    is_lab: bool,
) {
    h.raw("      <a class=\"nav-link");
    if is_active {
        h.raw(" nav-link-active");
    }
    if is_lab {
        h.raw(" nav-link-lab");
    }
    h.raw("\"");
    h.attr("href", href);
    if is_active {
        h.raw(" aria-current=\"page\"");
    }
    h.raw(">");
    h.text(label);
    h.raw("</a>\n");
}

fn render_footer(h: &mut HtmlBuf) {
    h.raw("<footer class=\"site-footer\">\n");
    h.raw("  <div class=\"site-footer-inner\">\n");
    h.raw("    <div class=\"footer-left\">\n");
    h.raw("      <span class=\"footer-brand-wrap\">");
    render_brand_mark(h, "footer-mark", 18);
    h.raw("<span class=\"footer-brand\">Korn-aphichit Ngaopan (@izenberk)</span></span>\n");
    h.raw("      <span class=\"footer-sep\" aria-hidden=\"true\">·</span>\n");
    h.raw("      <span class=\"mono footer-meta\">Single Static Rust Binary · Zero Runtime JS Deps</span>\n");
    h.raw("    </div>\n");
    h.raw("    <div class=\"footer-links mono\">\n");
    h.raw("      <a href=\"/lab\">Systems Lab</a>\n");
    h.raw("      <a href=\"/tools/arlog\">arlog</a>\n");
    h.raw("      <a href=\"/rss.xml\">RSS</a>\n");
    h.raw("      <a href=\"/sitemap.xml\">Sitemap</a>\n");
    h.raw("      <a href=\"https://github.com/izenberk/web-rust\" target=\"_blank\" rel=\"noopener noreferrer\">GitHub</a>\n");
    h.raw("    </div>\n");
    h.raw("  </div>\n");
    h.raw("</footer>\n");
}

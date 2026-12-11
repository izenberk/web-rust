//! Public editorial SSR pages, DBeaver-style `/tools/arlog` download hero, and SEO feeds.

use content_store::{ArticleRecord, SiteCache, TocHeading, ToolRecord};
use serde_json::json;

use crate::html::HtmlBuf;
use crate::layout::{NavSection, PageMeta, render_document};

/// A single downloadable variation displayed in the `/tools/arlog` DBeaver-style download grid.
#[derive(Debug, Clone)]
pub struct DownloadVariation {
    pub id: String,
    pub platform_key: String,
    pub os_label: String,
    pub badge: String,
    pub title: String,
    pub subtitle: String,
    pub filename: String,
    pub url: String,
    pub size_label: String,
    pub sha256: String,
    pub is_primary_default: bool,
}

/// Returns the default verified `arlog v2.2.0` download variations backed by `/downloads/*`.
#[must_use]
pub fn default_arlog_variations() -> Vec<DownloadVariation> {
    vec![
        DownloadVariation {
            id: "linux-x86_64".to_owned(),
            platform_key: "linux-x64".to_owned(),
            os_label: "Linux x86_64 (incl. WSL)".to_owned(),
            badge: "FULL BUNDLE · STATIC-PIE LINUX X86_64".to_owned(),
            title: "Download for Linux x86_64".to_owned(),
            subtitle: "Includes arlog v2.2.0 static-PIE Linux x86_64 binary (with built-in arlog-ops v2.2 skill) + 5 Workflow Agent Skills + local installer."
                .to_owned(),
            filename: "arlog-v2.2.0-linux-x86_64-bundle.tar.gz".to_owned(),
            url: "/downloads/arlog-v2.2.0-linux-x86_64-bundle.tar.gz".to_owned(),
            size_label: "2.92 MiB".to_owned(),
            sha256: "7989139accbfd4414b5eb70d99122037f4c7a645b681fa13e4b4bd766dbc9281".to_owned(),
            is_primary_default: true,
        },
        DownloadVariation {
            id: "portable-skills".to_owned(),
            platform_key: "portable".to_owned(),
            os_label: "macOS / Windows / Linux ARM64".to_owned(),
            badge: "PORTABLE SKILLS · ANY OS".to_owned(),
            title: "Download Workflow Skills (Portable)".to_owned(),
            subtitle: "5 Global Workflow Skills (req-analyzer, jit-spec, spec-implement, redteam-review, session-handoff). Install arlog-ops directly from arlog via 'arlog skill install'. Native macOS/Windows arlog binaries coming soon — build from source or run via WSL."
                .to_owned(),
            filename: "agent-skills-v2.2.0.tar.gz".to_owned(),
            url: "/downloads/agent-skills-v2.2.0.tar.gz".to_owned(),
            size_label: "11.4 KiB".to_owned(),
            sha256: "51502f816cf2f2fa2e50eb8fa6603b44629d9aaa6922239840aaf45520e92a1a".to_owned(),
            is_primary_default: false,
        },
        DownloadVariation {
            id: "installer-script".to_owned(),
            platform_key: "installer".to_owned(),
            os_label: "POSIX Shell (Linux / macOS / WSL)".to_owned(),
            badge: "VERIFIED CLI INSTALLER".to_owned(),
            title: "Download install.sh".to_owned(),
            subtitle: "Auto-detects OS/arch, verifies SHA256SUMS before unpacking, installs workflow skills into ~/.gemini/config/skills, and runs 'arlog skill install' in full mode."
                .to_owned(),
            filename: "install.sh".to_owned(),
            url: "/downloads/install.sh".to_owned(),
            size_label: "3.7 KiB".to_owned(),
            sha256: "736c323b414e19f5b7dd702990e27d473a2679379e07f6e2f64a2a00f4bac7ec".to_owned(),
            is_primary_default: false,
        },
    ]
}

/// Renders the clean editorial Home page (`GET /`) — zero Runtime HUD, zero WS, zero polling.
#[must_use]
pub fn render_home(cache: &SiteCache, origin: &str) -> String {
    let canonical = format!("{origin}/");
    let person_ld = json!({
        "@context": "https://schema.org",
        "@type": "Person",
        "name": "Korn-aphichit Ngaopan",
        "alternateName": "izenberk",
        "url": canonical,
        "sameAs": [
            "https://github.com/izenberk",
            "https://www.linkedin.com/in/korn-aphichit-ngaopan/"
        ]
    })
    .to_string();

    let meta = PageMeta {
        title: "izenberk — Rust Systems Engineering, Live Lab & Verifiable AI Tooling",
        description: "Engineering platform of Korn-aphichit Ngaopan: isolated Rust Systems Lab, deep-dive systems articles, and arlog local-first AI execution ledger.",
        canonical_url: &canonical,
        og_type: "website",
        active_nav: NavSection::Home,
        json_ld: Some(person_ld),
        noindex: false,
    };

    render_document(&meta, |h| {
        // Editorial Hero
        h.raw("<section class=\"hero-block\">\n");
        h.raw("  <div class=\"eyebrow mono\">KORN-APHICHIT NGAOPAN · @IZENBERK</div>\n");
        h.raw("  <h1 class=\"hero-title\">Deterministic Rust systems &amp; verifiable AI tooling.</h1>\n");
        h.raw("  <p class=\"hero-lead\">I build low-level Rust services, tail-latency benchmarks, and local-first verification tools designed for tight hardware budgets and fail-closed reliability.</p>\n");
        h.raw("  <div class=\"cta-row\">\n");
        h.raw("    <a class=\"btn btn-primary\" href=\"/lab\">Open Systems Lab &rarr;</a>\n");
        h.raw("    <a class=\"btn btn-secondary\" href=\"/articles\">Read Articles</a>\n");
        h.raw("    <a class=\"btn btn-ghost\" href=\"/tools\">Tools &amp; Env</a>\n");
        h.raw("  </div>\n");
        h.raw("</section>\n");

        // Bento Showcase Grid
        h.raw("<section class=\"section-wrap\" aria-label=\"Platform Highlights\">\n");
        h.raw("  <div class=\"bento-home\">\n");

        // Card 1: Systems Lab (2-col featured)
        h.raw("    <article class=\"card card-featured\">\n");
        h.raw("      <div class=\"card-kicker mono\">INTERACTIVE WORKSPACE · /LAB</div>\n");
        h.raw("      <h2 class=\"card-heading\">Rust Systems Mission Control</h2>\n");
        h.raw("      <p class=\"card-copy\">All live telemetry lives inside its own dedicated instrument console: real 10 Hz heap &amp; Linux VmRSS HUD, isolated dual Tokio runtimes, multiplayer Load Arena (Mutex vs. Lock-Free, serde_json vs. rkyv), and Live Trace Drawer.</p>\n");
        h.raw("      <div class=\"chip-row mono\">\n");
        h.raw("        <span class=\"chip\">10 Hz Allocator HUD</span>\n");
        h.raw("        <span class=\"chip\">HDR Tail Latency</span>\n");
        h.raw("        <span class=\"chip\">Dual Runtimes</span>\n");
        h.raw("      </div>\n");
        h.raw("      <div class=\"card-foot\">\n");
        h.raw("        <a class=\"text-link\" href=\"/lab\">Enter Systems Lab &rarr;</a>\n");
        h.raw("      </div>\n");
        h.raw("    </article>\n");

        // Card 2: arlog flagship
        h.raw("    <article class=\"card\">\n");
        h.raw("      <div class=\"card-kicker mono\">FLAGSHIP TOOL · v2.2.0</div>\n");
        h.raw("      <h2 class=\"card-heading\">arlog Execution Ledger</h2>\n");
        h.raw("      <p class=\"card-copy\">Local-first BLAKE3 + Ed25519 ledger with 11 offline MCP tools, required proof suites, env-scrubbed git-bound OS proofs, single-writer claims, zero-knowledge E2EE sync, and built-in arlog-ops v2.2.</p>\n");
        h.raw("      <div class=\"card-foot\">\n");
        h.raw("        <a class=\"text-link\" href=\"/tools/arlog\">Explore arlog &rarr;</a>\n");
        h.raw("      </div>\n");
        h.raw("    </article>\n");

        // Card 3: Agent Skills & My Env
        h.raw("    <article class=\"card\">\n");
        h.raw("      <div class=\"card-kicker mono\">WORKFLOW &amp; ENV</div>\n");
        h.raw("      <h2 class=\"card-heading\">5-Stage Agent Skills &amp; VPS Stack</h2>\n");
        h.raw("      <p class=\"card-copy\">Portable workflow skills covering requirements analysis, JIT specs, fail-closed builds, and red-team audits—paired with arlog's built-in arlog-ops skill and my 2 vCPU Rust VPS stack.</p>\n");
        h.raw("      <div class=\"card-foot\">\n");
        h.raw(
            "        <a class=\"text-link\" href=\"/tools\">Explore Tools &amp; Env &rarr;</a>\n",
        );
        h.raw("      </div>\n");
        h.raw("    </article>\n");

        h.raw("  </div>\n");
        h.raw("</section>\n");

        // Latest Published Articles
        h.raw("<section class=\"section-wrap\" aria-label=\"Latest Articles\">\n");
        h.raw("  <div class=\"section-head\">\n");
        h.raw("    <h2 class=\"section-title\">Latest Writing</h2>\n");
        h.raw("    <a class=\"text-link mono\" href=\"/articles\">All articles &rarr;</a>\n");
        h.raw("  </div>\n");
        if cache.published_articles.is_empty() {
            h.raw("  <p class=\"muted\">No published articles yet.</p>\n");
        } else {
            h.raw("  <div class=\"article-list\">\n");
            for article in cache.published_articles.iter().take(3) {
                render_article_card(h, article);
            }
            h.raw("  </div>\n");
        }
        h.raw("</section>\n");
    })
}

/// Renders the filterable published articles index (`GET /articles`).
#[must_use]
pub fn render_articles_index(cache: &SiteCache, active_tag: Option<&str>, origin: &str) -> String {
    let canonical = format!("{origin}/articles");
    let meta = PageMeta {
        title: "Articles — izenberk",
        description: "Deep-dive engineering stories on Rust concurrency, tail latency, memory layout, and verifiable AI workflows.",
        canonical_url: &canonical,
        og_type: "website",
        active_nav: NavSection::Articles,
        json_ld: None,
        noindex: false,
    };

    render_document(&meta, |h| {
        h.raw("<section class=\"page-header\">\n");
        h.raw("  <div class=\"eyebrow mono\">ENGINEERING WRITING</div>\n");
        h.raw("  <h1 class=\"page-title\">Articles</h1>\n");
        h.raw("  <p class=\"page-subtitle\">Notes from building deterministic Rust infrastructure, measuring real tail latency, and hardening AI agent tooling.</p>\n");
        h.raw("</section>\n");

        // Tag filter row + result count
        let filtered: Vec<&ArticleRecord> = cache
            .published_articles
            .iter()
            .filter(|a| match active_tag {
                Some(t) => a.tags.iter().any(|at| at == t),
                None => true,
            })
            .collect();

        h.raw("<div class=\"filter-bar\">\n");
        h.raw("  <nav class=\"tag-filter-row mono\" aria-label=\"Filter articles by tag\">\n");
        h.raw("    <a class=\"tag-pill");
        if active_tag.is_none() {
            h.raw(" tag-pill-active\" aria-current=\"page");
        }
        h.raw("\" href=\"/articles\">all</a>\n");
        for tag in &cache.all_tags {
            h.raw("    <a class=\"tag-pill");
            if active_tag == Some(tag.as_str()) {
                h.raw(" tag-pill-active\" aria-current=\"page");
            }
            h.raw("\"");
            let href = format!("/articles?tag={tag}");
            h.attr("href", &href);
            h.raw(">#");
            h.text(tag);
            h.raw("</a>\n");
        }
        h.raw("  </nav>\n");
        h.raw("  <div class=\"filter-count mono\">");
        h.u64(filtered.len() as u64);
        if filtered.len() == 1 {
            h.raw(" article");
        } else {
            h.raw(" articles");
        }
        if let Some(tag) = active_tag {
            h.raw(" · #");
            h.text(tag);
        }
        h.raw("</div>\n");
        h.raw("</div>\n");

        if filtered.is_empty() {
            h.raw("<div class=\"empty-panel\">\n");
            h.raw("  <p>No published articles match this filter yet.</p>\n");
            h.raw("  <a class=\"text-link\" href=\"/articles\">Reset filter &rarr;</a>\n");
            h.raw("</div>\n");
        } else {
            h.raw("<div class=\"article-list\">\n");
            for article in filtered {
                render_article_card(h, article);
            }
            h.raw("</div>\n");
        }
    })
}

/// Renders a single published article (`GET /articles/{slug}`) with responsive `860px` max prose column and sticky TOC.
#[must_use]
pub fn render_article_detail(article: &ArticleRecord, origin: &str) -> String {
    let canonical = format!("{origin}/articles/{}", article.slug);
    let title = format!("{} — izenberk", article.title);
    let article_ld = json!({
        "@context": "https://schema.org",
        "@type": "TechArticle",
        "headline": article.title,
        "description": article.summary,
        "datePublished": article.published_at,
        "dateModified": article.updated_at,
        "url": canonical,
        "author": {
            "@type": "Person",
            "name": "Korn-aphichit Ngaopan"
        }
    })
    .to_string();

    let meta = PageMeta {
        title: &title,
        description: &article.summary,
        canonical_url: &canonical,
        og_type: "article",
        active_nav: NavSection::Articles,
        json_ld: Some(article_ld),
        noindex: false,
    };

    render_document(&meta, |h| {
        h.raw(
            "<div class=\"breadcrumb mono\"><a href=\"/articles\">&larr; All Articles</a></div>\n",
        );

        h.raw("<div class=\"article-layout\">\n");
        h.raw("  <article class=\"prose-column\">\n");
        h.raw("    <header class=\"article-head\">\n");
        h.raw("      <div class=\"article-meta mono\">\n");
        h.raw("        <time");
        h.attr("datetime", &article.published_at);
        h.raw(">");
        h.text(short_date(&article.published_at));
        h.raw("</time>\n");
        h.raw("        <span>·</span>\n");
        h.raw("        <span>");
        h.u64(u64::from(article.reading_mins));
        h.raw(" min read</span>\n");
        h.raw("      </div>\n");
        h.raw("      <h1 class=\"article-title\">");
        h.text(&article.title);
        h.raw("</h1>\n");
        h.raw("      <p class=\"article-summary\">");
        h.text(&article.summary);
        h.raw("</p>\n");
        if !article.tags.is_empty() {
            h.raw("      <div class=\"chip-row mono\">\n");
            for tag in &article.tags {
                let href = format!("/articles?tag={tag}");
                h.raw("        <a class=\"chip chip-link\"");
                h.attr("href", &href);
                h.raw(">#");
                h.text(tag);
                h.raw("</a>\n");
            }
            h.raw("      </div>\n");
        }
        if let Some(preset) = &article.lab_preset_url {
            h.raw("      <div class=\"preset-callout\">\n");
            h.raw("        <div>\n");
            h.raw("          <div class=\"card-kicker mono\">INTERACTIVE EXPERIMENT</div>\n");
            h.raw("          <div class=\"preset-callout-text\">Reproduce the benchmark discussed in this article live in the Systems Lab.</div>\n");
            h.raw("        </div>\n");
            h.raw("        <a class=\"btn btn-primary btn-sm\"");
            h.attr("href", preset);
            h.raw(">Launch Preset in Lab &rarr;</a>\n");
            h.raw("      </div>\n");
        }
        h.raw("    </header>\n");

        render_toc_mobile(h, &article.toc);

        h.raw("    <div class=\"prose\">\n");
        h.sanitized(&article.compiled_html);
        h.raw("    </div>\n");
        h.raw("    <footer class=\"article-end-nav\">\n");
        h.raw(
            "      <a class=\"btn btn-ghost btn-sm\" href=\"/articles\">&larr; All Articles</a>\n",
        );
        h.raw("      <a class=\"btn btn-ghost btn-sm mono\" href=\"#main-content\">Back to Top &uarr;</a>\n");
        h.raw("    </footer>\n");
        h.raw("  </article>\n");

        render_toc_sidebar(h, &article.toc);
        h.raw("</div>\n");
    })
}

/// Renders the Tools & Engineering Environment index (`GET /tools`).
#[must_use]
pub fn render_tools_index(cache: &SiteCache, origin: &str) -> String {
    let canonical = format!("{origin}/tools");
    let meta = PageMeta {
        title: "Tools & Environment — izenberk",
        description: "Custom developer tooling (arlog v2.2.0 local-first execution ledger with 11 offline MCP tools, required proof suites, env-scrubbed git-bound OS proofs, Ed25519 attestation, E2EE ARLOGBN2 sync over Git or zero-knowledge SSE relay, and built-in arlog-ops v2.2 skill; 5-stage Global Agent Skills; Mission Control architecture) and production Linux/Rust environment.",
        canonical_url: &canonical,
        og_type: "website",
        active_nav: NavSection::Tools,
        json_ld: None,
        noindex: false,
    };

    render_document(&meta, |h| {
        h.raw("<section class=\"page-header\">\n");
        h.raw("  <div class=\"eyebrow mono\">TOOLING &amp; ENVIRONMENT</div>\n");
        h.raw("  <h1 class=\"page-title\">Tools &amp; My Env</h1>\n");
        h.raw("  <p class=\"page-subtitle\">Verifiable AI engineering tools, portable agent workflows, and the exact single-binary Linux VPS stack running this platform.</p>\n");
        h.raw("  <div class=\"cta-row\">\n");
        h.raw("    <a class=\"btn btn-primary\" href=\"/tools/arlog\">Download arlog v2.2.0 &rarr;</a>\n");
        h.raw("    <a class=\"btn btn-secondary\" href=\"/tools/arlog#all-variations\">All Platforms &amp; Checksums</a>\n");
        h.raw("  </div>\n");
        h.raw("</section>\n");

        h.raw("<section class=\"section-wrap\" aria-label=\"Custom Tools\">\n");
        h.raw("  <div class=\"section-head\"><h2 class=\"section-title\">Custom Tools &amp; Skills</h2></div>\n");
        h.raw("  <div class=\"tools-grid\">\n");
        for tool in cache.tools.iter().filter(|t| t.category != "env") {
            render_tool_card(h, tool);
        }
        h.raw("  </div>\n");
        h.raw("</section>\n");

        h.raw("<section class=\"section-wrap\" aria-label=\"Engineering Environment\">\n");
        h.raw("  <div class=\"section-head\"><h2 class=\"section-title\">My Env</h2></div>\n");
        h.raw("  <div class=\"tools-grid\">\n");
        for tool in cache.tools.iter().filter(|t| t.category == "env") {
            render_tool_card(h, tool);
        }
        h.raw("  </div>\n");
        h.raw("</section>\n");
    })
}

/// Renders a single tool specification page (`GET /tools/{slug}`), including the
/// DBeaver-style OS-aware instant download hero on `/tools/arlog`.
#[must_use]
pub fn render_tool_detail(
    tool: &ToolRecord,
    variations: &[DownloadVariation],
    origin: &str,
) -> String {
    let canonical = format!("{origin}/tools/{}", tool.slug);
    let title = format!("{} — izenberk", tool.name);
    let app_ld = json!({
        "@context": "https://schema.org",
        "@type": "SoftwareApplication",
        "name": tool.name,
        "softwareVersion": tool.version,
        "applicationCategory": "DeveloperApplication",
        "description": tool.summary,
        "url": canonical
    })
    .to_string();

    let meta = PageMeta {
        title: &title,
        description: &tool.summary,
        canonical_url: &canonical,
        og_type: "website",
        active_nav: NavSection::Tools,
        json_ld: Some(app_ld),
        noindex: false,
    };

    render_document(&meta, |h| {
        h.raw("<div class=\"breadcrumb mono\"><a href=\"/tools\">&larr; All Tools &amp; Env</a></div>\n");

        h.raw("<section class=\"tool-header\">\n");
        h.raw("  <div class=\"eyebrow mono\">");
        h.text(&tool.category.to_ascii_uppercase());
        if !tool.version.is_empty() {
            h.raw(" · v");
            h.text(&tool.version);
        }
        h.raw("</div>\n");
        h.raw("  <h1 class=\"page-title\">");
        h.text(&tool.name);
        h.raw("</h1>\n");
        h.raw("  <p class=\"page-subtitle\">");
        h.text(&tool.tagline);
        h.raw("</p>\n");
        h.raw("</section>\n");

        if tool.slug == "arlog" && !variations.is_empty() {
            render_dbeaver_download_section(h, variations, &tool.install_snippet);
        } else if !tool.install_snippet.is_empty() {
            h.raw("<div class=\"snippet-card\">\n");
            h.raw("  <div class=\"snippet-head mono\">\n");
            h.raw("    <span>QUICK COMMAND</span>\n");
            h.raw("    <button type=\"button\" class=\"btn btn-ghost btn-xs\"");
            h.attr("data-copy-text", &tool.install_snippet);
            h.raw(">Copy</button>\n");
            h.raw("  </div>\n");
            h.raw("  <pre class=\"snippet-code mono\">");
            h.text(&tool.install_snippet);
            h.raw("</pre>\n");
            h.raw("</div>\n");
        }

        h.raw("<div class=\"article-layout\">\n");
        h.raw("  <article class=\"prose-column\">\n");
        render_toc_mobile(h, &tool.toc);
        h.raw("    <div class=\"prose\">\n");
        h.sanitized(&tool.compiled_html);
        h.raw("    </div>\n");
        h.raw("  </article>\n");
        render_toc_sidebar(h, &tool.toc);
        h.raw("</div>\n");
    })
}

fn render_dbeaver_download_section(
    h: &mut HtmlBuf,
    variations: &[DownloadVariation],
    install_cmd: &str,
) {
    let primary = variations
        .iter()
        .find(|v| v.is_primary_default)
        .or_else(|| variations.first());

    if let Some(primary) = primary {
        h.raw("<section class=\"dl-hero\" id=\"dl-hero\" aria-label=\"Instant Download\">\n");
        h.raw("  <div class=\"dl-hero-main\">\n");
        h.raw("    <div class=\"dl-detected mono\" id=\"dl-detected-label\">Recommended · ");
        h.text(&primary.os_label);
        h.raw("</div>\n");
        h.raw("    <h2 class=\"dl-hero-title\" id=\"dl-hero-title\">");
        h.text(&primary.title);
        h.raw("</h2>\n");
        h.raw("    <p class=\"dl-hero-sub\" id=\"dl-hero-sub\">");
        h.text(&primary.subtitle);
        h.raw("</p>\n");
        h.raw("    <div class=\"dl-hero-actions\">\n");
        h.raw("      <a class=\"btn btn-primary btn-dl\" id=\"dl-primary-btn\"");
        h.attr("href", &primary.url);
        h.raw(" download>\n");
        h.raw("        <span id=\"dl-primary-label\">");
        h.text(&primary.title);
        h.raw("</span>\n");
        h.raw("        <span class=\"dl-size mono\" id=\"dl-primary-size\">");
        h.text(&primary.size_label);
        h.raw("</span>\n");
        h.raw("      </a>\n");
        h.raw("      <a class=\"btn btn-secondary\" href=\"#all-variations\">All Platforms &amp; Variations &darr;</a>\n");
        h.raw("    </div>\n");
        h.raw("    <div class=\"dl-file-meta mono\" id=\"dl-primary-file\">");
        h.text(&primary.filename);
        h.raw(" · SHA-256 verified</div>\n");
        h.raw("  </div>\n");

        if !install_cmd.is_empty() {
            h.raw("  <div class=\"dl-oneliner\">\n");
            h.raw("    <div class=\"snippet-head mono\">\n");
            h.raw(
                "      <span>OR INSTALL VIA TERMINAL (AUTO-DETECTS OS + VERIFIES SHA-256)</span>\n",
            );
            h.raw("      <button type=\"button\" class=\"btn btn-ghost btn-xs\"");
            h.attr("data-copy-text", install_cmd);
            h.raw(">Copy Command</button>\n");
            h.raw("    </div>\n");
            h.raw("    <pre class=\"snippet-code mono\">");
            h.text(install_cmd);
            h.raw("</pre>\n");
            h.raw("  </div>\n");
        }
        h.raw("</section>\n");
    }

    // Scannable All Platforms & Variations grid underneath
    h.raw("<section class=\"dl-variations\" id=\"all-variations\" aria-label=\"All Platforms and Variations\">\n");
    h.raw("  <div class=\"section-head\">\n");
    h.raw("    <h2 class=\"section-title\">All Platforms &amp; Variations</h2>\n");
    h.raw("    <div class=\"verify-links mono\">\n");
    h.raw("      <a href=\"/downloads/SHA256SUMS\" target=\"_blank\" rel=\"noopener noreferrer\">SHA256SUMS &#8599;</a>\n");
    h.raw("      <a href=\"/downloads/manifest.json\" target=\"_blank\" rel=\"noopener noreferrer\">manifest.json &#8599;</a>\n");
    h.raw("    </div>\n");
    h.raw("  </div>\n");
    h.raw("  <div class=\"variation-grid\">\n");
    for v in variations {
        h.raw("    <article class=\"variation-card\"");
        h.attr("data-dl-platform", &v.platform_key);
        h.attr("data-dl-os-label", &v.os_label);
        h.attr("data-dl-title", &v.title);
        h.attr("data-dl-subtitle", &v.subtitle);
        h.attr("data-dl-url", &v.url);
        h.attr("data-dl-filename", &v.filename);
        h.attr("data-dl-size", &v.size_label);
        h.raw(">\n");
        h.raw("      <div class=\"variation-top\">\n");
        h.raw("        <span class=\"variation-badge mono\">");
        h.text(&v.badge);
        h.raw("</span>\n");
        h.raw("        <span class=\"variation-size mono\">");
        h.text(&v.size_label);
        h.raw("</span>\n");
        h.raw("      </div>\n");
        h.raw("      <h3 class=\"variation-os\">");
        h.text(&v.os_label);
        h.raw("</h3>\n");
        h.raw("      <p class=\"variation-desc\">");
        h.text(&v.subtitle);
        h.raw("</p>\n");
        h.raw("      <div class=\"variation-actions\">\n");
        h.raw("        <a class=\"btn btn-secondary btn-sm\"");
        h.attr("href", &v.url);
        h.raw(" download>Download ");
        h.text(&v.filename);
        h.raw("</a>\n");
        h.raw("        <button type=\"button\" class=\"btn btn-ghost btn-xs mono\"");
        h.attr("data-copy-text", &v.sha256);
        h.raw(">Copy SHA-256</button>\n");
        h.raw("      </div>\n");
        h.raw("    </article>\n");
    }
    h.raw("  </div>\n");
    h.raw("</section>\n");
}

/// Renders the About page (`GET /about`).
#[must_use]
pub fn render_about(cache: &SiteCache, origin: &str) -> String {
    let canonical = format!("{origin}/about");
    let meta = PageMeta {
        title: "About — izenberk",
        description: &cache.about.summary,
        canonical_url: &canonical,
        og_type: "profile",
        active_nav: NavSection::About,
        json_ld: None,
        noindex: false,
    };

    render_document(&meta, |h| {
        h.raw("<section class=\"page-header\">\n");
        h.raw("  <div class=\"eyebrow mono\">ABOUT</div>\n");
        h.raw("  <h1 class=\"page-title\">");
        h.text(&cache.about.title);
        h.raw("</h1>\n");
        h.raw("  <p class=\"page-subtitle\">");
        h.text(&cache.about.summary);
        h.raw("</p>\n");
        h.raw("</section>\n");
        h.raw("<div class=\"about-layout\">\n");
        h.raw("  <article class=\"prose-column prose\">\n");
        h.sanitized(&cache.about.compiled_html);
        h.raw("  </article>\n");
        h.raw("  <aside class=\"profile-rail\" aria-label=\"Profile and Quick Links\">\n");
        h.raw("    <div class=\"profile-card\">\n");
        h.raw("      <div class=\"card-kicker mono\">ENGINEER PROFILE</div>\n");
        h.raw("      <div class=\"profile-name\">Korn-aphichit Ngaopan</div>\n");
        h.raw("      <div class=\"profile-handle mono\">@izenberk</div>\n");
        h.raw("      <div class=\"chip-row mono profile-chips\">\n");
        h.raw("        <span class=\"chip\">Rust</span>\n");
        h.raw("        <span class=\"chip\">Tail Latency</span>\n");
        h.raw("        <span class=\"chip\">AI Tooling</span>\n");
        h.raw("        <span class=\"chip\">Linux</span>\n");
        h.raw("      </div>\n");
        h.raw("      <ul class=\"profile-links mono\">\n");
        h.raw("        <li><a href=\"https://github.com/izenberk\" target=\"_blank\" rel=\"noopener noreferrer\">GitHub &#8599;</a></li>\n");
        h.raw("        <li><a href=\"https://www.linkedin.com/in/korn-aphichit-ngaopan/\" target=\"_blank\" rel=\"noopener noreferrer\">LinkedIn &#8599;</a></li>\n");
        h.raw("        <li><a href=\"/lab\">Systems Lab &rarr;</a></li>\n");
        h.raw("        <li><a href=\"/articles\">Engineering Articles &rarr;</a></li>\n");
        h.raw("        <li><a href=\"/tools\">Tools &amp; My Env &rarr;</a></li>\n");
        h.raw("      </ul>\n");
        h.raw("    </div>\n");
        h.raw("  </aside>\n");
        h.raw("</div>\n");
    })
}

/// Renders a clean `404 Not Found` HTML page for unknown browser paths.
#[must_use]
pub fn render_not_found_page(origin: &str) -> String {
    let canonical = format!("{origin}/404");
    let meta = PageMeta {
        title: "404 Not Found — izenberk",
        description: "The requested page does not exist.",
        canonical_url: &canonical,
        og_type: "website",
        active_nav: NavSection::None,
        json_ld: None,
        noindex: true,
    };
    render_document(&meta, |h| {
        h.raw("<section class=\"empty-panel\">\n");
        h.raw("  <div class=\"eyebrow mono\">HTTP 404</div>\n");
        h.raw("  <h1 class=\"page-title\">Page not found</h1>\n");
        h.raw("  <p class=\"page-subtitle\">That route does not exist or has not been published.</p>\n");
        h.raw("  <div class=\"cta-row\">\n");
        h.raw("    <a class=\"btn btn-primary\" href=\"/\">Back Home</a>\n");
        h.raw("    <a class=\"btn btn-secondary\" href=\"/lab\">Open Systems Lab</a>\n");
        h.raw("  </div>\n");
        h.raw("</section>\n");
    })
}

/// Renders `/robots.txt` allowing public crawlers and disallowing `/admin`.
#[must_use]
pub fn render_robots_txt(origin: &str) -> String {
    format!(
        "User-agent: *\nAllow: /\nDisallow: /admin\nDisallow: /admin/\n\nSitemap: {origin}/sitemap.xml\n"
    )
}

/// Renders `/sitemap.xml` covering static routes + all published articles and tools.
#[must_use]
pub fn render_sitemap_xml(cache: &SiteCache, origin: &str) -> String {
    let mut h = HtmlBuf::with_capacity(4_096);
    h.raw("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    h.raw("<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n");
    for path in ["/", "/lab", "/articles", "/tools", "/about"] {
        h.raw("  <url><loc>");
        h.text(origin);
        h.text(path);
        h.raw("</loc></url>\n");
    }
    for article in &cache.published_articles {
        h.raw("  <url><loc>");
        h.text(origin);
        h.raw("/articles/");
        h.text(&article.slug);
        h.raw("</loc><lastmod>");
        h.text(&article.updated_at);
        h.raw("</lastmod></url>\n");
    }
    for tool in &cache.tools {
        h.raw("  <url><loc>");
        h.text(origin);
        h.raw("/tools/");
        h.text(&tool.slug);
        h.raw("</loc></url>\n");
    }
    h.raw("</urlset>\n");
    h.into_string()
}

/// Renders `/rss.xml` (RSS 2.0) covering all **published** articles only.
#[must_use]
pub fn render_rss_xml(cache: &SiteCache, origin: &str) -> String {
    let mut h = HtmlBuf::with_capacity(4_096);
    h.raw("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    h.raw("<rss version=\"2.0\">\n<channel>\n");
    h.raw("  <title>izenberk.com — Systems Engineering Articles</title>\n");
    h.raw("  <link>");
    h.text(origin);
    h.raw("/articles</link>\n");
    h.raw("  <description>Rust systems engineering, tail latency, and verifiable AI tooling.</description>\n");
    for article in &cache.published_articles {
        h.raw("  <item>\n");
        h.raw("    <title>");
        h.text(&article.title);
        h.raw("</title>\n");
        h.raw("    <link>");
        h.text(origin);
        h.raw("/articles/");
        h.text(&article.slug);
        h.raw("</link>\n");
        h.raw("    <guid>");
        h.text(origin);
        h.raw("/articles/");
        h.text(&article.slug);
        h.raw("</guid>\n");
        h.raw("    <pubDate>");
        h.text(&article.published_at);
        h.raw("</pubDate>\n");
        h.raw("    <description>");
        h.text(&article.summary);
        h.raw("</description>\n");
        h.raw("  </item>\n");
    }
    h.raw("</channel>\n</rss>\n");
    h.into_string()
}

fn render_article_card(h: &mut HtmlBuf, article: &ArticleRecord) {
    let href = format!("/articles/{}", article.slug);
    h.raw("    <article class=\"article-card\">\n");
    h.raw("      <div class=\"article-meta mono\">\n");
    h.raw("        <time");
    h.attr("datetime", &article.published_at);
    h.raw(">");
    h.text(short_date(&article.published_at));
    h.raw("</time>\n");
    h.raw("        <span>·</span>\n");
    h.raw("        <span>");
    h.u64(u64::from(article.reading_mins));
    h.raw(" min read</span>\n");
    if article.lab_preset_url.is_some() {
        h.raw("        <span class=\"lab-badge\">Lab Preset</span>\n");
    }
    h.raw("      </div>\n");
    h.raw("      <h3 class=\"article-card-title\"><a");
    h.attr("href", &href);
    h.raw(">");
    h.text(&article.title);
    h.raw("</a></h3>\n");
    h.raw("      <p class=\"article-card-summary\">");
    h.text(&article.summary);
    h.raw("</p>\n");
    if !article.tags.is_empty() {
        h.raw("      <div class=\"chip-row mono\">\n");
        for tag in &article.tags {
            h.raw("        <span class=\"chip\">#");
            h.text(tag);
            h.raw("</span>\n");
        }
        h.raw("      </div>\n");
    }
    h.raw("    </article>\n");
}

fn render_tool_card(h: &mut HtmlBuf, tool: &ToolRecord) {
    let href = format!("/tools/{}", tool.slug);
    h.raw("    <article class=\"card\">\n");
    h.raw("      <div class=\"card-kicker mono\">");
    h.text(&tool.category.to_ascii_uppercase());
    if !tool.version.is_empty() {
        h.raw(" · v");
        h.text(&tool.version);
    }
    h.raw("</div>\n");
    h.raw("      <h3 class=\"card-heading\"><a");
    h.attr("href", &href);
    h.raw(">");
    h.text(&tool.name);
    h.raw("</a></h3>\n");
    h.raw("      <p class=\"card-copy\">");
    h.text(&tool.summary);
    h.raw("</p>\n");
    h.raw("      <div class=\"card-foot\">\n");
    h.raw("        <a class=\"text-link\"");
    h.attr("href", &href);
    if tool.slug == "arlog" {
        h.raw(">Download &amp; Spec &rarr;</a>\n");
    } else {
        h.raw(">Read Spec &rarr;</a>\n");
    }
    h.raw("      </div>\n");
    h.raw("    </article>\n");
}

fn render_toc_mobile(h: &mut HtmlBuf, toc: &[TocHeading]) {
    if toc.is_empty() {
        return;
    }
    h.raw("    <details class=\"toc-mobile\">\n");
    h.raw("      <summary class=\"toc-mobile-summary mono\">On this page (");
    h.u64(toc.len() as u64);
    h.raw(" sections)</summary>\n");
    h.raw("      <ul class=\"toc-list\">\n");
    for item in toc {
        let href = format!("#{}", item.id);
        h.raw("        <li class=\"toc-item");
        if item.level >= 3 {
            h.raw(" toc-item-sub");
        }
        h.raw("\"><a");
        h.attr("href", &href);
        h.raw(">");
        h.text(&item.text);
        h.raw("</a></li>\n");
    }
    h.raw("      </ul>\n");
    h.raw("    </details>\n");
}

fn render_toc_sidebar(h: &mut HtmlBuf, toc: &[TocHeading]) {
    if toc.is_empty() {
        return;
    }
    h.raw("  <aside class=\"toc-rail\" aria-label=\"Table of Contents\">\n");
    h.raw("    <div class=\"toc-sticky\">\n");
    h.raw("      <div class=\"toc-title mono\">ON THIS PAGE</div>\n");
    h.raw("      <ul class=\"toc-list\">\n");
    for item in toc {
        let href = format!("#{}", item.id);
        h.raw("        <li class=\"toc-item");
        if item.level >= 3 {
            h.raw(" toc-item-sub");
        }
        h.raw("\"><a");
        h.attr("href", &href);
        h.raw(">");
        h.text(&item.text);
        h.raw("</a></li>\n");
    }
    h.raw("      </ul>\n");
    h.raw("    </div>\n");
    h.raw("  </aside>\n");
}

fn short_date(iso: &str) -> &str {
    iso.get(..10).unwrap_or(iso)
}

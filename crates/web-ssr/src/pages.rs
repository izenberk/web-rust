//! Public editorial SSR pages, DBeaver-style `/tools/arlog` download hero, and SEO feeds.

use content_store::{ArticleLang, ArticleRecord, SiteCache, TocHeading, ToolRecord};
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

/// A single embedded `SKILL.md` preview rendered on `/tools/agent-skills` inside collapsible `<details>`.
struct SkillPreviewSpec {
    name: &'static str,
    group: &'static str,
    badge: &'static str,
    summary: &'static str,
    extra_note: Option<&'static str>,
    content: &'static str,
}

const SKILL_PREVIEWS: &[SkillPreviewSpec] = &[
    SkillPreviewSpec {
        name: "req-analyzer",
        group: "phases",
        badge: "PHASE 1 · REQUIREMENTS BRIEF",
        summary: "Interrogates vague ideas across 5 axes into a frozen Requirements Brief.",
        extra_note: None,
        content: include_str!("../assets/skills/req-analyzer/SKILL.md"),
    },
    SkillPreviewSpec {
        name: "jit-spec",
        group: "phases",
        badge: "PHASE 2 · TECHNICAL SPEC",
        summary: "Turns a settled brief into a falsifiable spec with bounds & oracles.",
        extra_note: Some("Also bundles references/rust.md inside agent-skills-v2.3.2.tar.gz."),
        content: include_str!("../assets/skills/jit-spec/SKILL.md"),
    },
    SkillPreviewSpec {
        name: "spec-implement",
        group: "phases",
        badge: "PHASE 3 · FAIL-CLOSED IMPLEMENT",
        summary: "Implements agent-delegated slices strictly from a LOCKED spec + quality gates.",
        extra_note: Some("Also bundles references/rust.md inside agent-skills-v2.3.2.tar.gz."),
        content: include_str!("../assets/skills/spec-implement/SKILL.md"),
    },
    SkillPreviewSpec {
        name: "redteam-review",
        group: "phases",
        badge: "PHASE 4 · ADVERSARIAL AUDIT",
        summary: "Adversarially audits diffs against locked specs, caps & failure invariants.",
        extra_note: Some("Also bundles references/rust.md inside agent-skills-v2.3.2.tar.gz."),
        content: include_str!("../assets/skills/redteam-review/SKILL.md"),
    },
    SkillPreviewSpec {
        name: "session-handoff",
        group: "phases",
        badge: "PHASE 5 · CONTEXT HANDOFF",
        summary: "Compresses settled state, verified proofs & dead-ends into 40–70 lines.",
        extra_note: None,
        content: include_str!("../assets/skills/session-handoff/SKILL.md"),
    },
    SkillPreviewSpec {
        name: "arlog-ops",
        group: "cross-cutting",
        badge: "CROSS-CUTTING · ARLOG v2.3",
        summary: "Compact MCP-first operational guide for arlog v2.3 execution ledgers.",
        extra_note: Some(
            "Also bundles references/cli.md. Re-sync anytime via `arlog skill install --gemini --force`.",
        ),
        content: include_str!("../assets/skills/arlog-ops/SKILL.md"),
    },
];

/// Returns the default `arlog v2.3.2` binary (GitHub Releases + Cargo) and Global Agent Skills
/// (`/downloads/*`) download variations displayed on `/tools/arlog`.
#[must_use]
pub fn default_arlog_variations() -> Vec<DownloadVariation> {
    vec![
        DownloadVariation {
            id: "arlog-github-release".to_owned(),
            platform_key: "github-release".to_owned(),
            os_label: "Linux / macOS · Pre-built Binary (POSIX sh)".to_owned(),
            badge: "ARLOG v2.3.2 · GITHUB RELEASES".to_owned(),
            title: "Install arlog v2.3.2 (GitHub Releases)".to_owned(),
            subtitle: "Pre-built Linux & macOS binaries via POSIX sh installer (Rust 1.88+, Edition 2024). Includes 11 offline MCP tools, Tier-2 policy seal, E2EE ARLOGBN2 sync, and Windows/Node hardening."
                .to_owned(),
            filename: "github.com/izenberk/arlog/releases/tag/v2.3.2".to_owned(),
            url: "https://github.com/izenberk/arlog/releases/tag/v2.3.2".to_owned(),
            size_label: "v2.3.2".to_owned(),
            sha256: "curl -fsSL https://raw.githubusercontent.com/izenberk/arlog/main/install.sh | sh"
                .to_owned(),
            is_primary_default: true,
        },
        DownloadVariation {
            id: "arlog-cargo-source".to_owned(),
            platform_key: "cargo-source".to_owned(),
            os_label: "Linux / macOS / Windows · Cargo (Rust 1.88+)".to_owned(),
            badge: "SOURCE BUILD · EDITION 2024".to_owned(),
            title: "Install via Cargo (v2.3.2)".to_owned(),
            subtitle: "Build directly from the signed v2.3.2 tag on any OS with Rust 1.88+ (includes Windows %APPDATA%\\arlog\\ state & safe .exe/.cmd/.bat proof runner)."
                .to_owned(),
            filename: "github.com/izenberk/arlog".to_owned(),
            url: "https://github.com/izenberk/arlog".to_owned(),
            size_label: "Rust 1.88+".to_owned(),
            sha256: "cargo install --git https://github.com/izenberk/arlog --tag v2.3.2".to_owned(),
            is_primary_default: false,
        },
        DownloadVariation {
            id: "agent-skills-portable".to_owned(),
            platform_key: "portable".to_owned(),
            os_label: "Any OS (Linux / macOS / WSL)".to_owned(),
            badge: "AGENT SKILLS · 6 SKILLS".to_owned(),
            title: "Download Global Agent Skills v2.3.2".to_owned(),
            subtitle: "All 6 skills: 5 Sequential Phases (req-analyzer, jit-spec, spec-implement, redteam-review, session-handoff) + 1 Cross-Cutting arlog-ops v2.3 (SKILL.md + references/cli.md)."
                .to_owned(),
            filename: "agent-skills-v2.3.2.tar.gz".to_owned(),
            url: "/downloads/agent-skills-v2.3.2.tar.gz".to_owned(),
            size_label: "17.8 KiB".to_owned(),
            sha256: "4c4feedc4cc154f0ac9f6cd14f2eb98464510c4d742541fd3fbef8b01577aab7".to_owned(),
            is_primary_default: false,
        },
        DownloadVariation {
            id: "agent-skills-installer-sh".to_owned(),
            platform_key: "installer".to_owned(),
            os_label: "Bash (Linux / macOS / WSL)".to_owned(),
            badge: "HTTPS SKILLS INSTALLER".to_owned(),
            title: "Download install.sh".to_owned(),
            subtitle: "Hardened Bash installer for Global Agent Skills v2.3.2: enforces --proto '=https' by default, checks flag values fail-closed, verifies SHA256SUMS, and supports custom --skills-dir."
                .to_owned(),
            filename: "install.sh".to_owned(),
            url: "/downloads/install.sh".to_owned(),
            size_label: "4.4 KiB".to_owned(),
            sha256: "00906ef27f0d86a8a4370d39667dff9466be452ea246a852b4773a2adc7e6479".to_owned(),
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
        lang: "en",
        alternates: Vec::new(),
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

        // Card 1: Systems Lab (2-col featured — all 4 live modules)
        h.raw("    <article class=\"card card-featured\">\n");
        h.raw("      <div class=\"card-kicker mono\">INTERACTIVE WORKSPACE · /LAB · 4 LIVE MODULES</div>\n");
        h.raw("      <h2 class=\"card-heading\">Rust Systems Mission Control</h2>\n");
        h.raw("      <p class=\"card-copy\">All live telemetry lives inside its own dedicated instrument console: real 10 Hz heap &amp; Linux VmRSS HUD, isolated dual Tokio runtimes, and four interactive systems labs—Load Arena, Mechanical Sympathy, Binary WAL, and 5-Node Raft Chaos.</p>\n");
        h.raw("      <div class=\"chip-row mono\">\n");
        h.raw("        <a class=\"chip chip-link\" href=\"/lab\">01 Load Arena</a>\n");
        h.raw(
            "        <a class=\"chip chip-link\" href=\"/lab?tab=sympathy\">02 Sympathy Lab</a>\n",
        );
        h.raw("        <a class=\"chip chip-link\" href=\"/lab?tab=wal\">03 Binary WAL</a>\n");
        h.raw("        <a class=\"chip chip-link\" href=\"/lab?tab=raft\">04 Raft Chaos</a>\n");
        h.raw("      </div>\n");
        h.raw("      <div class=\"card-foot\">\n");
        h.raw("        <a class=\"text-link\" href=\"/lab\">Enter Systems Lab &rarr;</a>\n");
        h.raw("      </div>\n");
        h.raw("    </article>\n");

        // Card 2: arlog flagship
        h.raw("    <article class=\"card\">\n");
        h.raw("      <div class=\"card-kicker mono\">FLAGSHIP TOOL · v2.3.2</div>\n");
        h.raw("      <h2 class=\"card-heading\">arlog Execution Ledger</h2>\n");
        h.raw("      <p class=\"card-copy\">Local-first Rust 1.88+ BLAKE3 + Ed25519 ledger with 11 offline MCP tools (6 read-only), Tier-2 policy seals, env-scrubbed OS proofs, E2EE ARLOGBN2 sync, and Windows/Node hardening.</p>\n");
        h.raw("      <div class=\"card-foot\">\n");
        h.raw("        <a class=\"text-link\" href=\"/tools/arlog\">Explore arlog &rarr;</a>\n");
        h.raw("      </div>\n");
        h.raw("    </article>\n");

        // Card 3: Agent Skills & My Env
        h.raw("    <article class=\"card\">\n");
        h.raw("      <div class=\"card-kicker mono\">WORKFLOW &amp; ENV</div>\n");
        h.raw("      <h2 class=\"card-heading\">Global Agent Skills &amp; VPS Stack</h2>\n");
        h.raw("      <p class=\"card-copy\">5 sequential workflow phases plus cross-cutting arlog-ops v2.3 packaged in agent-skills-v2.3.2.tar.gz, alongside my 2 vCPU Rust VPS stack.</p>\n");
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
        let canonical_articles = cache.canonical_published_articles(None);
        if canonical_articles.is_empty() {
            h.raw("  <p class=\"muted\">No published articles yet.</p>\n");
        } else {
            h.raw("  <div class=\"article-list\">\n");
            for article in canonical_articles.into_iter().take(4) {
                let langs = cache.published_langs_for_slug(&article.slug);
                render_article_card(h, article, langs, None);
            }
            h.raw("  </div>\n");
        }
        h.raw("</section>\n");
    })
}

/// Renders the filterable published articles index (`GET /articles`) with optional tag and language filters.
#[must_use]
pub fn render_articles_index(
    cache: &SiteCache,
    active_tag: Option<&str>,
    active_lang: Option<ArticleLang>,
    origin: &str,
) -> String {
    let canonical = format!("{origin}/articles");
    let meta = PageMeta {
        title: "Articles — izenberk",
        description: "Deep-dive engineering stories and bilingual EN/TH lab guides on Rust concurrency, tail latency, memory layout, binary WAL storage, and Raft consensus.",
        canonical_url: &canonical,
        og_type: "website",
        active_nav: NavSection::Articles,
        json_ld: None,
        noindex: false,
        lang: active_lang.map_or("en", ArticleLang::code),
        alternates: Vec::new(),
    };

    render_document(&meta, |h| {
        h.raw("<section class=\"page-header\">\n");
        h.raw("  <div class=\"eyebrow mono\">ENGINEERING WRITING · EN / ไทย</div>\n");
        h.raw("  <h1 class=\"page-title\">Articles</h1>\n");
        h.raw("  <p class=\"page-subtitle\">Notes and interactive lab guides on deterministic Rust infrastructure, tail latency, mechanical sympathy, binary storage, and Raft consensus.</p>\n");
        h.raw("</section>\n");

        // Deduplicated per-slug articles filtered by optional language & tag.
        // When `active_lang` is `None` and a tag exists only on a translation (e.g. `TH`),
        // match and surface that translation so every tag pill in `cache.all_tags` resolves.
        let filtered: Vec<&ArticleRecord> = cache
            .canonical_published_articles(active_lang)
            .into_iter()
            .filter_map(|canonical| match active_tag {
                None => Some(canonical),
                Some(t) if canonical.tags.iter().any(|at| at == t) => Some(canonical),
                Some(t) if active_lang.is_none() => cache
                    .published_articles
                    .iter()
                    .find(|a| a.slug == canonical.slug && a.tags.iter().any(|at| at == t)),
                Some(_) => None,
            })
            .collect();

        h.raw("<div class=\"filter-bar\">\n");
        h.raw(
            "  <nav class=\"lang-filter-row mono\" aria-label=\"Filter articles by language\">\n",
        );
        render_lang_filter_pill(h, "All", None, active_lang, active_tag);
        render_lang_filter_pill(h, "EN", Some(ArticleLang::En), active_lang, active_tag);
        render_lang_filter_pill(h, "ไทย", Some(ArticleLang::Th), active_lang, active_tag);
        h.raw("  </nav>\n");
        h.raw("  <div class=\"filter-count mono\">");
        h.u64(filtered.len() as u64);
        if filtered.len() == 1 {
            h.raw(" article");
        } else {
            h.raw(" articles");
        }
        if let Some(lang) = active_lang {
            h.raw(" · ");
            h.text(lang.badge_label());
        }
        if let Some(tag) = active_tag {
            h.raw(" · #");
            h.text(tag);
        }
        h.raw("</div>\n");
        h.raw("</div>\n");

        h.raw("<div class=\"filter-bar\">\n");
        h.raw("  <nav class=\"tag-filter-row mono\" aria-label=\"Filter articles by tag\">\n");
        let all_tags_href = articles_filter_href(None, active_lang);
        h.raw("    <a class=\"tag-pill");
        if active_tag.is_none() {
            h.raw(" tag-pill-active\" aria-current=\"page");
        }
        h.raw("\"");
        h.attr("href", &all_tags_href);
        h.raw(">all</a>\n");
        for tag in &cache.all_tags {
            let href = articles_filter_href(Some(tag), active_lang);
            h.raw("    <a class=\"tag-pill");
            if active_tag == Some(tag.as_str()) {
                h.raw(" tag-pill-active\" aria-current=\"page");
            }
            h.raw("\"");
            h.attr("href", &href);
            h.raw(">#");
            h.text(tag);
            h.raw("</a>\n");
        }
        h.raw("  </nav>\n");
        h.raw("</div>\n");

        if filtered.is_empty() {
            h.raw("<div class=\"empty-panel\">\n");
            h.raw("  <p>No published articles match this filter yet.</p>\n");
            h.raw("  <a class=\"text-link\" href=\"/articles\">Reset filter &rarr;</a>\n");
            h.raw("</div>\n");
        } else {
            h.raw("<div class=\"article-list\">\n");
            for article in filtered {
                let langs = cache.published_langs_for_slug(&article.slug);
                render_article_card(h, article, langs, active_lang);
            }
            h.raw("</div>\n");
        }
    })
}

/// Renders a single published article (`GET /articles/{slug}` or `/articles/{slug}/th`)
/// with responsive `860px` max prose column, pure-HTML `EN | ไทย` switcher, and sticky TOC.
#[must_use]
pub fn render_article_detail(cache: &SiteCache, article: &ArticleRecord, origin: &str) -> String {
    let (has_en, has_th) = cache.published_langs_for_slug(&article.slug);
    let en_path = format!("/articles/{}", article.slug);
    let th_path = format!("/articles/{}/th", article.slug);
    let canonical = if article.lang == ArticleLang::Th && has_en {
        format!("{origin}{th_path}")
    } else {
        format!("{origin}{en_path}")
    };

    let mut alternates = Vec::new();
    if has_en && has_th {
        alternates.push(("en", format!("{origin}{en_path}")));
        alternates.push(("th", format!("{origin}{th_path}")));
        alternates.push(("x-default", format!("{origin}{en_path}")));
    }

    let title = format!("{} — izenberk", article.title);
    let article_ld = json!({
        "@context": "https://schema.org",
        "@type": "TechArticle",
        "headline": article.title,
        "description": article.summary,
        "inLanguage": article.lang.code(),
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
        lang: article.lang.code(),
        alternates,
    };

    render_document(&meta, |h| {
        h.raw(
            "<div class=\"breadcrumb mono\"><a href=\"/articles\">&larr; All Articles</a></div>\n",
        );

        h.raw("<div class=\"article-layout\">\n");
        h.raw("  <article class=\"prose-column\">\n");
        h.raw("    <header class=\"article-head\">\n");
        h.raw("      <div class=\"article-meta-bar\">\n");
        h.raw("        <div class=\"article-meta mono\">\n");
        h.raw("          <time");
        h.attr("datetime", &article.published_at);
        h.raw(">");
        h.text(short_date(&article.published_at));
        h.raw("</time>\n");
        h.raw("          <span>·</span>\n");
        h.raw("          <span>");
        h.u64(u64::from(article.reading_mins));
        h.raw(" min read</span>\n");
        h.raw("          <span class=\"lang-badge\">");
        h.text(article.lang.badge_label());
        h.raw("</span>\n");
        h.raw("        </div>\n");
        if has_en && has_th {
            h.raw("        <nav class=\"lang-switch mono\" aria-label=\"Article language\">\n");
            h.raw("          <a class=\"lang-switch-btn");
            if article.lang == ArticleLang::En {
                h.raw(" lang-switch-active\" aria-current=\"page");
            }
            h.raw("\"");
            h.attr("href", &en_path);
            h.attr("hreflang", "en");
            h.raw(">EN</a>\n");
            h.raw("          <a class=\"lang-switch-btn");
            if article.lang == ArticleLang::Th {
                h.raw(" lang-switch-active\" aria-current=\"page");
            }
            h.raw("\"");
            h.attr("href", &th_path);
            h.attr("hreflang", "th");
            h.raw(">ไทย</a>\n");
            h.raw("        </nav>\n");
        }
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
        description: "Custom developer tooling: arlog v2.3.2 local-first Rust 1.88+ execution ledger with 11 offline MCP tools (6 read-only), Tier-2 policy seals, env-scrubbed OS proofs, E2EE ARLOGBN2 sync, and Global Agent Skills v2.3.2 (5 sequential phases + arlog-ops v2.3).",
        canonical_url: &canonical,
        og_type: "website",
        active_nav: NavSection::Tools,
        json_ld: None,
        noindex: false,
        lang: "en",
        alternates: Vec::new(),
    };

    render_document(&meta, |h| {
        h.raw("<section class=\"page-header\">\n");
        h.raw("  <div class=\"eyebrow mono\">TOOLING &amp; ENVIRONMENT</div>\n");
        h.raw("  <h1 class=\"page-title\">Tools &amp; My Env</h1>\n");
        h.raw("  <p class=\"page-subtitle\">Verifiable AI engineering tools, portable agent workflows, and the exact single-binary Linux VPS stack running this platform.</p>\n");
        h.raw("  <div class=\"cta-row\">\n");
        h.raw("    <a class=\"btn btn-primary\" href=\"/tools/arlog\">Download arlog v2.3.2 &rarr;</a>\n");
        h.raw("    <a class=\"btn btn-secondary\" href=\"/tools/agent-skills\">Global Agent Skills (6 Skills)</a>\n");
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
        lang: "en",
        alternates: Vec::new(),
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
        if tool.slug == "agent-skills" {
            render_skill_previews_section(h);
        }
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
        let is_local_primary = primary.url.starts_with("/downloads/");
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
        if is_local_primary {
            h.raw(" download>\n");
        } else {
            h.raw(" target=\"_blank\" rel=\"noopener noreferrer\">\n");
        }
        h.raw("        <span id=\"dl-primary-label\">");
        h.text(&primary.title);
        h.raw("</span>\n");
        h.raw("        <span class=\"dl-size mono\" id=\"dl-primary-size\">");
        h.text(&primary.size_label);
        h.raw("</span>\n");
        h.raw("      </a>\n");
        h.raw("      <a class=\"btn btn-secondary\" href=\"#all-variations\">All Install Methods &amp; Checksums &darr;</a>\n");
        h.raw("    </div>\n");
        h.raw("    <div class=\"dl-file-meta mono\" id=\"dl-primary-file\">");
        h.text(&primary.filename);
        if is_local_primary {
            h.raw(" · SHA-256 verified</div>\n");
        } else {
            h.raw(" · Rust 1.88+ (Edition 2024)</div>\n");
        }
        h.raw("  </div>\n");

        if !install_cmd.is_empty() {
            h.raw("  <div class=\"dl-oneliner\">\n");
            h.raw("    <div class=\"snippet-head mono\">\n");
            h.raw("      <span>INSTALL PRE-BUILT BINARY (POSIX SH · LINUX / MACOS)</span>\n");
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
    h.raw("    <h2 class=\"section-title\">All Install Methods &amp; Downloads</h2>\n");
    h.raw("    <div class=\"verify-links mono\">\n");
    h.raw("      <a href=\"https://github.com/izenberk/arlog\" target=\"_blank\" rel=\"noopener noreferrer\">GitHub Repo &#8599;</a>\n");
    h.raw("      <a href=\"/downloads/SHA256SUMS\" target=\"_blank\" rel=\"noopener noreferrer\">SHA256SUMS &#8599;</a>\n");
    h.raw("      <a href=\"/downloads/manifest.json\" target=\"_blank\" rel=\"noopener noreferrer\">manifest.json &#8599;</a>\n");
    h.raw("    </div>\n");
    h.raw("  </div>\n");
    h.raw("  <div class=\"variation-grid\">\n");
    for v in variations {
        let is_local = v.url.starts_with("/downloads/");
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
        if is_local {
            h.raw(" download>Download ");
            h.text(&v.filename);
            h.raw("</a>\n");
        } else {
            h.raw(" target=\"_blank\" rel=\"noopener noreferrer\">Open on GitHub &#8599;</a>\n");
        }
        h.raw("        <button type=\"button\" class=\"btn btn-ghost btn-xs mono\"");
        h.attr("data-copy-text", &v.sha256);
        if is_local {
            h.raw(">Copy SHA-256</button>\n");
        } else {
            h.raw(">Copy Command</button>\n");
        }
        h.raw("      </div>\n");
        h.raw("    </article>\n");
    }
    h.raw("  </div>\n");
    h.raw("</section>\n");
}

fn render_skill_previews_section(h: &mut HtmlBuf) {
    h.raw("<section class=\"skill-previews\" id=\"inspect-skills\" aria-label=\"Inspect SKILL.md Contents Before Installing\">\n");
    h.raw("  <h2 class=\"skill-previews-heading\">Inspect <code>SKILL.md</code> Contents Before Installing</h2>\n");
    h.raw("  <p class=\"skill-previews-lead\">Every file below matches the exact byte-for-byte <code>SKILL.md</code> shipped inside <code>agent-skills-v2.3.2.tar.gz</code>. Expand any skill to audit its instructions before running the installer.</p>\n");

    for (group_key, group_title) in [
        ("phases", "5 SEQUENTIAL PHASES"),
        ("cross-cutting", "1 CROSS-CUTTING SKILL"),
    ] {
        h.raw("  <div class=\"skill-preview-group-label mono\">");
        h.text(group_title);
        h.raw("</div>\n");
        h.raw("  <div class=\"skill-preview-list\">\n");
        for spec in SKILL_PREVIEWS.iter().filter(|s| s.group == group_key) {
            let src_id = format!("skill-src-{}", spec.name);
            let line_count = spec.content.lines().count() as u64;
            h.raw("    <details class=\"skill-preview-card\">\n");
            h.raw("      <summary class=\"skill-preview-summary\">\n");
            h.raw("        <div class=\"skill-preview-meta\">\n");
            h.raw("          <span class=\"skill-preview-badge mono\">");
            h.text(spec.badge);
            h.raw("</span>\n");
            h.raw("          <span class=\"skill-preview-name mono\">");
            h.text(spec.name);
            h.raw("/SKILL.md</span>\n");
            h.raw("          <span class=\"skill-preview-desc\">");
            h.text(spec.summary);
            h.raw("</span>\n");
            h.raw("        </div>\n");
            h.raw("        <span class=\"skill-preview-toggle mono\" aria-hidden=\"true\">Inspect</span>\n");
            h.raw("      </summary>\n");
            h.raw("      <div class=\"skill-preview-body\">\n");
            h.raw("        <div class=\"skill-preview-head mono\">\n");
            h.raw("          <span>");
            h.text(spec.name);
            h.raw("/SKILL.md · ");
            h.u64(line_count);
            h.raw(" lines</span>\n");
            h.raw("          <button type=\"button\" class=\"btn btn-ghost btn-xs\"");
            h.attr("data-copy-target", &src_id);
            h.raw(">Copy SKILL.md</button>\n");
            h.raw("        </div>\n");
            if let Some(note) = spec.extra_note {
                h.raw("        <div class=\"skill-preview-note\">");
                h.text(note);
                h.raw("</div>\n");
            }
            h.raw("        <pre class=\"skill-preview-code mono\"");
            h.attr("id", &src_id);
            h.raw("><code>");
            h.text(spec.content);
            h.raw("</code></pre>\n");
            h.raw("      </div>\n");
            h.raw("    </details>\n");
        }
        h.raw("  </div>\n");
    }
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
        lang: "en",
        alternates: Vec::new(),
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
        lang: "en",
        alternates: Vec::new(),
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
        let (has_en, _) = cache.published_langs_for_slug(&article.slug);
        let path = if article.lang == ArticleLang::Th && has_en {
            format!("/articles/{}/th", article.slug)
        } else {
            format!("/articles/{}", article.slug)
        };
        h.raw("  <url><loc>");
        h.text(origin);
        h.text(&path);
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

/// Renders `/rss.xml` (RSS 2.0) covering all **published** canonical articles only.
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
    for article in cache.canonical_published_articles(None) {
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

fn articles_filter_href(tag: Option<&str>, lang: Option<ArticleLang>) -> String {
    match (tag, lang) {
        (None, None) => "/articles".to_owned(),
        (Some(t), None) => format!("/articles?tag={t}"),
        (None, Some(l)) => format!("/articles?lang={}", l.code()),
        (Some(t), Some(l)) => format!("/articles?tag={t}&lang={}", l.code()),
    }
}

fn render_lang_filter_pill(
    h: &mut HtmlBuf,
    label: &str,
    target_lang: Option<ArticleLang>,
    active_lang: Option<ArticleLang>,
    active_tag: Option<&str>,
) {
    let href = articles_filter_href(active_tag, target_lang);
    h.raw("    <a class=\"tag-pill");
    if active_lang == target_lang {
        h.raw(" tag-pill-active\" aria-current=\"page");
    }
    h.raw("\"");
    h.attr("href", &href);
    h.raw(">");
    h.text(label);
    h.raw("</a>\n");
}

fn render_article_card(
    h: &mut HtmlBuf,
    article: &ArticleRecord,
    langs: (bool, bool),
    active_lang: Option<ArticleLang>,
) {
    let (has_en, has_th) = langs;
    let href =
        if (active_lang == Some(ArticleLang::Th) || article.lang == ArticleLang::Th) && has_en {
            format!("/articles/{}/th", article.slug)
        } else {
            format!("/articles/{}", article.slug)
        };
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
    if has_en && has_th {
        h.raw("        <span class=\"lang-badge\">EN · ไทย</span>\n");
    } else {
        h.raw("        <span class=\"lang-badge\">");
        h.text(article.lang.badge_label());
        h.raw("</span>\n");
    }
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

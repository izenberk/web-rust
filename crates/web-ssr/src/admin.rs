//! Owner-authenticated Content Studio SSR views (`/admin/login`, `/admin`, editors).

use content_store::{AboutRecord, ArticleLang, ArticleRecord, SiteCache};

use crate::STUDIO_JS_PATH;
use crate::layout::{NavSection, PageMeta, render_brand_mark, render_document};

/// Whether the admin article editor is creating a new article, editing an existing `(slug, lang)`,
/// or editing the unique singleton About Me page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminEditorMode {
    Create,
    Edit {
        existing_slug: String,
        existing_lang: ArticleLang,
    },
    About,
}

/// Form values bound to the Article Studio editor (populated on edit or validation retry).
#[derive(Debug, Clone, Default)]
pub struct AdminEditorForm {
    pub slug: String,
    pub lang: ArticleLang,
    pub title: String,
    pub summary: String,
    pub tags_csv: String,
    pub lab_preset_url: String,
    pub published: bool,
    pub raw_markdown: String,
}

impl AdminEditorForm {
    /// Builds an editor form pre-filled from an existing persisted article.
    #[must_use]
    pub fn from_article(article: &ArticleRecord) -> Self {
        Self {
            slug: article.slug.clone(),
            lang: article.lang,
            title: article.title.clone(),
            summary: article.summary.clone(),
            tags_csv: article.tags.join(", "),
            lab_preset_url: article.lab_preset_url.clone().unwrap_or_default(),
            published: article.published,
            raw_markdown: article.raw_markdown.clone(),
        }
    }

    /// Builds an editor form pre-filled from the unique singleton About Me page.
    #[must_use]
    pub fn from_about(about: &AboutRecord) -> Self {
        Self {
            slug: "about".to_owned(),
            lang: ArticleLang::En,
            title: about.title.clone(),
            summary: about.summary.clone(),
            tags_csv: String::new(),
            lab_preset_url: String::new(),
            published: true,
            raw_markdown: about.raw_markdown.clone(),
        }
    }
}

/// Renders the minimal owner token sign-in page (`GET /admin/login`).
#[must_use]
pub fn render_admin_login(error: Option<&str>, origin: &str) -> String {
    let canonical = format!("{origin}/admin/login");
    let meta = PageMeta {
        title: "Owner Sign-In — izenberk Studio",
        description: "Authenticated owner access for the izenberk Studio.",
        canonical_url: &canonical,
        og_type: "website",
        active_nav: NavSection::Admin,
        json_ld: None,
        noindex: true,
        lang: "en",
        alternates: Vec::new(),
    };

    render_document(&meta, |h| {
        h.raw("<section class=\"admin-auth-card\">\n");
        h.raw("  <div class=\"admin-auth-brand\">\n");
        h.raw("    ");
        render_brand_mark(h, "admin-brand-mark", 40);
        h.raw("\n");
        h.raw("    <div class=\"eyebrow mono\">OWNER STUDIO</div>\n");
        h.raw("  </div>\n");
        h.raw("  <h1 class=\"page-title\">Sign In</h1>\n");
        h.raw("  <p class=\"page-subtitle\">Enter your configured admin token to manage site pages, drafts, and published articles.</p>\n");
        if let Some(err) = error {
            h.raw("  <div class=\"alert alert-error\" role=\"alert\">");
            h.text(err);
            h.raw("</div>\n");
        }
        h.raw("  <form class=\"admin-form\" method=\"post\" action=\"/admin/login\">\n");
        h.raw("    <label class=\"field\">\n");
        h.raw("      <span class=\"field-label mono\">ADMIN TOKEN</span>\n");
        h.raw("      <input class=\"field-input mono\" type=\"password\" name=\"token\" required autocomplete=\"current-password\" autofocus>\n");
        h.raw("    </label>\n");
        h.raw(
            "    <button class=\"btn btn-primary\" type=\"submit\">Unlock Studio &rarr;</button>\n",
        );
        h.raw("  </form>\n");
        h.raw("</section>\n");
    })
}

/// Renders the owner Content Studio dashboard (`GET /admin`).
#[must_use]
pub fn render_admin_dashboard(
    cache: &SiteCache,
    csrf_token: &str,
    flash: Option<&str>,
    origin: &str,
) -> String {
    let canonical = format!("{origin}/admin");
    let meta = PageMeta {
        title: "Studio — izenberk",
        description: "Manage site pages, drafts, and published Markdown articles.",
        canonical_url: &canonical,
        og_type: "website",
        active_nav: NavSection::Admin,
        json_ld: None,
        noindex: true,
        lang: "en",
        alternates: Vec::new(),
    };

    render_document(&meta, |h| {
        h.raw("<section class=\"admin-top\">\n");
        h.raw("  <div>\n");
        h.raw("    <div class=\"eyebrow mono\">OWNER STUDIO · ATOMIC DISK STORE</div>\n");
        h.raw("    <h1 class=\"page-title\">Owner Studio</h1>\n");
        h.raw("    <p class=\"page-subtitle\">Manage site pages and Markdown articles. Saves persist atomically to disk and promote immediately into RAM.</p>\n");
        h.raw("  </div>\n");
        h.raw("  <div class=\"admin-top-actions\">\n");
        h.raw("    <a class=\"btn btn-primary\" href=\"/admin/articles/new\">+ Write New Article</a>\n");
        h.raw("    <form method=\"post\" action=\"/admin/logout\">\n");
        h.raw("      <input type=\"hidden\" name=\"csrf_token\"");
        h.attr("value", csrf_token);
        h.raw(">\n");
        h.raw("      <button class=\"btn btn-ghost btn-sm\" type=\"submit\">Sign Out</button>\n");
        h.raw("    </form>\n");
        h.raw("  </div>\n");
        h.raw("</section>\n");

        if let Some(msg) = flash {
            h.raw("<div class=\"alert alert-ok\" role=\"status\">");
            h.text(msg);
            h.raw("</div>\n");
        }

        // Pinned Unique Singleton Page: About Me (/about)
        h.raw("<section class=\"section-wrap\" aria-label=\"Singleton Pages\">\n");
        h.raw("  <div class=\"admin-list\">\n");
        h.raw("    <article class=\"admin-row\">\n");
        h.raw("      <div class=\"admin-row-main\">\n");
        h.raw("        <div class=\"admin-row-meta mono\">\n");
        h.raw("          <span class=\"status-pill status-live\">ABOUT PAGE · UNIQUE</span>\n");
        h.raw("          <span>/about</span>\n");
        h.raw("          <span>· updated ");
        h.text(
            cache
                .about
                .updated_at
                .get(..10)
                .unwrap_or(&cache.about.updated_at),
        );
        h.raw("</span>\n");
        h.raw("        </div>\n");
        h.raw("        <h2 class=\"admin-row-title\">");
        h.text(&cache.about.title);
        h.raw("</h2>\n");
        h.raw("        <p class=\"admin-row-summary\">");
        h.text(&cache.about.summary);
        h.raw("</p>\n");
        h.raw("      </div>\n");
        h.raw("      <div class=\"admin-row-actions\">\n");
        h.raw("        <a class=\"btn btn-secondary btn-sm\" href=\"/admin/about/edit\">Edit About Me</a>\n");
        h.raw("        <a class=\"btn btn-ghost btn-sm\" href=\"/about\">View &#8599;</a>\n");
        h.raw("      </div>\n");
        h.raw("    </article>\n");
        h.raw("  </div>\n");
        h.raw("</section>\n");

        if cache.all_articles.is_empty() {
            h.raw("<div class=\"empty-panel\">\n");
            h.raw("  <p>No articles stored yet.</p>\n");
            h.raw("  <a class=\"btn btn-primary\" href=\"/admin/articles/new\">Write your first article</a>\n");
            h.raw("</div>\n");
            return;
        }

        h.raw("<div class=\"admin-list\">\n");
        for article in &cache.all_articles {
            let lang_code = article.lang.code();
            let edit_href = format!("/admin/articles/{}/edit?lang={lang_code}", article.slug);
            let (has_pub_en, _) = cache.published_langs_for_slug(&article.slug);
            let view_href = if article.lang == ArticleLang::Th && !has_pub_en {
                format!("/articles/{}", article.slug)
            } else {
                article.lang.url_for_slug(&article.slug)
            };
            let del_action = format!("/admin/articles/{}/delete?lang={lang_code}", article.slug);
            let (has_en, has_th) = cache.all_langs_for_slug(&article.slug);

            h.raw("  <article class=\"admin-row\">\n");
            h.raw("    <div class=\"admin-row-main\">\n");
            h.raw("      <div class=\"admin-row-meta mono\">\n");
            if article.published {
                h.raw("        <span class=\"status-pill status-live\">PUBLISHED</span>\n");
            } else {
                h.raw("        <span class=\"status-pill status-draft\">DRAFT</span>\n");
            }
            h.raw("        <span class=\"lang-badge\">");
            h.text(article.lang.badge_label());
            h.raw("</span>\n");
            h.raw("        <span>");
            h.text(&view_href);
            h.raw("</span>\n");
            h.raw("        <span>· updated ");
            h.text(article.updated_at.get(..10).unwrap_or(&article.updated_at));
            h.raw("</span>\n");
            h.raw("      </div>\n");
            h.raw("      <h2 class=\"admin-row-title\">");
            h.text(&article.title);
            h.raw("</h2>\n");
            h.raw("      <p class=\"admin-row-summary\">");
            h.text(&article.summary);
            h.raw("</p>\n");
            h.raw("    </div>\n");

            h.raw("    <div class=\"admin-row-actions\">\n");
            let edit_label = format!("Edit {} ({})", article.title, article.lang.badge_label());
            h.raw("      <a class=\"btn btn-secondary btn-sm\"");
            h.attr("href", &edit_href);
            h.attr("aria-label", &edit_label);
            h.raw(">Edit</a>\n");
            if article.lang == ArticleLang::En && !has_th {
                let add_th_href = format!("/admin/articles/new?slug={}&lang=th", article.slug);
                h.raw("      <a class=\"btn btn-ghost btn-sm\"");
                h.attr("href", &add_th_href);
                h.raw(">+ Add ไทย</a>\n");
            } else if article.lang == ArticleLang::Th && !has_en {
                let add_en_href = format!("/admin/articles/new?slug={}&lang=en", article.slug);
                h.raw("      <a class=\"btn btn-ghost btn-sm\"");
                h.attr("href", &add_en_href);
                h.raw(">+ Add EN</a>\n");
            }
            if article.published {
                let view_label = format!("View {} ({})", article.title, article.lang.badge_label());
                h.raw("      <a class=\"btn btn-ghost btn-sm\"");
                h.attr("href", &view_href);
                h.attr("aria-label", &view_label);
                h.raw(">View &#8599;</a>\n");
            }
            h.raw("      <form method=\"post\"");
            h.attr("action", &del_action);
            let del_key = format!("{} ({})", article.slug, article.lang.badge_label());
            h.attr("data-confirm-delete", &del_key);
            h.raw(">\n");
            h.raw("        <input type=\"hidden\" name=\"csrf_token\"");
            h.attr("value", csrf_token);
            h.raw(">\n");
            let del_label = format!("Delete {} ({})", article.title, article.lang.badge_label());
            h.raw("        <button class=\"btn btn-danger btn-sm\" type=\"submit\"");
            h.attr("aria-label", &del_label);
            h.raw(">Delete</button>\n");
            h.raw("      </form>\n");
            h.raw("    </div>\n");
            h.raw("  </article>\n");
        }
        h.raw("</div>\n");

        // Native modal confirmation dialog (no role="dialog" / aria-modal; native showModal provides them)
        h.raw("<dialog id=\"confirm-delete-dialog\" class=\"confirm-dialog\" closedby=\"any\" aria-labelledby=\"confirm-delete-title\">\n");
        h.raw("  <h1 id=\"confirm-delete-title\" class=\"confirm-dialog-title\">Delete article permanently?</h1>\n");
        h.raw("  <p id=\"confirm-delete-body\" class=\"confirm-dialog-body\">This removes the Markdown file from disk immediately and cannot be undone.</p>\n");
        h.raw("  <form method=\"dialog\" class=\"confirm-dialog-actions\">\n");
        h.raw("    <button class=\"btn btn-secondary btn-sm\" value=\"cancel\" autofocus>Cancel</button>\n");
        h.raw("    <button class=\"btn btn-danger btn-sm\" value=\"delete\">Delete Article</button>\n");
        h.raw("  </form>\n");
        h.raw("</dialog>\n");
    })
}

/// Renders the Notion/Obsidian hybrid block & Markdown studio (`GET /admin/articles/new` or `/{slug}/edit`).
#[must_use]
pub fn render_admin_editor(
    mode: &AdminEditorMode,
    form: &AdminEditorForm,
    csrf_token: &str,
    error: Option<&str>,
    origin: &str,
) -> String {
    let (heading, action_url, submit_label, is_create, is_about) = match mode {
        AdminEditorMode::Create => (
            "New Article",
            "/admin/articles".to_owned(),
            "Save Article",
            true,
            false,
        ),
        AdminEditorMode::Edit {
            existing_slug,
            existing_lang,
        } => (
            "Edit Article",
            format!(
                "/admin/articles/{existing_slug}?lang={}",
                existing_lang.code()
            ),
            "Save Changes",
            false,
            false,
        ),
        AdminEditorMode::About => (
            "Edit About Me",
            "/admin/about".to_owned(),
            "Save About Me",
            false,
            true,
        ),
    };

    let canonical = format!("{origin}{action_url}");
    let title = format!("{heading} — izenberk Studio");
    let meta = PageMeta {
        title: &title,
        description: "Notion and Obsidian inspired block & Markdown writing studio.",
        canonical_url: &canonical,
        og_type: "website",
        active_nav: NavSection::Admin,
        json_ld: None,
        noindex: true,
        lang: "en",
        alternates: Vec::new(),
    };

    render_document(&meta, |h| {
        if let Some(err) = error {
            h.raw("<div class=\"alert alert-error\" role=\"alert\">");
            h.text(err);
            h.raw("</div>\n");
        }

        h.raw("<form class=\"studio-shell\" id=\"article-editor-form\" method=\"post\" data-studio-mode=\"blocks\"");
        h.attr("action", &action_url);
        if is_create {
            h.raw(" data-autoslug=\"true\"");
        }
        h.raw(">\n");
        h.raw("  <input type=\"hidden\" id=\"editor-csrf\" name=\"csrf_token\"");
        h.attr("value", csrf_token);
        h.raw(">\n");

        // Top Sticky Studio Action Bar
        h.raw("  <div class=\"studio-bar\">\n");
        h.raw("    <div class=\"studio-bar-left\">\n");
        h.raw("      <a class=\"btn btn-ghost btn-xs mono\" href=\"/admin\">&larr; Studio</a>\n");
        h.raw(
            "      <span class=\"studio-stats mono\" id=\"studio-stats\">0 words · 1 min</span>\n",
        );
        h.raw("      <span class=\"studio-dirty-pill mono\" id=\"studio-dirty-pill\" hidden>Unsaved</span>\n");
        h.raw("    </div>\n");

        h.raw("    <div class=\"studio-mode-group mono\" role=\"tablist\" aria-label=\"Editor View Mode\">\n");
        h.raw("      <button type=\"button\" role=\"tab\" class=\"studio-mode-btn\" data-view-mode=\"blocks\" aria-selected=\"true\">Blocks</button>\n");
        h.raw("      <button type=\"button\" role=\"tab\" class=\"studio-mode-btn\" data-view-mode=\"markdown\" aria-selected=\"false\">Markdown</button>\n");
        h.raw("      <button type=\"button\" role=\"tab\" class=\"studio-mode-btn\" data-view-mode=\"split\" aria-selected=\"false\">Split</button>\n");
        h.raw("      <button type=\"button\" role=\"tab\" class=\"studio-mode-btn\" data-view-mode=\"preview\" aria-selected=\"false\">Preview</button>\n");
        h.raw("    </div>\n");

        h.raw("    <div class=\"studio-bar-right\">\n");
        if is_about {
            h.raw(
                "      <span class=\"status-pill status-live mono\">UNIQUE PAGE · /about</span>\n",
            );
        } else {
            h.raw("      <label class=\"publish-toggle mono\">\n");
            h.raw("        <input type=\"checkbox\" id=\"editor-published\" name=\"published\" value=\"true\"");
            if form.published {
                h.raw(" checked");
            }
            h.raw(">\n");
            h.raw("        <span>Publish</span>\n");
            h.raw("      </label>\n");
        }
        h.raw("      <button class=\"btn btn-primary btn-sm\" type=\"submit\" id=\"btn-studio-save\">");
        h.text(submit_label);
        h.raw("</button>\n");
        h.raw("    </div>\n");
        h.raw("  </div>\n");

        // Formatting & Quick Block Insert Ribbon
        h.raw("  <div class=\"studio-toolbar\" role=\"toolbar\" aria-label=\"Formatting and Block Actions\">\n");
        h.raw("    <div class=\"toolbar-group\">\n");
        h.raw("      <button type=\"button\" class=\"tb-btn mono\" data-fmt=\"bold\" title=\"Bold (Ctrl+B)\"><strong>B</strong></button>\n");
        h.raw("      <button type=\"button\" class=\"tb-btn mono\" data-fmt=\"italic\" title=\"Italic (Ctrl+I)\"><em>I</em></button>\n");
        h.raw("      <button type=\"button\" class=\"tb-btn mono\" data-fmt=\"code\" title=\"Inline Code (Ctrl+E)\">&lt;/&gt;</button>\n");
        h.raw("      <button type=\"button\" class=\"tb-btn mono\" data-fmt=\"link\" title=\"Link (Ctrl+K)\">Link</button>\n");
        h.raw("    </div>\n");
        h.raw("    <span class=\"tb-sep\" aria-hidden=\"true\"></span>\n");
        h.raw("    <div class=\"toolbar-group mono\">\n");
        h.raw("      <button type=\"button\" class=\"tb-btn\" data-insert-block=\"h1\">+ H1</button>\n");
        h.raw("      <button type=\"button\" class=\"tb-btn\" data-insert-block=\"h2\">+ H2</button>\n");
        h.raw("      <button type=\"button\" class=\"tb-btn\" data-insert-block=\"h3\">+ H3</button>\n");
        h.raw("      <button type=\"button\" class=\"tb-btn\" data-insert-block=\"code\">+ Code</button>\n");
        h.raw("      <button type=\"button\" class=\"tb-btn\" data-insert-block=\"quote\">+ Quote</button>\n");
        h.raw("      <button type=\"button\" class=\"tb-btn\" data-insert-block=\"ul\">+ List</button>\n");
        h.raw("      <button type=\"button\" class=\"tb-btn\" data-insert-block=\"table\">+ Table</button>\n");
        h.raw("      <button type=\"button\" class=\"tb-btn\" data-insert-block=\"hr\">+ Rule</button>\n");
        h.raw("    </div>\n");
        h.raw("    <span class=\"tb-hint mono\">Markdown: <code>#</code> <code>##</code> <code>###</code> <code>&gt;</code> <code>-</code> <code>1.</code> <code>```</code> · <code>/</code> menu · <code>Ctrl+S</code> save</span>\n");
        h.raw("  </div>\n");

        // Workspace Area (Document Canvas + Optional Live Preview)
        h.raw("  <div class=\"studio-workspace\">\n");
        h.raw("    <div class=\"studio-doc-col\">\n");

        // Notion-style Page Title & Summary directly on the canvas
        h.raw("      <div class=\"studio-page-head\">\n");
        h.raw("        <label class=\"sr-only\" for=\"editor-title\">Article Title</label>\n");
        h.raw("        <input class=\"studio-title-input\" id=\"editor-title\" type=\"text\" name=\"title\" maxlength=\"160\" required placeholder=\"Untitled Article\"");
        h.attr("value", &form.title);
        h.raw(">\n");
        h.raw("        <label class=\"sr-only\" for=\"editor-summary\">Article Summary</label>\n");
        h.raw("        <input class=\"studio-summary-input\" id=\"editor-summary\" type=\"text\" name=\"summary\" maxlength=\"320\" required placeholder=\"Add a concise one-line summary for article cards and SEO...\"");
        h.attr("value", &form.summary);
        h.raw(">\n");

        // Compact Collapsible Properties Drawer (article-only; hidden for unique About Me page)
        if !is_about {
            h.raw("        <details class=\"studio-props\"");
            if error.is_some() || is_create {
                h.raw(" open");
            }
            h.raw(">\n");
            h.raw("          <summary class=\"studio-props-summary mono\">Page Properties (Slug, Language, Tags, Lab Preset)</summary>\n");
            h.raw("          <div class=\"studio-props-grid\">\n");
            h.raw("            <label class=\"prop-row\">\n");
            h.raw("              <span class=\"prop-key mono\">slug</span>\n");
            h.raw("              <input class=\"prop-val mono\" id=\"editor-slug\" type=\"text\" name=\"slug\" maxlength=\"80\" required placeholder=\"my-rust-article\"");
            h.attr("value", &form.slug);
            h.raw(">\n");
            h.raw("            </label>\n");
            h.raw("            <label class=\"prop-row\">\n");
            h.raw("              <span class=\"prop-key mono\">lang</span>\n");
            h.raw(
                "              <select class=\"prop-val mono\" id=\"editor-lang\" name=\"lang\">\n",
            );
            h.raw("                <option value=\"en\"");
            if form.lang == ArticleLang::En {
                h.raw(" selected");
            }
            h.raw(">English (EN)</option>\n");
            h.raw("                <option value=\"th\"");
            if form.lang == ArticleLang::Th {
                h.raw(" selected");
            }
            h.raw(">Thai (ไทย)</option>\n");
            h.raw("              </select>\n");
            h.raw("            </label>\n");
            h.raw("            <label class=\"prop-row\">\n");
            h.raw("              <span class=\"prop-key mono\">tags</span>\n");
            h.raw("              <input class=\"prop-val mono\" type=\"text\" name=\"tags\" maxlength=\"260\" placeholder=\"rust, systems, tail-latency\"");
            h.attr("value", &form.tags_csv);
            h.raw(">\n");
            h.raw("            </label>\n");
            h.raw("            <label class=\"prop-row\">\n");
            h.raw("              <span class=\"prop-key mono\">lab_preset</span>\n");
            h.raw("              <input class=\"prop-val mono\" type=\"text\" name=\"lab_preset_url\" maxlength=\"256\" placeholder=\"/lab?mode=serialization_rkyv&amp;concurrency=16\"");
            h.attr("value", &form.lab_preset_url);
            h.raw(">\n");
            h.raw("            </label>\n");
            h.raw("          </div>\n");
            h.raw("        </details>\n");
        }
        h.raw("      </div>\n");

        // Block Canvas (hydrated by studio.js in Blocks / Split mode)
        h.raw("      <div class=\"studio-blocks-wrap\" id=\"studio-blocks-wrap\" hidden>\n");
        h.raw("        <div class=\"studio-blocks-list\" id=\"studio-blocks-list\"></div>\n");
        h.raw("        <button type=\"button\" class=\"studio-add-tail mono\" id=\"btn-add-tail-block\">+ Click to add block or type /</button>\n");
        h.raw("      </div>\n");

        // Canonical Markdown Textarea (always authoritative for form submit; visible in Markdown mode & zero-JS fallback)
        h.raw("      <div class=\"studio-raw-wrap\" id=\"studio-raw-wrap\">\n");
        h.raw("        <label class=\"sr-only\" for=\"editor-markdown\">Markdown Body</label>\n");
        h.raw("        <textarea class=\"studio-raw-textarea mono\" id=\"editor-markdown\" name=\"raw_markdown\" rows=\"20\" required placeholder=\"## Start writing in Markdown...\">");
        h.text(&form.raw_markdown);
        h.raw("</textarea>\n");
        h.raw("      </div>\n");

        h.raw("    </div>\n");

        // Auto-Updating Server-Sanitized Preview Pane (visible in Split & Preview modes)
        h.raw("    <section class=\"studio-preview-col\" id=\"studio-preview-col\" aria-label=\"Live Sanitized Preview\">\n");
        h.raw("      <div class=\"preview-head mono\">\n");
        h.raw("        <span>LIVE SANITIZED PREVIEW</span>\n");
        h.raw("        <span id=\"preview-status\" class=\"muted\">Auto-synced</span>\n");
        h.raw("      </div>\n");
        h.raw("      <div class=\"prose preview-body\" id=\"editor-preview-output\">\n");
        h.raw("        <p class=\"muted\">Start typing to preview your rendered article...</p>\n");
        h.raw("      </div>\n");
        h.raw("    </section>\n");
        h.raw("  </div>\n");

        // Floating Slash Command Menu (controlled by studio.js)
        h.raw("  <div class=\"slash-menu\" id=\"studio-slash-menu\" role=\"listbox\" aria-label=\"Insert Block Type\" hidden></div>\n");

        h.raw("</form>\n");
        h.raw("<script defer");
        h.attr("src", STUDIO_JS_PATH);
        h.raw("></script>\n");
    })
}

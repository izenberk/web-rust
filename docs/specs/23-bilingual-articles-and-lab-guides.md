# Technical Spec 23 — Bilingual (`EN` / `TH`) Article Versioning, Additive Seeding & Lab Guides

## 1. Metadata & Ownership Mode

- **Status:** `LOCKED` (approved under user-directed full-automation mode from frozen Brief 08)
- **Target Paths & Ownership Modes:**
  - `crates/content-store` — `agent-delegated`
  - `crates/web-ssr` — `agent-delegated`
  - `crates/server-control` — `agent-delegated`
  - `content/articles/` — `agent-delegated`
  - `web-ui/` — `agent-delegated`
- **Linked Requirements Brief:** `docs/briefs/08-bilingual-articles-and-lab-guides.md` (`FROZEN`)
- **Dependencies Added:** **None.** Zero additions to `Cargo.toml` or `web-ui/package.json` (`ADR-0001` preserved).

---

## 2. Scope & Explicit Non-Goals

- **In Scope:**
  1. `ArticleLang::{En, Th}` enum and composite `(slug, lang)` article identity in `crates/content-store` (`{slug}.md` for `En`, `{slug}.th.md` for `Th`), backward-compatible frontmatter (`lang: en|th`, defaulting to `En`), Thai-aware `reading_mins`, and safe additive `.seeded-manifest` seeding on `ContentStore::load_or_seed`.
  2. Bilingual SSR rendering in `crates/web-ssr`: dynamic `<html lang="...">`, `<link rel="alternate" hreflang="...">`, deduplicated `/articles` index cards with `EN · ไทย` badges and `?lang=en|th` + `?tag=...` filters, pure-HTML `EN | ไทย` switcher on article detail pages, bilingual `sitemap.xml`, and bilingual `/admin` dashboard & editor (`lang` selector + `+ Add ไทย` / `+ Add EN` shortcuts).
  3. Axum routes in `crates/server-control`: `GET /articles/{slug}/th`, `GET /articles/{slug}/en` (`308` to `/articles/{slug}` when `En` exists, else `404`), `?lang=en|th` query support on `/articles`, `/admin/articles/new`, `/admin/articles/{slug}/edit`, and `/admin/articles/{slug}/delete`.
  4. 8 published Lab Guide articles in `content/articles/` (`lab-01-load-arena`, `lab-02-sympathy-lab`, `lab-03-binary-wal`, `lab-04-raft-chaos`, each in `EN` and `TH`, with `lab_preset_url: /lab?tab=...`), plus Home page (`/`) featured Systems Lab card update and `/lab` guide links.
- **Explicit Non-Goals:** Translating site chrome, client-side JS locale persistence, or locales beyond `en` and `th`.

---

## 3. Public Contracts & Constants

### 3.1 `crates/content-store`

```rust
pub const MAX_SEEDED_MANIFEST_BYTES: usize = 16 * 1024; // 16 KiB hard read cap

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum ArticleLang {
    #[default]
    En,
    Th,
}

impl ArticleLang {
    pub const fn code(self) -> &'static str;        // "en" | "th"
    pub const fn badge_label(self) -> &'static str; // "EN" | "ไทย"
    pub fn parse(raw: &str) -> Option<Self>;        // case-insensitive "en" | "th"
    pub fn filename_for_slug(self, slug: &str) -> String; // "{slug}.md" | "{slug}.th.md"
    pub fn url_for_slug(self, slug: &str) -> String;      // "/articles/{slug}" | "/articles/{slug}/th"
}
```

- `ArticleDraftInput` & `ArticleRecord`: add `pub lang: ArticleLang`.
- `ContentError`: add `InvalidLang` (for untrusted/malformed `lang` input).
- `SiteCache` methods:
  - `find_published_article(&self, slug: &str) -> Option<&ArticleRecord>` — prefers `(slug, En)`, falls back to `(slug, Th)`.
  - `find_published_article_lang(&self, slug: &str, lang: ArticleLang) -> Option<&ArticleRecord>` — exact `(slug, lang)` published lookup.
  - `find_any_article(&self, slug: &str) -> Option<&ArticleRecord>` — prefers `(slug, En)`, falls back to `(slug, Th)`.
  - `find_any_article_lang(&self, slug: &str, lang: ArticleLang) -> Option<&ArticleRecord>` — exact `(slug, lang)` lookup (drafts + published).
  - `published_langs_for_slug(&self, slug: &str) -> (bool, bool)` — returns `(has_en, has_th)` across `published_articles`.
  - `all_langs_for_slug(&self, slug: &str) -> (bool, bool)` — returns `(has_en, has_th)` across `all_articles`.
  - `canonical_published_articles(&self, lang_filter: Option<ArticleLang>) -> Vec<&ArticleRecord>` — deduplicated per `slug` (`None` picks `En` if published else `Th`; `Some(l)` returns published articles with `a.lang == l`).
- `ContentStore` mutations:
  - `create_article(&self, input: ArticleDraftInput)` — uniqueness checked on `(slug, lang)`; writes `lang.filename_for_slug(&slug)`.
  - `update_article(&self, existing_slug: &str, input: ArticleDraftInput)` — delegates to `update_article_lang(existing_slug, input.lang, input)`.
  - `update_article_lang(&self, existing_slug: &str, existing_lang: ArticleLang, input: ArticleDraftInput)` — atomically updates `(existing_slug, existing_lang)` -> `(input.slug, input.lang)`, rejecting conflict if target `(slug, lang)` differs and already exists, removing old file only when `(existing_slug, existing_lang) != (input.slug, input.lang)`.
  - `delete_article(&self, slug: &str)` — delegates to `delete_article_lang(slug, ArticleLang::En)`.
  - `delete_article_lang(&self, slug: &str, lang: ArticleLang)` — removes only `lang.filename_for_slug(&slug)`.

### 3.2 Disk Filename Parsing & Additive `.seeded-manifest`

- Filename grammar in `load_articles_from_dir`:
  - Ignore dotfiles (`.seeded-manifest`, `.tmp-*`) and `_about.md`.
  - Files ending in `.th.md` parse `slug = stem` with expected `ArticleLang::Th`.
  - Files ending in `.md` (not `.th.md`) parse `slug = stem` with expected `ArticleLang::En`.
  - Both validate `slug` via `validate_slug`, verify frontmatter `slug == filename_slug`, and verify optional frontmatter `lang` (if present) matches filename language (mismatches are logged and skipped fail-closed).
- Additive `.seeded-manifest` in `ContentStore::load_or_seed`:
  - Stored at `data_dir/.seeded-manifest`, UTF-8 newline-separated `{slug}:{lang}` keys.
  - Legacy inaugural keys: `["arlog-v2-1-zero-knowledge-e2ee-ledger-sync:en", "dual-runtime-tail-latency:en", "local-first-ai-execution-ledger:en"]`.
  - If `.seeded-manifest` does not exist yet AND `dir_has_markdown_files(&data_dir)?` is `true` (an existing VPS upgrading from `<= v1.1.0`): mark those 3 legacy keys as already seeded in memory so any legacy article the owner previously deleted is **never** resurrected, while still seeding new built-in articles (`lab-01..04` EN & TH) whose target files do not exist on disk.
  - For each `(slug, lang, raw)` in `SEED_ARTICLES`: if `{slug}:{lang}` is not in manifest and target file does not exist on disk, write atomically; insert key into manifest.
  - Persist `.seeded-manifest` atomically whenever updated.

### 3.3 `crates/web-ssr` & `crates/server-control`

- `PageMeta`: add `pub lang: &'a str` and `pub alternates: Vec<(&'static str, String)>`.
  - Renders `<html lang="...">` and `<link rel="alternate" hreflang="..." href="...">` for each alternate.
- `render_articles_index(cache, active_tag, active_lang, origin)`:
  - Renders language filter pills (`All`, `EN`, `ไทย`) preserving `?tag=` and tag pills preserving `?lang=`.
  - Uses `cache.canonical_published_articles(active_lang)` so bilingual articles appear **once** with `EN · ไทย` badges.
- `render_article_detail(cache, article, origin)`:
  - Computes canonical URL: `/articles/{slug}` for `En` (or Thai-only fallback served at `/articles/{slug}`? Specifically, `article.lang.url_for_slug(&article.slug)` if `has_en`, else `/articles/{slug}` for Thai-only so canonical always matches the served URL!).
  - When both `En` and `Th` are published for `article.slug`, emits `hreflang="en"`, `hreflang="th"`, `hreflang="x-default"` (`en`), and renders a pure-HTML **`EN | ไทย`** switcher pill in `.article-head`.
- `render_sitemap_xml`: emits `/articles/{slug}` for every published `En` (or Thai-only) article AND `/articles/{slug}/th` for every published `Th` article when `En` is also published.
- `render_rss_xml`: emits `cache.canonical_published_articles(None)` (1 canonical RSS item per published slug).
- `render_home`: updates featured Systems Lab Bento card to showcase all 4 live labs (`01 Load Arena`, `02 Sympathy Lab`, `03 Binary WAL`, `04 Raft Chaos`) with deep-link chips (`/lab?tab=load`, `/lab?tab=sympathy`, `/lab?tab=wal`, `/lab?tab=raft`) and deduplicated `cache.canonical_published_articles(None)` for Latest Writing.
- `render_admin_dashboard` & `render_admin_editor`:
  - Dashboard rows show language pill (`EN` / `ไทย`), language-scoped `Edit` / `View` / `Delete` links (`?lang=en|th`), and `+ Add ไทย` / `+ Add EN` shortcut when the sibling translation does not exist yet.
  - Editor form includes `<select name="lang">` (`en` / `th`) and preserves `existing_lang` on edit (`POST /admin/articles/{slug}?lang=...`).
- `web-ui/index.html`:
  - Update `<meta name="description">`, OpenGraph, and Twitter descriptions to cover all 4 live labs.
  - Add clean non-blocking `Guide (EN / ไทย) ↗` links in each of the 4 lab panels pointing to `/articles/lab-01-load-arena`, `/articles/lab-02-sympathy-lab`, `/articles/lab-03-binary-wal`, `/articles/lab-04-raft-chaos` (plus `/th`).

---

## 4. Failure & Safety Matrix

| Adversarial Input / Fault | Detection Mechanism | Required Behavior | Max Resource Impact |
| :--- | :--- | :--- | :--- |
| Arbitrary `lang` query/form value (e.g., `../../etc`, `fr`) | `ArticleLang::parse` strict allowlist (`en` \| `th`) | Public `?lang=` ignores invalid value (falls back to `All`); `/admin` POST returns `400 Bad Request` | `0 B` disk write |
| Crafted `.th.md` file with mismatched `lang: en` frontmatter | `load_articles_from_dir` cross-check | Log warning and skip file fail-closed; server stays online | Bounded `MAX_ARTICLE_FILE_BYTES` |
| Oversized or corrupt `.seeded-manifest` (`> 16 KiB`) | Length check before parsing | Log warning, treat as empty/existing-files-only without crashing boot | `<= 16 KiB` read cap |
| Owner deletes a seeded article in `/admin` and server restarts | `.seeded-manifest` retains `{slug}:{lang}` key | Article stays deleted; never resurrected | `O(1)` set lookup |
| Owner edits a seeded article in `/admin` and server upgrades | Target file exists on disk + key in `.seeded-manifest` | Owner edits preserved intact; never overwritten | `0` overwrites |
| Slug rename collision into existing `(target_slug, target_lang)` | Composite `(slug, lang)` uniqueness check | Reject with `SlugAlreadyExists`; leave existing files untouched | `0` data loss |
| XSS in Thai title, summary, or Markdown body | `HtmlBuf::text` escaping + `ammonia` sanitizer + strict CSP | Escaped / stripped cleanly | Zero XSS |
| Editorial pages leaking `/lab` telemetry HUD or WS scripts | Separate `web-ssr` layout (`EDITORIAL_CSP`) | Zero HUD/WS/chart scripts on `/`, `/articles*`, `/tools*`, `/about` | `< 25 KiB` HTML |

---

## 5. Falsifiable Acceptance Oracles

1. **Bilingual Store Round-Trip & Isolation (`content-store`):** Creating `(slug, En)` and `(slug, Th)` persists `{slug}.md` and `{slug}.th.md`, updates/deletes each independently without touching the sibling, and deduplicates `canonical_published_articles(None)` to 1 entry while reporting `published_langs_for_slug == (true, true)`.
2. **Additive `.seeded-manifest` Upgrade Oracle (`content-store`):** Booting `ContentStore::load_or_seed` on a pre-populated legacy directory (with 1 edited legacy file and 1 deleted legacy file, no `.seeded-manifest`) preserves the edited file, does NOT resurrect the deleted legacy file, and automatically seeds all 8 new Lab Guide files (`4` EN + `4` TH); deleting a newly seeded Lab Guide and rebooting keeps it deleted.
3. **Thai Reading Time & Heading ID Oracle (`content-store`):** Compiling a ~1,500-character Thai Markdown article with Thai headings yields `reading_mins >= 2` and valid ASCII deduplicated heading `id`s passing `ammonia`.
4. **Public Bilingual Routing, Switcher & SEO Oracle (`web-ssr` + `server-control`):**
   - `GET /articles` renders 1 card per bilingual slug with `EN · ไทย` badge; `GET /articles?lang=th` renders Thai cards linking to `/articles/{slug}/th`.
   - `GET /articles/lab-04-raft-chaos` returns `200` with `<html lang="en">`, `hreflang="th"`, and `ไทย` toggle link.
   - `GET /articles/lab-04-raft-chaos/th` returns `200` with `<html lang="th">`, `hreflang="en"`, and `EN` toggle link.
   - `GET /articles/lab-04-raft-chaos/en` returns `308` to `/articles/lab-04-raft-chaos`.
   - `GET /articles/dual-runtime-tail-latency/th` (no Thai translation) returns `404`.
   - `GET /sitemap.xml` includes both `/articles/lab-04-raft-chaos` and `/articles/lab-04-raft-chaos/th`.
5. **Owner Admin Bilingual Lifecycle Oracle (`server-control`):** Authenticated owner creates a Thai translation for an existing English slug via `/admin/articles`, edits it via `/admin/articles/{slug}/edit?lang=th`, verifies live `/articles/{slug}/th` updates while `/articles/{slug}` stays unchanged, and deletes `?lang=th` leaving English intact.
6. **Home & `/lab` UI Sync + Editorial Isolation Oracle:** `GET /` showcases all 4 live labs (`Load Arena`, `Sympathy Lab`, `Binary WAL`, `Raft Chaos`) with zero HUD/WS markup; `GET /lab` includes guide links to the 4 lab articles.
7. **Quality Gate Oracle:** `./scripts/quality-gates.sh` exits `0` cleanly (verified via `arlog_run_proof`).

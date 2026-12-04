# Spec 09: `izenberk.com` Platform Redesign, Owner Article Studio & Isolated `/lab`

## 1. Metadata & Ownership Mode
- **Target Paths:** `crates/content-store`, `crates/web-ssr`, `crates/server-control`, `web-ui/`, `content/`
- **Status:** `LOCKED` (user-delegated full automation for local dev review; release deferred)
- **Owner Mode:** `agent-delegated`
- **Linked Requirements Brief:** [04-platform-redesign.md](../briefs/04-platform-redesign.md)
- **Approved New Workspace Dependencies:**
  - `arc-swap = "1"` (lock-free `SiteCache` reads)
  - `pulldown-cmark = { version = "0.13", default-features = false, features = ["html"] }` (CommonMark + tables/footnotes/strikethrough/tasklists)
  - `ammonia = "4"` (strict allowlist HTML5 sanitizer)
  - `hmac = "0.12"`, `sha2 = "0.10"`, `subtle = "2"` (constant-time admin token verification & HMAC-SHA256 stateless CSRF tokens — 100% pure Rust, zero OpenSSL)
  - `axum` feature addition: `form` (for `application/x-www-form-urlencoded` admin article submissions, bounded by `DefaultBodyLimit`)
- **Explicitly Not Added (Pure-Rust Musl & ADR-0001 Hygiene):** Zero C libraries (`rusqlite`, `oniguruma`), zero Tailwind/frontend runtime deps, zero proc-macro template engines that conflict with `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]`.

## 2. Scope & Explicit Non-Goals
- **In Scope:**
  1. `crates/content-store`: Atomic VPS disk Markdown store (`/opt/mission-control/data/articles/*.md`, configurable via `CONTENT_DATA_DIR`), initial empty-dir seeding from embedded `content/articles/`, pure-Rust frontmatter serializer/parser, deterministic classed syntax highlighter (`hl-*` classes), `ammonia` HTML sanitizer producing a `SanitizedHtml` newtype, TOC/reading-time extractor, and `ArcSwap<SiteCache>` snapshot store.
  2. `crates/web-ssr`: Auto-escaping `HtmlWriter` (only `SanitizedHtml` bypasses text escaping), handcrafted Precision Engineering Editorial CSS (`editorial.css` + `syntax.css` + `@view-transition`), tiny external `< 3 KiB` `editorial.js` (DBeaver-style OS-aware download hero swapper, clipboard copy buttons, live `/admin/articles/preview` hook), SSR views for `/`, `/articles`, `/articles/{slug}`, `/tools`, `/tools/{slug}` (including DBeaver-style `/tools/arlog` download hero + variations grid), `/about`, `/admin/articles*`, `/robots.txt`, `/sitemap.xml`, and `/rss.xml`.
  3. `web-ui/` (`/lab` isolation): Move Mission Control UI (10 Hz Runtime HUD top bar, Load Arena, Trace Drawer) cleanly onto `/lab` with a shared top site nav back to `/`, `/articles`, `/tools`, `/about`, a deterministic pre-populated `Slot A` baseline benchmark snapshot in HTML + initial store state (zero `--` in `Slot A`), and validated URL preset query parsing (`?mode=&concurrency=&duration_ms=&payload_bytes=`).
  4. `crates/server-control`: Route table serving all editorial SSR routes, `/lab`, `/ws`, `/health`, `/healthz`, `/downloads/*`, `/assets/*`, `/admin/articles*` behind defense-in-depth auth + HMAC CSRF (`404` when unconfigured), `308 Permanent Redirect` from `/arlog` and `/docs*` to `/tools*`, and route-scoped strict CSP headers.
- **Explicit Non-Goals:** Image upload endpoints, SQLite/Notion sync, Tailwind CSS, Phase 2/3 lab modules, git push / GitHub Release tagging.

## 3. Public Contracts & Constants

### 3.1 `crates/content-store` Hard Bounds
- `MAX_ARTICLES: usize = 500`
- `MAX_ARTICLE_MARKDOWN_BYTES: usize = 262_144` (`256 KiB`)
- `MAX_ARTICLE_FILE_BYTES: usize = 307_200` (`300 KiB` total including frontmatter)
- `MAX_ADMIN_FORM_BYTES: usize = 307_200` (`300 KiB`)
- `MAX_SLUG_BYTES: usize = 80` (strict `^[a-z0-9]+(?:-[a-z0-9]+)*$`)
- `MAX_TITLE_CHARS: usize = 160`
- `MAX_SUMMARY_CHARS: usize = 320`
- `MAX_TAGS_PER_ARTICLE: usize = 8`
- `MAX_TAG_CHARS: usize = 32` (`^[a-z0-9][a-z0-9-]*$`)
- `MAX_LAB_PRESET_URL_BYTES: usize = 256` (must start with `/lab` and contain no control chars/quotes)
- `MAX_TOC_HEADINGS: usize = 64`

### 3.2 `crates/content-store` Core Types & API
- `SanitizedHtml(String)` — opaque newtype constructed **only** via `compile_markdown_to_sanitized_html()`; exposes `as_str(&self) -> &str`.
- `TocHeading { id: String, text: String, level: u8 }`
- `ArticleDraftInput { slug, title, summary, tags, lab_preset_url, published, raw_markdown }`
- `ArticleRecord { slug, title, summary, tags, lab_preset_url, published, published_at, updated_at, reading_mins, raw_markdown, compiled_html: SanitizedHtml, toc: Vec<TocHeading> }`
- `ToolRecord { slug, category, name, tagline, version, summary, install_snippet, compiled_html: SanitizedHtml, toc: Vec<TocHeading>, sort_order }`
- `AboutRecord { title, summary, compiled_html: SanitizedHtml }`
- `SiteCache { published_articles: Vec<ArticleRecord>, all_articles: Vec<ArticleRecord>, tools: Vec<ToolRecord>, about: AboutRecord, all_tags: Vec<String>, generated_at_iso: String }`
- `ContentError` enum (`InvalidSlug`, `InvalidTitle`, `InvalidSummary`, `TooManyTags`, `InvalidTag`, `InvalidPresetUrl`, `PayloadTooLarge`, `ArticleLimitReached`, `SlugAlreadyExists`, `ArticleNotFound`, `IoFailure`, `ParseFailure`).
- `ContentStore`:
  - `load_or_seed(data_dir: PathBuf) -> Result<Self, ContentError>` (seeds inaugural embedded article only if `data_dir` has zero `.md` files; skips any corrupt `.md` file on disk with `tracing::error!` rather than aborting boot).
  - `snapshot(&self) -> Arc<SiteCache>` (lock-free `ArcSwap::load_full`).
  - `preview_markdown(&self, raw_markdown: &str) -> Result<(SanitizedHtml, Vec<TocHeading>, u16), ContentError>`.
  - `create_article(&self, input: ArticleDraftInput) -> Result<ArticleRecord, ContentError>` (serialized under writer mutex).
  - `update_article(&self, existing_slug: &str, input: ArticleDraftInput) -> Result<ArticleRecord, ContentError>`.
  - `delete_article(&self, slug: &str) -> Result<(), ContentError>`.

### 3.3 Admin Auth & CSRF (`crates/server-control/src/admin_auth.rs`)
- Environment variables (all optional; if `ADMIN_AUTH_TOKEN` is absent or empty, `/admin/*` is **disabled** and returns `404 Not Found`):
  - `ADMIN_AUTH_TOKEN`: required (`>= 24` chars in production, validated non-empty) secret used for constant-time auth verification AND as the HMAC-SHA256 key for stateless CSRF tokens.
  - `CF_ACCESS_TEAM_EMAIL`: optional expected `Cf-Access-Authenticated-User-Email` header value (enforced strictly when peer comes from `TRUSTED_PROXIES` and this env var is set; supports Cloudflare Access edge SSO + app-side identity check).
- Auth verification on `/admin/*`:
  1. If `AdminAuthConfig` is `None` -> `404 Not Found`.
  2. If `CF_ACCESS_TEAM_EMAIL` is set -> require matching `Cf-Access-Authenticated-User-Email` header (case-insensitive) AND presence of non-empty `Cf-Access-Jwt-Assertion` header (fail closed `401` if missing/mismatched).
  3. Require valid owner session cookie (`izenberk_admin`, `HttpOnly; SameSite=Strict; Path=/admin`, `Secure` when `X-Forwarded-Proto: https`) signed via HMAC-SHA256 over `ADMIN_AUTH_TOKEN`, OR `Authorization: Bearer <ADMIN_AUTH_TOKEN>` (constant-time `subtle::ConstantTimeEq`). Unauthenticated `GET /admin/*` renders a minimal sign-in form at `/admin/login` (strictly behind Cloudflare Access in prod; returns `401` on `POST` APIs).
  4. Every mutating `POST /admin/articles*` requires a valid HMAC-SHA256 CSRF token matching the active session/request (`403 Forbidden` on mismatch).

## 4. Execution Mechanics & Route Semantics

### 4.1 Atomic Disk Write Protocol
1. Acquire writer `Mutex`.
2. Validate all fields against Section 3.1 bounds before allocating output buffers.
3. Compile Markdown -> classed HTML (`hl-*`) -> `ammonia` sanitization -> build complete candidate `SiteCache` in memory.
4. Serialize canonical frontmatter + Markdown (`<= MAX_ARTICLE_FILE_BYTES`).
5. Write to `{data_dir}/.{slug}.tmp.{pid}`, call `file.sync_all()`, `std::fs::rename(tmp, final_path)`, and `fsync` parent dir.
6. Atomically call `ArcSwap::store(Arc::new(candidate_cache))`.

### 4.2 Route-Scoped Security Headers
- **Public Editorial (`/`, `/articles*`, `/tools*`, `/about`, `/robots.txt`, `/sitemap.xml`, `/rss.xml`, `308` redirects):**
  - `Content-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'self'; frame-ancestors 'none'; form-action 'none'`
- **Systems Lab (`/lab`):**
  - `Content-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self' ws: wss:; object-src 'none'; base-uri 'self'; frame-ancestors 'none'; form-action 'none'`
- **Owner Admin (`/admin/*`):**
  - `Content-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'self'; frame-ancestors 'none'; form-action 'self'`
  - Plus `Cache-Control: no-store` and `X-Robots-Tag: noindex, nofollow`.
- **Global on every response:** `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: strict-origin-when-cross-origin`, `Permissions-Policy: camera=(), microphone=(), geolocation=(), payment=()`.

### 4.3 DBeaver-Style Download Hero (`/tools/arlog`)
- SSR renders a prominent instant-download CTA defaulting to `arlog-v1.1.2-linux-x86_64-bundle.tar.gz` (`1.58 MiB`) + copyable verified `install.sh` one-liner + clean **All Platforms & Variations** grid below (`Linux x86_64 Full Bundle`, `Portable Agent Skills (macOS / Windows / Any OS)`, `install.sh` CLI Auto-Installer, plus compact `SHA256SUMS` & `manifest.json` links).
- External `editorial.js` (`script-src 'self'`) reads `navigator.userAgentData` / `navigator.userAgent` and matches against `data-platform` entries embedded on the variations cards—updating only the hero button's `href`, label, badge, and detected OS subtitle with zero extra network calls and clean zero-JS fallback.

### 4.4 Legacy Redirects & Preserved Endpoints
- `GET /arlog`, `/arlog/` -> `308 Permanent Redirect` to `/tools/arlog`
- `GET /docs`, `/docs/` -> `308 Permanent Redirect` to `/tools`
- `GET /docs/arlog` -> `308 Permanent Redirect` to `/tools/arlog`
- `GET /docs/skills` -> `308 Permanent Redirect` to `/tools/agent-skills`
- `GET /docs/mission-control` -> `308 Permanent Redirect` to `/tools/mission-control`
- Preserved unchanged: `GET /health`, `GET /healthz`, `GET /ws`, `GET /downloads/{file}` (all `arlog` v1.1.2 + global skills bundles & checksums).

## 5. Failure & Safety Matrix
| Adversarial Input / Fault | Detection Mechanism | Required Behavior | Max Resource Impact |
| :--- | :--- | :--- | :--- |
| XSS in Markdown (`<script>`, `javascript:`, `onerror=`, `style=`) | `ammonia` HTML5 allowlist pass | Strip disallowed tags/attrs/schemes completely while keeping `hl-*` span classes | `<= 2x` input size |
| Slug traversal (`../etc/passwd`, `A/B`, `.hidden`) | `validate_slug` regex/byte check before any `Path::join` | Return `ContentError::InvalidSlug` (`400`); zero filesystem touch | `0 B` disk |
| Oversized Markdown (`> 256 KiB`) or form (`> 300 KiB`) | `DefaultBodyLimit` + length check before compile | Reject `413`/`400`; live `SiteCache` untouched | `<= 300 KiB` |
| Corrupt `.md` file on VPS disk at startup | Frontmatter parse failure during `load_or_seed` | Log `tracing::error!`, skip corrupt file, continue booting cleanly | `<= 300 KiB` read |
| Unconfigured `ADMIN_AUTH_TOKEN` | `Option<AdminAuthConfig>::None` | Every `/admin/*` route returns `404 Not Found` | `0 B` alloc |
| Missing/invalid admin auth or CSRF token | Constant-time HMAC / token check | Return `401` / `403` (or `/admin/login` on `GET`); zero state mutation | `0 B` disk |
| Public GET for unpublished draft slug | Lookup against `published_articles` only | Return `404 Not Found`; excluded from `/`, `/articles`, `/sitemap.xml`, `/rss.xml` | `0 B` leak |
| Invalid `/lab?mode=evil&concurrency=9999` | Client preset validator reusing protocol bounds | Ignore/clamp invalid fields safely + show non-blocking UI notice | `0` invalid WS frames |

## 6. Falsifiable Acceptance Oracles
1. **Oracle 1 (Sanitization & Syntax Highlighting):** Feeding `<script>alert(1)</script>`, `[x](javascript:alert(1))`, `<img src=x onerror=alert(1)>`, and `<span style="color:red">` alongside a fenced `rust` code block into `content-store` produces zero script/event/inline-style output while preserving `<pre class="code-block">` and `<span class="hl-kw">`.
2. **Oracle 2 (Atomic Persistence & Restart Durability):** Creating, editing, publishing, and deleting an article via `ContentStore` persists `.md` files in `data_dir`, reloads identically in a fresh `ContentStore::load_or_seed` instance, leaves no stray `.tmp.*` files, and never overwrites existing articles on subsequent seeds.
3. **Oracle 3 (Corrupt File Resilience):** Placing a malformed `.md` file alongside valid `.md` files in `data_dir` boots cleanly with all valid articles served and the malformed file skipped.
4. **Oracle 4 (Draft Isolation):** A saved draft (`published: false`) is visible in `all_articles` and `/admin/articles`, returns `404` on `GET /articles/{slug}`, and is absent from `/`, `/articles`, `/sitemap.xml`, and `/rss.xml`.
5. **Oracle 5 (Strict `/lab` Isolation & SEO):** `GET /`, `/articles`, `/articles/{slug}`, `/tools`, `/tools/arlog`, `/about` return `200`, valid `<title>`, `<link rel="canonical">`, `og:title`, `og:description`, editorial CSP (`connect-src 'self'`, `form-action 'none'`), and **zero** Runtime HUD / Trace Drawer / `/ws` markup.
6. **Oracle 6 (`/lab` Baseline & Presets):** `GET /lab` returns `200` with Lab CSP (`connect-src 'self' ws: wss:`), pre-populated `Slot A` baseline throughput/latency metrics (zero `--` in `Slot A`), shared top nav links, and `/ws` compatibility.
7. **Oracle 7 (DBeaver Download Hero & Legacy Redirects):** `GET /tools/arlog` renders instant download CTA + all variations + `/downloads/*` links; `GET /arlog` and `/docs/*` return `308` to `/tools/*`; `GET /downloads/manifest.json` and `/health` return `200`.
8. **Oracle 8 (Admin Auth Fail-Closed & CSRF):** Without `ADMIN_AUTH_TOKEN`, all `/admin/*` routes return `404`. With `ADMIN_AUTH_TOKEN` set, unauthenticated `POST` returns `401`, invalid CSRF returns `403`, and authenticated `POST` with valid CSRF creates/updates/deletes an article and immediately reflects on `GET /articles/{slug}`.

# `izenberk.com` Platform Redesign — Architecture & Implementation Blueprint

> **Status:** Aligned with repository architecture (`AGENTS.md`, `ADR-0001`, `docs/DEPLOY_SPEC.md`, `docs/BLUEPRINT.md`) and settled user decisions.
> **Next Step:** Freeze `docs/briefs/04-platform-redesign.md` via `req-analyzer`, then decompose into `LOCKED` slice specs under `docs/specs/`.

## 1. Executive Summary & System Objectives

This blueprint specifies the architecture for evolving `izenberk.com` from a single-page telemetry console into a cohesive, multi-section engineering platform, interactive systems laboratory, and owner-authenticated Markdown publishing studio—compiled and deployed as a **single static `x86_64-unknown-linux-musl` Rust 2024 binary** via the existing pull-only GitHub Releases + `cloudflared` pipeline.

### Core Functional Pillars
1. **Home (`/`)**: Clean, distraction-free editorial landing page introducing Korn-aphichit Ngaopan, featuring a concise identity hero, Bento showcase linking into the Systems Lab, flagship `arlog` tooling, Agent Skills, and latest engineering stories. **No telemetry bars, live polling, trace drawers, or WebSocket connections.**
2. **Systems Lab (`/lab`)**: Dedicated, full-viewport interactive instrument console isolating **all** systems-engineering telemetry and benchmarking: the Always-On `10 Hz` Runtime HUD (top system bar), `/ws` WebSocket stream, Load Arena (and future Phase 2/3 modules), and Live Trace Drawer.
3. **Articles (`/articles`, `/articles/{slug}`)**: Distraction-free storytelling and deep-dive systems writing stored as atomic Markdown files on VPS disk (`/opt/mission-control/data/articles/*.md`, seeded from Git on first boot), pre-compiled into sanitized, server-highlighted HTML, and served lock-free from RAM (`ArcSwap<SiteCache>`).
4. **Private Article Studio (`/admin/articles`)**: Owner-only web Markdown editor for creating, editing, previewing, drafting, publishing/unpublishing, and deleting articles directly on the website—strictly gated by **Cloudflare Access + app-side verification**.
5. **Tools & Env (`/tools`, `/tools/{slug}`)**: Git-tracked hub showcasing **`arlog` v1.1.2** (flagship local-first BLAKE3 hash-chained AI execution ledger with verified `/downloads/*` static bundles), **Global Agent Skills** (`arlog-ops`, `req-analyzer`, `jit-spec`, `spec-implement`, `redteam-review`, `session-handoff`), **MCP Servers**, and the production Linux/Rust/AI engineering environment (`My Env`).
6. **About (`/about`)**: Git-tracked personal engineering narrative, systems philosophy, architecture timeline, and verified external profiles.

### Key Architectural Principles
* **Strict UX & Network Isolation for `/lab`**: Every live telemetry surface—the top Runtime HUD bar, sparklines, `/ws` WebSocket client, benchmark controls, and bottom Live Trace Drawer—lives **exclusively on `/lab`**. Editorial routes (`/`, `/articles*`, `/tools*`, `/about`) ship minimal semantic navigation + pure SSR HTML + handcrafted CSS (`< 25 KiB` HTML/CSS payload, zero chart JS, zero background polling).
* **Pure-Rust Atomic Disk Persistence (Zero SQLite/C Friction)**: Articles authored on `/admin/articles` persist as plain UTF-8 `.md` files with structured frontmatter inside `/opt/mission-control/data/articles/` via temp-file + `fsync` + atomic `rename`. This keeps the `x86_64-unknown-linux-musl` binary 100% pure Rust, survives `deploy-pull.sh` binary swaps cleanly, and makes backups trivial.
* **Single Static Binary & Existing Ops Compatibility**: Preserves the existing `x86_64-unknown-linux-musl` GitHub Releases pull model (`ops/scripts/deploy-pull.sh`), `/opt/mission-control/app`, `ops/systemd/mission-control.service.template`, Cloudflare Tunnel (`cloudflared`) ingress, `/health` & `/healthz`, `/ws`, and `/downloads/*` SHA-256 verified bundles.
* **Zero Runtime JS Dependencies (`ADR-0001`)**: Continues handcrafted CSS with Precision Engineering Editorial tokens and native CSS `@view-transition`—no Tailwind build pipeline, no JS UI frameworks, and no client-side syntax highlighter.
* **Strict Workload Isolation**: Benchmark saturation in `rt-workload` on `/lab` must never degrade SSR content latency (`p99 < 5 ms` target on editorial routes under active Load Arena runs).
* **Crawler & Zero-JS Resilience**: All editorial routes are pure SSR HTML with canonical URLs, OpenGraph, JSON-LD, `robots.txt`, `sitemap.xml`, and `rss.xml`. `/lab` embeds a concrete pre-populated `Slot A` baseline benchmark snapshot in its initial HTML so crawlers and WebSocket-blocked browsers see real data instead of `--` placeholders.
* **Fail-Closed Security**: Defense-in-depth auth on `/admin/*` (Cloudflare Access + app-side verification; disabled/fail-closed if unconfigured), route-scoped strict `Content-Security-Policy` (`style-src 'self'`, `script-src 'self'`, zero inline styles/scripts), allowlist HTML sanitization (`ammonia`), strict slug validation, proxy-aware IP extraction via `TRUSTED_PROXIES`, and `systemd` cgroup/filesystem sandboxing.

---

## 2. Engineering & Governance Guardrails

All work implementing this blueprint follows repository contracts in `AGENTS.md`:

1. **Brief -> Locked Spec -> Implement -> Red-Team**: Settle requirements in `docs/briefs/04-platform-redesign.md` first, write falsifiable slice specs in `docs/specs/` (approving any new crates or `Cargo.toml` dependencies explicitly), implement strictly from `LOCKED` specs, and audit with `redteam-review`.
2. **Contract-First Shared Schemas**: Define shared DTOs, presets, and wire contracts in `crates/protocol-schema` before dependent crates.
3. **Zero Runtime Panics**: Maintain `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing))]` across all production crates.
4. **Preserve Working Lab & Bundle Oracles**: Keep existing Phase 1 (`telemetry-alloc`, `lab-loadtest`, `protocol-schema`, `server-control` WS/queue engine) and Slice 07 (`scripts/package-arlog-bundle.sh --verify`) guarantees intact.
5. **OS-Verified Proofs (`arlog`)**: Verify every completed slice via `arlog_run_proof` and `./scripts/quality-gates.sh`.

---

## 3. Runtime Topology & Resource Budget (2 vCPU / 4 GiB RAM / 60 GiB SSD)

### 3.1 Dual Tokio Runtime & Existing Cloudflare Tunnel Ingress

```text
+-----------------------------------------------------------------------------------+
|                        Linux VPS (2 vCPU, 4 GiB RAM, 60 GiB SSD)                  |
|                                                                                   |
|  [Cloudflare Edge (TLS 1.3, HTTP/2, HTTP/3, Brotli/Zstd, Cloudflare Access)]      |
|         |                                                                         |
|         v  (outbound tunnel only; UFW allows SSH 22/tcp only)                     |
|  [cloudflared -> http://127.0.0.1:<APP_PORT>]                                     |
|         |                                                                         |
|         v                                                                         |
|  +-----------------------------------------------------------------------------+  |
|  | Single Static Binary: /opt/mission-control/app (musl + TrackingAllocator)   |  |
|  |                                                                             |  |
|  |  +-----------------------------------+   +-------------------------------+  |  |
|  |  | rt-control (1-2 Workers)          |   | rt-workload (1 Worker + 1     |  |  |
|  |  |-----------------------------------|   | blocking coordinator)         |  |  |
|  |  | - Axum SSR Router (/, /articles,  |   |-------------------------------|  |  |
|  |  |   /tools, /about, /lab, /health,  |   | - Module 01: Load Arena       |  |  |
|  |  |   /sitemap.xml, /rss.xml)         |   |   (Mutex/RwLock/Atomics,      |  |  |
|  |  | - /admin/articles (Owner Studio)  |<->|    serde_json vs rkyv)        |  |  |
|  |  | - ArcSwap<SiteCache> RAM Reader   |mpsc - Future Phase 2/3 Modules:   |  |  |
|  |  | - Embedded /assets/* & /downloads |   |   Sympathy, Binary WAL, Raft  |  |  |
|  |  | - /ws 10 Hz HUD Broadcast (/lab)  |   |                               |  |  |
|  |  +-----------------------------------+   +-------------------------------+  |  |
|  +-----------------------------------------------------------------------------+  |
|         | (serialized atomic writes on /admin/articles save/delete)               |
|         v                                                                         |
|  [/opt/mission-control/data/articles/{slug}.md]  (survives binary upgrades)       |
+-----------------------------------------------------------------------------------+
```

* **Control vs. Workload Separation**: Preserves `DualRuntime` (`rt-control` for HTTP SSR, admin mutations, embedded assets/downloads, and `/ws` fanout; `rt-workload` for isolated benchmark execution via bounded `mpsc` dispatch with a `1`-active-job cap and `5 s` hard timeout).
* **Core Affinity Note**: `lab-loadtest` spawns `std::thread` contention workers (`WORKLOAD_MAX_THREADS`) to measure real multi-core lock contention. Do **not** blindly pin all contention threads onto a single vCPU (which turns cross-core cache-line contention into single-core time-slicing).
* **Filesystem Isolation**: `/opt/mission-control/data/articles/` lives inside the existing `ReadWritePaths=/opt/mission-control` boundary in `ops/systemd/mission-control.service.template`, requiring zero loosening of systemd sandboxing.

### 3.2 Memory & Disk Budget (Preserving Hardened Cgroup Bounds)

| Component | Target / Ceiling | Enforcement Mechanism |
|---|---|---|
| OS + `cloudflared` | ~256 MiB | Host baseline |
| `rt-control` + `ArcSwap<SiteCache>` + Embedded Assets | <= 48 MiB | Pre-rendered HTML cache + embedded `/downloads/*` (`<= 4 MiB` cap) |
| `TrackingAllocator` + Pre-allocated `LoadArena` | Bounded fixed arena | Compile-time arena size caps in `lab-loadtest`; lock-free atomic telemetry in `telemetry-alloc` |
| Process Idle `VmRSS` Target | `< 80 MiB` | Compact syntax highlighting footprint; bounded article count & sizes |
| Process Cgroup Soft / Hard Limits | `MemoryHigh=512M`, `MemoryMax=1G` | Existing `ops/systemd/mission-control.service.template` |
| VPS Article Disk Storage | `/opt/mission-control/data/articles/` | Hard cap on max articles and max Markdown size per article |

---

## 4. Cargo Workspace & Crate Architecture

Keep the existing workspace layout and extend it cleanly with single-responsibility crates (each added to `AGENTS.md` when specced):

```text
web-rust/
├── Cargo.toml                      # Workspace root (edition = "2024")
├── content/                        # Git-tracked embedded content & initial article seeds
│   ├── articles/                   # Inaugural seed article(s) (*.md) copied on empty data dir
│   ├── tools/                      # Tool & Env specs (arlog.md, agent-skills.md, mcp.md, my-env.md)
│   ├── about.md                    # Personal engineering narrative
│   └── media/                      # Self-hosted static diagrams/images (webp/png/svg)
├── crates/
│   ├── protocol-schema/            # Shared wire types, Lab presets, Editorial DTOs
│   ├── telemetry-alloc/            # Existing GlobalAlloc wrapper & zero-alloc /proc VmRSS reader
│   ├── lab-loadtest/               # Existing Module 01 Load Arena + deterministic baseline snapshot
│   ├── content-store/              # Atomic Markdown store, pulldown-cmark -> classed syntect -> ammonia, ArcSwap<SiteCache>
│   ├── web-ssr/                    # Askama templates (public + /admin/articles), SEO/OG/JSON-LD/Sitemap/RSS, CSS
│   └── server-control/             # Binary entrypoint: DualRuntime, Axum router, admin auth/CSRF, CSP, /ws
├── web-ui/                         # Existing zero-dep TypeScript + HiDPI Canvas bundle (/lab app + tiny copy.js)
├── scripts/
│   ├── package-arlog-bundle.sh     # Existing arlog + global skills deterministic packager
│   └── quality-gates.sh            # Full TS + Rust + bundle + deploy verification gate
└── ops/
    ├── systemd/mission-control.service.template
    └── scripts/deploy-pull.sh
```

### Candidate Dependencies (Require Explicit Approval in Locked Specs)
* **SSR & Templates**: `askama` (compile-time checked HTML templates)
* **Content Pipeline**: `pulldown-cmark`, `syntect` (`ClassedHTMLGenerator` + external CSS stylesheet for strict CSP), `ammonia` (strict allowlist HTML sanitizer preserving only `syntect` highlight classes & safe attributes), `arc-swap` (lock-free `SiteCache` reads)
* **Admin Auth & Crypto**: Constant-time comparison (`subtle`) + HMAC/JWT verification (pure Rust, zero OpenSSL, keeping `musl` builds clean)

---

## 5. UX Design System & Route Specifications

### 5.1 Aesthetic Direction: "Precision Engineering Editorial" (Honoring `ADR-0001`)
* **Handcrafted CSS (Zero Framework Overhead)**: Modular CSS custom properties compiled/embedded directly with zero Tailwind or runtime UI dependencies.
* **Surface Palette**: Deep obsidian-slate background (`#0B0E14`), elevated card surface (`#111620`), subtle hairline border (`#1F2937`), alabaster primary text (`#F3F4F6`), muted slate secondary text (`#9CA3AF`), rust-amber accent (`#F97316`) for primary CTAs, emerald (`#10B981`) for nominal states.
* **Typography**:
  * **Editorial & UI Prose**: Clean system geometric sans-serif (`16px–18px`, `1.7` line-height, `68ch` max measure on `/articles/{slug}`).
  * **Telemetry, Code & Schemas**: Monospace stack with `font-variant-numeric: tabular-nums` inside `/lab` and code blocks.
* **Zero-JS Page Transitions**: Native cross-document CSS `@view-transition { navigation: auto; }` paired with `view-transition-name: site-nav` on the persistent top navigation bar.
* **Clean Shell Separation**:
  * **Editorial Shell (`/`, `/articles*`, `/tools*`, `/about`)**: Persistent minimal top nav bar (`izenberk` | `Home`, `Lab`, `Articles`, `Tools`, `About`) + content + compact footer. **Zero Runtime HUD, zero Trace Drawer, zero live metrics bar, zero WebSocket.**
  * **DBeaver-Style Instant Download Hero (`/tools/arlog`)**: Clean, high-readability download hero at the top of the tool page with a single prominent instant-download CTA auto-matched to the visitor's detected OS/architecture (SSR defaults to Linux `x86_64` full bundle for cacheability & zero-JS; tiny `< 2 KiB` external `script-src 'self'` helper progressively refines the CTA via `navigator.userAgentData`/`navigator.userAgent` using `data-*` metadata already in the page, with zero extra fetches). All platform variations (`Linux x86_64 Full Bundle`, `Portable Agent Skills (macOS / Windows / Any OS)`, `install.sh` CLI auto-installer, and `SHA256SUMS` / `manifest.json` verification links) sit cleanly organized underneath in a scannable variations grid—ready to promote future macOS/Windows/ARM64 native binaries automatically when added to the manifest.
  * **Lab Shell (`/lab`)**: Shared top nav bar for seamless exit back to editorial pages, followed immediately by the **Always-On 10 Hz Runtime HUD (top system bar)**, interactive Lab Stage (Module selector, controls, live charts, A/B slots), and collapsible **Live Trace Drawer**.
  * **Admin Shell (`/admin/articles*`)**: Clean distraction-free Markdown authoring UI (metadata inputs, Markdown editor, live server-rendered preview, draft/published toggle, delete confirmation). Never linked prominently in public nav; accessible directly by URL behind Cloudflare Access.

### 5.2 Complete Route Table

| Method & Path | Handler | Cache / Backing | Description |
|---|---|---|---|
| `GET /` | `web-ssr` | `ArcSwap` RAM HTML | Clean Home hub: Hero, Bento showcase (Systems Lab card, `arlog` v1.1.2 card, Agent Skills, latest 3 published Articles) |
| `GET /lab` | `web-ssr` + `web-ui` | `ArcSwap` RAM HTML + WS | Dedicated Systems Lab workspace: 10 Hz Runtime HUD top bar, `/ws` stream, Load Arena + pre-populated `Slot A` baseline, Trace Drawer, preset query parsing (`?mode=...`) |
| `GET /ws` | `server-control` | Live Stream | Existing `10 Hz` telemetry & benchmark control WebSocket (`16 KiB` frame cap, `200` viewer cap, `5`/IP cap) — connected **only** on `/lab` |
| `GET /articles` | `web-ssr` | `ArcSwap` RAM HTML | Published engineering writing index with tag filter links (`?tag=...`) |
| `GET /articles/{slug}` | `web-ssr` | `ArcSwap` RAM HTML | Distraction-free `68ch` published article view, sticky TOC, server-highlighted code blocks, "Launch Preset in Lab ->" links |
| `GET /admin/articles` | `web-ssr` | Auth-gated (no-store) | Owner dashboard listing all published articles & drafts with quick edit/publish/delete actions |
| `GET /admin/articles/new` | `web-ssr` | Auth-gated (no-store) | New article Markdown authoring form |
| `GET /admin/articles/{slug}/edit` | `web-ssr` | Auth-gated (no-store) | Edit existing article Markdown & metadata |
| `POST /admin/articles/preview` | `content-store` | Auth + CSRF (no-store) | Server-compiled & sanitized HTML preview using the exact production Markdown pipeline |
| `POST /admin/articles` | `content-store` | Auth + CSRF (no-store) | Create new article atomically on disk + promote `ArcSwap<SiteCache>` |
| `POST /admin/articles/{slug}` | `content-store` | Auth + CSRF (no-store) | Update existing article atomically on disk + promote `ArcSwap<SiteCache>` |
| `POST /admin/articles/{slug}/delete` | `content-store` | Auth + CSRF (no-store) | Delete article atomically from disk + rebuild `ArcSwap<SiteCache>` |
| `GET /tools` | `web-ssr` | `ArcSwap` RAM HTML | Split showcase: **Custom Tools** (`arlog` v1.1.2, Global Agent Skills, MCP Servers) + **My Env** (VPS/Linux/Rust/AI workflow) |
| `GET /tools/{slug}` | `web-ssr` | `ArcSwap` RAM HTML | Deep-dive specification & install docs (`/tools/arlog`, `/tools/agent-skills`, `/tools/mission-control`, `/tools/my-env`) |
| `GET /about` | `web-ssr` | `ArcSwap` RAM HTML | Personal narrative, systems philosophy, career/architecture timeline, verified external links |
| `GET /downloads/{file}` | `server-control` | Embedded `rust-embed` | Preserved SHA-256 verified `arlog` + skills bundles (`arlog-v1.1.2-linux-x86_64-bundle.tar.gz`, `agent-skills-v1.1.2.tar.gz`, `install.sh`, `SHA256SUMS`, `manifest.json`) |
| `GET /assets/{file}` | `server-control` | Embedded `rust-embed` | Hashed static CSS (`main.{hash}.css`, `syntax.{hash}.css`), `/lab` Canvas/WS JS bundle, tiny `< 2 KiB` copy/editor helper |
| `GET /media/{file}` | `server-control` | Embedded `rust-embed` | Self-hosted static article/tool images (`Cache-Control: public, max-age=31536000, immutable`) |
| `GET /health`, `GET /healthz` | `server-control` | Live Atomic JSON | Preserved ops/CI health endpoint (`status`, `protocol_version`, `connected_peers`, `queued_count`, `active_job_id`) |
| `GET /robots.txt` | `web-ssr` | Static | Allows crawlers on public routes, disallows `/admin/`, points to `https://izenberk.com/sitemap.xml` |
| `GET /sitemap.xml` | `web-ssr` | `ArcSwap` RAM XML | Generated XML sitemap covering public static routes + all **published** articles and tools |
| `GET /rss.xml` | `web-ssr` | `ArcSwap` RAM XML | RSS 2.0 feed for **published** `/articles` |
| `GET /arlog` | `server-control` | `308 Permanent Redirect` | Redirects to `/tools/arlog` |
| `GET /docs`, `/docs/` | `server-control` | `308 Permanent Redirect` | Redirects to `/tools` |
| `GET /docs/arlog` | `server-control` | `308 Permanent Redirect` | Redirects to `/tools/arlog` |
| `GET /docs/skills` | `server-control` | `308 Permanent Redirect` | Redirects to `/tools/agent-skills` |
| `GET /docs/mission-control` | `server-control` | `308 Permanent Redirect` | Redirects to `/tools/mission-control` |

---

## 6. Content Persistence & Compilation Pipeline

### 6.1 Atomic Markdown Storage on VPS Disk
* **Location**: Configurable via `CONTENT_DATA_DIR` (default `/opt/mission-control/data/articles`).
* **Initial Seeding**: On startup, if the data directory does not exist or contains zero `.md` files, seed it atomically with the inaugural Git-tracked article(s) embedded in the binary. Existing VPS articles are **never** overwritten on binary upgrade.
* **On-Disk Format**: UTF-8 Markdown with deterministic frontmatter (`slug`, `title`, `summary`, `tags`, `published`, `published_at`, `updated_at`, optional `lab_preset_url`, optional `og_image`) followed by raw Markdown body.
* **Atomic Write Protocol**: All mutations serialize through a single in-process write mutex:
  1. Validate slug (`^[a-z0-9]+(?:-[a-z0-9]+)*$`), metadata bounds, payload size, and total article count cap.
  2. Compile Markdown (`pulldown-cmark` -> classed `syntect` -> `ammonia`) and build the candidate `SiteCache` in memory first.
  3. Write the canonical `.md` file to a sibling temporary file (`.{slug}.tmp.{pid}`), call `sync_all()` (`fsync`), atomically `rename()` over `{slug}.md`, and `fsync` the parent directory.
  4. Atomically promote the new `SiteCache` via `ArcSwap::store(...)`.
  * If any step fails before `rename()`, neither disk nor live readers are affected.
* **Draft Isolation**: Articles with `published: false` are stored on disk and visible in `/admin/articles`, but strictly excluded from `/`, `/articles`, `/articles/{slug}` (returns `404`), `/sitemap.xml`, and `/rss.xml`.

### 6.2 Compile & Sanitize Pipeline
1. **Parse & Extract**: Parse Markdown with `pulldown-cmark` (tables, footnotes, heading anchors), extract TOC (`[{id, text, level}]`), and compute reading time (`words / 220`).
2. **Server-Side Classed Syntax Highlighting**: Highlight fenced code blocks via `syntect::html::ClassedHTMLGenerator` emitting CSS classes paired with an external `syntax.css` stylesheet (zero inline `style="..."` attributes, preserving `style-src 'self'`).
3. **Strict HTML Sanitization**: Pass all generated HTML through `ammonia::Builder` configured with an explicit allowlist of safe tags/attributes (permitting only `syntect` highlight class prefixes on `<span>`/`<pre>`/`<code>` and safe `href` schemes `https`, `mailto`, and relative `/`).

---

## 7. Security & Hardening

### 7.1 Admin Auth Defense-in-Depth (`/admin/*`)
* **Edge Layer (Cloudflare Access)**: Restricts `https://izenberk.com/admin/*` at Cloudflare Edge via Zero Trust SSO (GitHub/Google/Email OTP) so unauthenticated internet traffic never reaches the VPS.
* **Application Layer (Mandatory Verification)**:
  * `server-control` verifies incoming `/admin/*` requests against configured server-side credentials in `/opt/mission-control/.env` (Cloudflare Access JWT / verified identity header when behind trusted proxy **and/or** constant-time admin secret token, plus CSRF token validation on every `POST`).
  * **Fail-Closed Default**: If admin auth env configuration is missing or empty, **all `/admin/*` routes are disabled** (`404` or `503`), making accidental open exposure impossible in local dev or misconfigured deployments.
  * All `/admin/*` responses emit `Cache-Control: no-store` and `X-Robots-Tag: noindex, nofollow`.

### 7.2 Route-Scoped HTTP Security Headers
* **Public Editorial routes (`/`, `/articles*`, `/tools*`, `/about`)**:
  * `Content-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'self'; frame-ancestors 'none'; form-action 'none'`
* **Systems Lab route (`/lab`)**:
  * Same policy with `connect-src 'self' ws: wss:` (strictly scoped to `/lab`).
* **Owner Admin routes (`/admin/*`)**:
  * Same policy with `form-action 'self'` (required for native HTML form submissions) + `Cache-Control: no-store`.
* **Global headers on all responses (including `404`, `405`, `503`)**:
  * `X-Content-Type-Options: nosniff`
  * `X-Frame-Options: DENY`
  * `Referrer-Policy: strict-origin-when-cross-origin`
  * `Permissions-Policy: camera=(), microphone=(), geolocation=(), payment=()`

### 7.3 Proxy-Aware Limits & Lab Guardrails
* **Client IP Extraction**: Any per-IP limits reuse the CIDR-validated `TRUSTED_PROXIES` extractor in `crates/server-control/src/ip.rs`.
* **Lab WS & Job Limits (Preserved)**: Max `200` concurrent WS viewers, `5` WS connections per IP, `16 KiB` frame cap, `1` active global job, bounded FIFO queue, `1 job / 5 s` per IP, `5 s` hard job timeout.

---

## 8. Phased Implementation Roadmap

1. **Phase 1 — `content-store` (Atomic Markdown Disk Store + Compiler + `ArcSwap`)**:
   * Create `content/` with inaugural seed article(s) (linking to `/lab` preset), `arlog` v1.1.2 + Agent Skills + `My Env` tool docs, and `/about` narrative.
   * Build `crates/content-store` (strict slug/frontmatter validator, atomic `.md` file store, `pulldown-cmark` -> classed `syntect` -> `ammonia` pipeline, TOC/reading-time extractor, `ArcSwap<SiteCache>`).
2. **Phase 2 — `web-ssr` Public Editorial Routes, Design System & SEO**:
   * Build handcrafted Precision Engineering Editorial CSS + external `syntax.css` + native `@view-transition` + tiny `< 2 KiB` `copy.js`.
   * Implement Askama templates and Axum handlers for `/`, `/articles`, `/articles/{slug}`, `/tools`, `/tools/{slug}`, `/about`, `/robots.txt`, `/sitemap.xml`, `/rss.xml`, `308` legacy redirects, and preserved `/downloads/*` + `/health`/`/healthz`.
3. **Phase 3 — Owner Article Studio (`/admin/articles`)**:
   * Implement defense-in-depth auth middleware (Cloudflare Access + app-side verification, fail-closed when unconfigured) and CSRF protection.
   * Implement `/admin/articles` list, create, edit, server-rendered preview, draft/publish toggle, and delete flows wired to `content-store` atomic disk writes + `ArcSwap` promotion.
4. **Phase 4 — `/lab` Route Isolation & Baseline Snapshot**:
   * Move Mission Control UI (`web-ui/` — Runtime HUD top bar, `/ws` client, Load Arena, Trace Drawer) exclusively to `GET /lab`, sharing the top site nav for clean navigation back to editorial pages.
   * Pre-populate `Slot A` baseline metrics in `/lab` SSR HTML and add validated URL preset query parsing (`?mode=...`).
5. **Phase 5 — Hardening, Isolation Verification & Release Cutover**:
   * Verify `x86_64-unknown-linux-musl` static release build & smoke tests in `.github/workflows/release.yml`, run load-isolation latency tests (`GET /` & `/articles/{slug}` while Load Arena saturates `rt-workload`), and verify zero-JS `curl` snapshots + admin fail-closed tests + idle `VmRSS < 80 MiB`.

---

## 9. QA & Verification Acceptance Criteria (Definition of Done)

1. **Quality Gate & Static Musl Build**:
   * `./scripts/quality-gates.sh` exits `0` (`package-arlog-bundle.sh --verify`, `web-ui` typecheck/test/build, `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `ops/scripts/test-deploy-pull.sh`).
   * `cargo build --release --locked --target x86_64-unknown-linux-musl --bin server-control` produces a statically linked binary (`file` confirms `statically linked` or `static-pie linked`).
2. **Strict `/lab` Isolation Audit**:
   * `curl` of `/`, `/articles`, `/tools`, `/about` confirms **zero** Runtime HUD markup, zero Trace Drawer markup, zero `/ws` script loading, and valid `<title>`, canonical URL, OpenGraph, and JSON-LD metadata.
   * `curl` of `/lab` confirms real pre-populated `Slot A` metrics (zero `--` placeholders in `Slot A`) and intact `/ws` protocol compatibility.
3. **Atomic Persistence, Draft Isolation & Admin Auth Gate**:
   * Unit/integration tests verify atomic create/edit/publish/delete across simulated restarts, draft exclusion from public routes/sitemap/RSS, fail-closed `/admin/*` when auth is unconfigured or invalid, CSRF rejection, and slug traversal rejection.
4. **Workload Isolation & Security Gate**:
   * Sustained Load Arena runs on `rt-workload` cause `0` HTTP `5xx` errors on concurrent `GET /` and `GET /articles/{slug}` (`p99 < 5 ms` target); idle `VmRSS < 80 MiB`.
   * XSS payloads (`<script>`, `javascript:`, `onerror=`, inline `style=`) fed through `content-store` are stripped by `ammonia` while preserving valid `syntect` highlight classes.

# Requirements Brief: `izenberk.com` Platform Redesign & Owner Article Studio

- **Status:** `LOCKED`
- **Source Blueprint:** [REDESIGN.md](../archive/REDESIGN.md)
- **Preserves:** [01-phase1-mvp.md](./01-phase1-mvp.md), [02-arlog-tooling-and-docs.md](../archive/briefs/02-arlog-tooling-and-docs.md), [03-responsive-web-ui.md](../archive/briefs/03-responsive-web-ui.md), and [ADR-0001](../adr/0001-web-ui-zero-runtime-deps.md)

## 1. Problem & Success Criteria
Evolve `izenberk.com` from a single-page telemetry console into a cohesive multi-section engineering platform with an owner-only web Markdown publishing studio, deployed as a single static Linux binary via the existing pull-only release and Cloudflare Tunnel pipeline. This redesign succeeds when:
1. **Strict Systems-Lab Isolation:** All live systems-engineering telemetry and benchmarking surfaces—the top `10 Hz` Runtime HUD bar, sparklines, WebSocket stream, benchmark controls, and Live Trace Drawer—reside exclusively on `/lab`. Public editorial pages (`/`, `/articles`, `/articles/{slug}`, `/tools`, `/tools/{slug}`, `/about`) render with minimal navigation and clean content: zero telemetry bar, zero polling, zero WebSocket connection, and zero chart scripting.
2. **Crawler-Ready Server-Rendered Editorial Platform:** All public editorial routes render complete server-side HTML with canonical links, OpenGraph/social metadata, structured data, `robots.txt`, `sitemap.xml`, and `rss.xml`, while `/lab` pre-populates concrete baseline benchmark metrics in `Slot A` on initial HTML load (zero `--` placeholders for crawlers or WebSocket-blocked browsers) and supports validated preset query deep-links.
3. **Owner-Authenticated Web Article Publishing:** The site owner can create, edit, server-preview, save as draft, publish/unpublish, and delete Markdown articles directly on the website under `/admin/articles`, with articles persisting atomically on VPS disk across binary upgrades and updating live public pages immediately without restart.
4. **Backward Compatibility, OS-Aware Tool Downloads & Workload Isolation:** Existing operational endpoints (`/health`, `/healthz`, `/ws`) and SHA-256 verified downloads (`/downloads/*`) remain intact; `/tools/arlog` presents a clean, scannable download hero that detects the visitor's OS/architecture to offer a prominent one-click instant download button with all platform variations and checksum links cleanly listed underneath; legacy paths (`/arlog`, `/docs`, `/docs/*`) return `308 Permanent Redirect` to `/tools/*`; and active Load Arena benchmarks on `/lab` never cause `5xx` errors or latency collapse on concurrent editorial traffic.

## 2. Explicit Non-Goals
- Image or binary file uploads from the web article editor in v1 (articles reference static/repo-hosted media or external HTTPS images).
- Database engines, external CMS integrations, or incoming content-sync webhooks (e.g., Notion API mirroring) in v1.
- Adopting CSS frameworks, client-side UI frameworks, or client-side syntax highlighters (preserves handcrafted zero-runtime-dependency styling).
- Multi-user accounts, public comments, reactions, analytics tracking, or web-based editing of `/tools` or `/about` (those remain Git-tracked in-repo).
- Changing VPS ingress from Cloudflare Tunnel to a local reverse proxy, or altering the pull-only GitHub Releases deployment workflow.
- Implementing Phase 2/3 lab engines (Mechanical Sympathy, Binary WAL, Raft) beyond preserving their roadmap slots inside `/lab`.

## 3. Actors & Trust Model
- **Public Visitors & Crawlers (Untrusted):** Anonymous internet browsers, mobile devices, search crawlers, and download scripts accessing public editorial routes, `/lab`, `/ws`, `/downloads/*`, and SEO feeds. All URL paths, query parameters, headers, and WebSocket frames are hostile inputs.
- **Site Owner (Authenticated, Defense-in-Depth):** Single maintainer accessing `/admin/articles*` behind **Cloudflare Access** (Zero Trust SSO at the edge) **plus** mandatory application-side credential verification and per-mutation CSRF protection.
- **Markdown Authoring Input (Sanitized Before Publish):** Even owner-authored Markdown is treated as untrusted HTML output and must pass strict server-side allowlist HTML sanitization and external-class syntax highlighting before preview or publication.
- **Concurrency Profile:** High-concurrency read-only editorial requests alongside up to `200` concurrent `/lab` WebSocket viewers and `1` active CPU-heavy benchmark job; infrequent serialized owner writes on `/admin/articles` that must never block or tear concurrent readers.

## 4. Core Invariants & Hard Bounds
1. **Strict `/lab` Isolation:** Public editorial HTML responses (`/`, `/articles*`, `/tools*`, `/about`) must never include Runtime HUD markup, Trace Drawer markup, live telemetry polling, or WebSocket client initialization.
2. **Atomic Disk Persistence & Lock-Free Reads:** Article creates, updates, and deletes serialize through a single writer, validate and compile the full candidate snapshot in memory first, persist via atomic write-sync-rename on VPS disk, and only then atomically publish the new in-memory snapshot. Public reads never perform disk I/O or contend on write locks.
3. **Draft & Admin Fail-Closed Isolation:** Unpublished drafts are accessible only inside `/admin/articles` and never leak into `/`, `/articles`, `/articles/{slug}`, `/sitemap.xml`, or `/rss.xml`. When admin auth configuration is absent or invalid, `/admin/*` fails closed with `404 Not Found` (zero accidental open admin exposure).
4. **Strict Security Headers & Zero Inline Execution:** Every HTTP response carries `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy`, `Permissions-Policy`, and a route-scoped strict `Content-Security-Policy` forbidding inline scripts and inline styles (`connect-src` allows WebSockets strictly on `/lab`; `form-action` allows `'self'` strictly on `/admin/*` and `'none'` on public editorial routes). All `/admin/*` responses carry `Cache-Control: no-store` and `X-Robots-Tag: noindex, nofollow`.
5. **No Upgrade Data Loss:** Initial inaugural articles are seeded only when the VPS article directory is empty; binary upgrades never overwrite or delete owner-authored VPS articles.
6. **Hard Numeric Bounds:**
   - Maximum stored articles on VPS disk: `500` articles
   - Maximum raw Markdown body size per article: `262,144 bytes` (`256 KiB`)
   - Maximum admin form submission body size: `307,200 bytes` (`300 KiB`)
   - Slug constraints: `1..=80` ASCII lowercase letters, digits, and single internal hyphens only (no dots, slashes, or traversal sequences)
   - Metadata bounds: title `1..=160` chars, summary `1..=320` chars, tags `0..=8` per article (`1..=32` chars each)
   - Idle process resident memory target: `VmRSS < 80 MiB` (inside existing `512 MiB` soft / `1 GiB` hard cgroup limits)
   - Public editorial HTML + core stylesheet payload target: `< 25 KiB` per page (excluding images and `/downloads/*`)
   - Editorial route tail latency target under active `/lab` load saturation: `p99 < 5 ms` with `0` HTTP `5xx` errors
   - Existing Lab & bundle bounds preserved: `200` concurrent WS viewers, `5` WS/IP, `16 KiB` WS frame cap, `5 s` job timeout, `<= 4 MiB` total `/downloads/*` payload, `>= 320 px` responsive viewport support

## 5. Failure & Edge-Case Policy
- **Malformed Article File on VPS Disk at Startup:** Skip only the corrupt file and emit a structured error log so the server boots cleanly and the rest of the site and `/lab` remain online; never crash-loop the service over one damaged file.
- **Invalid Save / Slug Collision / Oversized Payload / Disk Error in `/admin/articles`:** Reject with HTTP `400`/`409`/`413`/`500` and a clear error banner in the editor while leaving both on-disk files and the live public snapshot completely unchanged.
- **Unconfigured Admin Auth Environment:** Return `404 Not Found` on all `/admin/*` routes (invisible to scanners).
- **Missing/Invalid Admin Credential or CSRF Token (When Configured):** Reject with `401 Unauthorized` / `403 Forbidden` and zero state mutation.
- **Unknown Public Route, Unpublished Draft Slug, or Path Traversal Attempt:** Return `404 Not Found` with full security headers; disallowed HTTP methods return `405 Method Not Allowed`.
- **Unrecognized, Spoofed, or Unavailable Browser OS/Arch Detection on `/tools/arlog`:** Keep the server-rendered default instant download button and full platform variations list intact without errors, blank states, or broken links.
- **Invalid `/lab` Preset Query Parameters:** Clamp or ignore invalid preset values safely with a clear UI notice rather than throwing or dispatching invalid workload jobs.
- **Malicious HTML/Script Payloads in Markdown:** Strip disallowed tags, event handlers, inline style attributes, and unsafe URL schemes completely during compilation while preserving allowlisted syntax-highlighting classes.

## 6. Open Risks / Deferred Decisions
- **In-Process HTTP Rate Limiting for Public Editorial Routes:** `DEFERRED` — v1 relies on Cloudflare Edge rate limiting/WAF for public GET routes while keeping existing in-process per-IP caps on `/ws` and Lab jobs; proxy-aware in-process HTTP rate limiting can be added later if needed.
- **Web Editor Image Uploads & Local Media Management:** `DEFERRED` to a post-v1 iteration once article authoring volume justifies multipart upload validation, magic-byte inspection, and disk quota management.
- **External CMS / Database Sync (SQLite or Notion Webhook):** `DEFERRED` — pure-disk atomic Markdown files keep the single static binary lean and simple; a database/webhook backend remains a clean future swap behind the same rendered-snapshot boundary.

## 7. Settled Trade-Off Decisions
| Decision | Chosen Option | Rejected Alternative(s) | Cost Accepted |
| :--- | :--- | :--- | :--- |
| Live Telemetry Placement | Isolate top Runtime HUD, Trace Drawer, and `/ws` strictly inside `/lab` | Show live HUD or pulse bar on Home (`/`) and all pages | Home visitors must click into `/lab` to watch live 10 Hz process telemetry, trading ambient spectacle for clean editorial reading and zero background traffic |
| Article Persistence | Atomic plain-text Markdown files on VPS disk with lock-free RAM snapshot | Git-only immutable articles; bundled SQLite database | Requires an authenticated write path and VPS disk backups for `/opt/mission-control/data/articles/`, and lacks ad-hoc SQL queries, in exchange for pure-Rust static builds and zero C-library build friction |
| Admin Authentication | Cloudflare Access edge SSO plus mandatory app-side verification and CSRF; `404` when unconfigured | Standalone in-app password login only; Cloudflare Access without app verification | Requires configuring both Cloudflare Access and VPS `.env` credentials before `/admin/articles` activates, adding one-time ops setup for defense-in-depth |
| Styling & Transitions | Handcrafted CSS with editorial tokens and native cross-document View Transitions | Tailwind CSS build pipeline; SPA client-side router | Manual maintenance of CSS utility/layout classes and progressive fallback in browsers without View Transitions, keeping zero runtime JS dependencies and minimal CI overhead |
| Legacy Route Migration | `308 Permanent Redirect` from `/arlog` and `/docs/*` to `/tools/*`; preserve `/downloads/*` and `/ws` | Remove old routes (`404`); keep separate `/docs` top-level nav; rename `/ws` to `/ws/lab` | Must maintain redirect mappings and tool slugs aligned with legacy docs paths, avoiding broken bookmarks, scripts, and test oracles |
| Startup Corrupt-File Policy | Skip malformed disk file with loud error log and continue booting | Abort startup immediately on any corrupt article file | A manually corrupted article disappears from public view until repaired instead of halting deploy, preventing an unrelated disk typo from taking down the entire site |
| Editor Scope (v1) | Markdown-only Articles editor (no uploads); Tools and About stay Git-tracked | Full CMS with image uploads and web editing for Tools/About | Adding new images or editing Tools/About still goes through Git releases, cutting upload attack surface and v1 complexity dramatically |
| Tool Download OS Detection | Server-render a cacheable default hero + full variations list, then progressively adapt the primary button on the client from embedded metadata | Server-side User-Agent HTML branching (`Vary: User-Agent`) or client-only JS download rendering | Zero-JS visitors always see the default Linux `x86_64` primary button (with all variations immediately visible below), in exchange for zero cache fragmentation, zero extra fetches, and strict CSP compliance |

# Requirements Brief: `/arlog` AI Tooling Page, `/docs` Hub & Packaged Bundle

- **Status:** `LOCKED` (user-delegated full automation)
- **Source Goal:** `arlog` ledger `main` @ seq `9` + user request to include `/docs` for project tools
- **Preserves:** [01-phase1-mvp.md](./01-phase1-mvp.md) guardrails & Phase 2/3 lab roadmap

## 1. Problem & Success Criteria
Extend the existing Rust Systems Mission Control web application with two first-class public tooling surfaces—`/arlog` and `/docs`—plus a verifiable downloadable bundle containing `arlog` v1.0 and the 6-skill global agent skill set (`arlog-ops`, `req-analyzer`, `jit-spec`, `spec-implement`, `redteam-review`, `session-handoff`). This slice succeeds when:
1. Visiting `/arlog` directly or via in-app navigation renders the AI Tooling & Bundle page inside Mission Control while keeping the Always-On 100 ms Runtime HUD and Live Trace Drawer operational.
2. Visiting `/docs` (or deep-linked sections `/docs/arlog`, `/docs/skills`, `/docs/mission-control`) renders a searchable, copy-friendly documentation hub covering `arlog` v1.0 CLI/MCP contracts, the global agent skill workflow, and Mission Control architecture/operations.
3. Visitors can download a verified full Linux `x86_64` bundle (`arlog` v1.0 static binary + 6 global skills + installer), a portable skills-only archive, a standalone SHA-256-verifying installer script, `SHA256SUMS`, and a machine-readable manifest directly from the same static single-binary server.
4. All Phase 1 MVP guardrails remain strictly intact: zero runtime frontend dependencies, zero new backend crate dependencies, strict Content-Security-Policy (zero inline script/style, zero raw HTML injection), fail-closed path sanitization, and unchanged behavior on `/`, `/health`, `/healthz`, and `/ws`.

## 2. Explicit Non-Goals
- Multi-architecture native `arlog` binaries (macOS ARM64, Windows x64, Linux ARM64) inside the embedded binary; non-Linux `x86_64` visitors receive the portable skills archive plus build-from-source guidance.
- Server-side dynamic archive generation on HTTP request (all downloadable artifacts are pre-packaged deterministically before build).
- Interactive remote execution of `arlog` commands on the VPS or exposing the server's own `.arlog/` directory over HTTP.
- User authentication, analytics tracking, download counters, or persistent server-side database state.
- Implementation of Phase 2 (`lab-sympathy`, `lab-storage`) or Phase 3 (`lab-consensus`) labs.

## 3. Actors & Trust Model
- **Actors:** Anonymous public internet visitors (engineers, recruiters, CLI/AI tool adopters) and automated download clients (`curl`, browsers) fetching `/arlog`, `/docs`, and `/downloads/*`.
- **Trust Boundary:** All HTTP request paths, headers, and query strings are untrusted and potentially adversarial (path traversal, encoded dot segments, extension probing, oversized paths, disallowed HTTP methods). Downloadable artifacts embedded in the release binary are build-time trusted inputs verified by deterministic SHA-256 integrity checks in the quality gate prior to release.
- **Concurrency Profile:** Read-only static byte serving over the existing control plane alongside up to 200 concurrent WebSocket viewers; zero blocking disk I/O at request time in release builds.

## 4. Core Invariants & Hard Bounds
1. **Single Static Binary Delivery:** All UI assets, documentation content, and packaged bundle downloads are embedded into the single static release binary so VPS pull-deploy requires zero extra nginx rules, buckets, or runtime files.
2. **Fail-Closed Route & Extension Surface:** Only explicitly allowlisted SPA paths (`/`, `/arlog`, `/docs`, `/docs/arlog`, `/docs/skills`, `/docs/mission-control`) serve the application HTML shell; unknown routes fail closed with `404` and full security headers. Downloadable archive/script/checksum extensions are strictly scoped to the `downloads/` prefix and rejected everywhere else.
3. **Strict CSP & DOM Safety:** Zero inline scripts, zero inline style attributes, zero raw HTML string interpolation; every response (HTML, JS/CSS, downloads, `404`, `503`) carries `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, `X-Frame-Options: DENY`, and the strict self-hosted Content-Security-Policy.
4. **Cryptographic Bundle Integrity:** Every downloadable artifact listed in the bundle manifest must have an exact matching SHA-256 digest in `SHA256SUMS`, zero Windows zone-identifier metadata files, and zero path-traversal entries inside archives.
5. **Hard Numeric Bounds:**
   - Total embedded downloadable bundle payload ceiling: `<= 4,194,304 bytes` (`4 MiB`) across all files in `downloads/`
   - Single archive ceiling: `<= 3,145,728 bytes` (`3 MiB`)
   - Maximum relative static/download URL path length: `256 bytes` (unchanged)
   - Maximum manifest JSON payload size fetched by UI: `<= 65,536 bytes` (`64 KiB`)
   - Maximum installer download size for checksum file: `<= 8,192 bytes` (`8 KiB`)
   - Client-side documentation search input cap: `128 characters`
   - New runtime frontend or backend dependencies added: `0`

## 5. Failure & Edge-Case Policy
- **Unknown Route or Traversal Attempt (e.g., `/arlog/../Cargo.toml`, `/docs/unknown`, `/downloads/../index.html`, `/evil.tar.gz`):** Return HTTP `404` (`text/plain; charset=utf-8`) with all four security headers; never fall back to the HTML shell on unknown paths.
- **Disallowed HTTP Method (`POST`, `PUT`, `DELETE` on `/arlog`, `/docs`, `/downloads/*`):** Reject with HTTP `405 Method Not Allowed`.
- **Missing or Unreadable Manifest in Browser (`/downloads/manifest.json` network/parse failure):** Fall back gracefully to compiled-in metadata defaults while displaying a non-blocking warning notice; never crash or leave the `/arlog` page blank.
- **Clipboard API Unavailable on Copy Action:** Surface a clear status message advising manual selection rather than throwing an unhandled promise rejection.
- **Bundle Checksum or Packaging Mismatch During Build/CI:** Fail the quality gate immediately with a non-zero exit code before any release binary can be compiled or published.
- **Corrupt or Tampered Download During User Install (`install.sh`):** Abort installation prior to placing any binary or skill files when SHA-256 verification fails or when target checksum entry is absent.

## 6. Open Risks / Deferred Decisions
- **Multi-Platform Native `arlog` Binaries:** Providing prebuilt macOS (`aarch64`/`x86_64`) and Linux `aarch64` binaries is `DEFERRED` to a future release workflow that pulls multi-target `arlog` releases without bloating the embedded web binary.
- **Automated `arlog` Upstream Version Sync:** Re-running the local packaging script to bump `arlog` beyond `v1.0.0` remains an explicit maintainer action (`DEFERRED` to future CI integration once `arlog` has a public release repo).

## 7. Settled Trade-Off Decisions
| Decision | Chosen Option | Rejected Alternative(s) | Cost Accepted |
| :--- | :--- | :--- | :--- |
| Bundle Hosting Model | Embed pre-packaged bundles (`~1.65 MiB`) directly in the static server binary under `/downloads/*` | Serve from separate VPS disk folder or external GitHub Release URLs | Release binary grows by `~1.65 MiB` and updating `arlog` requires re-packaging and a new release |
| SPA Routing Strategy | Explicit allowlisted SPA routes (`/`, `/arlog`, `/docs`, `/docs/arlog`, `/docs/skills`, `/docs/mission-control`) | Wildcard catch-all SPA fallback returning `index.html` for all paths | Adding new top-level routes requires updating both server allowlist and client router, but unknown paths remain strictly `404` |
| Download Extension Policy | Prefix-scoped allowlist (`.tar.gz`, `.sh`, `SHA256SUMS` permitted only under `downloads/`) | Global extension allowlist across the whole static bundle | Slightly more explicit MIME routing rules, preventing accidental exposure of scripts or archives outside `downloads/` |
| Documentation Authoring | Typed structured content modules rendered via safe DOM APIs with client-side filter | Runtime Markdown parser library or server-side HTML rendering | Docs content lives in structured TypeScript modules instead of raw runtime Markdown, preserving zero runtime deps and strict CSP |
| Cross-Platform Bundle Coverage | Ship full Linux `x86_64` static binary + skills bundle alongside portable any-OS skills-only archive | Ship empty placeholder binaries or drop non-Linux support | Non-Linux `x86_64` users must compile `arlog` separately while still getting instant skill installation |

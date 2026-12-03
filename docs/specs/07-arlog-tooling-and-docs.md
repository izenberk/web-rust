# Technical Spec 07: `/arlog` AI Tooling Page, `/docs` Hub & Packaged Bundle

## 1. Metadata & Ownership Mode
- **Status:** `LOCKED` (user-delegated full automation)
- **Owner Mode:** `agent-delegated`
- **Target Paths:**
  - `crates/server-control/src/server.rs`, `crates/server-control/src/assets.rs`, `crates/server-control/src/lib.rs`, `crates/server-control/tests/slice07_oracles.rs`
  - `web-ui/index.html`, `web-ui/src/main.ts`, `web-ui/src/state/store.ts`, `web-ui/src/router.ts`, `web-ui/src/content/arlogToolkit.ts`, `web-ui/src/content/toolsDocs.ts`, `web-ui/src/ui/arlogView.ts`, `web-ui/src/ui/docsView.ts`, `web-ui/src/ui/missionControlView.ts`, `web-ui/src/styles/main.css`, `web-ui/src/__tests__/*.test.ts`
  - `scripts/package-arlog-bundle.sh`, `scripts/quality-gates.sh`, `.github/workflows/release.yml`, `web-ui/public/downloads/*`
- **Linked Brief:** [02-arlog-tooling-and-docs.md](../briefs/02-arlog-tooling-and-docs.md)
- **Dependencies Added:** None (`0` Cargo crates, `0` npm packages).

## 2. Scope & Explicit Non-Goals
**In Scope:**
1. Deterministic packaging & verification script (`scripts/package-arlog-bundle.sh`) producing and verifying committed artifacts under `web-ui/public/downloads/` (copied into `web-ui/dist/downloads/` by Vite and embedded via `rust-embed`):
   - `arlog-v1.0.0-linux-x86_64-bundle.tar.gz` (`bin/arlog` static x86_64 binary + `skills/` (all 6 global skills) + `install.sh` + `README.md`)
   - `agent-skills-v1.0.0.tar.gz` (`skills/` (all 6 global skills) + `install.sh` + `README.md`)
   - `install.sh` (standalone curl-downloadable installer verifying SHA-256 via `SHA256SUMS` before installing)
   - `SHA256SUMS` (standard `sha256sum` format for the archives and `install.sh`)
   - `manifest.json` (versioned schema describing exact files, sizes, SHA-256 digests, platforms, and skill inventory)
2. Explicit allowlisted SPA routes in `crates/server-control` for `/arlog`, `/arlog/`, `/docs`, `/docs/`, `/docs/arlog`, `/docs/skills`, `/docs/mission-control`, plus prefix-scoped `downloads/` MIME, `Content-Disposition`, and `Cache-Control` handling in `assets.rs`.
3. Zero-dependency TypeScript SPA routing (`History API` + `popstate`) and two full UI views integrated into the 4-zone Mission Control shell:
   - `/arlog`: AI Tooling & Packaged Bundle showcase (artifact download cards with live manifest reconciliation, copyable SHA-256 & install commands, `arlog` v1.0 trust-tier architecture, 6-skill catalog, quick-start workflow).
   - `/docs` (`/docs/arlog`, `/docs/skills`, `/docs/mission-control`): Searchable, copy-friendly documentation hub for `arlog` v1.0 CLI/MCP, Global Agent Skill Suite, and Mission Control architecture/ops.
4. Wiring `--verify` into `scripts/quality-gates.sh` and `.github/workflows/release.yml` smoke test for `/arlog`, `/docs`, and `/downloads/manifest.json`.

**Explicit Non-Goals:**
- Changes to `crates/protocol-schema`, `crates/telemetry-alloc`, `crates/lab-loadtest`, or WebSocket protocol `v1`.
- Dynamic server-side archive compression or exposing `.arlog/` ledger files over HTTP.
- Multi-OS native `arlog` binaries beyond `linux-x86_64`.

## 3. Public Contracts & Constants

### 3.1 Rust (`crates/server-control`)
- Preserve `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing))]`.
- New / updated public helpers in `crates/server-control/src/assets.rs` (re-exported from `lib.rs`):
  - `pub const DOWNLOADS_PREFIX: &str = "downloads/";`
  - `pub const SPA_ROUTE_PATHS: &[&str] = &["/", "/arlog", "/arlog/", "/docs", "/docs/", "/docs/arlog", "/docs/skills", "/docs/mission-control"];`
  - `pub fn content_type_for_path(path: &str) -> Option<&'static str>`:
    - Existing extensions unchanged (`html`, `js`, `css`, `svg`, `json`, `ico`, `png`, `woff2`).
    - **Strictly when `rel.starts_with(DOWNLOADS_PREFIX)`** (where `rel = path.strip_prefix('/').unwrap_or(path)`):
      - `*.tar.gz` -> `Some("application/gzip")`
      - `*.sh` -> `Some("text/plain; charset=utf-8")`
      - Exact file `"downloads/SHA256SUMS"` -> `Some("text/plain; charset=utf-8")`
    - All other extensions/paths (`.rs`, `.txt`, `.tar.gz` outside `downloads/`, `.sh` outside `downloads/`, `SHA256SUMS` outside `downloads/`) MUST return `None`.
  - `pub fn content_disposition_for_path(path: &str) -> Option<String>`:
    - Strictly for sanitized paths under `downloads/` ending in `.tar.gz` or `.sh` whose basename contains only `[A-Za-z0-9._-]`: returns `Some(format!("attachment; filename=\"{file_name}\""))`.
    - Returns `None` for `downloads/SHA256SUMS`, `downloads/manifest.json`, and all non-download assets.
  - `pub fn cache_control_for_path(path: &str) -> &'static str`:
    - `assets/*` -> `"public, max-age=31536000, immutable"`
    - `downloads/*.tar.gz` -> `"public, max-age=86400"`
    - All other paths (`index.html`, `downloads/manifest.json`, `downloads/SHA256SUMS`, `downloads/install.sh`) -> `"no-cache"`
- Router updates in `crates/server-control/src/server.rs`:
  - Explicit `GET` routes serving `serve_embedded_index()`:
    - `/`, `/arlog`, `/arlog/`, `/docs`, `/docs/`, `/docs/arlog`, `/docs/skills`, `/docs/mission-control`
  - Existing routes preserved unchanged: `/health`, `/healthz`, `/ws`, `/{*path}`.

### 3.2 Bundle Manifest Contract (`web-ui/public/downloads/manifest.json`)
```json
{
  "schema_version": 1,
  "bundle_version": "1.0.0",
  "arlog_version": "1.0.0",
  "generated_utc": "YYYY-MM-DDTHH:MM:SSZ",
  "artifacts": [
    {
      "id": "arlog-bundle-linux-x86_64",
      "filename": "arlog-v1.0.0-linux-x86_64-bundle.tar.gz",
      "url": "/downloads/arlog-v1.0.0-linux-x86_64-bundle.tar.gz",
      "platform": "linux-x86_64 (static-pie)",
      "kind": "full_bundle",
      "size_bytes": 1234567,
      "sha256": "<64 lowercase hex>"
    }
  ],
  "skills": [
    { "name": "arlog-ops", "stage": "Ledger & Proof Gate", "files": 1 }
  ]
}
```
- Compile-time / script bounds:
  - `MAX_TOTAL_DOWNLOADS_BYTES = 4_194_304` (`4 MiB`)
  - `MAX_SINGLE_ARCHIVE_BYTES = 3_145_728` (`3 MiB`)
  - `MAX_MANIFEST_BYTES = 65_536` (`64 KiB`)
  - `MAX_SHA256SUMS_BYTES = 8_192` (`8 KiB`)
  - `MAX_DOC_SEARCH_CHARS = 128`

### 3.3 TypeScript (`web-ui`)
- Extended `ActiveTab` union in `web-ui/src/state/store.ts`:
  - `export type ActiveTab = "overview" | "load_arena" | "arlog" | "docs";`
  - `export type DocsSection = "arlog" | "skills" | "mission_control";`
- Pure URL router module (`web-ui/src/router.ts`):
  - `resolveRoute(pathname: string): { tab: ActiveTab; docsSection: DocsSection }`
    - `"/arlog"` or `"/arlog/"` -> `{ tab: "arlog", docsSection: "arlog" }`
    - `"/docs"` or `"/docs/"` or `"/docs/arlog"` -> `{ tab: "docs", docsSection: "arlog" }`
    - `"/docs/skills"` -> `{ tab: "docs", docsSection: "skills" }`
    - `"/docs/mission-control"` -> `{ tab: "docs", docsSection: "mission_control" }`
    - `"/"` or any other path -> `{ tab: "overview", docsSection: "arlog" }`
  - `routeToPathname(tab: ActiveTab, docsSection: DocsSection): string`
    - `"overview"` | `"load_arena"` -> `"/"`
    - `"arlog"` -> `"/arlog"`
    - `"docs"` + `"arlog"` -> `"/docs/arlog"` (or `"/docs"` on root docs)
    - `"docs"` + `"skills"` -> `"/docs/skills"`
    - `"docs"` + `"mission_control"` -> `"/docs/mission-control"`
- Strict manifest parser (`parseBundleManifest(raw: unknown): BundleManifest | null`):
  - Validates `schema_version === 1`, non-empty version strings, array bounds (`<= 16` artifacts, `<= 32` skills), exact 64-hex `sha256`, finite positive `size_bytes <= MAX_SINGLE_ARCHIVE_BYTES`, and `url` strictly matching `/downloads/[A-Za-z0-9._-]+`. Fails closed (`null`) on malformed payloads.

## 4. Data Layout / Execution Mechanics
- **Packaging (`scripts/package-arlog-bundle.sh`):**
  - Mode `--build` (maintainer refresh): copies `arlog` binary + global skill files (explicitly excluding `*:Zone.Identifier` and hidden files), embeds clean `install.sh` and `README.md`, builds deterministic tarballs (`--sort=name --owner=0 --group=0 --numeric-owner`, `gzip -n`), writes `SHA256SUMS` and `manifest.json`, then runs `--verify`.
  - Mode `--verify` (quality gate / CI): verifies all required files exist, checks total & per-file byte caps, verifies `sha256sum -c --strict SHA256SUMS`, verifies `manifest.json` digests & byte lengths match disk files 1:1, inspects `tar -tzf` entries of every `.tar.gz` to assert zero absolute paths, zero `..` segments, and zero `:Zone.Identifier` entries.
- **Server Serving (`crates/server-control`):**
  - Synchronous, zero-disk-I/O embedded lookup via `EmbeddedUiAssets::get(rel)` with `apply_security_headers` applied unconditionally on all responses (`200`, `404`, `503`).
  - `Content-Disposition` attached only after `sanitize_asset_path` succeeds and basename passes strict `[A-Za-z0-9._-]+` validation.
- **Browser Lifecycle (`web-ui`):**
  - On bootstrap, `resolveRoute(window.location.pathname)` initializes `activeTab` and `docsSection` before first render so `/arlog` and `/docs/*` open immediately without flash.
  - Navigation clicks dispatch `select_tab` / `select_docs_section` and push clean URLs via `history.pushState`; `window.addEventListener("popstate", ...)` syncs Back/Forward cleanly.
  - `/arlog` fetches `/downloads/manifest.json` once asynchronously (capped at `64 KiB` text length, validated by `parseBundleManifest`) to update exact byte sizes & SHA-256 digests while keeping static defaults immediately visible.
  - All DOM updates strictly use `document.createElement` + `textContent` (zero `innerHTML`, zero inline `style`).

## 5. Failure & Safety Matrix
| Adversarial Input / Fault | Detection Mechanism | Required Behavior | Max Resource Impact |
| :--- | :--- | :--- | :--- |
| `GET /arlog/../Cargo.toml` or `GET /downloads/..%2findex.html` | Axum exact route + `sanitize_asset_path` | Return HTTP `404` + all 4 security headers | O(path len <= 256 B), zero allocation |
| `GET /docs/evil` or `GET /unknown-route` | Not in explicit SPA route table; fails `content_type_for_path` | Return HTTP `404` + all 4 security headers (NO SPA fallback) | O(path len <= 256 B) |
| `GET /evil.tar.gz` or `GET /assets/script.sh` or `GET /SHA256SUMS` | `content_type_for_path` prefix check (`downloads/` only) | Return HTTP `404` + all 4 security headers | O(path len <= 256 B) |
| `POST /arlog` or `POST /docs` or `POST /downloads/manifest.json` | Axum `get(...)` method gate | Return HTTP `405 Method Not Allowed` | O(1) |
| Malformed/oversized `manifest.json` (`> 64 KiB` or bad `sha256`/`url`) | `parseBundleManifest` fail-closed validation | Ignore bad payload, retain safe defaults, surface warning notice | `<= 64 KiB` bounded parse |
| Archive with `:Zone.Identifier`, `../`, or `> 3 MiB` | `scripts/package-arlog-bundle.sh --verify` | Fail quality gate with non-zero exit code | Build-time abort |
| Tampered bundle downloaded by `install.sh` | `sha256sum -c` / `shasum -a 256 -c` before unpack | Abort install with non-zero exit before touching `~/.local/bin` or skills dir | Temporary dir cleaned on EXIT trap |
| XSS payload in docs search box (`<img onerror=...>`) | `textContent`-only rendering + `128`-char input slice | Treated strictly as plain substring filter; zero HTML parsing | O(docs entries) |

## 6. Falsifiable Acceptance Oracles
1. **Oracle 1 (Explicit SPA Routes & Security Headers):** Live `server-control` returns `200`, `text/html; charset=utf-8`, `Cache-Control: no-cache`, and all 4 security headers (`nosniff`, `no-referrer`, `DENY`, exact `CONTENT_SECURITY_POLICY`) for `/`, `/arlog`, `/arlog/`, `/docs`, `/docs/`, `/docs/arlog`, `/docs/skills`, `/docs/mission-control`, while returning `404` + security headers for `/docs/unknown`, `/arlog/unknown`, and `/unknown.txt`, and `405` for `POST /arlog` and `POST /docs`.
2. **Oracle 2 (Prefix-Scoped Download Serving & Headers):** `GET /downloads/manifest.json` returns `200` (`application/json`, `no-cache`), `GET /downloads/SHA256SUMS` returns `200` (`text/plain; charset=utf-8`, `no-cache`), `GET /downloads/install.sh` returns `200` (`text/plain; charset=utf-8`, `attachment; filename="install.sh"`, `no-cache`), and `GET /downloads/arlog-v1.0.0-linux-x86_64-bundle.tar.gz` + `agent-skills-v1.0.0.tar.gz` return `200` (`application/gzip`, `attachment; filename="..."`, `public, max-age=86400`), all with 4 security headers; meanwhile `content_type_for_path("evil.tar.gz")`, `content_type_for_path("assets/run.sh")`, and `content_type_for_path("SHA256SUMS")` all return `None`.
3. **Oracle 3 (Bundle Packaging & Integrity Gate):** `bash scripts/package-arlog-bundle.sh --verify` exits `0`, confirms `total <= 4 MiB`, confirms `sha256sum -c --strict`, confirms `manifest.json` matches actual files and digests, and confirms zero `..`, leading `/`, or `:Zone.Identifier` entries inside both tarballs.
4. **Oracle 4 (Installer End-to-End Dry Verification):** Running `web-ui/public/downloads/install.sh` against a local mock HTTP server in a temp sandbox succeeds on valid SHA-256 (installing `arlog` and all 6 skills) and aborts non-zero without writing files when SHA-256 mismatches.
5. **Oracle 5 (SPA Router & Store Unit Tests):** Vitest verifies `resolveRoute` / `routeToPathname` for all valid & unknown paths, `parseBundleManifest` accepting valid manifests and rejecting invalid URLs/hashes/oversized payloads, and `filterDocEntries` handling empty, matching, non-matching, and `>128`-char queries safely.
6. **Oracle 6 (Zero-Dep & Full Repo Quality Gate):** `web-ui/package.json` `"dependencies"` remains `{}`, `Cargo.toml` dependencies remain unchanged, and `./scripts/quality-gates.sh` passes cleanly with zero warnings.

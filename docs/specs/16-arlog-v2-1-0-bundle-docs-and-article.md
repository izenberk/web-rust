# Technical Spec 16: `arlog` v2.1.0 Bundle Repackaging, Docs Sync & Editorial Article

- **Status:** `LOCKED` (User-directed goal `#1`: `"Update website and write article for arlog v2.1"`)
- **Owner Mode:** `agent-delegated`
- **Task:** `arlog-v2-1-update`
- **Target Paths:**
  - `docs/specs/16-arlog-v2-1-0-bundle-docs-and-article.md`
  - `scripts/package-arlog-bundle.sh`, `scripts/quality-gates.sh`
  - `web-ui/public/downloads/*`
  - `content/tools/arlog.md`, `content/tools/agent-skills.md`
  - `content/articles/arlog-v2-1-zero-knowledge-e2ee-ledger-sync.md`
  - `crates/content-store/src/store.rs`, `crates/content-store/tests/acceptance.rs`
  - `web-ui/src/content/arlogToolkit.ts`, `web-ui/src/content/toolsDocs.ts`
  - `web-ui/src/__tests__/arlogDocs.test.ts`
  - `crates/web-ssr/src/pages.rs`, `crates/web-ssr/tests/acceptance.rs`
  - `crates/server-control/src/editorial.rs`
  - `crates/server-control/tests/slice07_oracles.rs`, `crates/server-control/tests/slice09_oracles.rs`

---

## 1. Scope & Explicit Non-Goals

### In Scope
1. **Bundle Repackaging (`v2.1.0`):**
   - Repackage `web-ui/public/downloads/` for `arlog` `v2.1.0` from `/home/izenberk/.local/bin/arlog` (Linux `x86_64` ELF PIE binary):
     - Remove superseded `v1.4.1` archives (`arlog-v1.4.1-linux-x86_64-bundle.tar.gz`, `agent-skills-v1.4.1.tar.gz`).
     - Emit deterministic `arlog-v2.1.0-linux-x86_64-bundle.tar.gz`, `agent-skills-v2.1.0.tar.gz`, `install.sh`, `SHA256SUMS`, and `manifest.json`.
     - Accurately label the binary platform in `manifest.json`, `editorial.rs`, and `pages.rs` (`linux-x86_64 (glibc)` matching the actual stripped dynamically-linked PIE binary rather than `static-pie`).
   - Keep `DEFAULT_BUNDLE_MANIFEST` (`web-ui/src/content/arlogToolkit.ts`), `default_arlog_variations()` (`crates/web-ssr/src/pages.rs`), and Rust/TS tests in exact SHA-256, byte-size, `generated_utc`, and `2.1.0` parity with `web-ui/public/downloads/manifest.json`.
2. **Website & Docs Sync for `arlog v2.1.0`:**
   - Update `content/tools/arlog.md`, `content/tools/agent-skills.md`, `web-ui/src/content/arlogToolkit.ts`, `web-ui/src/content/toolsDocs.ts`, `crates/web-ssr/src/pages.rs`, and `crates/server-control/src/editorial.rs` to reflect `arlog v2.1.0` (`arlog-ops` v2.1):
     - **Slim Offline MCP Core (11 tools; 6 read-only):** 100% local/offline stdio server; all identity, key, sync, and relay operations remain strictly Tier-2 `HumanCli`.
     - **Cross-Machine Identity & Ed25519 Event Attestation (`arlog machine`):** external `0600` keystore (`~/.arlog/keystore` or `$ARLOG_KEYSTORE_DIR`), `.arlog/machines.json` peer registry (max `32` machines), machine-local `.arlog/config.json`, `actor@machine_id` claim provenance, `arlog verify` / `arlog_verify_chain` checking BLAKE3 + Ed25519 signatures (`UNTRUSTED_MACHINE_SIGNATURE`), and monotonic `arlog machine revoke` (relay SSE eviction before local registry update).
     - **Workspace Root Authority & Recovery Tokens (`arlog key`):** `init-root`, `export-recovery` / `import-recovery` (`arlog-rec-v2:` / Argon2id `arlog-rec-v2p:`), `export-root` / `import-root` (`arlog-root-v2:` / `arlog-root-v2p:`).
     - **End-to-End Encrypted Multi-Machine Sync (`arlog sync`):** signed E2EE `ARLOGBN2` snapshots (`<= 64 MiB`) over Git orphan refs (`refs/arlog/<ws>/machines/<machine_id>`), zero-knowledge relay (`--relay <URL>` + `arlog sync watch` with `250ms` stat poller, `2s`/`10s` debounce, SSE + `30s` fallback poll, per-peer quarantine, `Zeroizing` passphrase cleanup), and air-gapped portable bundles (`export`/`import`); fast-forward linear chains and deterministic `<= 64 B` auto-fork on offline divergence.
     - **Zero-Knowledge Live Sync Relay (`arlog serve` — Private Network Only):** `bootstrap`, `run` (default `127.0.0.1:8787`, `2 GiB` quota, `<= 32` conns / `<= 24` SSE, `<= 64 MiB` snapshots; front with LAN/Tailscale/WireGuard/SSH tunnel), and `status`.
     - **Cross-Machine OS Proofs (`EnvFingerprint`):** attested remote `GREEN` proofs on matching clean `HEAD` accepted by default (unless `require_local_env_proof` is configured), flagging `CROSS_ENV_PROOF_MISMATCH` on environment drift.
   - Keep `content/tools/arlog.md` and `content/tools/agent-skills.md` frontmatter `summary` strictly within `MAX_SUMMARY_CHARS = 320`.
3. **Editorial Deep-Dive Article for `arlog v2.1`:**
   - Author `content/articles/arlog-v2-1-zero-knowledge-e2ee-ledger-sync.md` (published `2026-12-10T10:00:00Z`) covering the v2.1 architecture: keeping MCP 100% offline, Ed25519 attestation & external `0600` keystores, E2EE `ARLOGBN2` snapshots over Git orphan refs / zero-knowledge SSE relay / air-gapped bundles, deterministic divergence auto-forks, monotonic revocation, and cross-machine proof verification (`EnvFingerprint` / `CROSS_ENV_PROOF_MISMATCH`).
   - Register the article in `SEED_ARTICLES` in `crates/content-store/src/store.rs` so fresh deployments, local builds, and SSR/control-plane tests serve `/articles/arlog-v2-1-zero-knowledge-e2ee-ledger-sync`, `/articles`, `/`, `/sitemap.xml`, and `/rss.xml` with the new article.
   - Respect all `content-store` bounds (`MAX_SLUG_BYTES = 80`, `MAX_TITLE_CHARS = 160`, `MAX_SUMMARY_CHARS = 320`, `MAX_TAGS_PER_ARTICLE = 8`, `MAX_TAG_CHARS = 32`, `MAX_ARTICLE_MARKDOWN_BYTES = 262_144`).
4. **Verification Oracles:**
   - Update `web-ui/src/__tests__/arlogDocs.test.ts` to assert `arlog_version === "2.1.0"`, positive search oracles for v2.1 features (`arlog machine`, `arlog sync`, `arlog serve`, `ARLOGBN2`, `Ed25519`, `CROSS_ENV_PROOF_MISMATCH`, `arlog key`), and zero hits for removed v1.3.x terms.
   - Update `crates/web-ssr/tests/acceptance.rs`, `crates/server-control/tests/slice07_oracles.rs`, `crates/server-control/tests/slice09_oracles.rs`, and `crates/content-store/tests/acceptance.rs` to assert `2.1.0` bundle serving and the new published `arlog-v2-1-zero-knowledge-e2ee-ledger-sync` article across `/articles/{slug}`, `/sitemap.xml`, and `/rss.xml`.

### Explicit Non-Goals
- No new dependencies in `Cargo.toml` or `package.json`.
- No edits to `.arlog/config.json` (Tier-2 human-owned workspace config).
- No changes to `ContentStore::load_or_seed` non-overwrite semantics (never silently re-seed over an already-populated VPS `data_dir`).
- No `Cargo.toml` version bump, git tag, or `git push` unless explicitly requested (commit locally on `main` before final `arlog_run_proof` calls so `GitStateBinding` verifies a clean `HEAD` without `digest_truncated`).

---

## 2. Public Contracts & Compile-Time Bounds

- **Artifact Size Ceilings (enforced in `scripts/package-arlog-bundle.sh --verify` and `parseBundleManifest`):**
  - `MAX_TOTAL_BYTES = 4,194,304` (4 MiB across all files in `web-ui/public/downloads/`)
  - `MAX_SINGLE_ARCHIVE_BYTES = 3,145,728` (3 MiB per `.tar.gz`)
  - `MAX_MANIFEST_BYTES = 65,536` (64 KiB)
  - `MAX_SHA256SUMS_BYTES = 8,192` (8 KiB)
- **Manifest Schema (`schema_version: 1`):**
  - `bundle_version`: `"2.1.0"`
  - `arlog_version`: `"2.1.0"`
  - `artifacts`: 3 items (`arlog-v2.1.0-linux-x86_64-bundle.tar.gz`, `agent-skills-v2.1.0.tar.gz`, `install.sh`) with verified `size_bytes` and lowercase 64-hex `sha256`.
  - `skills`: 5 items (`req-analyzer`, `jit-spec`, `spec-implement`, `redteam-review`, `session-handoff`).
- **Docs Filter Bound:** `MAX_DOC_SEARCH_CHARS = 128` unchanged.
- **Content Store Bounds:** `MAX_SLUG_BYTES = 80`, `MAX_TITLE_CHARS = 160`, `MAX_SUMMARY_CHARS = 320`, `MAX_TAGS_PER_ARTICLE = 8`, `MAX_TAG_CHARS = 32`.

---

## 3. Failure Matrix

| Adversarial Input / Fault | Detection Mechanism | Required Behavior | Max Resource Impact |
| :--- | :--- | :--- | :--- |
| Wrong `arlog` binary version during `--build` | `arlog --version` check against `ARLOG_VERSION="2.1.0"` | Abort non-zero before writing artifacts | Zero partial writes |
| `arlog v2.1.0` archive exceeds `3 MiB` or total exceeds `4 MiB` | `verify_bundle()` & `parseBundleManifest` size checks | Fail build/tests non-zero | Bounded disk/RAM |
| `arlog-ops` bundled inside `.tar.gz` or missing `references/cli.md` on full install | `verify_bundle()` archive scan & mock-server oracle | Fail verification non-zero | Temp dir cleaned on EXIT |
| Frontmatter summary/title/slug exceeds `content-store` bounds | `ContentStore::load_or_seed` & acceptance tests | Fail compilation/tests immediately | Zero runtime allocation |
| Stale `1.4.1` version strings or SHA-256 drift across TS/Rust/downloads | Vitest parity, `web-ssr` acceptance, `slice07_oracles`, `slice09_oracles` | Fail CI / quality gates | Zero runtime allocation |
| Post-proof edits causing `STALE_PROOF` | `arlog` `GitStateBinding` | Finish all edits before final `arlog_run_proof` calls | Zero stale proofs |

---

## 4. Falsifiable Acceptance Oracles

1. `bash scripts/package-arlog-bundle.sh --verify` exits `0` and verifies exact SHA-256 parity across `SHA256SUMS`, `manifest.json`, and all 3 downloadable files (`<= 4 MiB` total, each archive `<= 3 MiB`), `arlog 2.1.0` execution, `arlog-ops/SKILL.md` + `arlog-ops/references/cli.md` install in `full` mode, exclusion in `skills-only`, and fail-closed tamper rejection.
2. `npm --prefix web-ui run test` asserts exact SHA-256, byte-size, `arlog_version == "2.1.0"`, 5-skill parity, positive v2.1 search oracles (`arlog machine`, `arlog sync`, `arlog serve`, `ARLOGBN2`, `Ed25519`, `CROSS_ENV_PROOF_MISMATCH`, `arlog key`), and zero hits for removed v1.3.x orchestration terms.
3. `cargo test --workspace` proves `/tools/arlog`, `/tools/agent-skills`, `/downloads/manifest.json`, `/downloads/SHA256SUMS`, `/downloads/install.sh`, both `v2.1.0` `.tar.gz` archives, and `/articles/arlog-v2-1-zero-knowledge-e2ee-ledger-sync` (plus `/sitemap.xml` and `/rss.xml`) serve `200 OK` with exact headers, security headers, and `2.1.0` metadata.
4. `./scripts/quality-gates.sh` exits `0` cleanly.
5. `arlog_run_proof` records fresh OS-verified `GREEN` proofs after all edits, and `arlog-v2-1-update` is marked `COMPLETED` with exact proof seq citations.

# Technical Spec 17: `arlog` v2.2.0 Bundle Repackaging & Website Docs Sync

- **Status:** `LOCKED` (User-directed goal `#14`: `"Update website for arlog v2.2"`)
- **Owner Mode:** `agent-delegated`
- **Task:** `arlog-v2-2-update`
- **Target Paths:**
  - `docs/specs/17-arlog-v2-2-0-bundle-and-docs-sync.md`
  - `scripts/package-arlog-bundle.sh`, `scripts/quality-gates.sh`
  - `web-ui/public/downloads/*`
  - `content/tools/arlog.md`, `content/tools/agent-skills.md`
  - `web-ui/src/content/arlogToolkit.ts`, `web-ui/src/content/toolsDocs.ts`
  - `web-ui/src/__tests__/arlogDocs.test.ts`
  - `crates/web-ssr/src/pages.rs`, `crates/web-ssr/tests/acceptance.rs`
  - `crates/server-control/src/editorial.rs`
  - `crates/server-control/tests/slice07_oracles.rs`, `crates/server-control/tests/slice09_oracles.rs`

---

## 1. Scope & Explicit Non-Goals

### In Scope
1. **Bundle Repackaging (`v2.2.0`):**
   - Repackage `web-ui/public/downloads/` for `arlog` `v2.2.0` from `/home/izenberk/.local/bin/arlog` (Linux `x86_64` static-PIE stripped binary):
     - Remove superseded `v2.1.0` archives (`arlog-v2.1.0-linux-x86_64-bundle.tar.gz`, `agent-skills-v2.1.0.tar.gz`).
     - Emit deterministic `arlog-v2.2.0-linux-x86_64-bundle.tar.gz`, `agent-skills-v2.2.0.tar.gz`, `install.sh`, `SHA256SUMS`, and `manifest.json`.
     - Accurately label the binary platform in `manifest.json`, `editorial.rs`, and `pages.rs` (`linux-x86_64 (static-pie)` matching the stripped static-PIE binary).
   - Keep `DEFAULT_BUNDLE_MANIFEST` (`web-ui/src/content/arlogToolkit.ts`), `default_arlog_variations()` (`crates/web-ssr/src/pages.rs`), and Rust/TS tests in exact SHA-256, byte-size, `generated_utc`, and `2.2.0` parity with `web-ui/public/downloads/manifest.json`.
2. **Website & Docs Sync for `arlog v2.2.0` (`arlog-ops` v2.2):**
   - Update `content/tools/arlog.md`, `content/tools/agent-skills.md`, `web-ui/src/content/arlogToolkit.ts`, `web-ui/src/content/toolsDocs.ts`, `crates/web-ssr/src/pages.rs`, and `crates/server-control/src/editorial.rs` to reflect `arlog v2.2.0` (`arlog-ops` v2.2 — MCP Core, Proof Policy & Relay Sync):
     - **Required Proof Suite Gate (`required_completion_suite` / `REQUIRED_SUITE_INCOMPLETE`):** `.arlog/config.json` can declare `required_completion_suite` (e.g. `"default"`), surfaced as `completion_gate.required_suite` in `arlog_get_state(task: "<id>")`; marking `COMPLETED` without passing every required step fails closed with `REQUIRED_SUITE_INCOMPLETE` (exit code 1 on CLI) unless explicitly waived via Tier-2 `human_waiver`.
     - **Proof Environment Scrubbing (`proof_env` / `env_passed_keys`):** Proofs scrub host environment variables by default (`proof_env: { mode: "scrub", passthrough: [...] }`); `arlog_get_proof_detail` exposes `env_passed_keys` and diagnostic `hint` on `RED` failures.
     - **Language Presets (`arlog init --preset rust|node|go|python`):** Opt-in presets populate narrow `allowlist` rules, `proof_suites.default`, `required_completion_suite: "default"`, and stack-specific `proof_env.passthrough` extras in machine-local `.arlog/config.json`.
     - **Static-PIE Linux `x86_64` Binary:** Zero glibc runtime dependency in the packaged Linux `x86_64` binary.
     - Preserve all v2.1.0 offline MCP core (11 tools; 6 read-only), Ed25519 attestation, E2EE `ARLOGBN2` sync, zero-knowledge relay (`arlog serve`), and `EnvFingerprint` cross-machine proof documentation accurately.
   - Keep `content/tools/arlog.md` and `content/tools/agent-skills.md` frontmatter `summary` strictly within `MAX_SUMMARY_CHARS = 320`.
3. **Verification Oracles:**
   - Update `web-ui/src/__tests__/arlogDocs.test.ts` to assert `arlog_version === "2.2.0"`, positive search oracles for v2.2 features (`required_completion_suite`, `REQUIRED_SUITE_INCOMPLETE`, `proof_env`, `env_passed_keys`, `completion_gate.required_suite`, `--preset`), preserve v2.1 search oracles, and assert zero hits for removed v1.3.x terms.
   - Update `crates/web-ssr/tests/acceptance.rs`, `crates/server-control/tests/slice07_oracles.rs`, and `crates/server-control/tests/slice09_oracles.rs` to assert `2.2.0` bundle serving and `/tools/arlog` download hero parity.

### Explicit Non-Goals
- No new editorial article (goal `#14` is `"Update website for arlog v2.2"`; existing historical articles including `arlog-v2-1-zero-knowledge-e2ee-ledger-sync` remain untouched).
- No new dependencies in `Cargo.toml` or `package.json`.
- No edits to `.arlog/config.json` (Tier-2 human-owned workspace config).
- No `Cargo.toml` version bump, git tag, or `git push` unless explicitly requested (commit locally on `main` before final `arlog_run_proof` calls so `GitStateBinding` verifies a clean `HEAD` without `digest_truncated`).

---

## 2. Public Contracts & Compile-Time Bounds

- **Artifact Size Ceilings (enforced in `scripts/package-arlog-bundle.sh --verify` and `parseBundleManifest`):**
  - `MAX_TOTAL_BYTES = 4,194,304` (4 MiB across all files in `web-ui/public/downloads/`)
  - `MAX_SINGLE_ARCHIVE_BYTES = 3,145,728` (3 MiB per `.tar.gz`)
  - `MAX_MANIFEST_BYTES = 65,536` (64 KiB)
  - `MAX_SHA256SUMS_BYTES = 8,192` (8 KiB)
- **Manifest Schema (`schema_version: 1`):**
  - `bundle_version`: `"2.2.0"`
  - `arlog_version`: `"2.2.0"`
  - `artifacts`: 3 items (`arlog-v2.2.0-linux-x86_64-bundle.tar.gz`, `agent-skills-v2.2.0.tar.gz`, `install.sh`) with verified `size_bytes` and lowercase 64-hex `sha256`.
  - `skills`: 5 items (`req-analyzer`, `jit-spec`, `spec-implement`, `redteam-review`, `session-handoff`).
- **Docs Filter Bound:** `MAX_DOC_SEARCH_CHARS = 128` unchanged.
- **Content Store Bounds:** `MAX_SLUG_BYTES = 80`, `MAX_TITLE_CHARS = 160`, `MAX_SUMMARY_CHARS = 320`, `MAX_TAGS_PER_ARTICLE = 8`, `MAX_TAG_CHARS = 32`.

---

## 3. Failure Matrix

| Adversarial Input / Fault | Detection Mechanism | Required Behavior | Max Resource Impact |
| :--- | :--- | :--- | :--- |
| Wrong `arlog` binary version during `--build` | `arlog --version` check against `ARLOG_VERSION="2.2.0"` | Abort non-zero before writing artifacts | Zero partial writes |
| `arlog v2.2.0` archive exceeds `3 MiB` or total exceeds `4 MiB` | `verify_bundle()` & `parseBundleManifest` size checks | Fail build/tests non-zero | Bounded disk/RAM |
| `arlog-ops` bundled inside `.tar.gz` or missing `references/cli.md` on full install | `verify_bundle()` archive scan & mock-server oracle | Fail verification non-zero | Temp dir cleaned on EXIT |
| Frontmatter summary/title/slug exceeds `content-store` bounds | `ContentStore::load_or_seed` & acceptance tests | Fail compilation/tests immediately | Zero runtime allocation |
| Stale `2.1.0` version strings or SHA-256 drift across TS/Rust/downloads | Vitest parity, `web-ssr` acceptance, `slice07_oracles`, `slice09_oracles` | Fail CI / quality gates | Zero runtime allocation |
| Post-proof edits causing `STALE_PROOF` | `arlog` `GitStateBinding` | Commit cleanly and finish all edits before final `arlog_run_proof` calls | Zero stale proofs |

---

## 4. Falsifiable Acceptance Oracles

1. `bash scripts/package-arlog-bundle.sh --verify` exits `0` and verifies exact SHA-256 parity across `SHA256SUMS`, `manifest.json`, and all 3 downloadable files (`<= 4 MiB` total, each archive `<= 3 MiB`), `arlog 2.2.0` execution, `arlog-ops/SKILL.md` + `arlog-ops/references/cli.md` install in `full` mode, exclusion in `skills-only`, and fail-closed tamper rejection.
2. `npm --prefix web-ui run test` asserts exact SHA-256, byte-size, `arlog_version == "2.2.0"`, 5-skill parity, positive v2.2 & v2.1 search oracles (`required_completion_suite`, `REQUIRED_SUITE_INCOMPLETE`, `proof_env`, `env_passed_keys`, `completion_gate.required_suite`, `--preset`, `arlog machine`, `arlog sync`, `arlog serve`, `ARLOGBN2`, `Ed25519`, `CROSS_ENV_PROOF_MISMATCH`, `arlog key`), and zero hits for removed v1.3.x orchestration terms.
3. `cargo test --workspace` proves `/tools/arlog`, `/tools/agent-skills`, `/downloads/manifest.json`, `/downloads/SHA256SUMS`, `/downloads/install.sh`, and both `v2.2.0` `.tar.gz` archives serve `200 OK` with exact headers, security headers, and `2.2.0` metadata.
4. `./scripts/quality-gates.sh` exits `0` cleanly.
5. `arlog_run_proof` records fresh OS-verified `GREEN` proofs on a clean git tree after all edits, and `arlog-v2-2-update` is marked `COMPLETED` with exact proof seq citations.

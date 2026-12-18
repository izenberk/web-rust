# Technical Spec 15: `arlog` v1.4.1 Bundle Repackaging, Lean Ledger Docs Sync & `v0.2.6` Release

- **Status:** `LOCKED` (User-directed cutoff update for `arlog v1.4.1` + `v0.2.6` release; `.arlog/` intentionally untouched pending operator re-init)
- **Owner Mode:** `agent-delegated`
- **Target Paths:**
  - `docs/specs/15-arlog-v1-4-1-bundle-and-docs.md`
  - `scripts/package-arlog-bundle.sh`, `scripts/quality-gates.sh`
  - `web-ui/public/downloads/*`
  - `content/tools/arlog.md`, `content/tools/agent-skills.md`
  - `web-ui/src/content/arlogToolkit.ts`, `web-ui/src/content/toolsDocs.ts`
  - `web-ui/src/__tests__/arlogDocs.test.ts`
  - `crates/web-ssr/src/pages.rs`, `crates/web-ssr/tests/acceptance.rs`
  - `crates/server-control/tests/slice07_oracles.rs`, `crates/server-control/tests/slice09_oracles.rs`
  - `Cargo.toml`, `Cargo.lock` (release bump `0.2.5` -> `0.2.6`)

---

## 1. Scope & Explicit Non-Goals

### In Scope
1. **Bundle Repackaging (`v1.4.1`):**
   - Repackage `web-ui/public/downloads/` for `arlog` `v1.4.1` from `/home/izenberk/.local/bin/arlog` (`static-pie` Linux x86_64):
     - Remove superseded `v1.3.1` archives (`arlog-v1.3.1-linux-x86_64-bundle.tar.gz`, `agent-skills-v1.3.1.tar.gz`).
     - Emit deterministic `arlog-v1.4.1-linux-x86_64-bundle.tar.gz`, `agent-skills-v1.4.1.tar.gz`, `install.sh`, `SHA256SUMS`, and `manifest.json`.
   - Keep `DEFAULT_BUNDLE_MANIFEST` (`web-ui/src/content/arlogToolkit.ts`), `default_arlog_variations()` (`crates/web-ssr/src/pages.rs`), and Rust/TS tests in exact SHA-256, byte-size, `generated_utc`, and `1.4.1` parity with `web-ui/public/downloads/manifest.json`.
2. **Docs & `/tools` Pivot to `arlog v1.4.1` (Skipping `v1.3.x` Orchestration Ceremony):**
   - Remove all superseded `v1.3.x` orchestration concepts (`arlog mode`, `human_manual`, `master_supervised`, `master_autonomous`, `arlog mode grant`, `arlog mode mcp-config`, `AUTONOMOUS_BUDGET_EXHAUSTED`, Step Contracts `SPEC_LOCKED`/`IMPLEMENTED`/`AUDITED`, `SELF_AUDIT_FORBIDDEN`, audit circuit breaker, `--role` / `ROLE_VIOLATION`, and `arlog_submit_audit_verdict`).
   - Accurately document the lean `arlog v1.4.1` architecture across `content/tools/arlog.md`, `content/tools/agent-skills.md`, `web-ui/src/content/toolsDocs.ts`, `web-ui/src/content/arlogToolkit.ts`, and `crates/web-ssr/src/pages.rs`:
     - **11 strict JSON-RPC 2.0 MCP stdio tools** (6 read/audit `--read-only` safe + 5 Tier-1 write/proof tools); `arlog mcp [--read-only] [--default-actor <NAME>] [--model-id <NAME>]`.
     - **Single-Writer Task Claims:** max 1 active mutating claim per branch (`claim`/`reclaim`/`release` via `state_update` or Tier-2 `arlog claim <T> [--release | --reclaim --reason "<R>"]`); unauthorized writes fail closed with `TASK_CLAIM_VIOLATION`; terminal `COMPLETED`/`CANCELLED` auto-releases claims.
     - **Task-Scoped Handoffs:** `arlog status --task <T> [--max-bytes 512..=8192]` / `arlog_get_state(task, max_bytes)` (default `<= 2 KiB` YAML or JSON `TaskContextPacket` with active goal, claim holder, `spec_path`, `context_files`, `depends_on`, pending gates/alerts, latest proof/rationale, active decisions).
     - **Multi-path `file_diff`:** accepts `path` or `paths: [...]` array.
     - **Read-Only Audit Reviews:** `arlog mcp --read-only` exposes the 6 read/audit tools (`arlog_get_audit_digest` + `arlog_get_proof_detail` + inline BLAKE3 check); the driver logs audit verdicts/findings via `rationale` before fixes.
     - **Git-Bound Stale-Proof Guard & Named Proof Suites:** `arlog_run_proof_suite`, `arlog_run_proof`, `arlog prove (--suite <N> | -- <BIN> [ARGS])`, `GitStateBinding`, `STALE_PROOF`.
     - **Built-in Slim `arlog-ops` Skill (v1.4) + CLI Reference:** `arlog skill print [--cli-ref]` and `arlog skill install (--dir|--project|--claude|--codex|--gemini) [--force]` writing `arlog-ops/SKILL.md` and `arlog-ops/references/cli.md` atomically with symlink rejection.
     - **Tier-2 HumanCli Governance:** `init`, `goal`, `decide`, `approve`, `revoke`, `claim`, `fork`, `unhalt`, `allowlist`, `session new [--carry-open]`, `update`.
   - Keep `content/tools/arlog.md` frontmatter `summary` within `content-store`'s `MAX_SUMMARY_CHARS = 320`.
   - Update `web-ui/src/__tests__/arlogDocs.test.ts` to assert `arlog_version === "1.4.1"`, search hits for v1.4.1 core features (`arlog claim`, `TASK_CLAIM_VIOLATION`, `--task`, `--read-only`, `arlog_get_audit_digest`, `arlog_run_proof_suite`, `STALE_PROOF`, `arlog skill`, `display_tz`, `arlog update`, `arlog report`, `BLAKE3`), and zero hits for removed v1.3.x terms (`master_autonomous`, `arlog mode`, `SELF_AUDIT_FORBIDDEN`, `--role auditor`, `SPEC_LOCKED`, `arlog_submit_audit_verdict`).
3. **Release Bump (`v0.2.6`):**
   - Bump `[workspace.package].version` in `Cargo.toml` from `0.2.5` to `0.2.6` and refresh `Cargo.lock`.
   - Commit cleanly on `main` and create local annotated tag `v0.2.6` (no `git push`).

### Explicit Non-Goals
- Do NOT mutate `.arlog/` (ledger has v1.3.x history incompatible with `arlog v1.4.1` `verify`; user will reset/re-init `.arlog/` afterward).
- No new dependencies in `Cargo.toml` or `package.json`.
- No `git push` to remote origin.

---

## 2. Public Contracts & Compile-Time Bounds

- **Artifact Size Ceilings (enforced in `scripts/package-arlog-bundle.sh --verify` and `parseBundleManifest`):**
  - `MAX_TOTAL_BYTES = 4,194,304` (4 MiB across all files in `web-ui/public/downloads/`)
  - `MAX_SINGLE_ARCHIVE_BYTES = 3,145,728` (3 MiB per `.tar.gz`)
  - `MAX_MANIFEST_BYTES = 65,536` (64 KiB)
  - `MAX_SHA256SUMS_BYTES = 8,192` (8 KiB)
- **Manifest Schema (`schema_version: 1`):**
  - `bundle_version`: `"1.4.1"`
  - `arlog_version`: `"1.4.1"`
  - `artifacts`: 3 items (`arlog-v1.4.1-linux-x86_64-bundle.tar.gz`, `agent-skills-v1.4.1.tar.gz`, `install.sh`) with verified `size_bytes` and lowercase 64-hex `sha256`.
  - `skills`: 5 items (`req-analyzer`, `jit-spec`, `spec-implement`, `redteam-review`, `session-handoff`).
- **Docs Filter Bound:** `MAX_DOC_SEARCH_CHARS = 128` unchanged.
- **Content Store Bound:** `MAX_SUMMARY_CHARS = 320` for tool frontmatter `summary`.

---

## 3. Falsifiable Acceptance Oracles

1. `bash scripts/package-arlog-bundle.sh --verify` exits `0` and verifies exact SHA-256 parity across `SHA256SUMS`, `manifest.json`, and all 3 downloadable files (`<= 4 MiB` total, each archive `<= 3 MiB`), `arlog 1.4.1` binary execution, `arlog-ops/SKILL.md` + `arlog-ops/references/cli.md` install in `full` mode, exclusion in `skills-only`, and fail-closed tamper rejection.
2. `npm --prefix web-ui run test` asserts exact SHA-256, byte-size, `arlog_version == "1.4.1"`, 5-skill parity, positive v1.4.1 search oracles, and zero hits for removed v1.3.x orchestration terms.
3. `cargo test --workspace --locked` proves `/tools/arlog`, `/tools/agent-skills`, `/downloads/manifest.json`, `/downloads/SHA256SUMS`, `/downloads/install.sh`, and both `v1.4.1` `.tar.gz` archives serve `200 OK` with exact headers, security headers, and `1.4.1` metadata.
4. `./scripts/quality-gates.sh` exits `0` cleanly.
5. `git status` is clean, `.arlog/` is untouched, `Cargo.toml`/`Cargo.lock` reflect `0.2.6`, and local annotated tag `v0.2.6` points to `HEAD`.

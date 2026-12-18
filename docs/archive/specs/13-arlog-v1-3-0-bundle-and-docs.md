# Technical Spec 13: `arlog` v1.3.0 Bundle Repackaging & Orchestration Upgrade Docs

- **Status:** `LOCKED` (Tier-2 `master_autonomous` grant `#110` for 2 tasks)
- **Owner Mode:** `agent-delegated`
- **Tasks:**
  1. `arlog-v1-3-0-bundle` — Repackage `v1.3.0` static binary + 5 workflow skills bundle, verify `arlog-ops/SKILL.md` + `arlog-ops/references/cli.md` install, sync manifest/SSR defaults and Rust/TS bundle oracles.
  2. `arlog-v1-3-0-docs` (`depends_on: ["arlog-v1-3-0-bundle"]`) — Sync editorial Markdown, Mission Control `/docs` & `/arlog` catalogs, SSR hero copy, and Vitest docs search oracles for the `arlog v1.3.0` Orchestration Upgrade.
- **Target Paths:**
  - Task 1 (`arlog-v1-3-0-bundle`):
    - `docs/specs/13-arlog-v1-3-0-bundle-and-docs.md`
    - `scripts/package-arlog-bundle.sh`, `scripts/quality-gates.sh`
    - `web-ui/public/downloads/*`
    - `web-ui/src/content/arlogToolkit.ts` (`DEFAULT_BUNDLE_MANIFEST`)
    - `web-ui/src/__tests__/arlogDocs.test.ts` (version parity)
    - `crates/web-ssr/src/pages.rs`, `crates/web-ssr/tests/acceptance.rs`
    - `crates/server-control/tests/slice07_oracles.rs`, `crates/server-control/tests/slice09_oracles.rs`
  - Task 2 (`arlog-v1-3-0-docs`):
    - `content/tools/arlog.md`, `content/tools/agent-skills.md`
    - `web-ui/src/content/arlogToolkit.ts` (trust tiers, skill cards, quickstart)
    - `web-ui/src/content/toolsDocs.ts`
    - `web-ui/src/__tests__/arlogDocs.test.ts` (v1.3.0 orchestration search oracles)
    - `crates/web-ssr/src/pages.rs` (editorial hero/meta copy)

---

## 1. Scope & Explicit Non-Goals

### In Scope
1. **Task 1 (`arlog-v1-3-0-bundle`):**
   - Repackage `web-ui/public/downloads/` for `arlog` `v1.3.0` from `/home/izenberk/.local/bin/arlog` (`static-pie` Linux x86_64):
     - Remove superseded `v1.2.0` archives (`arlog-v1.2.0-linux-x86_64-bundle.tar.gz`, `agent-skills-v1.2.0.tar.gz`).
     - Emit deterministic `arlog-v1.3.0-linux-x86_64-bundle.tar.gz`, `agent-skills-v1.3.0.tar.gz`, `install.sh`, `SHA256SUMS`, and `manifest.json`.
   - Extend `scripts/package-arlog-bundle.sh --verify` mock-server oracle to verify `arlog skill install --dir <SKILLS_DIR> --force` installs **both** `arlog-ops/SKILL.md` **and** `arlog-ops/references/cli.md` in `full` mode (and neither in `skills-only` or tampered failure runs).
   - Keep `DEFAULT_BUNDLE_MANIFEST` (`web-ui/src/content/arlogToolkit.ts`), `default_arlog_variations()` (`crates/web-ssr/src/pages.rs`), and Rust/TS tests in exact SHA-256, size, and `1.3.0` parity with `web-ui/public/downloads/manifest.json`.
2. **Task 2 (`arlog-v1-3-0-docs`):**
   - Update `content/tools/arlog.md`, `content/tools/agent-skills.md`, `web-ui/src/content/toolsDocs.ts`, `web-ui/src/content/arlogToolkit.ts`, and `crates/web-ssr/src/pages.rs` copy for the `arlog v1.3.0` Orchestration Upgrade:
     - Orchestration modes (`human_manual`, `master_supervised`, `master_autonomous`) via Tier-2 `arlog mode show|set|grant|revoke-grant` (`max_audit_rounds` `1..=10`, default `3`; `autonomous_max_tasks` `1..=20`, default `5`; `AUTONOMOUS_BUDGET_EXHAUSTED` fail-closed at `N + 1`).
     - Single-writer task claims (`claim`/`reclaim`/`release`, `arlog claim`, `TASK_CLAIM_VIOLATION`, auto-release on `SPEC_LOCKED`/`IMPLEMENTED`/`COMPLETED`/`CANCELLED`).
     - Step Contract governance (`SPEC_LOCKED` → `IMPLEMENTED` → `AUDITED` → `COMPLETED`) with `spec_path`, `context_files`, `depends_on`, `task_class` (`feature` vs. `chore`).
     - Distinct-actor audit & circuit breaker (`SELF_AUDIT_FORBIDDEN`, `NEEDS_REMEDIATION` rollback to `SPEC_LOCKED` requiring fresh post-rollback `Proof(GREEN)`, auto-blocking `ESCALATE` gate at `max_audit_rounds`, Tier-2 `arlog approve` reset).
     - Process-level MCP `--role <orchestrator|architect|implementer|auditor>` (`ROLE_VIOLATION`), `--default-actor`, `--model-id`, and task-scoped handoffs (`arlog status --task <T> --max-bytes <512..=8192>` / `arlog_get_state(task, max_bytes)`).
     - Built-in slim `arlog-ops` skill (`arlog skill print [--cli-ref]`, `arlog skill install` writing both `SKILL.md` and `references/cli.md`).

### Explicit Non-Goals
- No new dependencies in `Cargo.toml` or `package.json`.
- No workspace version bump (`Cargo.toml` stays `0.2.3`) or `git push`.
- No edits to `.arlog/config.json` (Tier-2 human-owned workspace config).

---

## 2. Public Contracts & Compile-Time Bounds

- **Artifact Size Ceilings (enforced in `scripts/package-arlog-bundle.sh --verify` and `parseBundleManifest`):**
  - `MAX_TOTAL_BYTES = 4,194,304` (4 MiB across all files in `web-ui/public/downloads/`)
  - `MAX_SINGLE_ARCHIVE_BYTES = 3,145,728` (3 MiB per `.tar.gz`)
  - `MAX_MANIFEST_BYTES = 65,536` (64 KiB)
  - `MAX_SHA256SUMS_BYTES = 8,192` (8 KiB)
- **Manifest Schema (`schema_version: 1`):**
  - `bundle_version`: `"1.3.0"`
  - `arlog_version`: `"1.3.0"`
  - `artifacts`: 3 items (`arlog-v1.3.0-linux-x86_64-bundle.tar.gz`, `agent-skills-v1.3.0.tar.gz`, `install.sh`) with verified `size_bytes` and lowercase 64-hex `sha256`.
  - `skills`: 5 items (`req-analyzer`, `jit-spec`, `spec-implement`, `redteam-review`, `session-handoff`).
- **Docs Filter Bound:** `MAX_DOC_SEARCH_CHARS = 128` unchanged.

---

## 3. Execution Mechanics & Failure Matrix

| Adversarial Input / Fault | Detection Mechanism | Required Behavior | Max Resource Impact |
| :--- | :--- | :--- | :--- |
| Wrong `arlog` binary version during `--build` | `arlog --version` check against `ARLOG_VERSION="1.3.0"` | Abort build non-zero before writing artifacts | Zero partial writes |
| `arlog-ops` accidentally bundled in either `.tar.gz` | Archive member scan in `verify_bundle()` | Fail verification with explicit assertion error | Bounded temp scan |
| Missing `arlog-ops/references/cli.md` after `full` install | Mock-server post-install assertion in `verify_bundle()` | Fail verification non-zero | Bounded temp dir cleaned on EXIT |
| Tampered archive bytes or SHA-256 mismatch during `install.sh` | `sha256sum -c --strict` prior to extraction | Abort non-zero; leave target `--bin-dir` and `--skills-dir` untouched | `<= 3 MiB` temp dir cleaned on EXIT |
| Manifest or version drift between `public/downloads/manifest.json`, `arlogToolkit.ts`, and `web-ssr` defaults | `web-ui` Vitest parity test + `slice07_oracles` + `slice09_oracles` + `web-ssr` acceptance test | Fail CI / quality gates | Zero runtime allocation |

---

## 4. Falsifiable Acceptance Oracles

1. `bash scripts/package-arlog-bundle.sh --verify` exits `0` and proves:
   - Exact SHA-256 parity across `SHA256SUMS`, `manifest.json`, and all 3 downloadable files (`<= 4 MiB` total, each archive `<= 3 MiB`).
   - Both `v1.3.0` tarballs contain all 5 workflow skills and **do not** contain `skills/arlog-ops/`.
   - Mock-server `--mode full` install installs executable `arlog` (`1.3.0`), all 5 workflow skills, `arlog-ops/SKILL.md`, **and** `arlog-ops/references/cli.md`.
   - Mock-server `--mode skills-only` install installs all 5 workflow skills and neither `bin/arlog` nor `arlog-ops`.
   - Mock-server tampered archive fails closed with non-zero exit and zero files written to target directories.
2. `npm --prefix web-ui run test` asserts exact SHA-256, byte-size, `arlog_version == "1.3.0"`, and 5-skill parity between `DEFAULT_BUNDLE_MANIFEST` and `public/downloads/manifest.json`, plus search hits for `master_autonomous`, `arlog mode`, `arlog claim`, `SELF_AUDIT_FORBIDDEN`, `--role auditor`, and `SPEC_LOCKED` (in addition to existing v1.2 search oracles).
3. `cargo test --workspace` proves `/tools/arlog`, `/tools/agent-skills`, `/downloads/manifest.json`, `/downloads/SHA256SUMS`, `/downloads/install.sh`, and both `v1.3.0` `.tar.gz` archives serve `200 OK` with exact headers, security headers, and `1.3.0` metadata.
4. `./scripts/quality-gates.sh` exits `0` cleanly (bundle verify + TypeScript typecheck/lint/test/build + `cargo fmt` + `cargo clippy -D warnings` + `cargo test --workspace` + ops deploy suite).

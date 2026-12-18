# Technical Spec 14: `arlog` v1.3.1 Bundle Repackaging, Docs Sync & `v0.2.5` Release

- **Status:** `LOCKED` (Tier-2 `master_autonomous` grant `#136` for 2 tasks)
- **Owner Mode:** `agent-delegated`
- **Tasks (2/2 grant slots — v1.3.1 unified `feature` + `chore` budget):**
  1. `arlog-v1-3-1-update` (`task_class: "feature"`, `step_contract: true`) — Repackage `v1.3.1` static-pie binary + 5 workflow skills bundle, sync manifest/SSR defaults, editorial Markdown, Mission Control `/docs` & `/arlog` catalogs, and Rust/TS parity & search oracles for `arlog v1.3.1`.
  2. `release-v0-2-5` (`task_class: "chore"`, `depends_on: ["arlog-v1-3-1-update"]`) — Bump workspace version from `0.2.4` to `0.2.5` in `Cargo.toml` and `Cargo.lock`, verify `cargo test --workspace --locked` on a clean git tree, and create local annotated tag `v0.2.5` (no `git push`).
- **Target Paths:**
  - Task 1 (`arlog-v1-3-1-update`):
    - `docs/specs/14-arlog-v1-3-1-bundle-and-docs.md`
    - `scripts/package-arlog-bundle.sh`, `scripts/quality-gates.sh`
    - `web-ui/public/downloads/*`
    - `content/tools/arlog.md`, `content/tools/agent-skills.md`
    - `web-ui/src/content/arlogToolkit.ts`, `web-ui/src/content/toolsDocs.ts`
    - `web-ui/src/__tests__/arlogDocs.test.ts`
    - `crates/web-ssr/src/pages.rs`, `crates/web-ssr/tests/acceptance.rs`
    - `crates/server-control/tests/slice07_oracles.rs`, `crates/server-control/tests/slice09_oracles.rs`
  - Task 2 (`release-v0-2-5`):
    - `Cargo.toml`, `Cargo.lock`

---

## 1. Scope & Explicit Non-Goals

### In Scope
1. **Task 1 (`arlog-v1-3-1-update`):**
   - Repackage `web-ui/public/downloads/` for `arlog` `v1.3.1` from `/home/izenberk/.local/bin/arlog` (`static-pie` Linux x86_64):
     - Remove superseded `v1.3.0` archives (`arlog-v1.3.0-linux-x86_64-bundle.tar.gz`, `agent-skills-v1.3.0.tar.gz`).
     - Emit deterministic `arlog-v1.3.1-linux-x86_64-bundle.tar.gz`, `agent-skills-v1.3.1.tar.gz`, `install.sh`, `SHA256SUMS`, and `manifest.json`.
   - Keep `DEFAULT_BUNDLE_MANIFEST` (`web-ui/src/content/arlogToolkit.ts`), `default_arlog_variations()` (`crates/web-ssr/src/pages.rs`), and Rust/TS tests in exact SHA-256, byte-size, and `1.3.1` parity with `web-ui/public/downloads/manifest.json`.
   - Sync `content/tools/arlog.md`, `content/tools/agent-skills.md`, `web-ui/src/content/toolsDocs.ts`, `web-ui/src/content/arlogToolkit.ts`, and `crates/web-ssr/src/pages.rs` for `arlog v1.3.1`:
     - **12 MCP stdio tools** (up from 11): dedicated `arlog_submit_audit_verdict` (`task`, `outcome: "PASS" | "NEEDS_REMEDIATION"`, `summary <= 2,048` B) — the sole write tool advertised on `--role auditor` (7 tools total on `--role auditor`; safe to pre-approve in host CLIs; legacy verdict-only `arlog_append_event` remains accepted).
     - **`arlog mode mcp-config`** (`[--binary <PATH>] [--orchestrator-model <ID>] [--architect-model <ID>] [--implementer-model <ID>] [--auditor-model <ID>]`) — read-only multi-role `.mcp.json` snippet generator (`arlog-orchestrator`, `arlog-architect`, `arlog-implementer`, `arlog-auditor`; rejects `--branch`).
     - **`file_diff` multi-path support:** accepts `paths: [...]` array or `path`.
     - **Unified `master_autonomous` run grant budget:** an active Tier-2 run grant (`arlog mode grant --tasks <1..=20>`, default `5`) pre-authorizes up to `N` total tasks where both `feature` Step Contract and `chore` tasks consume 1 slot, failing closed at `N + 1` (`AUTONOMOUS_BUDGET_EXHAUSTED`).
     - **Delegated subagent claim discipline:** when delegating to a separate implementer subagent, let the implementer claim after `SPEC_LOCKED` rather than pre-claiming under the orchestrator actor.
     - Built-in `arlog-ops` v1.3.1 (`SKILL.md` + `references/cli.md`) shipped inside the `arlog v1.3.1` binary via `arlog skill install`.
   - Extend `web-ui/src/__tests__/arlogDocs.test.ts` with search oracles for `arlog_submit_audit_verdict` and `arlog mode mcp-config` (preserving all existing v1.2/v1.3.0 oracles and `MAX_DOC_SEARCH_CHARS = 128`) and assert `arlog_version === "1.3.1"`.
2. **Task 2 (`release-v0-2-5`):**
   - Bump `[workspace.package].version` in `Cargo.toml` from `0.2.4` to `0.2.5` and refresh `Cargo.lock`.
   - Commit cleanly on `main`, run OS-verified `cargo test --workspace --locked`, and create local annotated tag `v0.2.5`.

### Explicit Non-Goals
- No new dependencies in `Cargo.toml` or `package.json`.
- No edits to `.arlog/config.json` (Tier-2 human-owned workspace config).
- No `git push` to remote origin (leave clean commits + annotated tag `v0.2.5` ready for operator push).

---

## 2. Public Contracts & Compile-Time Bounds

- **Artifact Size Ceilings (enforced in `scripts/package-arlog-bundle.sh --verify` and `parseBundleManifest`):**
  - `MAX_TOTAL_BYTES = 4,194,304` (4 MiB across all files in `web-ui/public/downloads/`)
  - `MAX_SINGLE_ARCHIVE_BYTES = 3,145,728` (3 MiB per `.tar.gz`)
  - `MAX_MANIFEST_BYTES = 65,536` (64 KiB)
  - `MAX_SHA256SUMS_BYTES = 8,192` (8 KiB)
- **Manifest Schema (`schema_version: 1`):**
  - `bundle_version`: `"1.3.1"`
  - `arlog_version`: `"1.3.1"`
  - `artifacts`: 3 items (`arlog-v1.3.1-linux-x86_64-bundle.tar.gz`, `agent-skills-v1.3.1.tar.gz`, `install.sh`) with verified `size_bytes` and lowercase 64-hex `sha256`.
  - `skills`: 5 items (`req-analyzer`, `jit-spec`, `spec-implement`, `redteam-review`, `session-handoff`).
- **Docs Filter Bound:** `MAX_DOC_SEARCH_CHARS = 128` unchanged.

---

## 3. Execution Mechanics & Failure Matrix

| Adversarial Input / Fault | Detection Mechanism | Required Behavior | Max Resource Impact |
| :--- | :--- | :--- | :--- |
| Wrong `arlog` binary version during `--build` | `arlog --version` check against `ARLOG_VERSION="1.3.1"` | Abort build non-zero before writing artifacts | Zero partial writes |
| `arlog-ops` accidentally bundled in either `.tar.gz` | Archive member scan in `verify_bundle()` | Fail verification with explicit assertion error | Bounded temp scan |
| Missing `arlog-ops/references/cli.md` after `full` install | Mock-server post-install assertion in `verify_bundle()` | Fail verification non-zero | Bounded temp dir cleaned on EXIT |
| Tampered archive bytes or SHA-256 mismatch during `install.sh` | `sha256sum -c --strict` prior to extraction | Abort non-zero; leave target `--bin-dir` and `--skills-dir` untouched | `<= 3 MiB` temp dir cleaned on EXIT |
| Manifest, version, or MCP tool-count drift (`1.3.0` / `11` tools) | `web-ui` Vitest parity & search oracles + `slice07_oracles` + `slice09_oracles` + `web-ssr` acceptance + red-team grep | Fail CI / audit | Zero runtime allocation |
| Dirty working tree or post-proof edit during OS verification | `arlog` `GitStateBinding` (`STALE_PROOF` / `digest_truncated`) | Commit cleanly before final `arlog_run_proof` calls; never edit after proof | Zero stale proofs |

---

## 4. Falsifiable Acceptance Oracles

1. `bash scripts/package-arlog-bundle.sh --verify` exits `0` and proves:
   - Exact SHA-256 parity across `SHA256SUMS`, `manifest.json`, and all 3 downloadable files (`<= 4 MiB` total, each archive `<= 3 MiB`).
   - Both `v1.3.1` tarballs contain all 5 workflow skills and **do not** contain `skills/arlog-ops/`.
   - Mock-server `--mode full` install installs executable `arlog` (`1.3.1`), all 5 workflow skills, `arlog-ops/SKILL.md`, and `arlog-ops/references/cli.md`.
   - Mock-server `--mode skills-only` install installs all 5 workflow skills and neither `bin/arlog` nor `arlog-ops`.
   - Mock-server tampered archive fails closed with non-zero exit and zero files written to target directories.
2. `npm --prefix web-ui run test` asserts exact SHA-256, byte-size, `arlog_version == "1.3.1"`, and 5-skill parity between `DEFAULT_BUNDLE_MANIFEST` and `public/downloads/manifest.json`, plus search hits for `arlog_submit_audit_verdict` and `arlog mode mcp-config` (in addition to all existing v1.2/v1.3.0 search oracles).
3. `cargo test --workspace` proves `/tools/arlog`, `/tools/agent-skills`, `/downloads/manifest.json`, `/downloads/SHA256SUMS`, `/downloads/install.sh`, and both `v1.3.1` `.tar.gz` archives serve `200 OK` with exact headers, security headers, and `1.3.1` metadata.
4. `./scripts/quality-gates.sh` exits `0` cleanly (bundle verify + TypeScript typecheck/lint/test/build + `cargo fmt` + `cargo clippy -D warnings` + `cargo test --workspace` + ops deploy suite).
5. Independent distinct-actor `redteam-auditor` submits `arlog_submit_audit_verdict(outcome: "PASS")` on `arlog-v1-3-1-update` against clean-tree OS proofs.
6. For `release-v0-2-5`: `Cargo.toml` and `Cargo.lock` reflect `0.2.5`, clean-tree OS proof `cargo test --workspace --locked` exits `0`, and local annotated tag `v0.2.5` points to the release commit.

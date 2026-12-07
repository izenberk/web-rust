# Technical Spec 11: `arlog` v1.2.0 Bundle, Built-In `arlog-ops` Split & Docs Sync

- **Status:** `LOCKED`
- **Owner Mode:** `agent-delegated` (user-approved scope & packaging split)
- **Target Paths:**
  - `scripts/package-arlog-bundle.sh`, `scripts/quality-gates.sh`
  - `web-ui/public/downloads/*`
  - `content/tools/arlog.md`, `content/tools/agent-skills.md`, `content/about.md`
  - `crates/web-ssr/src/pages.rs`, `crates/web-ssr/tests/acceptance.rs`
  - `crates/server-control/src/editorial.rs`, `crates/server-control/tests/slice07_oracles.rs`, `crates/server-control/tests/slice09_oracles.rs`
  - `web-ui/src/content/arlogToolkit.ts`, `web-ui/src/content/toolsDocs.ts`, `web-ui/src/__tests__/arlogDocs.test.ts`

---

## 1. Scope & Explicit Non-Goals

### In Scope
1. Repackage `web-ui/public/downloads/` for `arlog` `v1.2.0`:
   - Remove superseded `v1.1.2` archives (`arlog-v1.1.2-linux-x86_64-bundle.tar.gz`, `agent-skills-v1.1.2.tar.gz`).
   - Build deterministic `arlog-v1.2.0-linux-x86_64-bundle.tar.gz`, `agent-skills-v1.2.0.tar.gz`, `install.sh`, `SHA256SUMS`, and `manifest.json`.
2. Split `arlog-ops` out of the packaged workflow skills archives now that `arlog-ops` ships inside the `arlog` v1.2.0 repo/binary (`arlog skill install` / `arlog skill print`):
   - Both archives package only the **5** workflow skills (`req-analyzer`, `jit-spec`, `spec-implement`, `redteam-review`, `session-handoff`).
   - In `full` install mode (`INCLUDE_BIN="1"`), the extracted `install.sh` installs `bin/arlog`, copies the 5 workflow skills into `${SKILLS_DIR}`, and invokes `"${BIN_DIR}/arlog" skill install --dir "${SKILLS_DIR}" --force` to install `arlog-ops/SKILL.md` directly from the verified binary.
   - In `skills-only` mode (`INCLUDE_BIN="0"`), `install.sh` copies only the 5 workflow skills and prints the `arlog skill install` command for installing `arlog-ops`.
3. Update editorial Markdown docs (`content/tools/arlog.md`, `content/tools/agent-skills.md`, `content/about.md`), SSR fallback/hero copy (`crates/web-ssr`, `crates/server-control`), TypeScript manifest/docs catalogs (`web-ui/src/content/`), and acceptance tests to reflect `arlog` v1.2.0 (11 MCP tools, git-bound stale-proof guard, proof suites, read-only audit mode, `arlog stats`, `arlog allowlist`, `arlog session new`, and built-in `arlog skill print|install`).

### Explicit Non-Goals
- No new dependencies in `Cargo.toml` or `package.json`.
- No release tag bump (`Cargo.toml` stays `0.2.1`) or `git push`.
- No edits to `.arlog/config.json` (Tier-2 human-owned workspace config).

---

## 2. Public Contracts & Compile-Time Bounds

- **Artifact Size Ceilings (enforced by `scripts/package-arlog-bundle.sh --verify` and `parseBundleManifest`):**
  - `MAX_TOTAL_BYTES = 4,194,304` (4 MiB across all files in `web-ui/public/downloads/`)
  - `MAX_SINGLE_ARCHIVE_BYTES = 3,145,728` (3 MiB per `.tar.gz`)
  - `MAX_MANIFEST_BYTES = 65,536` (64 KiB)
  - `MAX_SHA256SUMS_BYTES = 8,192` (8 KiB)
- **Manifest Schema (`schema_version: 1`):**
  - `bundle_version`: `"1.2.0"`
  - `arlog_version`: `"1.2.0"`
  - `artifacts`: 3 items (`arlog-v1.2.0-linux-x86_64-bundle.tar.gz`, `agent-skills-v1.2.0.tar.gz`, `install.sh`) with verified `size_bytes` and lowercase 64-hex `sha256`.
  - `skills`: 5 items (`req-analyzer`, `jit-spec`, `spec-implement`, `redteam-review`, `session-handoff`).

---

## 3. Execution Mechanics & Failure Matrix

| Adversarial Input / Fault | Detection Mechanism | Required Behavior | Max Resource Impact |
| :--- | :--- | :--- | :--- |
| Wrong `arlog` binary version during `--build` | `arlog --version` check against `ARLOG_VERSION="1.2.0"` | Abort build non-zero before writing artifacts | Zero partial writes |
| `arlog-ops` accidentally bundled in either `.tar.gz` | Archive member scan in `verify_bundle()` | Fail verification with explicit assertion error | Bounded temp scan |
| Tampered archive bytes or SHA-256 mismatch during `install.sh` | `sha256sum -c --strict` prior to extraction | Abort non-zero; leave target `--bin-dir` and `--skills-dir` untouched | `<= 3 MiB` temp dir cleaned on EXIT trap |
| Manifest drift between `public/downloads/manifest.json`, `arlogToolkit.ts`, and `web-ssr` defaults | `web-ui` Vitest parity test + `slice07_oracles` + `slice09_oracles` | Fail CI / quality gates | Zero runtime allocation |

---

## 4. Falsifiable Acceptance Oracles

1. `bash scripts/package-arlog-bundle.sh --verify` exits `0` and proves:
   - Exact SHA-256 parity across `SHA256SUMS`, `manifest.json`, and all 3 downloadable files (`<= 4 MiB` total).
   - Both `v1.2.0` tarballs contain all 5 workflow skills and **do not** contain `skills/arlog-ops/`.
   - Mock-server `--mode full` install installs executable `arlog` (`1.2.0`), all 5 workflow skills, AND `arlog-ops/SKILL.md` via `arlog skill install --dir`.
   - Mock-server `--mode skills-only` install installs all 5 workflow skills and neither `bin/arlog` nor `arlog-ops/SKILL.md`.
   - Mock-server tampered archive fails closed with non-zero exit and zero files written to target directories.
2. `npm --prefix web-ui run test` asserts exact SHA-256, byte-size, `arlog_version == "1.2.0"`, and 5-skill parity between `DEFAULT_BUNDLE_MANIFEST` and `public/downloads/manifest.json`, plus search hits for `arlog skill install`, `STALE_PROOF`, `arlog_run_proof_suite`, and `arlog_get_audit_digest`.
3. `cargo test --workspace` proves `/tools/arlog`, `/tools/agent-skills`, `/downloads/manifest.json`, `/downloads/SHA256SUMS`, `/downloads/install.sh`, and both `v1.2.0` `.tar.gz` archives serve `200 OK` with exact headers, security headers, and `1.2.0` metadata.
4. `./scripts/quality-gates.sh` exits `0` cleanly (bundle verify + TypeScript typecheck/lint/test/build + `cargo fmt` + `cargo clippy -D warnings` + `cargo test --workspace` + ops deploy suite).

# Technical Spec 18: `arlog` v2.3.2 Docs Sync, 6-Skill Bundle Repackaging & Hardened Bash Installer

- **Status:** `LOCKED` (User-approved scope & design decisions)
- **Owner Mode:** `agent-delegated`
- **Task:** `arlog-v2-3-2-update`
- **Target Paths:**
  - `docs/specs/18-arlog-v2-3-2-and-skills-update.md`
  - `scripts/package-arlog-bundle.sh`, `scripts/quality-gates.sh`
  - `web-ui/public/downloads/*` (`agent-skills-v2.3.2.tar.gz`, `install.sh`, `SHA256SUMS`, `manifest.json`)
  - `crates/web-ssr/assets/skills/*/SKILL.md` (6 synced compile-time preview copies)
  - `crates/web-ssr/assets/editorial.css`, `crates/web-ssr/assets/editorial.js`
  - `crates/web-ssr/src/lib.rs`, `crates/web-ssr/src/pages.rs`, `crates/web-ssr/tests/acceptance.rs`
  - `crates/server-control/src/editorial.rs`, `crates/server-control/tests/slice07_oracles.rs`, `crates/server-control/tests/slice09_oracles.rs`
  - `content/tools/arlog.md`, `content/tools/agent-skills.md`
  - `web-ui/src/content/arlogToolkit.ts`, `web-ui/src/content/toolsDocs.ts`, `web-ui/src/ui/arlogView.ts`
  - `web-ui/src/__tests__/arlogDocs.test.ts`

---

## 1. Scope & Explicit Non-Goals

### In Scope
1. **Decouple `arlog` Binary Hosting to GitHub Releases & Update `/tools/arlog` (`v2.2.0` → `v2.3.2`):**
   - Stop bundling `arlog-v*-linux-x86_64-bundle.tar.gz` inside `web-ui/public/downloads/` (removes the ~3 MiB embedded binary from `web-rust` and eliminates binary version drift).
   - Point `/tools/arlog` binary installation directly to GitHub Releases (`https://github.com/izenberk/arlog`, Rust `1.88+`, Edition `2024`):
     - Pre-built binary (POSIX `sh`, Linux/macOS): `curl -fsSL https://raw.githubusercontent.com/izenberk/arlog/main/install.sh | sh`
     - Cargo: `cargo install --git https://github.com/izenberk/arlog --tag v2.3.2`
   - Update `/tools/arlog`, `/tools`, `/`, and Mission Control docs (`arlogToolkit.ts`, `toolsDocs.ts`) for `arlog v2.3.2`:
     - **MCP Tools (11 total; 6 read-only; 100% offline stdio JSON-RPC 2.0)** + `--read-only` mode (zero ledger write surface), highlighting `arlog_run_proof_suite`, `arlog_get_audit_digest`, and `arlog_get_proof_detail`.
     - **Context Bus & Claims:** Task-scoped context packet (`arlog_get_state(task)`, default `<= 2 KiB`, configurable `512..=8192 B`), compact branch handoff (`<= 16 KiB`), single-writer task claims (`actor@machine`).
     - **Cross-Machine E2EE Sync (`ARLOGBN2`):** Live Zero-Knowledge Relay (`arlog serve` + `arlog sync watch`), Daemonless Git orphan refs (`refs/arlog/*`), offline portable bundles (`sync export|import`), per-machine Ed25519 signing, immutable auto-fork reconciliation, and **Remembered Default Sync Remote** (`arlog sync remote set|show|clear`, `-u`, `ARLOG_RELAY`, `--disable-git-fallback`).
     - **Security & Verification Hardening:**
       - Out-of-workspace Tier-2 Policy Seal (`arlog policy seal|status`, auto-sealed on every `arlog init` & `allowlist add|remove`, fail-closed `CONFIG_SEAL_MISMATCH`).
       - Configurable `proof_env` scrubbing (`mode: "scrub"` default + `NO_COLOR=1`), `required_completion_suite`, `denied_arg_patterns`, stale-proof/drift guard, prompt-injection defense (`UNTRUSTED_DATA_NOT_INSTRUCTIONS`).
       - Windows & Node hardening (`v2.3.2`): safe `.exe`/`.cmd`/`.bat` PATH resolution + fail-closed `cmd.exe` metacharacter check, Windows `%APPDATA%\arlog\` user-state precedence, `O(n)` ANSI stripping, Vitest zero-test detection, narrowed `TEST_SUITE_MODIFIED`, and non-blocking `INFORM` not entering `pending_gates`.
     - Links to split documentation in `izenberk/arlog`: `README.md`, `docs/guides/mcp-and-security.md`, `docs/guides/cross-machine-sync.md`, `docs/guides/cli-reference.md`, `CHANGELOG.md`.

2. **Repackage Global Agent Skills Bundle (`v2.3.2` — 6 Skills) & Enhance `/tools/agent-skills`:**
   - Repackage `web-ui/public/downloads/agent-skills-v2.3.2.tar.gz` deterministically from `/home/izenberk/.gemini/config/skills/` containing **all 6 skills** (excluding `:Zone.Identifier` and dotfiles):
     - 5 Sequential Phases: `req-analyzer`, `jit-spec`, `spec-implement`, `redteam-review`, `session-handoff`
     - 1 Cross-Cutting Skill: `arlog-ops` (v2.3, including both `SKILL.md` and `references/cli.md`)
   - Regenerate `SHA256SUMS` and `manifest.json` (`schema_version: 1`, `bundle_version: "2.3.2"`, `arlog_version: "2.3.2"`, 2 artifacts, 6 skills).
   - Sync the 6 cleaned `SKILL.md` files into `crates/web-ssr/assets/skills/<skill>/SKILL.md` during `--build` and verify byte-for-byte parity with `agent-skills-v2.3.2.tar.gz` during `--verify`.
   - Enhance `/tools/agent-skills` UX:
     - Present structure explicitly as **5 Sequential Phases + 1 Cross-Cutting Skill (`arlog-ops`)**.
     - Add anti-drift note on `/tools/agent-skills` and in installer post-install output:
       `arlog skill install --gemini --force   # or --claude | --codex | --project`
     - Add `--skills-dir` examples for `~/.gemini/config/skills` (default), `~/.claude/skills`, `~/.codex/skills`, and `<repo>/.agents/skills`.
     - Render SSR collapsible `<details>` previews of all 6 `SKILL.md` files directly on `/tools/agent-skills` with one-click Copy buttons (`data-copy-target`, zero duplicate DOM attributes, strict CSP compliant, zero runtime JS required to read).
   - Bump versioned immutable SSR asset paths (`editorial-v6.css` → `editorial-v7.css`, `editorial-v3.js` → `editorial-v4.js`) so production browsers pick up new `<details>` preview styles and `data-copy-target` support immediately.

3. **Harden Web-Side Skills Installer (`web-ui/public/downloads/install.sh`) & Fix Platform Badge:**
   - Change web-side installer platform label from `POSIX Shell` → `Bash (Linux / macOS / WSL)` across `manifest.json`, `pages.rs`, `editorial.rs`, and `arlogToolkit.ts` (keep GitHub `arlog` binary installer labeled `POSIX sh`).
   - Enforce `--proto '=https'` and `^https://` origin validation by default; allow `http://` strictly when explicit `--allow-insecure-http` dev/test flag is passed.
   - Validate argument counts (`$# -ge 2`) before reading `$2` for `--base-url`, `--mode`, `--skills-dir`, and `--bin-dir` so missing values emit a clear error message (exit `2`) instead of `set -u` unbound variable crashes.
   - Target `agent-skills-v2.3.2.tar.gz` and new `SHA256SUMS`. Print the `arlog skill install --gemini --force` drift-sync note after installation completes.

### Explicit Non-Goals
- No `Cargo.toml` version bump, git tag, or `git push`.
- No new dependencies in `Cargo.toml` or `package.json`.
- No modifications to `.arlog/config.json` (Tier-2 human-owned workspace config).
- Existing historical articles (including `arlog-v2-1-zero-knowledge-e2ee-ledger-sync`) remain untouched.

---

## 2. Public Contracts & Compile-Time Bounds

- **Artifact Size Ceilings (`scripts/package-arlog-bundle.sh --verify` & `parseBundleManifest`):**
  - `MAX_TOTAL_BYTES = 1,048,576` (1 MiB across `web-ui/public/downloads/`; actual ~20 KiB)
  - `MAX_SINGLE_ARCHIVE_BYTES = 3,145,728` (3 MiB cap preserved in `arlogToolkit.ts`)
  - `MAX_MANIFEST_BYTES = 65,536` (64 KiB)
  - `MAX_SHA256SUMS_BYTES = 8,192` (8 KiB)
- **Manifest Schema (`schema_version: 1`):**
  - `bundle_version`: `"2.3.2"`
  - `arlog_version`: `"2.3.2"`
  - `artifacts`: 2 items (`agent-skills-v2.3.2.tar.gz` [`skills_only`], `install.sh` [`installer`]) with verified `size_bytes` and lowercase 64-hex `sha256`.
  - `skills`: 6 items (`req-analyzer`, `jit-spec`, `spec-implement`, `redteam-review`, `session-handoff`, `arlog-ops`).
- **Content Store Bounds:** `MAX_SLUG_BYTES = 80`, `MAX_TITLE_CHARS = 160`, `MAX_SUMMARY_CHARS = 320`, `MAX_TAGS_PER_ARTICLE = 8`, `MAX_TAG_CHARS = 32`.
- **Immutable Editorial Asset Paths:**
  - `EDITORIAL_CSS_PATH = "/assets/editorial-v7.css"`
  - `EDITORIAL_JS_PATH = "/assets/editorial-v4.js"`

---

## 3. Failure Matrix

| Adversarial Input / Fault | Detection Mechanism | Required Behavior | Max Resource Impact |
| :--- | :--- | :--- | :--- |
| Plain `http://` `--base-url` without `--allow-insecure-http` | URL scheme check + `curl --proto '=https'` | Exit `2` before network call or target write | Zero disk/network write |
| Missing value after `--base-url`, `--mode`, `--skills-dir`, `--bin-dir` | `[[ $# -ge 2 ]]` guard in `install.sh` | Print readable `ERROR: <flag> requires a value` and exit `2` (never unbound variable) | Zero disk/network write |
| Tampered archive or mismatched `SHA256SUMS` | `sha256sum -c --strict` / `shasum -a 256 -c` before unpack | Exit non-zero; clean temp dir via `trap EXIT`; leave `SKILLS_DIR` untouched | Bounded temp dir |
| Drift between `agent-skills-v2.3.2.tar.gz` and SSR `SKILL.md` previews | `package-arlog-bundle.sh --verify` byte-for-byte comparison | Fail build/quality-gates non-zero | Zero runtime allocation |
| XSS / HTML syntax inside `SKILL.md` preview content | `HtmlBuf::text` escaping inside `<pre><code>` | All `<`, `>`, `&`, `"` escaped strictly; zero `innerHTML` | Static compile-time `include_str!` |
| Stale `2.2.0` strings or `POSIX Shell` badge on web installer | Vitest parity, `web-ssr` acceptance, `slice07_oracles`, `slice09_oracles` | Fail CI / quality gates | Zero runtime allocation |

---

## 4. Falsifiable Acceptance Oracles

1. `bash scripts/package-arlog-bundle.sh --verify` exits `0` and verifies:
   - Exact SHA-256 parity across `SHA256SUMS`, `manifest.json`, `agent-skills-v2.3.2.tar.gz`, and `install.sh` (no stale `arlog-v*.tar.gz` or `v2.2.0` files).
   - Archive contains all 6 skills (`req-analyzer`, `jit-spec`, `spec-implement`, `redteam-review`, `session-handoff`, `arlog-ops` with `SKILL.md` + `references/cli.md`) and zero `:Zone.Identifier` / traversal entries.
   - Byte-for-byte parity between archive `skills/<name>/SKILL.md` and `crates/web-ssr/assets/skills/<name>/SKILL.md`.
   - `install.sh` rejects missing flag values cleanly (exit `2`, no unbound variable), rejects `http://` without `--allow-insecure-http` (exit `2`), succeeds with `--allow-insecure-http` against mock HTTP server (installing all 6 skills and printing the `arlog skill install --gemini --force` sync note), and rejects tampered SHA-256 archives cleanly.
2. `npm --prefix web-ui run test` asserts exact SHA-256, byte-size, `arlog_version == "2.3.2"`, 2-artifact / 6-skill parity (including `arlog-ops`), positive v2.3.2 / v2.2 / v2.1 search oracles, and zero hits for removed v1.3.x terms.
3. `cargo test --workspace` proves `/tools/arlog` (v2.3.2 hero, GitHub Releases & Cargo commands, split docs links, Bash badge), `/tools/agent-skills` (5 phases + cross-cutting `arlog-ops`, `--skills-dir` examples, anti-drift note, all 6 `<details>` `SKILL.md` previews), and `/downloads/{manifest.json,SHA256SUMS,install.sh,agent-skills-v2.3.2.tar.gz}` serve `200 OK` with strict security headers.
4. `./scripts/quality-gates.sh` exits `0` cleanly.
5. `arlog_run_proof` records fresh OS-verified `GREEN` proofs after all edits, and `arlog-v2-3-2-update` is marked `COMPLETED` with exact proof seq citations.

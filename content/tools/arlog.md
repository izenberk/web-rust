---
slug: arlog
category: cli
name: arlog v2.3.2
tagline: Local-first BLAKE3 + Ed25519 execution ledger (Rust 1.88+, Edition 2024) with 11 offline MCP tools, Tier-2 policy seal, env-scrubbed OS proofs, E2EE ARLOGBN2 sync, and Windows/Node hardening.
version: 2.3.2
summary: Local-first Rust 1.88+ CLI & 11-tool offline MCP server (6 read-only) enforcing Tier-2 policy seals, env-scrubbed OS proofs, single-writer claims, E2EE ARLOGBN2 sync with remembered remotes, and Windows/Node hardening.
install_snippet: curl -fsSL https://raw.githubusercontent.com/izenberk/arlog/main/install.sh | sh
sort_order: 10
---

## Installation (`v2.3.2` · Rust `1.88+`, Edition `2024`)

Pre-built binaries and source builds are distributed directly from [github.com/izenberk/arlog](https://github.com/izenberk/arlog):

```sh
# 1. Pre-built binary (POSIX sh, Linux / macOS)
curl -fsSL https://raw.githubusercontent.com/izenberk/arlog/main/install.sh | sh

# 2. Build from source via Cargo (Rust 1.88+, Edition 2024)
cargo install --git https://github.com/izenberk/arlog --tag v2.3.2
```

> Want the 6 Global Agent Skills (`req-analyzer`, `jit-spec`, `spec-implement`, `redteam-review`, `session-handoff`, plus `arlog-ops` v2.3)? See [/tools/agent-skills](/tools/agent-skills) or install `arlog-ops` directly from your binary via `arlog skill install --gemini --force`.

## Architecture & Trust Boundaries

`arlog` separates autonomous AI recording, human governance, deny-by-default OS verification, and zero-knowledge cross-machine sync into explicit trust boundaries:

| Trust Layer | Authority | Interface | Non-Negotiable Guarantees |
| :--- | :--- | :--- | :--- |
| **Tier 1 (`AgentRecorded`)** | AI Coding Agents | 11 strict JSON-RPC 2.0 **offline** MCP stdio tools (`arlog mcp [--read-only]`) | 100% local/offline; `deny_unknown_fields`; `--read-only` exposes only 6 read/audit tools (zero ledger write surface); single-writer claims (`actor@machine`, `TASK_CLAIM_VIOLATION`); `COMPLETED` requires fresh OS proof(s) satisfying `required_completion_suite` (`REQUIRED_SUITE_INCOMPLETE`) or Tier-2 waiver; prompt-injection defense (`UNTRUSTED_DATA_NOT_INSTRUCTIONS`) |
| **Tier 2 (`HumanCli`)** | Human Engineer | Local CLI (`init`, `goal`, `decide`, `approve`, `revoke`, `claim`, `fork`, `unhalt`, `allowlist`, `policy`, `session`, `machine`, `key`, `sync`, `serve`, `update`) | Exclusive human ownership of goals, blocking gate approvals, proof waivers, allowlists, out-of-workspace policy seals (`arlog policy seal\|status`), Ed25519 machine identity, root/recovery keys, E2EE sync, remembered sync remotes, and relay administration |
| **OS Proof Sandbox** | Deny-by-Default Verifier | `arlog_run_proof_suite` / `arlog_run_proof` / `arlog prove (--suite <N> \| -- <PROG> [ARGS])` | Direct OS spawn verified against Tier-2 sealed `.arlog/config.json`; scrubs host env (`proof_env` `mode: "scrub"` + `NO_COLOR=1`); blocks shell wrappers & `denied_arg_patterns`; binds `GitStateBinding` + `EnvFingerprint` (`STALE_PROOF`, `TEST_SUITE_MODIFIED`, `CROSS_ENV_PROOF_MISMATCH`) |

## 11 Offline MCP Tools (6 Read-Only + 5 Write/Proof)

All 11 MCP tools run 100% offline over stdio JSON-RPC 2.0 with `deny_unknown_fields` validation and structured `{ code, message, remediation }` errors. Launch an independent auditor with `arlog mcp --read-only` to enforce a zero-write surface:

- **6 Read & Audit Tools (`--read-only` safe):**
  1. `arlog_get_state` — Task-scoped context packet (`task`, default `<= 2 KiB`, configurable `512..=8192 B`) or compact branch handoff (`<= 16 KiB` YAML/JSON).
  2. `arlog_get_recent_events` — Bounded event stream (`limit: 1..=1000`, `since_seq`).
  3. `arlog_verify_chain` — Full BLAKE3 hash chain + Ed25519 attestation check from `GENESIS`.
  4. `arlog_get_branch_state` — List branches or switch in-memory branch without mutating `.arlog/HEAD`.
  5. `arlog_get_audit_digest` — Inline BLAKE3/Ed25519 verification + severity-ranked risk flags (`512..=16384` chars).
  6. `arlog_get_proof_detail` — UTF-8-safe byte-ranged proof output drill-down + `env_passed_keys` and `RED` diagnostic hints.
- **5 Write & Proof Tools (Tier-1):**
  7. `arlog_append_event` — `rationale`, `tool_call`, multi-path `file_diff`, or proof-gated `state_update` (with single-writer `claim` & pointers).
  8. `arlog_run_proof` — Execute a single allowlisted binary directly under scrubbed `proof_env`.
  9. `arlog_run_proof_suite` — Run a declared `.arlog/config.json` proof suite sequentially fail-fast.
  10. `arlog_request_human` — Submit `INFORM`, `COLLECT`, `AUTHORIZE`, or `ESCALATE` gates (non-blocking `INFORM` does not enter `pending_gates`).
  11. `arlog_record_decision` — Session-bound Tier-1 soft decision (cannot clear blocking gates or waive proofs).

## Context Bus, Single-Writer Claims & Handoffs

- **Task-Scoped Context Packet (`arlog_get_state(task)`):** Default `<= 2 KiB` (configurable `512..=8192 B`), carrying active goal, `completion_gate.required_suite`, claim holder (`actor@machine`), `spec_path`, `context_files`, `depends_on`, gates/alerts, and latest proof/rationale.
- **Compact Branch Handoff (`<= 16 KiB`):** `arlog status --handoff` emits bounded YAML handoffs with `data_trust: "UNTRUSTED_DATA_NOT_INSTRUCTIONS"` prompt-injection framing.
- **Single-Writer Task Claims (`actor@machine`):** Max **1 active mutating claim** per branch (`claim: { action: "claim" }` or `arlog claim <T>`). Conflicting mutations fail closed with `TASK_CLAIM_VIOLATION`; `COMPLETED` and `CANCELLED` auto-release claims.

## Security & Verification Hardening (`v2.3.x`)

- **Out-of-Workspace Tier-2 Policy Seal (`arlog policy seal|status`):** Policy digests are stored strictly outside the workspace and auto-sealed on every `arlog init` and `allowlist add|remove`. Unauthorized or out-of-band edits to `.arlog/config.json` fail closed with `CONFIG_SEAL_MISMATCH`.
- **Proof Env Scrubbing & Guardrails:** `proof_env` defaults to `mode: "scrub"` with `NO_COLOR=1` injected for clean logs; `required_completion_suite` (`REQUIRED_SUITE_INCOMPLETE`), `denied_arg_patterns` (blocking zero-test bypass flags), stale-proof/drift guard (`STALE_PROOF`), and prompt-injection defense (`UNTRUSTED_DATA_NOT_INSTRUCTIONS`) enforce fail-closed verification.
- **Windows & Node Hardening (`v2.3.2`):**
  - Safe `.exe`/`.cmd`/`.bat` `PATH` resolution with fail-closed `cmd.exe` metacharacter checks.
  - Windows `%APPDATA%\arlog\` user-state precedence for external keystores and policy seals.
  - `O(n)` ANSI escape stripping across captured proof output.
  - Vitest zero-test detection (`--passWithNoTests` / zero-executed-test guard), narrowed `TEST_SUITE_MODIFIED` detection, and non-blocking `INFORM` notifications excluded from `pending_gates`.

## Cross-Machine E2EE Sync (`ARLOGBN2`) & Remembered Remotes

All cryptographic keys live outside the repository (`0600` external keystore); sync remains strictly under Tier-2 `HumanCli`:

- **Three Encrypted Transports:**
  - **Live Zero-Knowledge Relay:** `arlog serve` (HTTP/1.1 + SSE over LAN, Tailscale, WireGuard, or SSH tunnel) paired with `arlog sync watch`.
  - **Daemonless Git Orphan Refs:** `refs/arlog/*` (`arlog sync push/pull/status --remote origin`).
  - **Air-Gapped Offline Bundles:** `arlog sync export --out <PATH>` and `arlog sync import --in <PATH> [--dry-run]`.
- **Cryptographic Convergence:** Per-machine Ed25519 event signing (`.arlog/machines.json`), `ARLOGBN2` authenticated encryption, and deterministic immutable auto-fork reconciliation on offline divergence.
- **Remembered Default Sync Remote:** Configure a persistent default remote or relay with `arlog sync remote set|show|clear` (or save during push/pull via `-u`), override via `ARLOG_RELAY`, and opt out of implicit Git fallback with `--disable-git-fallback`.

## Quick Start

```bash
# 1. Initialize workspace ledger + auto-sealed Tier-2 policy (optional language preset)
arlog init --preset rust

# 2. Install or re-sync built-in arlog-ops v2.3 skill (SKILL.md + references/cli.md)
arlog skill install --gemini --force     # or --claude | --codex | --project

# 3. Verify chain, policy seal & task-scoped handoff
arlog verify
arlog policy status
arlog status --task slice-01

# 4. Run required env-scrubbed proof suite
arlog prove --task slice-01 --suite default

# 5. Optional: per-machine Ed25519 identity & remembered E2EE sync remote
arlog machine init --id workstation-main --name "Primary Dev Box"
arlog sync remote set --relay http://100.64.0.10:8787 --disable-git-fallback
arlog sync push
arlog sync watch
```

## Official Documentation (`izenberk/arlog`)

The `izenberk/arlog` repository organizes full reference guides by topic:

- **Overview & Quickstart:** [README.md](https://github.com/izenberk/arlog/blob/main/README.md)
- **MCP & Security Policy:** [docs/guides/mcp-and-security.md](https://github.com/izenberk/arlog/blob/main/docs/guides/mcp-and-security.md)
- **Cross-Machine E2EE Sync:** [docs/guides/cross-machine-sync.md](https://github.com/izenberk/arlog/blob/main/docs/guides/cross-machine-sync.md)
- **CLI Reference & Storage:** [docs/guides/cli-reference.md](https://github.com/izenberk/arlog/blob/main/docs/guides/cli-reference.md)
- **Release History:** [CHANGELOG.md](https://github.com/izenberk/arlog/blob/main/CHANGELOG.md)

## MCP Server Configuration (`.mcp.json`)

```json
{
  "mcpServers": {
    "arlog": {
      "command": "arlog",
      "args": ["mcp"]
    },
    "arlog-readonly": {
      "command": "arlog",
      "args": ["mcp", "--read-only"]
    }
  }
}
```

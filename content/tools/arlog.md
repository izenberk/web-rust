---
slug: arlog
category: cli
name: arlog v2.2.0
tagline: Local-first BLAKE3 + Ed25519 execution ledger with offline MCP core, required proof suites, env-scrubbed OS proofs, single-writer claims, and zero-knowledge E2EE sync.
version: 2.2.0
summary: Local-first Rust CLI & 11-tool offline MCP server enforcing Tier-1/Tier-2 authority, single-writer claims, required proof suites & env-scrubbed git-bound OS proofs, Ed25519 attestation, E2EE ARLOGBN2 sync, and built-in arlog-ops v2.2.
install_snippet: curl -fsSL https://izenberk.com/downloads/install.sh | bash -s -- --base-url https://izenberk.com
sort_order: 10
---

## Architecture & Trust Boundaries

`arlog` keeps agent execution lean, auditable, and strictly bounded between AI recording, human governance, real OS verification, and zero-knowledge cross-machine sync:

| Trust Layer | Authority | Interface | Non-Negotiable Guarantees |
| :--- | :--- | :--- | :--- |
| **Tier 1 (`AgentRecorded`)** | AI Coding Agents | 11 strict JSON-RPC 2.0 **offline** MCP stdio tools (`arlog mcp [--read-only] [--default-actor <NAME>] [--model-id <NAME>]`) | 100% local/offline; `deny_unknown_fields` validation; single-writer claims with machine provenance (`actor@machine_id`, `TASK_CLAIM_VIOLATION`); multi-path `file_diff`; `COMPLETED` strictly requires fresh prior `proof`/`proof_set` satisfying `required_completion_suite` (`REQUIRED_SUITE_INCOMPLETE`) or a Tier-2 waiver |
| **Tier 2 (`HumanCli`)** | Human Engineer | Local CLI (`init`, `goal`, `decide`, `approve`, `revoke`, `claim`, `fork`, `unhalt`, `allowlist`, `session`, `machine`, `key`, `sync`, `serve`, `update`) | Exclusive human ownership of goals, blocking gate approvals, proof waivers, claim takeovers, allowlists, proof policy presets, session rollovers, Ed25519 machine identity, root/recovery keys, E2EE sync, and relay administration |
| **OS Proof Sandbox** | Deny-by-Default Verifier | `arlog_run_proof_suite` / `arlog_run_proof` / `arlog prove (--suite <NAME> \| -- <PROG> [ARGS])` | Direct OS process spawn against machine-local `.arlog/config.json` `allowlist`, `proof_suites`, and `proof_env` (`mode: "scrub"` by default); forbids `sh`/`bash`/`env`/`xargs`/`cmd`/`pwsh` wrappers; captures `GitStateBinding` + `EnvFingerprint` (`STALE_PROOF` & `CROSS_ENV_PROOF_MISMATCH`) |

## What's New in `v2.2.0`: Proof Policy Gates, Env Scrubbing & Stack Presets

`v2.2.0` hardens proof execution and ships as a **static-PIE Linux `x86_64` binary** (zero glibc dependency) while keeping the 11-tool MCP core 100% offline:

- **Required Proof Suite Gate (`required_completion_suite` / `REQUIRED_SUITE_INCOMPLETE`):** Declare `required_completion_suite` (for example `"default"`) in machine-local `.arlog/config.json`. `arlog_get_state(task: "<id>")` surfaces `completion_gate.required_suite`, and marking a task `COMPLETED` fails closed with `REQUIRED_SUITE_INCOMPLETE` (CLI exit code `1`) if any required suite step is missing—unless explicitly resolved by a Tier-2 `human_waiver`.
- **Host Environment Scrubbing (`proof_env` / `env_passed_keys`):** Proofs scrub the host environment by default (`"proof_env": { "mode": "scrub", "passthrough": [...] }`) so ambient secrets never leak into test runs. On `Proof(RED)`, inspect `env_passed_keys` and diagnostic `hint` directly via `arlog_get_proof_detail`.
- **Stack Presets (`arlog init --preset rust|node|go|python`):** Opt-in language presets bootstrap a narrow `allowlist`, `proof_suites.default`, `required_completion_suite: "default"`, and stack-appropriate `proof_env.passthrough` keys (`CARGO_TARGET_DIR`/`RUSTUP_TOOLCHAIN`/`SCCACHE_DIR` for Rust, plus Node/Go/Python equivalents) in `.arlog/config.json`.
- **Static-PIE Linux `x86_64` Distribution:** The packaged `arlog` v2.2.0 binary is statically linked (`static-pie`), eliminating host glibc version drift across Linux distributions and containers.

## Cross-Machine Attestation & Zero-Knowledge Relay Sync (`v2.1+`)

All identity, key, sync, and relay operations remain strictly under Tier-2 `HumanCli` so the MCP server stays 100% local and offline:

- **Per-Machine Ed25519 Attestation (`arlog machine`):** Device private keys and workspace E2EE keys live strictly **outside** `.arlog/` and your repository (`~/.arlog/keystore` or `$ARLOG_KEYSTORE_DIR`, `0600` permissions), while `.arlog/config.json` remains strictly machine-local. Enrolling up to `32` workstations in `.arlog/machines.json` lets `arlog verify` and `arlog_verify_chain` verify both the BLAKE3 hash chain and every Ed25519 event signature (`UNTRUSTED_MACHINE_SIGNATURE` halts mutations).
- **Signed E2EE `ARLOGBN2` Snapshots (`arlog sync`):** Push and pull encrypted, signed snapshots (`<= 64 MiB`) across three transports:
  - **Git Orphan Refs:** `refs/arlog/<ws>/machines/<machine_id>` (`arlog sync push/pull/status --remote origin`).
  - **Zero-Knowledge Live Relay:** `--relay <URL>` plus foreground `arlog sync watch --relay <URL>` (`250ms` stat-only poller, `2s` quiet / `10s` max debounce, live SSE pull + `30s` fallback poll, per-peer quarantine on untrusted/revoked/tampered payloads, and once-at-startup passphrase unlock with `Zeroizing` cleanup).
  - **Air-Gapped Portable Bundles:** `arlog sync export --out <PATH>` and `arlog sync import --in <PATH> [--dry-run]`.
- **Deterministic Convergence Without Silent Overwrites:** Linear peer chains fast-forward cleanly; offline divergence deterministically creates a `<= 64 B` auto-fork branch so no workstation ever silently clobbers another machine's history.
- **Zero-Knowledge Live Sync Relay (`arlog serve` — Private Network Only):** Bootstrap a workspace with a pinned root Ed25519 public key (`arlog serve bootstrap`) and run a lightweight HTTP/1.1 + SSE relay (`arlog serve run`, default `127.0.0.1:8787`, `2 GiB` quota, `<= 32` conns / `<= 24` SSE, `<= 64 MiB` snapshots) behind LAN, Tailscale, WireGuard, or SSH tunnels.
- **Root Authority Keys & Monotonic Revocation (`arlog key` / `arlog machine revoke`):** Dedicated workspace root Ed25519 keys (`arlog key init-root`) authorize relay enrollment and revocation, backed by checksummed or Argon2id-wrapped recovery tokens (`arlog-rec-v2p:...` / `arlog-root-v2p:...`). Revoking with `--relay` evicts the machine's live SSE session on the relay *before* updating `.arlog/machines.json`.
- **Cross-Machine OS Proofs (`EnvFingerprint`):** Every proof binds `GitStateBinding` and `EnvFingerprint`. Attested remote `GREEN` proofs on matching clean `HEAD` are accepted by default (unless `require_local_env_proof` is set), flagging `CROSS_ENV_PROOF_MISMATCH` on environment drift.

## Core Execution Primitives (Slim MCP + Claims + Audits)

- **Single-Writer Task Claims (`arlog claim`):** Max **1 active mutating claim** per branch with machine provenance (`actor@machine_id`). Conflicting writes fail closed with `TASK_CLAIM_VIOLATION`; `COMPLETED` and `CANCELLED` auto-release claims.
- **Task-Scoped Handoffs (`--task`):** Fetch `<= 2 KiB` task context packets (`arlog status --task <T> [--max-bytes 512..=8192]` or `arlog_get_state(task: "<T>")`) containing active goal, `completion_gate.required_suite`, claim holder (`actor@machine_id`), `spec_path`, `context_files`, `depends_on`, pending gates/alerts, latest proof/rationale, and active decisions.
- **Multi-Path `file_diff` Checkpoints:** Log 1–3 logical milestone diffs per task using either `paths: [...]` or `path`.
- **Strict Read-Only Audit Mode (`arlog mcp --read-only`):** Expose only the 6 read/audit tools (`arlog_get_state`, `arlog_get_recent_events`, `arlog_verify_chain`, `arlog_get_branch_state`, `arlog_get_audit_digest`, `arlog_get_proof_detail`) and reject all mutations.

## Built-In Slim `arlog-ops` Skill & CLI Reference

`arlog-ops` v2.2 ships embedded inside the `arlog` v2.2.0 binary—installing both the slim MCP-first `SKILL.md` and full `references/cli.md` atomically with symlink rejection:

```bash
# Install arlog-ops/SKILL.md + references/cli.md directly from the binary
arlog skill install --gemini --force     # ~/.gemini/config/skills/arlog-ops/
arlog skill install --claude --force     # ~/.claude/skills/arlog-ops/
arlog skill install --codex --force      # ~/.codex/skills/arlog-ops/
arlog skill install --project --force    # <workspace>/.agents/skills/arlog-ops/
arlog skill install --dir /custom/path   # explicit target directory

# Print the embedded slim SKILL.md or companion CLI reference
arlog skill print
arlog skill print --cli-ref
```

## Workspace & Multi-Machine Quick Start

Initialize a workspace ledger (optionally with a language preset), verify chain integrity, run required proof suites, and sync cleanly across machines:

```bash
# 1. Initialize local ledger + .mcp.json (optional preset populates allowlist, proof_suites.default, required_completion_suite & proof_env)
arlog init --preset rust

# 2. Set the top-level human goal (Tier-2 authority)
arlog goal "Implement spec-driven release pipeline"

# 3. Verify BLAKE3 chain + Ed25519 attestations & inspect task handoff
arlog verify
arlog stats
arlog status --task slice-01

# 4. Run the required proof suite (env-scrubbed + git-bound) or an allowlisted binary
arlog prove --task slice-01 --suite default
arlog prove --task slice-01 -- cargo test --workspace

# 5. Optional: enable per-machine Ed25519 identity & E2EE sync
arlog machine init --id workstation-main --name "Primary Dev Box"
arlog sync push --remote origin
arlog sync pull --remote origin

# 6. Optional: zero-knowledge live sync over a private relay
arlog key init-root
arlog machine enroll --relay http://100.64.0.10:8787 --id workstation-main
arlog sync watch --relay http://100.64.0.10:8787
```

## Proof Suites, Env Scrubbing, Stale-Proof Guard & Audit Drill-Down

- **Git-Bound Stale-Proof Guard:** Every proof records git `HEAD`, `EnvFingerprint`, and a `.gitignore`-aware BLAKE3 working-tree digest before and after execution. Marking a task `COMPLETED` fails closed with `STALE_PROOF` if repository files change after the proof ran, mutate mid-run (`mutated_during_proof: true`), or exceed digest caps (`digest_truncated: true`).
- **Required Proof Suites & Env Scrubbing:** Declare multi-command sequences under `proof_suites` plus `required_completion_suite` and `proof_env` (`mode: "scrub"` + `passthrough`) in `.arlog/config.json`. Run them fail-fast via `arlog_run_proof_suite` or `arlog prove --suite <NAME>`, then cite all proof sequence numbers in `evidence: { "kind": "proof_set", "seqs": [...] }`.
- **Read-Only Audit Drill-Down:** Start `arlog mcp --read-only` (6 read/audit tools) backed by `arlog_get_audit_digest` (severity-ranked `CRITICAL`..`LOW` risk flags + inline BLAKE3/Ed25519 check) and `arlog_get_proof_detail` (UTF-8-safe byte-ranged output drill-down + `env_passed_keys`).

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

## Display Timezone (`--tz`)

Override UTC display timestamps cleanly across `status`, `report`, `tail`, and `replay` without mutating canonical UTC ledger events:

```bash
arlog status --handoff --tz +07:00
ARLOG_TZ=+07:00 arlog tail -n 10
```

---
slug: arlog
category: cli
name: arlog v1.4.1
tagline: Local-first BLAKE3 execution ledger with single-writer task claims, task-scoped handoffs, read-only audit digests, and git-bound OS proofs.
version: 1.4.1
summary: Daemonless Rust CLI & 11-tool MCP stdio server enforcing Tier-1 vs. Tier-2 authority, single-writer task claims, task-scoped handoffs, multi-path file_diff, read-only audit digests, git-bound stale-proof guards, and built-in arlog-ops v1.4.
install_snippet: curl -fsSL https://izenberk.com/downloads/install.sh | bash -s -- --base-url https://izenberk.com
sort_order: 10
---

## Architecture & Trust Boundaries

`arlog` keeps agent execution lean, auditable, and strictly bounded between AI recording, human governance, and real OS verification:

| Trust Layer | Authority | Interface | Non-Negotiable Guarantees |
| :--- | :--- | :--- | :--- |
| **Tier 1 (`AgentRecorded`)** | AI Coding Agents | 11 strict JSON-RPC 2.0 MCP stdio tools (`arlog mcp [--read-only] [--default-actor <NAME>] [--model-id <NAME>]`) | `deny_unknown_fields` validation; single-writer branch claims (`TASK_CLAIM_VIOLATION`); `file_diff` supports `paths: [...]` or `path`; `COMPLETED` strictly requires fresh prior `proof`/`proof_set` or a Tier-2 waiver |
| **Tier 2 (`HumanCli`)** | Human Engineer | Local CLI (`init`, `goal`, `decide`, `approve`, `revoke`, `claim`, `fork`, `unhalt`, `allowlist`, `session`, `update`) | Exclusive human ownership of goals, blocking gate approvals, proof waivers, claim takeovers, allowlist rules, session rollovers, forks, and halted-branch recovery |
| **OS Proof Sandbox** | Deny-by-Default Verifier | `arlog_run_proof_suite` / `arlog_run_proof` / `arlog prove (--suite <NAME> \| -- <PROG> [ARGS])` | Direct OS process spawn against `.arlog/config.json` `allowlist` / `proof_suites`; forbids `sh`/`bash`/`env`/`xargs`/`cmd`/`pwsh` wrappers; captures pre-/post-execution git state (`STALE_PROOF` guard) and bounded `<= 16 KiB` redacted output |

## Lean Ledger Core (`v1.4.1`)

`v1.4.1` focuses on the high-signal execution primitives that keep multi-session engineering fast and verifiable without heavy orchestration ceremony:

- **Single-Writer Task Claims (`arlog claim`):** Max **1 active mutating claim** per branch (`claim` / `reclaim` / `release` via `state_update` or Tier-2 `arlog claim <TASK> [--release | --reclaim --reason "<TEXT>"]`). Unauthorized mutations or conflicting claims fail closed with `TASK_CLAIM_VIOLATION`; terminal `COMPLETED` and `CANCELLED` states auto-release claims.
- **Task-Scoped Handoffs (`--task`):** Fetch `<= 2 KiB` task context packets (`arlog status --task <T> [--max-bytes 512..=8192]` or `arlog_get_state(task: "<T>")`) containing the active goal, claim holder, `spec_path`, `context_files`, `depends_on`, pending gates/alerts, latest proof/rationale, and active decisions.
- **Multi-Path `file_diff` Checkpoints:** Log 1–3 logical milestone diffs per task using either `paths: [...]` or `path`, keeping ledger telemetry compact and easy to audit.
- **Strict Read-Only Audit Mode (`arlog mcp --read-only`):** Expose only the 6 read/audit tools (`arlog_get_state`, `arlog_get_recent_events`, `arlog_verify_chain`, `arlog_get_branch_state`, `arlog_get_audit_digest`, `arlog_get_proof_detail`) and reject all mutations; the driver logs audit verdicts and remediation findings via `rationale` before applying fixes.
- **Actor & Model Attribution:** Pass `--default-actor <NAME>` and `--model-id <NAME>` (or `ARLOG_ACTOR` / `ARLOG_MODEL_ID`) on `arlog mcp` for clear provenance across sessions and models.

## Built-In Slim `arlog-ops` Skill & CLI Reference

`arlog-ops` v1.4 ships embedded inside the `arlog` v1.4.1 binary—installing both the slim MCP-first `SKILL.md` and full `references/cli.md` atomically with symlink rejection:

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

## Workspace Quick Start

Initialize a workspace ledger, set your top-level goal, verify hash-chain integrity, inspect task handoffs, and run an OS-verified proof:

```bash
# 1. Initialize local ledger + .mcp.json in your repo
arlog init

# 2. Set the top-level human goal (Tier-2 authority)
arlog goal "Implement spec-driven release pipeline"

# 3. Verify BLAKE3 hash chain, check telemetry stats & render task/branch handoff
arlog verify
arlog stats
arlog status --task slice-01
arlog status --handoff --tz +07:00

# 4. Run an allowlisted OS-verified proof (or named proof_suites entry)
arlog prove --task slice-01 -- cargo test --workspace
arlog prove --task slice-01 --suite quality
```

## Proof Suites, Stale-Proof Guard & Audit Drill-Down

- **Git-Bound Stale-Proof Guard:** Every proof records git `HEAD` and a `.gitignore`-aware BLAKE3 working-tree digest before and after execution. Marking a task `COMPLETED` fails closed with `STALE_PROOF` if repository files change after the proof ran, mutate mid-run (`mutated_during_proof: true`), or exceed digest caps (`digest_truncated: true`).
- **Named Proof Suites:** Declare multi-command sequences under `proof_suites` in `.arlog/config.json` and run them fail-fast via `arlog_run_proof_suite` or `arlog prove --suite <NAME>`, then cite all proof sequence numbers in `evidence: { "kind": "proof_set", "seqs": [...] }`.
- **Read-Only Audit Drill-Down:** Start `arlog mcp --read-only` (6 read/audit tools) backed by `arlog_get_audit_digest` (severity-ranked `CRITICAL`..`LOW` risk flags + inline BLAKE3 check) and `arlog_get_proof_detail` (UTF-8-safe byte-ranged output drill-down).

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

---
slug: arlog
category: cli
name: arlog v1.3.1
tagline: Local-first BLAKE3 execution ledger with multi-agent orchestration governance, single-writer claims, Step Contracts, dedicated audit verdicts, and git-bound OS proofs.
version: 1.3.1
summary: Daemonless Rust CLI & 12-tool MCP stdio server enforcing Tier-1 vs. Tier-2 authority, orchestration modes with unified run grants, dedicated arlog_submit_audit_verdict, arlog mode mcp-config, multi-path file_diff, git-bound stale-proof guards, and built-in arlog-ops v1.3.1.
install_snippet: curl -fsSL https://izenberk.com/downloads/install.sh | bash -s -- --base-url https://izenberk.com
sort_order: 10
---

## Architecture & Trust Boundaries

`arlog` separates autonomous agent orchestration from human authority and real OS verification:

| Trust Layer | Authority | Interface | Non-Negotiable Guarantees |
| :--- | :--- | :--- | :--- |
| **Tier 1 (`AgentRecorded`)** | AI Coding Agents | 12 strict JSON-RPC 2.0 MCP stdio tools (`arlog mcp [--read-only \| --role <ROLE>]`, incl. `arlog_submit_audit_verdict`) | `deny_unknown_fields` validation; optional `--role` (`orchestrator`/`architect`/`implementer`/`auditor`) least privilege (`ROLE_VIOLATION`); single-writer branch claims (`TASK_CLAIM_VIOLATION`); `file_diff` supports `paths: [...]` or `path`; `COMPLETED` requires fresh prior `proof`/`proof_set` (plus `AUDITED PASS` under Step Contract) or Tier-2 waiver |
| **Tier 2 (`HumanCli`)** | Human Engineer | Local CLI (`mode` [incl. `mcp-config`], `goal`, `decide`, `approve`, `revoke`, `claim`, `fork`, `unhalt`, `allowlist`, `session`, `update`) | Exclusive human ownership of orchestration modes, unified autonomous run grants, goals, approvals, claim takeovers, allowlist rules, session rollovers, forks, and halted-branch recovery |
| **OS Proof Sandbox** | Deny-by-Default Verifier | `arlog_run_proof_suite` / `arlog_run_proof` / `arlog prove (--suite <NAME> \| -- <PROG> [ARGS])` | Direct OS process spawn against `.arlog/config.json` `allowlist` / `proof_suites`; forbids `sh`/`bash`/`env`/`xargs`/`cmd`/`pwsh` wrappers; captures pre-/post-execution git state (`STALE_PROOF` guard) and bounded `<= 16 KiB` redacted output |

## Orchestration Upgrade (`v1.3.1`)

`v1.3.1` delivers fail-closed multi-agent orchestration governance and streamlined role-isolated auditing directly inside the hash-chained ledger:

- **Three Orchestration Modes & Unified Grant Budget (`arlog mode set`):**
  - `human_manual` (default): Step Contract opt-in per task (`step_contract: true`).
  - `master_supervised`: `feature` tasks enforce `SPEC_LOCKED` (requiring `spec_path` + Tier-2 `arlog approve`) → `IMPLEMENTED` (fresh `Proof(GREEN)`) → `AUDITED` (distinct-actor `PASS`) → `COMPLETED`; `chore` tasks use proof-only `IMPLEMENTED → COMPLETED`. Tier-1 cannot downgrade `feature`.
  - `master_autonomous`: An active Tier-2 run grant (`arlog mode grant --tasks <1..=20>`, default `5`) pre-authorizes up to `N` total tasks where both `feature` Step Contract and `chore` tasks consume 1 slot, failing closed at `N + 1` with `AUTONOMOUS_BUDGET_EXHAUSTED`.
- **Single-Writer Task Claims & Subagent Delegation:** Max **1 active mutating claim** per branch (`claim` / `reclaim` / `release` or Tier-2 `arlog claim`). When delegating to a separate implementer subagent, let the **implementer** claim after `SPEC_LOCKED` rather than pre-claiming under the orchestrator actor. Unauthorized mutations fail closed with `TASK_CLAIM_VIOLATION`; `SPEC_LOCKED`, `IMPLEMENTED`, `COMPLETED`, and `CANCELLED` auto-release claims for clean phase handoffs.
- **Dedicated Audit Verdict Tool & Circuit Breaker (`arlog_submit_audit_verdict`):** `v1.3.1` introduces dedicated `arlog_submit_audit_verdict` (`task`, `outcome: "PASS" | "NEEDS_REMEDIATION"`, `summary <= 2,048` B) — the sole write tool advertised on `--role auditor` (7 tools total on `--role auditor`; safe to pre-approve in host CLIs; legacy verdict-only `arlog_append_event` remains accepted). Core rejects self-audits (`SELF_AUDIT_FORBIDDEN`). Each `NEEDS_REMEDIATION` rolls back to `SPEC_LOCKED` (requiring a fresh post-rollback `Proof(GREEN)`); hitting `max_audit_rounds` (default `3`, `1..=10`) auto-blocks with an `ESCALATE` gate until Tier-2 `arlog approve --task <T>` grants a fresh window.
- **Multi-Path `file_diff` & Multi-Role `.mcp.json` Generator (`arlog mode mcp-config`):** `file_diff` events accept either a `paths: [...]` array or a single `path`. Generate a ready-to-paste 4-role `.mcp.json` snippet (`arlog-orchestrator`, `arlog-architect`, `arlog-implementer`, `arlog-auditor`) via `arlog mode mcp-config [--binary <PATH>] [--orchestrator-model <ID>] [--architect-model <ID>] [--implementer-model <ID>] [--auditor-model <ID>]` (read-only; rejects `--branch`).
- **Task-Scoped Handoffs & Process-Level Roles:** Fetch `<= 2 KiB` task packets (`arlog status --task <T> --max-bytes <512..=8192>` or `arlog_get_state(task: "<T>")`) with mode, phase, claim holder, audit rounds, `spec_path`, `context_files`, `depends_on`, and lineage. Start role-scoped MCP servers via `arlog mcp --role <orchestrator|architect|implementer|auditor> [--default-actor <NAME>] [--model-id <NAME>]`.

## Built-In Slim `arlog-ops` Skill & CLI Reference

`arlog-ops` v1.3.1 ships embedded inside the `arlog` v1.3.1 binary—installing both the slim MCP-first `SKILL.md` and full `references/cli.md` atomically with symlink rejection:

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

Initialize a workspace ledger, configure an orchestration mode and goal, verify hash-chain integrity, and run an OS-verified proof:

```bash
# 1. Initialize local ledger + .mcp.json in your repo
arlog init

# 2. Set the top-level human goal and optional autonomous run grant (Tier-2 authority)
arlog goal "Implement spec-driven release pipeline"
arlog mode set master_autonomous --max-audit-rounds 3 --autonomous-max-tasks 5
arlog mode grant --tasks 3 --rationale "Approve 3-task autonomous slice"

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
- **Read-Only & Role-Scoped Audit:** Start `arlog mcp --read-only` (6 read/audit tools) or `arlog mcp --role auditor` (6 read/audit tools + dedicated `arlog_submit_audit_verdict`, 7 tools total; legacy verdict-only `arlog_append_event` remains accepted), backed by `arlog_get_audit_digest` (severity-ranked `CRITICAL`..`LOW` risk flags + inline BLAKE3 check) and `arlog_get_proof_detail` (UTF-8-safe byte-ranged output drill-down).

## MCP Server Configuration (`.mcp.json`)

Print a ready-to-paste 4-role `.mcp.json` snippet (`arlog-orchestrator`, `arlog-architect`, `arlog-implementer`, `arlog-auditor`) without touching files on disk:

```bash
arlog mode mcp-config --binary /home/izenberk/.local/bin/arlog --auditor-model claude-sonnet-4-6
```

```json
{
  "mcpServers": {
    "arlog": {
      "command": "arlog",
      "args": ["mcp"]
    },
    "arlog-auditor": {
      "command": "arlog",
      "args": ["mcp", "--role", "auditor", "--default-actor", "redteam-auditor"]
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

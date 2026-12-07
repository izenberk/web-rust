---
slug: arlog
category: cli
name: arlog v1.2.0
tagline: Local-first BLAKE3 hash-chained AI execution ledger, git-bound OS proof sandbox, and built-in arlog-ops skill.
version: 1.2.0
summary: Daemonless Rust CLI & MCP stdio server enforcing Tier-1 agent vs. Tier-2 human authority boundaries, git-bound stale-proof guards, proof suites, read-only audit tools, and embedded arlog-ops skill distribution.
install_snippet: curl -fsSL https://izenberk.com/downloads/install.sh | bash -s -- --base-url https://izenberk.com
sort_order: 10
---

## Architecture & Trust Boundaries

`arlog` separates autonomous agent bookkeeping from human authority and real OS verification:

| Trust Layer | Authority | Interface | Non-Negotiable Guarantees |
| :--- | :--- | :--- | :--- |
| **Tier 1 (`AgentRecorded`)** | AI Coding Agent | 11 strict JSON-RPC 2.0 MCP stdio tools (`arlog mcp [--read-only]`) | `deny_unknown_fields` schema validation; cannot approve blocking gates, issue waivers, or unhalt branches; `COMPLETED` requires a fresh prior `proof` / `proof_set` (or Tier-2 waiver); `CANCELLED` requires an explanatory `note` |
| **Tier 2 (`HumanCli`)** | Human Engineer | Local CLI (`goal`, `decide`, `approve`, `revoke`, `fork`, `unhalt`, `allowlist`, `session`, `update`) | Exclusive human ownership of top-level goals, approvals, revocations, allowlist rules, session rollovers, copy-on-write forks, and halted-branch recovery |
| **OS Proof Sandbox** | Deny-by-Default Verifier | `arlog_run_proof_suite` / `arlog_run_proof` / `arlog prove (--suite <NAME> \| -- <PROG> [ARGS])` | Direct OS process spawn against `.arlog/config.json` `allowlist` / `proof_suites`; forbids `sh`/`bash`/`env`/`xargs`/`cmd`/`pwsh` wrappers; captures pre-/post-execution git state (`STALE_PROOF` guard) and bounded `<= 16 KiB` redacted output |

## Built-In `arlog-ops` Agent Skill (`v1.2.0`)

Starting in `v1.2.0`, the `arlog-ops` skill ships directly inside the `arlog` repository and binary so agent instructions never drift from the installed CLI/MCP contract:

```bash
# Install arlog-ops directly into your AI client's global or project skill directory
arlog skill install --gemini --force     # ~/.gemini/config/skills/arlog-ops/SKILL.md
arlog skill install --claude --force     # ~/.claude/skills/arlog-ops/SKILL.md
arlog skill install --codex --force      # ~/.codex/skills/arlog-ops/SKILL.md
arlog skill install --project --force    # <workspace>/.agents/skills/arlog-ops/SKILL.md
arlog skill install --dir /custom/path   # explicit target directory

# Or print the embedded SKILL.md to stdout
arlog skill print
```

## Workspace Quick Start

Initialize a workspace ledger, set a Tier-2 goal, verify hash-chain integrity, and run an OS-verified proof or suite:

```bash
# 1. Initialize local ledger + .mcp.json in your repo
arlog init

# 2. Set the top-level human goal (Tier-2 authority)
arlog goal "Implement spec-driven release pipeline"

# 3. Verify BLAKE3 hash chain, check telemetry stats & render compact handoff
arlog verify
arlog stats
arlog status --handoff --tz +07:00

# 4. Run an allowlisted OS-verified proof (or named proof_suites entry)
arlog prove --task slice-01 -- cargo test --workspace
arlog prove --task slice-01 --suite quality
```

## Proof Suites, Stale-Proof Guard & Audit Drill-Down (`v1.2.0`)

- **Git-Bound Stale-Proof Guard:** Every proof records git `HEAD` and a `.gitignore`-aware BLAKE3 working-tree digest before and after execution. Marking a task `COMPLETED` fails closed with `STALE_PROOF` if repository files change after the proof ran or mid-run (`mutated_during_proof: true`).
- **Named Proof Suites:** Declare multi-command sequences under `proof_suites` in `.arlog/config.json` and run them fail-fast via `arlog_run_proof_suite` or `arlog prove --suite <NAME>`, then cite all proof sequence numbers in `evidence: { "kind": "proof_set", "seqs": [...] }`.
- **Read-Only Audit & Drill-Down:** Start `arlog mcp --read-only` to expose only the 6 read/audit tools—including `arlog_get_audit_digest` (severity-ranked `CRITICAL`..`LOW` risk flags with inline BLAKE3 chain check) and `arlog_get_proof_detail` (UTF-8-safe byte-ranged proof output inspection).

## MCP Server Configuration (`.mcp.json`)

```json
{
  "mcpServers": {
    "arlog": {
      "command": "arlog",
      "args": ["mcp"]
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

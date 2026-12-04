---
slug: arlog
category: cli
name: arlog v1.1.2
tagline: Local-first BLAKE3 hash-chained AI execution ledger and OS-verified proof sandbox.
version: 1.1.2
summary: Daemonless Rust CLI & MCP stdio server enforcing Tier-1 agent vs. Tier-2 human authority boundaries, secret redaction, and deny-by-default OS test proofs.
install_snippet: curl -fsSL https://izenberk.com/downloads/install.sh | bash -s -- --base-url https://izenberk.com
sort_order: 10
---

## Architecture & Trust Boundaries

`arlog` separates autonomous agent bookkeeping from human authority and real OS verification:

| Trust Layer | Authority | Interface | Non-Negotiable Guarantees |
| :--- | :--- | :--- | :--- |
| **Tier 1 (`AgentRecorded`)** | AI Coding Agent | 8 strict JSON-RPC 2.0 MCP stdio tools | `deny_unknown_fields` schema validation; cannot approve blocking gates, issue waivers, or unhalt branches; `COMPLETED` requires a prior `Proof(GREEN)` sequence number |
| **Tier 2 (`HumanCli`)** | Human Engineer | Local CLI (`goal`, `decide`, `approve`, `revoke`, `fork`, `unhalt`, `update`) | Exclusive human ownership of top-level goals, approvals, revocations, copy-on-write forks, and halted-branch recovery |
| **OS Proof Sandbox** | Deny-by-Default Verifier | `arlog_run_proof` / `arlog prove -- <PROG> [ARGS]` | Direct OS process spawn against `.arlog/config.json` allowlist; forbids `sh`/`bash`/`env`/`xargs`/`cmd`/`pwsh` wrappers; captures bounded `<= 16 KiB` redacted output |

## Workspace Quick Start

Initialize a workspace ledger, set a Tier-2 goal, verify hash-chain integrity, and run an OS-verified proof:

```bash
# 1. Initialize local ledger + .mcp.json in your repo
arlog init

# 2. Set the top-level human goal (Tier-2 authority)
arlog goal "Implement spec-driven release pipeline"

# 3. Verify BLAKE3 hash chain & render compact handoff (supports --tz)
arlog verify
arlog status --handoff --tz +07:00

# 4. Run an allowlisted OS-verified proof directly
arlog prove --task slice-01 -- cargo test --workspace
```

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

## Display Timezone (`v1.1.2`)

Override UTC display timestamps cleanly across `status`, `report`, `tail`, and `replay` without mutating canonical UTC ledger events:

```bash
arlog status --handoff --tz +07:00
ARLOG_TZ=+07:00 arlog tail -n 10
```

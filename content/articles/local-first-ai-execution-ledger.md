---
slug: local-first-ai-execution-ledger
title: Never Trust Self-Reported Green Builds: Designing arlog as a Local-First Execution Ledger
summary: Why autonomous coding agents need cryptographic hash chains, Tier-1 vs. Tier-2 authority boundaries, and an OS-verified proof sandbox instead of markdown checklists.
tags: rust, ai-guardrails, arlog, security
lab_preset_url:
published: true
published_at: 2026-12-03T08:00:00Z
updated_at: 2026-12-04T01:00:00Z
---

## The Verification Gap in Agentic Coding

When an AI coding agent says *"tests pass"*, there is often no structural boundary between an actual OS exit code and a plausible-sounding summary. Over long multi-session builds, context compaction also erases settled architectural trade-offs and rejected approaches.

**`arlog`** solves both problems with a tiny, daemonless, local-first execution ledger written in Rust:

- **BLAKE3 Hash Chain:** Every ledger event links cryptographically from `GENESIS` to the branch tip. Tampering or corruption halts mutations immediately (exit code `3`) until a human inspects and runs `arlog unhalt`.
- **Two Strict Authority Tiers:** Agents operate at **Tier 1 (`AgentRecorded`)** over 8 strict JSON-RPC 2.0 MCP tools. Humans own **Tier 2 (`HumanCli`)** decisions (`goal`, `decide`, `approve`, `revoke`, `fork`, `unhalt`).
- **Deny-by-Default OS Proof Sandbox:** Marking a task `COMPLETED` is rejected unless the ledger references a prior OS-verified `Proof(GREEN)` event executed directly via `arlog_run_proof`—never through shell wrappers like `sh`, `bash`, or `env`.

## Example Allowlist Rule

```json
{
  "schema_version": 1,
  "allowlist": [
    {
      "program": "cargo",
      "allowed_arg_prefixes": ["fmt", "clippy", "test", "check"],
      "timeout_secs": 300
    }
  ]
}
```

## Pairing the Ledger With Spec-Driven Skills

This entire website redesign—from Requirements Brief (`req-analyzer`) to locked Technical Spec (`jit-spec`), fail-closed implementation (`spec-implement`), and adversarial review (`redteam-review`)—is governed by the exact same 6-skill workflow packaged alongside `arlog` on [/tools/arlog](/tools/arlog).

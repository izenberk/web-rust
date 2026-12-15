---
slug: agent-skills
category: skill
name: Global Agent Skills (5 Phases + arlog-ops)
tagline: Six portable spec-driven engineering skills packaged in agent-skills-v2.3.2.tar.gz — 5 sequential workflow phases plus 1 cross-cutting arlog-ops v2.3 skill.
version: 2.3.2
summary: Six composable SKILL.md modules packaged in agent-skills-v2.3.2.tar.gz (5 sequential engineering phases + 1 cross-cutting arlog-ops v2.3 skill with references/cli.md), installed via a hardened HTTPS-first Bash installer.
install_snippet: curl -fsSL https://izenberk.com/downloads/install.sh | bash -s -- --base-url https://izenberk.com
sort_order: 20
---

## Architecture: 5 Sequential Phases + 1 Cross-Cutting Skill

The Global Agent Skills suite (`agent-skills-v2.3.2.tar.gz`) separates feature delivery into **5 Sequential Phases** supported continuously by **1 Cross-Cutting Execution Ledger Skill (`arlog-ops`)**. You can [inspect every `SKILL.md` below](#inspect-skills) before installing.

### 5 Sequential Engineering Phases

| Phase | Skill | Core Role & Invariants |
| :--- | :--- | :--- |
| **Phase 1** | `req-analyzer` | Interrogates vague ideas across 5 systems axes (Goals, Trust, Invariants, Bounds, Failure Policy) into a frozen Requirements Brief (`docs/briefs/`) with zero premature code |
| **Phase 2** | `jit-spec` | Converts a settled brief into a dense, falsifiable technical spec (`docs/specs/`) with compile-time caps, failure matrix, and deterministic acceptance oracles |
| **Phase 3** | `spec-implement` | Implements an agent-delegated slice strictly from a `LOCKED` spec while honoring `AGENTS.md` write boundaries, zero unapproved deps, and full quality gates |
| **Phase 4** | `redteam-review` | Adversarially audits code and diffs against locked spec bounds, concurrency hazards, security invariants, and missing edge-case oracles; pairs with `arlog mcp --read-only` |
| **Phase 5** | `session-handoff` | Compresses settled state, verified proofs, rejected dead-ends, and the exact next resume step into a compact 40–70 line handoff note |

### 1 Cross-Cutting Execution Ledger Skill

| Scope | Skill | Included Files & Invariants |
| :--- | :--- | :--- |
| **Cross-Cutting** | `arlog-ops` | Includes both `SKILL.md` and `references/cli.md` synced to `arlog v2.3` — governs session handoffs (`<= 2 KiB` task packets), single-writer claims (`actor@machine`), Tier-2 policy seals (`CONFIG_SEAL_MISMATCH`), env-scrubbed OS proofs (`proof_env` / `NO_COLOR=1`), read-only audits (`arlog_get_audit_digest` + `arlog_get_proof_detail`), and human/sync escalations |

## Installation (Bash: Linux / macOS / WSL)

The web installer (`install.sh`, **Bash: Linux / macOS / WSL**) enforces `--proto '=https'` by default, validates all CLI flag values fail-closed, verifies `agent-skills-v2.3.2.tar.gz` against [SHA256SUMS](/downloads/SHA256SUMS), and installs all 6 skills cleanly.

```bash
# Default target (~/.gemini/config/skills — Antigravity / Gemini)
curl -fsSL https://izenberk.com/downloads/install.sh | bash -s -- \
  --base-url https://izenberk.com
```

### Target Other Agent Tools (`--skills-dir`)

Override `--skills-dir` to install the exact same 6 skills for Claude Code, Codex CLI, or a project-local repository directory:

```bash
# Claude Code (~/.claude/skills)
curl -fsSL https://izenberk.com/downloads/install.sh | bash -s -- \
  --base-url https://izenberk.com \
  --skills-dir "$HOME/.claude/skills"

# Codex CLI (~/.codex/skills)
curl -fsSL https://izenberk.com/downloads/install.sh | bash -s -- \
  --base-url https://izenberk.com \
  --skills-dir "$HOME/.codex/skills"

# Project-local skills (<repo>/.agents/skills)
curl -fsSL https://izenberk.com/downloads/install.sh | bash -s -- \
  --base-url https://izenberk.com \
  --skills-dir "./.agents/skills"
```

### Direct Downloads & Checksums

- **Skills Tarball (6 skills):** [agent-skills-v2.3.2.tar.gz](/downloads/agent-skills-v2.3.2.tar.gz)
- **Bash Installer (Linux / macOS / WSL):** [install.sh](/downloads/install.sh)
- **Checksums & Manifest:** [SHA256SUMS](/downloads/SHA256SUMS) · [manifest.json](/downloads/manifest.json)

## Preventing `arlog-ops` Version Drift

`agent-skills-v2.3.2.tar.gz` bundles the `arlog-ops` skill matching `arlog v2.3` (`SKILL.md` + `references/cli.md`) so fresh environments work immediately. Once you have the `arlog` CLI installed (see [/tools/arlog](/tools/arlog)), you can re-sync `arlog-ops` to match your exact installed `arlog` binary at any time:

```bash
arlog skill install --gemini --force   # or --claude | --codex | --project
```

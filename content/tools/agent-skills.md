---
slug: agent-skills
category: skill
name: Global Agent Skills (5-Stage Workflow + arlog-ops)
tagline: Portable spec-driven engineering skills governing requirements, JIT specs, fail-closed builds, and red-team audits—paired with arlog v1.3.1's built-in orchestration-ready arlog-ops skill.
version: 1.3.1
summary: Five composable workflow SKILL.md modules packaged in agent-skills-v1.3.1.tar.gz, paired with the slim arlog-ops v1.3.1 skill and references/cli.md shipped directly inside the arlog v1.3.1 binary.
install_snippet: curl -fsSL https://izenberk.com/downloads/install.sh | bash -s -- --base-url https://izenberk.com --mode skills-only
sort_order: 20
---

## Five-Stage Workflow + Built-In `arlog-ops`

Every feature in this repository moves through a repeatable gate sequence so design trade-offs are settled before code exists and verified adversarially before release. In `arlog` v1.3.1, **`arlog-ops` v1.3.1 (slim `SKILL.md` + `references/cli.md`) ships directly inside the `arlog` binary** (`arlog skill install`), while the **5 workflow skills** ship in the portable `agent-skills-v1.3.1.tar.gz` archive:

| Stage | Skill | Distribution & Core Invariants |
| :--- | :--- | :--- |
| **Cross-Cutting** | `arlog-ops` | **Built into `arlog` v1.3.1 (`arlog skill install`)** — Single source of truth for 12 MCP tools, task-scoped handoffs, delegated single-writer claims (implementer claims after `SPEC_LOCKED`), unified `master_autonomous` budgets (`feature` + `chore`), multi-path `file_diff`, Step Contract governance (`SPEC_LOCKED` → `IMPLEMENTED` → `AUDITED` → `COMPLETED`), OS proof suites, stale-proof checks, `arlog_submit_audit_verdict`, and Tier-2 human gates |
| **Phase 1** | `req-analyzer` | **Packaged workflow skill** — Interrogates vague ideas across 5 axes (Goals, Trust, Invariants, Bounds, Failure Policy) into a locked Requirements Brief with zero premature code |
| **Phase 2** | `jit-spec` | **Packaged workflow skill** — Converts a settled brief into a dense technical spec with compile-time upper bounds, failure matrix, and falsifiable acceptance oracles |
| **Phase 3** | `spec-implement` | **Packaged workflow skill** — Implements an agent-delegated slice strictly from a `LOCKED` spec while honoring `AGENTS.md` write boundaries and running full quality gates |
| **Phase 4** | `redteam-review` | **Packaged workflow skill** — Adversarially audits diffs against spec caps, concurrency hazards, XSS/traversal inputs, and missing edge-case tests; pairs with `arlog mcp --role auditor` (generated via `arlog mode mcp-config`) and dedicated `arlog_submit_audit_verdict` |
| **Phase 5** | `session-handoff` | **Packaged workflow skill** — Compresses settled state, rejected paths, and exact next steps before switching machines or context windows |

## Installation

### 1. Full Linux `x86_64` Bundle (`arlog` + all skills automatically)

The full installer downloads `arlog-v1.3.1-linux-x86_64-bundle.tar.gz`, verifies SHA-256, installs the 5 workflow skills, installs `arlog` v1.3.1, and automatically runs `arlog skill install --dir <SKILLS_DIR> --force` to install `arlog-ops/SKILL.md` and `arlog-ops/references/cli.md`:

```bash
curl -fsSL https://izenberk.com/downloads/install.sh | bash -s -- \
  --base-url https://izenberk.com
```

### 2. Portable Workflow Skills + Built-In `arlog-ops` (Any OS)

The portable workflow archive (`agent-skills-v1.3.1.tar.gz`) works on Linux, macOS, and WSL. Download it from [/tools/arlog](/tools/arlog) or install the 5 workflow skills and then install `arlog-ops` from your `arlog` binary:

```bash
# Install the 5 portable workflow skills
curl -fsSL https://izenberk.com/downloads/install.sh | bash -s -- \
  --base-url https://izenberk.com \
  --mode skills-only \
  --skills-dir ~/.gemini/config/skills

# Install arlog-ops v1.3.1 (SKILL.md + references/cli.md) directly from arlog v1.3.1
arlog skill install --gemini --force
```

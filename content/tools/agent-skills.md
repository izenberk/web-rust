---
slug: agent-skills
category: skill
name: Global Agent Skills (6-Stage Workflow)
tagline: Portable spec-driven engineering skills governing requirements, JIT specs, fail-closed builds, and red-team audits.
version: 1.1.2
summary: Six composable SKILL.md modules packaged inside the arlog bundle to keep AI coding agents disciplined across multi-session Rust and TypeScript engineering.
install_snippet: curl -fsSL https://izenberk.com/downloads/install.sh | bash -s -- --base-url https://izenberk.com --mode skills-only
sort_order: 20
---

## Six-Stage Engineering Pipeline

Every feature in this repository moves through a repeatable gate sequence so design trade-offs are settled before code exists and verified adversarially before release:

| Stage | Skill | Role & Core Invariants |
| :--- | :--- | :--- |
| **Cross-Cutting** | `arlog-ops` | Single source of truth for reading handoffs, recording frozen briefs/locked specs, running OS proofs, and escalating human gates |
| **Phase 1** | `req-analyzer` | Interrogates vague ideas across 5 axes (Goals, Trust, Invariants, Bounds, Failure Policy) into a locked Requirements Brief with zero premature code |
| **Phase 2** | `jit-spec` | Converts a settled brief into a dense technical spec with compile-time upper bounds, failure matrix, and falsifiable acceptance oracles |
| **Phase 3** | `spec-implement` | Implements an agent-delegated slice strictly from a `LOCKED` spec while honoring `AGENTS.md` write boundaries and running full quality gates |
| **Phase 4** | `redteam-review` | Adversarially audits diffs against spec caps, concurrency hazards, XSS/traversal inputs, and missing edge-case tests |
| **Phase 5** | `session-handoff` | Compresses settled state, rejected paths, and exact next steps before switching machines or context windows |

## Portable Installation (Any OS)

The portable skills archive (`agent-skills-v1.1.2.tar.gz`) works on Linux, macOS, and WSL. Download it directly from [/tools/arlog](/tools/arlog) or install with:

```bash
curl -fsSL https://izenberk.com/downloads/install.sh | bash -s -- \
  --base-url https://izenberk.com \
  --mode skills-only \
  --skills-dir ~/.gemini/config/skills
```

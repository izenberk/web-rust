# Project Agent Contract

## Workspace Manifest
- **Stacks:** `rust`, `typescript`
- **Architecture Doc:** `docs/BLUEPRINT.md`
- **Briefs Directory:** `docs/briefs/`
- **Specs Directory:** `docs/specs/`
- **ADR Directory:** `docs/adr/`
- **Quality Gate Command:** `./scripts/quality-gates.sh`

## Ownership & Write Boundaries
| Path / Crate | Mode | Agent Permissions |
| :--- | :--- | :--- |
| `crates/protocol-schema` | `shared-contract` | Propose changes in spec; edit only after spec is `LOCKED` |
| `crates/telemetry-alloc` | `agent-delegated` | Full implementation strictly from a `LOCKED` spec + Rust concept walkthrough for human review |
| `crates/lab-loadtest` | `agent-delegated` | Full implementation strictly from a `LOCKED` spec + Rust concept walkthrough for human review |
| `crates/lab-storage` | `agent-delegated` | Full implementation strictly from a `LOCKED` spec + Rust concept walkthrough for human review |
| `crates/lab-sympathy` | `agent-delegated` | Full implementation strictly from a `LOCKED` spec + Rust concept walkthrough for human review |
| `crates/lab-consensus` | `agent-delegated` | Full implementation strictly from a `LOCKED` spec + Rust concept walkthrough for human review |
| `crates/content-store` | `agent-delegated` | Full implementation strictly from a `LOCKED` spec |
| `crates/web-ssr` | `agent-delegated` | Full implementation strictly from a `LOCKED` spec |
| `crates/server-control` | `agent-delegated` | Full implementation strictly from a `LOCKED` spec |
| `web-ui/` | `agent-delegated` | Full implementation strictly from a `LOCKED` spec |

## Repo-Specific Invariants
- Never add dependencies to `Cargo.toml` or `package.json` without explicit approval in the active spec.
- Never bypass `./scripts/quality-gates.sh` or weaken workspace lints to get a green build.

## Execution Ledger (arlog)
This repository uses `arlog` as the source of truth for execution state and verification.
- Load and follow the `arlog-ops` global skill for all ledger operations.
- Session Start: Read the latest handoff/dashboard projection before planning or editing code.
- State Transitions: Record frozen briefs, locked specs, and settled architectural trade-offs.
- Verification Gate: Run verification through the `arlog` verifier before marking any task complete, then update handoff state.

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
| `crates/telemetry-alloc` | `human-crafted` | **Read-only on `src/`**. Allowed to write tests in `tests/` and review diffs |
| `crates/lab-loadtest` | `human-crafted` | **Read-only on `src/`**. Allowed to write tests in `tests/` and review diffs |
| `crates/lab-storage` | `human-crafted` | **Read-only on `src/`**. Allowed to write tests in `tests/` and review diffs |
| `crates/lab-sympathy` | `human-crafted` | **Read-only on `src/`**. Allowed to write tests in `tests/` and review diffs |
| `crates/lab-consensus` | `human-crafted` | **Read-only on `src/`**. Allowed to write tests in `tests/` and review diffs |
| `crates/server-control` | `agent-delegated` | Full implementation strictly from a `LOCKED` spec |
| `web-ui/` | `agent-delegated` | Full implementation strictly from a `LOCKED` spec |

## Repo-Specific Invariants
- Never add dependencies to `Cargo.toml` or `package.json` without explicit approval in the active spec.
- Never bypass `./scripts/quality-gates.sh` or weaken workspace lints to get a green build.

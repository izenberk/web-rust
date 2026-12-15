---
name: session-handoff
description: >
  Use at the end of a coding session, before switching machines or CLI tools,
  or when context grows long between slices to compress current state, settled
  invariants, rejected approaches, and the exact next resume step into a
  compact handoff note. Do NOT use to write specs, implement code, or audit
  diffs.
---

# Session Handoff Compressor

Preserve high-signal engineering state across fresh sessions, tool switches,
and machines so the next agent starts with zero context drift and never
retries dead ends.

## Inputs to Read First

1. `AGENTS.md` (if present) — resolve active docs/specs paths and quality-gate
   commands.
2. Active brief/spec for the current slice.
3. Current repository state (if shell access is available: `git status -sb`,
   recent commits `git log -n 5 --oneline`, and `git diff --stat`).

## Hard Constraints

- **Ruthless brevity.** Target **40 to 70 lines max**. A long handoff note
  wastes the next session's context window.
- **Zero code dumps.** Reference file paths and symbol names; never paste full
  functions or raw logs.
- **Preserve rejected paths.** Explicitly list dead ends, rejected designs, or
  failed fixes so the next session never wastes cycles repeating them.
- **Truthful verification status.** Clearly separate what was *actually run
  and observed passing* from what is *unverified*. Never imply gates passed
  if they were not executed.
- **arlog-first when active.** If `arlog` (`arlog_*` MCP tools or `.arlog/HEAD`) is
  active in the workspace, record mid-phase slice handoffs directly in `arlog`
  (via a `rationale` event with commit SHA, settled invariants, and next exact
  step + an unclaimed `PENDING` `state_update` carrying `depends_on` and
  `context_files`) instead of editing `HANDOFF.md`. Reserve `HANDOFF.md` edits
  for phase/release boundaries or repos without `arlog`.
- **Single clear resume handle.** End with one concrete command or prompt that
  the next session can execute immediately.

## Output Format

When `arlog` is inactive (or at a phase/release boundary when explicitly updating
`HANDOFF.md`), emit inline (or write to `HANDOFF.md` / repo handoff path if
requested) using these exact five sections:

### 1. State Snapshot
- **Slice / Goal:** `<active spec or slice ID>`
- **Git State:** `<branch, latest commit hash/title, clean or dirty files>`
- **Stage in Loop:** `<req-analyzer | jit-spec | implement | redteam-review | human-review>`

### 2. Completed & Verified
- Bullet list of finished items + exact verification commands actually run and
  their pass/fail outcome.

### 3. Settled Invariants & Rejected Approaches (Do Not Retry)
- **Invariants:** Key constraints locked during this session.
- **Rejected:** `<approach tried/discussed>` — `<1-line reason it failed or was cut>`.

### 4. Open Blockers & Unverified Gaps
- Concrete remaining issues, failing tests, or checks not yet executed.

### 5. Next Exact Step
- One copy-pasteable command or prompt to resume cleanly in a fresh session.
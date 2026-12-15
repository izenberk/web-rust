import type { DocsSection } from "../state/store";

export const MAX_DOC_SEARCH_CHARS = 128;

export interface DocTableRow {
  readonly col1: string;
  readonly col2: string;
  readonly col3: string;
}

export interface DocEntry {
  readonly id: string;
  readonly section: DocsSection;
  readonly code: string;
  readonly title: string;
  readonly badge: string;
  readonly summary: string;
  readonly tags: readonly string[];
  readonly bullets?: readonly string[];
  readonly tableHeaders?: readonly [string, string, string];
  readonly tableRows?: readonly DocTableRow[];
  readonly snippetTitle?: string;
  readonly snippet?: string;
}

export interface DocsSectionMeta {
  readonly id: DocsSection;
  readonly path: string;
  readonly code: string;
  readonly label: string;
  readonly description: string;
}

export const DOCS_SECTIONS: readonly DocsSectionMeta[] = [
  {
    id: "arlog",
    path: "/docs/arlog",
    code: "DOC_01",
    label: "arlog v2.3.2 CLI, MCP, Policy Seal & E2EE Sync",
    description:
      "Local-first Rust 1.88+ (Edition 2024) execution ledger with 11 offline MCP tools (6 read-only), Tier-2 policy seal, env-scrubbed OS proofs, E2EE ARLOGBN2 sync with remembered remotes, and Windows/Node hardening.",
  },
  {
    id: "skills",
    path: "/docs/skills",
    code: "DOC_02",
    label: "Global Agent Skills (5 Phases + arlog-ops)",
    description:
      "5 sequential engineering phases (req-analyzer → jit-spec → spec-implement → redteam-review → session-handoff) plus 1 cross-cutting arlog-ops v2.3 skill packaged in agent-skills-v2.3.2.tar.gz.",
  },
  {
    id: "mission_control",
    path: "/docs/mission-control",
    code: "DOC_03",
    label: "Mission Control & Ops",
    description:
      "Dual-runtime architecture, HTTP/WS endpoints, strict CSP security headers, and VPS pull-deploy.",
  },
];

export const TOOL_DOC_ENTRIES: readonly DocEntry[] = [
  // ===================== SECTION 1: ARLOG v2.3.2 CLI, MCP, POLICY SEAL & SYNC =====================
  {
    id: "arlog-cli-read-proof",
    section: "arlog",
    code: "ARLOG_01",
    title: "CLI Reference — Read, Task Handoff, Stats, Skill, Report & OS Proofs (v2.3.2)",
    badge: "SAFE FOR AGENTS & HUMANS",
    summary:
      "Read-only task-scoped and branch projections, ledger telemetry stats, built-in arlog-ops v2.3 skill + CLI ref distribution, Markdown reports, BLAKE3 + Ed25519 attestation verification, deterministic replay, and deny-by-default env-scrubbed OS proof/suite execution (Rust 1.88+, Edition 2024).",
    tags: [
      "CLI",
      "status",
      "--task",
      "stats",
      "skill",
      "report",
      "md",
      "verify",
      "Ed25519",
      "prove",
      "suite",
      "EnvFingerprint",
      "replay",
      "tail",
      "--tz",
      "timezone",
      "Rust 1.88",
    ],
    tableHeaders: ["Command", "Purpose", "Key Flags / Behavior"],
    tableRows: [
      {
        col1: "arlog status --task <T> [--max-bytes 512..=8192]",
        col2: "Emit <= 2 KiB task-scoped YAML handoff or JSON TaskContextPacket",
        col3: "Includes active goal, completion_gate.required_suite, claim holder (actor@machine), spec_path, context_files, depends_on, pending gates/alerts, latest proof/rationale & active decisions",
      },
      {
        col1: "arlog status --handoff",
        col2: "Emit <= 16 KiB YAML A2A branch handoff projection or JSON state",
        col3: "[--tail 0..=100] [--all] | [--json] with UNTRUSTED_DATA_NOT_INSTRUCTIONS prompt-injection defense framing",
      },
      {
        col1: "arlog report (alias: arlog md)",
        col2: "Render full-fidelity Markdown report or atomically write branch session.md",
        col3: "[-w|--write] [--stdout] [--summary|--no-proof-output|--expand-proofs]; folds GREEN proof output in <details> by default",
      },
      {
        col1: "arlog stats [--json]",
        col2: "Inspect read-only event/byte breakdown, proof health, and handoff budget",
        col3: "Reports stale open tasks and session.md freshness without mutating ledger",
      },
      {
        col1: "arlog verify",
        col2: "Verify BLAKE3 hash chain from GENESIS plus Ed25519 event attestations",
        col3: "Verifies peer signatures when .arlog/machines.json exists; exits 3 on tamper, UNTRUSTED_MACHINE_SIGNATURE, or halted branch",
      },
      {
        col1: "arlog prove --task <T> (--suite <N> | -- <BIN> [ARGS])",
        col2: "Execute allowlisted binary or named proof suite directly with GitStateBinding & EnvFingerprint",
        col3: "[--allow-red] permits RED capture; enforces policy seal, scrubbed proof_env (+ NO_COLOR=1), denied_arg_patterns, O(n) ANSI stripping & Windows/Node hardening",
      },
      {
        col1: "arlog skill print [--cli-ref] | install",
        col2: "Print or atomically install embedded arlog-ops/SKILL.md + references/cli.md",
        col3: "install (--dir <PATH> | --project | --claude | --codex | --gemini) [--force] with symlink rejection",
      },
      {
        col1: "arlog tail -n 20",
        col2: "Inspect recent ledger events or follow live appends",
        col3: "[--since-seq SEQ] [--type K] [--task T] [--actor A] [--stage RED|GREEN] [-f] [--json|--csv]",
      },
      {
        col1: "arlog replay --at <SEQ>",
        col2: "Deterministically reconstruct branch SessionState at sequence SEQ",
        col3: "[--json] for structured snapshot auditing",
      },
    ],
  },
  {
    id: "arlog-cli-tier2",
    section: "arlog",
    code: "ARLOG_02",
    title: "CLI Reference — Tier-2 HumanCli Governance, Policy Seal & Claims",
    badge: "HUMAN-INITIATED ONLY",
    summary:
      "Mutating governance commands reserved strictly for human operators in the local terminal. Includes out-of-workspace Tier-2 policy seals (arlog policy seal|status) auto-sealed on every arlog init and allowlist add|remove.",
    tags: [
      "Tier-2",
      "HumanCli",
      "arlog policy seal",
      "arlog policy status",
      "CONFIG_SEAL_MISMATCH",
      "arlog claim",
      "TASK_CLAIM_VIOLATION",
      "--preset",
      "goal",
      "approve",
      "decide",
      "revoke",
      "fork",
      "unhalt",
      "allowlist",
      "session",
      "update",
    ],
    tableHeaders: ["Command", "Governance Action", "Authority Boundary"],
    tableRows: [
      {
        col1: "arlog policy seal | status",
        col2: "Seal or verify out-of-workspace Tier-2 digest of .arlog/config.json",
        col3: "Auto-sealed on every arlog init & allowlist add|remove; tampered configs fail closed with CONFIG_SEAL_MISMATCH",
      },
      {
        col1: "arlog claim <T> [--release | --reclaim --reason <R>]",
        col2: "Acquire, release, or forcibly reclaim the single-writer task claim on the active branch",
        col3: "Max 1 active mutating claim per branch (actor@machine); unauthorized edits fail closed with TASK_CLAIM_VIOLATION",
      },
      {
        col1: "arlog init [--preset rust|node|go|python]",
        col2: "Bootstrap .arlog/ ledger, config.json, auto-sealed policy, and .mcp.json",
        col3: "[--no-mcp-json] [--mcp-bin BIN]; presets populate narrow allowlist, proof_suites.default, required_completion_suite & stack proof_env.passthrough",
      },
      {
        col1: "arlog allowlist list|add|remove",
        col2: "Manage proof execution allowlist rules in .arlog/config.json (auto-reseals policy)",
        col3: "add <PROG> (--prefix <P>... | --allow-any-args) [--timeout SECS] [--replace]",
      },
      {
        col1: "arlog session new [--carry-open]",
        col2: "Roll over to a fresh session boundary cleanly",
        col3: "--carry-open preserves active goal, non-waiver Tier-2 decisions & open tasks with pointers (without stale claims)",
      },
      {
        col1: 'arlog goal "<TEXT>" | --clear',
        col2: "Commit an Intent event updating or clearing the active branch objective",
        col3: "Sets top-level target displayed in status --handoff",
      },
      {
        col1: "arlog approve (--req ID | --task T)",
        col2: "Resolve pending blocking human gates",
        col3: "Unblocks paused agent workflows with a hash-chained Tier-2 decision",
      },
      {
        col1: "arlog decide ... [--waive-proof]",
        col2: "Record Tier-2 decision or issue explicit proof waiver",
        col3: "Only Tier-2 waiver may satisfy COMPLETED without fresh Proof(GREEN)",
      },
      {
        col1: "arlog revoke --seq <N> --reason ...",
        col2: "Supersede a prior decision cleanly in the append-only log",
        col3: "Preserves immutable audit trail without rewriting history",
      },
      {
        col1: "arlog fork --at <SEQ> --name <BR>",
        col2: "Fork an isolated copy-on-write ledger branch from sequence SEQ",
        col3: "Branch names <= 64 B ([A-Za-z0-9._-], no ..)",
      },
      {
        col1: 'arlog unhalt --reason "<TEXT>"',
        col2: "Verify integrity and clear a halted branch after remediation",
        col3: "Mandatory recovery step when halted: true",
      },
      {
        col1: "arlog update [--check]",
        col2: "Check for or install a checksum-verified release of arlog",
        col3: "[--version TAG] [--force] [--install-dir DIR]; pre-built POSIX sh installer & Cargo git tag install also available on GitHub",
      },
    ],
  },
  {
    id: "arlog-mcp-tools",
    section: "arlog",
    code: "ARLOG_03",
    title: "MCP v2.3.2 Server — 11 Offline stdio JSON-RPC Tools & --read-only Mode",
    badge: "11 TOOLS · 6 READ-ONLY",
    summary:
      "Run via `arlog mcp [--read-only] [--default-actor <N>] [--model-id <M>]`. 100% offline stdio JSON-RPC 2.0 with `deny_unknown_fields`, prompt-injection framing (`UNTRUSTED_DATA_NOT_INSTRUCTIONS`), Tier-2 policy seal enforcement (`CONFIG_SEAL_MISMATCH`), required proof suite gates (`REQUIRED_SUITE_INCOMPLETE`), scrubbed `proof_env` + `NO_COLOR=1`, and non-blocking `INFORM` excluded from `pending_gates`. `--read-only` exposes only the 6 read/audit tools (zero ledger write surface).",
    tags: [
      "MCP",
      "JSON-RPC",
      "offline",
      "--read-only",
      "arlog_run_proof",
      "arlog_run_proof_suite",
      "arlog_get_audit_digest",
      "arlog_get_proof_detail",
      "env_passed_keys",
      "arlog_get_state",
      "completion_gate.required_suite",
      "arlog_append_event",
      "file_diff",
      "STALE_PROOF",
      "REQUIRED_SUITE_INCOMPLETE",
      "UNTRUSTED_DATA_NOT_INSTRUCTIONS",
      "INFORM",
    ],
    tableHeaders: ["MCP Tool", "Required / Key Parameters", "Contract & Guardrail"],
    tableRows: [
      {
        col1: "arlog_get_state",
        col2: "branch?, task?, max_bytes? (512..=8192), format? ('handoff'|'json'), tail_limit? (0..=100)",
        col3: "Returns <= 2 KiB task packet (completion_gate.required_suite & actor@machine claim) or <= 16 KiB branch YAML/JSON (--read-only safe)",
      },
      {
        col1: "arlog_get_recent_events",
        col2: "branch?, limit? (1..=1000), since_seq?",
        col3: "Streams structured delta events for auditing or handoff reconstruction (--read-only safe)",
      },
      {
        col1: "arlog_verify_chain",
        col2: "branch?",
        col3: "Verifies BLAKE3 chain + Ed25519 attestations from GENESIS -> { branch, verified, verified_events } (--read-only safe)",
      },
      {
        col1: "arlog_get_branch_state",
        col2: "branch?, switch? (default false)",
        col3: "In-memory branch switch without mutating .arlog/HEAD (--read-only safe)",
      },
      {
        col1: "arlog_get_audit_digest",
        col2: "branch?, task?, since_seq?, max_chars? (512..=16384)",
        col3: "Inline BLAKE3 + Ed25519 verification + severity-ranked CRITICAL..LOW risk flags (--read-only safe)",
      },
      {
        col1: "arlog_get_proof_detail",
        col2: "branch?, seq (>= 1), offset?, max_bytes? (1..=16384)",
        col3: "UTF-8-safe byte-ranged inspection of persisted Proof output with BLAKE3 provenance, env_passed_keys & diagnostic hint (--read-only safe)",
      },
      {
        col1: "arlog_append_event",
        col2: "type ('rationale'|'tool_call'|'file_diff'|'state_update'), payload, actor?, model_id?",
        col3: "file_diff accepts `paths: [...]` or `path`; state_update supports pointers, single-writer claim, artifacts & proof-gated COMPLETED",
      },
      {
        col1: "arlog_run_proof",
        col2: "task, program, args? (<= 64 items)",
        col3: "Deny-by-default sealed allowlist; forbids shell wrappers & denied_arg_patterns; captures pre-/post-run GitStateBinding",
      },
      {
        col1: "arlog_run_proof_suite",
        col2: "task, suite (named entry in config.json proof_suites)",
        col3: "Runs declared steps sequentially fail-fast (zero shell), appending one Proof event per step",
      },
      {
        col1: "arlog_request_human",
        col2: "request_id, task, intent ('INFORM'|'COLLECT'|'AUTHORIZE'|'ESCALATE'), question",
        col3: "AUTHORIZE/ESCALATE require blocking: true and freeze branch completions; non-blocking INFORM does not enter pending_gates",
      },
      {
        col1: "arlog_record_decision",
        col2: "decision, rationale, request_id?, task?",
        col3: "Soft Tier-1 AgentRecorded decision; cannot clear gates or waive proofs",
      },
    ],
  },
  {
    id: "arlog-claims-handoffs-audit",
    section: "arlog",
    code: "ARLOG_04",
    title: "Context Bus, Single-Writer Claims & Read-Only Audits (v2.3.2)",
    badge: "SLIM MCP CORE",
    summary:
      "Task-scoped context packets (`arlog_get_state(task)`, default <= 2 KiB, configurable 512..=8192 B), compact branch handoffs (<= 16 KiB), single-writer task claims (`actor@machine`), and `--read-only` audit servers with `UNTRUSTED_DATA_NOT_INSTRUCTIONS` prompt-injection defense.",
    tags: [
      "claims",
      "arlog claim",
      "TASK_CLAIM_VIOLATION",
      "--task",
      "handoff",
      "completion_gate.required_suite",
      "file_diff",
      "--read-only",
      "audit",
      "arlog_get_audit_digest",
      "UNTRUSTED_DATA_NOT_INSTRUCTIONS",
    ],
    bullets: [
      "Single-Writer Claims: max 1 active mutating claim per branch via state_update (`claim: { action: 'claim' }`) or Tier-2 `arlog claim <T>`, carrying machine provenance (`actor@machine`); unauthorized writes fail closed with TASK_CLAIM_VIOLATION and COMPLETED/CANCELLED auto-release.",
      "Task-Scoped Context Packet: call `arlog_get_state(task: '<T>', max_bytes: 512..=8192)` (default <= 2 KiB) or `arlog status --task <T>` for goal, completion_gate.required_suite, claim holder, pointers, pending gates/alerts, and latest proof/rationale.",
      "Prompt-Injection Defense: every handoff/audit response marks ledger payloads `UNTRUSTED_DATA_NOT_INSTRUCTIONS` so stored text is never treated as executable tool directives.",
      "Read-Only Audits: run `arlog mcp --read-only` (6 read/audit tools, zero ledger write surface) backed by `arlog_get_audit_digest` + `arlog_get_proof_detail`.",
    ],
    snippetTitle: "Task Claim, Compact Handoff & Read-Only Audit Workflow",
    snippet: `# 1. Tier-2 Human: set goal & inspect compact <= 2 KiB task-scoped handoff
arlog goal "Ship v2.3.2 verified feature slice"
arlog status --task my-feature-slice --max-bytes 2048

# 2. Manage single-writer branch claim from CLI if needed
arlog claim my-feature-slice --release
arlog claim my-feature-slice --reclaim --reason "Previous worker stalled"

# 3. Start strict read-only audit MCP server (6 read/audit tools; zero write surface)
arlog mcp --read-only`,
  },
  {
    id: "arlog-e2ee-sync-relay",
    section: "arlog",
    code: "ARLOG_05",
    title: "Cross-Machine E2EE Sync (ARLOGBN2), Relay & Remembered Remotes (v2.3.2)",
    badge: "TIER-2 E2EE SYNC",
    summary:
      "Synchronize signed E2EE ARLOGBN2 ledgers across workstations via Live Zero-Knowledge Relay (`arlog serve` + `arlog sync watch`), Daemonless Git orphan refs (`refs/arlog/*`), or offline bundles (`sync export|import`). Persist defaults with `arlog sync remote set|show|clear`, `-u`, `ARLOG_RELAY`, and `--disable-git-fallback`.",
    tags: [
      "arlog machine",
      "arlog key",
      "arlog sync",
      "arlog sync remote",
      "ARLOG_RELAY",
      "--disable-git-fallback",
      "arlog serve",
      "ARLOGBN2",
      "Ed25519",
      "E2EE",
      "SSE",
      "relay",
      "refs/arlog/*",
      "UNTRUSTED_MACHINE_SIGNATURE",
      "CROSS_ENV_PROOF_MISMATCH",
    ],
    tableHeaders: ["Command", "Sync / Key Action", "Cryptographic & Operational Guarantee"],
    tableRows: [
      {
        col1: "arlog sync remote set|show|clear",
        col2: "Remember default Git remote or zero-knowledge relay URL per workspace",
        col3: "Supports `-u` on push/pull, `ARLOG_RELAY` env override, and `--disable-git-fallback` fail-closed mode",
      },
      {
        col1: "arlog machine init|list|trust|enroll|revoke",
        col2: "Manage per-machine Ed25519 device identity & trusted peer registry (.arlog/machines.json, max 32)",
        col3: "Keys live outside repo (`~/.arlog/keystore` or `%APPDATA%\\arlog\\` on Windows, 0600); `revoke --relay` evicts live SSE first",
      },
      {
        col1: "arlog key init-root | export-recovery | import-recovery | export-root | import-root",
        col2: "Manage dedicated workspace root Ed25519 authority and checksummed/Argon2id recovery tokens",
        col3: "Emits arlog-rec-v2 / arlog-rec-v2p and arlog-root-v2 / arlog-root-v2p tokens; root key governs relay admin mutations",
      },
      {
        col1: "arlog sync push|pull|status [--remote <N> | --relay <URL> | -u]",
        col2: "Push/pull signed E2EE ARLOGBN2 snapshots (<= 64 MiB) over Git orphan refs (`refs/arlog/*`) or live relay",
        col3: "Linear chains fast-forward; offline divergence deterministically creates immutable auto-fork branch; .arlog/config.json stays machine-local",
      },
      {
        col1: "arlog sync watch [--relay <URL>] [--fallback-secs 5..=300]",
        col2: "Run foreground live E2EE watcher with stat-only poller & SSE subscriber",
        col3: "250ms stat poller (2s quiet / 10s max debounce), live SSE + fallback poll, per-peer quarantine & Zeroizing passphrase cleanup",
      },
      {
        col1: "arlog sync export --out <P> | import --in <P> [--dry-run]",
        col2: "Transfer signed E2EE ARLOGBN2 bundles across air-gapped or non-Git hosts",
        col3: "Verifies Ed25519 signature, decrypts, plans, and atomically applies snapshot",
      },
      {
        col1: "arlog serve bootstrap | run | status",
        col2: "Run private-network zero-knowledge HTTP/1.1 + SSE sync relay",
        col3: "Default 127.0.0.1:8787, pinned root pubkey, 2 GiB quota, <= 32 conns / <= 24 SSE; front with LAN, Tailscale, WireGuard, or SSH tunnel",
      },
    ],
    snippetTitle: "Zero-Knowledge Multi-Machine Sync & Remembered Remote",
    snippet: `# 1. Initialize per-machine Ed25519 identity + workspace root key (Tier-2 CLI)
arlog machine init --id workstation-main --name "Primary Dev Box"
arlog key init-root

# 2. Remember default relay remote (disable implicit Git fallback)
arlog sync remote set --relay http://100.64.0.10:8787 --disable-git-fallback
arlog sync remote show

# 3. Push/pull or run live SSE watcher using remembered default remote
arlog sync push
arlog sync watch`,
  },
  {
    id: "arlog-allowlist-exit-codes",
    section: "arlog",
    code: "ARLOG_06",
    title: "Policy Seal, Proof Scrubbing, Windows/Node Hardening & Exit Codes (v2.3.2)",
    badge: "FAIL-CLOSED · v2.3.2",
    summary:
      "Out-of-workspace Tier-2 policy seal (`CONFIG_SEAL_MISMATCH`), default `proof_env` scrubbing (`mode: 'scrub'` + `NO_COLOR=1`), `required_completion_suite`, `denied_arg_patterns`, stale-proof/drift guard, and v2.3.2 Windows & Node hardening (`.exe`/`.cmd`/`.bat` safe PATH resolution + `cmd.exe` metacharacter check, `%APPDATA%\\arlog\\` precedence, O(n) ANSI stripping, Vitest zero-test detection, narrowed `TEST_SUITE_MODIFIED`).",
    tags: [
      "config.json",
      "allowlist",
      "arlog policy seal",
      "CONFIG_SEAL_MISMATCH",
      "proof_suites",
      "required_completion_suite",
      "REQUIRED_SUITE_INCOMPLETE",
      "proof_env",
      "NO_COLOR=1",
      "env_passed_keys",
      "denied_arg_patterns",
      "STALE_PROOF",
      "TEST_SUITE_MODIFIED",
      "CROSS_ENV_PROOF_MISMATCH",
      "Vitest",
      "Windows",
      "%APPDATA%",
      "display_tz",
      "ARLOG_TZ",
      "--tz",
      "exit codes",
      "security",
    ],
    bullets: [
      "Tier-2 Policy Seal: out-of-workspace digest auto-sealed on every `arlog init` & `allowlist add|remove`; check with `arlog policy status` and reseal manually via `arlog policy seal` (tampered configs fail closed with CONFIG_SEAL_MISMATCH).",
      "Proof Env Scrubbing & Denied Args: `proof_env` defaults to `mode: 'scrub'` + `NO_COLOR=1`; `denied_arg_patterns` blocks zero-test bypass flags, and `arlog_get_proof_detail` exposes `env_passed_keys` + diagnostic hints.",
      "Windows & Node Hardening (v2.3.2): safe `.exe`/`.cmd`/`.bat` PATH resolution with fail-closed `cmd.exe` metacharacter checks, `%APPDATA%\\arlog\\` user-state precedence, O(n) ANSI stripping, Vitest zero-test detection, narrowed `TEST_SUITE_MODIFIED`, and non-blocking `INFORM` excluded from `pending_gates`.",
      "Stale-Proof & Cross-Machine Guards: post-proof edits or mid-run mutations fail closed with `STALE_PROOF`; remote attested GREEN proofs on matching clean HEAD pass unless `require_local_env_proof` is set (flagging `CROSS_ENV_PROOF_MISMATCH`).",
      "Display Timezone: ledger events stay canonical UTC; override display via `--tz +07:00`, `ARLOG_TZ=+07:00`, or `display_tz`.",
      "Exit 0 — Success; Exit 1 — Runtime/domain/allowlist/policy/STALE_PROOF/REQUIRED_SUITE_INCOMPLETE/claim failure; Exit 2 — CLI usage error; Exit 3 — Integrity failure (BLAKE3, Ed25519, CONFIG_SEAL_MISMATCH, halted branch) or Proof(RED) without --allow-red.",
    ],
    snippetTitle: "Official Split Docs (github.com/izenberk/arlog) & .arlog/config.json",
    snippet: `# Official arlog v2.3.2 guides on GitHub:
# - Overview & Quickstart: https://github.com/izenberk/arlog/blob/main/README.md
# - MCP & Security Policy: https://github.com/izenberk/arlog/blob/main/docs/guides/mcp-and-security.md
# - Cross-Machine Sync:    https://github.com/izenberk/arlog/blob/main/docs/guides/cross-machine-sync.md
# - CLI & Storage:         https://github.com/izenberk/arlog/blob/main/docs/guides/cli-reference.md
# - Release History:       https://github.com/izenberk/arlog/blob/main/CHANGELOG.md

# Verify policy seal & inspect proof policy
arlog policy status`,
  },

  // ===================== SECTION 2: GLOBAL AGENT SKILLS =====================
  {
    id: "skills-pipeline-overview",
    section: "skills",
    code: "SKILLS_01",
    title: "Closed-Loop Engineering Pipeline (5 Sequential Phases + 1 Cross-Cutting arlog-ops)",
    badge: "SPEC-DRIVEN WORKFLOW",
    summary:
      "Every non-trivial change flows through 5 sequential engineering phases supported continuously by 1 cross-cutting arlog-ops v2.3 skill so requirements, specs, implementation, red-team findings, and OS proofs never drift.",
    tags: ["workflow", "pipeline", "req-analyzer", "jit-spec", "spec-implement", "redteam-review", "session-handoff", "arlog-ops"],
    snippetTitle: "End-to-End Agent Workflow Topology",
    snippet: `[Cross-Cutting] arlog-ops v2.3 -> handoff + BLAKE3/Ed25519 verify + OS proofs + gates
       |
       v
Phase 1: req-analyzer   -> Interrogate 5 axes -> Freeze Requirements Brief (docs/briefs/)
       |
       v
Phase 2: jit-spec       -> Audit mechanisms -> Emit Falsifiable Spec (docs/specs/ -> LOCKED)
       |
       v
Phase 3: spec-implement -> Implement strictly inside AGENTS.md boundaries + quality gates
       |
       v
Phase 4: redteam-review -> Adversarial audit on diff, bounds, concurrency, missing oracles
       |
       v
Phase 5: session-handoff -> Compress state + rejected dead-ends into 40-70 line handoff`,
  },
  {
    id: "skills-ownership-matrix",
    section: "skills",
    code: "SKILLS_02",
    title: "AGENTS.md Ownership Modes & Skill Contracts",
    badge: "WRITE BOUNDARIES",
    summary:
      "Global skills read AGENTS.md first to enforce hard ownership boundaries, zero unapproved dependencies, and mandatory quality gates across polyglot repos.",
    tags: ["AGENTS.md", "ownership", "human-crafted", "agent-delegated", "shared-contract"],
    tableHeaders: ["Ownership Mode", "Allowed Skill Actions", "Hard Prohibition"],
    tableRows: [
      {
        col1: "human-crafted",
        col2: "jit-spec emits public signatures & oracles; redteam-review audits read-only",
        col3: "Agents NEVER edit src/ implementation files or write bodies",
      },
      {
        col1: "shared-contract",
        col2: "Propose schema changes in spec; edit only after spec is LOCKED",
        col3: "Zero silent wire/type drift across Rust & TypeScript boundaries",
      },
      {
        col1: "agent-delegated",
        col2: "Full implementation strictly from a LOCKED spec via spec-implement",
        col3: "No unapproved Cargo.toml/package.json deps; never weaken lints/gates",
      },
    ],
  },
  {
    id: "skills-install-locations",
    section: "skills",
    code: "SKILLS_03",
    title: "Installing Global Skills Across CLI Tools & Preventing arlog-ops Drift",
    badge: "BASH · LINUX / MACOS / WSL",
    summary:
      "agent-skills-v2.3.2.tar.gz packages all 6 skills (5 sequential phases + arlog-ops v2.3 with SKILL.md and references/cli.md), installed via a hardened HTTPS-first Bash installer with --skills-dir targets for Gemini, Claude, Codex, and project-local repos.",
    tags: ["install", "skills", "global", "Bash", "antigravity", "codex", "claude", "arlog skill install"],
    bullets: [
      "Default install target: ~/.gemini/config/skills/<skill-name>/SKILL.md (override with --skills-dir for ~/.claude/skills, ~/.codex/skills, or <repo>/.agents/skills).",
      "Hardened Bash installer (Linux / macOS / WSL) enforces --proto '=https' by default, checks flag values fail-closed, and verifies SHA256SUMS before unpacking.",
      "Prevent arlog-ops drift anytime after upgrading arlog with: `arlog skill install --gemini --force` (or `--claude` | `--codex` | `--project`).",
    ],
    snippetTitle: "Install All 6 Global Skills & Sync arlog-ops",
    snippet: `# Install all 6 skills into default ~/.gemini/config/skills (HTTPS + SHA-256 verified)
curl -fsSL https://izenberk.com/downloads/install.sh | bash -s -- --base-url https://izenberk.com

# Or target Claude Code, Codex CLI, or project-local skills:
curl -fsSL https://izenberk.com/downloads/install.sh | bash -s -- --base-url https://izenberk.com --skills-dir "$HOME/.claude/skills"
curl -fsSL https://izenberk.com/downloads/install.sh | bash -s -- --base-url https://izenberk.com --skills-dir "$HOME/.codex/skills"
curl -fsSL https://izenberk.com/downloads/install.sh | bash -s -- --base-url https://izenberk.com --skills-dir "./.agents/skills"

# Re-sync arlog-ops to your installed arlog binary version anytime:
arlog skill install --gemini --force   # or --claude | --codex | --project`,
  },

  // ===================== SECTION 3: MISSION CONTROL & OPS =====================
  {
    id: "mc-http-ws-surface",
    section: "mission_control",
    code: "OPS_01",
    title: "HTTP & WebSocket v1 Surface (Single Static Binary)",
    badge: "STRICT CSP + FAIL-CLOSED",
    summary:
      "Axum serves the embedded Vite production bundle, explicit SPA routes, health probes, WebSocket telemetry, and SHA-256-verified Global Agent Skills downloads from one static musl binary with zero disk I/O at request time.",
    tags: ["HTTP", "WebSocket", "routes", "CSP", "rust-embed", "downloads"],
    tableHeaders: ["Endpoint", "Method & Content-Type", "Cache & Security Policy"],
    tableRows: [
      {
        col1: "/, /arlog, /docs, /docs/{arlog,skills,mission-control}",
        col2: "GET · text/html; charset=utf-8",
        col3: "no-cache · nosniff, DENY, no-referrer, strict self-only CSP",
      },
      {
        col1: "/downloads/*.tar.gz",
        col2: "GET · application/gzip (attachment)",
        col3: "public, max-age=86400 · prefix-scoped downloads/ only",
      },
      {
        col1: "/downloads/install.sh, /downloads/SHA256SUMS, /downloads/manifest.json",
        col2: "GET · text/plain or application/json",
        col3: "no-cache · strict filename validation & security headers",
      },
      {
        col1: "/health, /healthz",
        col2: "GET · application/json",
        col3: "Returns status, protocol_version, peers, queue depth, active job",
      },
      {
        col1: "/ws",
        col2: "GET Upgrade · JSON v1 (<= 16 KiB ingress)",
        col3: "200 global viewers, 5/IP, CF-Connecting-IP aware, 10 s lag cutoff",
      },
    ],
  },
  {
    id: "mc-dual-runtime-guardrails",
    section: "mission_control",
    code: "OPS_02",
    title: "Dual-Runtime Isolation & VPS Resource Ceilings",
    badge: "PHASE 1 INVARIANTS",
    summary:
      "Control-plane responsiveness always outranks raw benchmark saturation on 1–2 vCPU hosts. Heavy benchmarks run on a separate Tokio runtime against pre-allocated memory under a 5-second cooperative watchdog.",
    tags: ["Tokio", "rt-control", "rt-workload", "systemd", "cgroup", "TrackingAllocator"],
    bullets: [
      "rt-control (<= 2 workers): Axum HTTP/WS, 100 ms HUD ticks, fair FIFO queue (cap 32, 1/IP/5 s), live trace fan-out.",
      "rt-workload (1 worker + 1 blocking coordinator): single active heavy job, <= 64 MiB pre-allocated LoadArena, 5 s cooperative stop flag.",
      "systemd hardening: NoNewPrivileges=true, ProtectSystem=strict, ProtectHome=true, MemoryHigh=512M, MemoryMax=1G, CPUQuota=180%, TasksMax=64.",
      "Phase 2/3 roadmap preserved untouched: lab-sympathy (False Sharing, AoS vs SoA), lab-storage (Binary WAL + CRC32/Bloom), lab-consensus (5-Node Deterministic Raft).",
    ],
  },
  {
    id: "mc-deploy-quality-gates",
    section: "mission_control",
    code: "OPS_03",
    title: "Automated Pull-Only VPS CI/CD & Quality Gate Runbook",
    badge: "ZERO SSH · AUTO-ROLLBACK",
    summary:
      "Read-only ci.yml gates every push/PR to main; release.yml builds and smoke-tests the static x86_64-unknown-linux-musl binary on v* tags or workflow_dispatch. On the VPS, mission-control-updater.timer polls every 3 min via deploy-pull.sh with flock, idempotent SHA-256 skip, AUTO_ROLLBACK=1, and failed-SHA quarantine.",
    tags: [
      "ci.yml",
      "release.yml",
      "workflow_dispatch",
      "deploy-pull.sh",
      "systemd timer",
      "AUTO_ROLLBACK",
      "flock",
      "quality-gates.sh",
      "musl",
      "SHA-256",
      "Cloudflare Tunnel",
    ],
    snippetTitle: "Local Verification & Automated VPS Pull-Deploy Commands",
    snippet: `# Run full repository quality gates (bundle verify + TS + Rust + CI/CD deploy tests)
./scripts/quality-gates.sh

# Refresh packaged Global Agent Skills v2.3.2 bundle & synced SSR previews
bash scripts/package-arlog-bundle.sh --build

# Inspect automated Pull-Only systemd timer & logs on VPS
systemctl list-timers mission-control-updater.timer
journalctl -u mission-control-updater.service -n 40 --no-pager`,
  },
];

/**
 * Deterministic, bounded client-side filter for `/docs` entries.
 */
export function filterDocEntries(
  entries: readonly DocEntry[],
  section: DocsSection,
  rawQuery: string,
): readonly DocEntry[] {
  const sectionEntries = entries.filter((e) => e.section === section);
  const query = rawQuery.slice(0, MAX_DOC_SEARCH_CHARS).trim().toLowerCase();
  if (query.length === 0) {
    return sectionEntries;
  }

  return sectionEntries.filter((entry) => {
    if (
      entry.title.toLowerCase().includes(query) ||
      entry.summary.toLowerCase().includes(query) ||
      entry.code.toLowerCase().includes(query) ||
      entry.badge.toLowerCase().includes(query)
    ) {
      return true;
    }
    if (entry.tags.some((t) => t.toLowerCase().includes(query))) {
      return true;
    }
    if (entry.bullets?.some((b) => b.toLowerCase().includes(query))) {
      return true;
    }
    if (
      entry.tableRows?.some(
        (r) =>
          r.col1.toLowerCase().includes(query) ||
          r.col2.toLowerCase().includes(query) ||
          r.col3.toLowerCase().includes(query),
      )
    ) {
      return true;
    }
    if (entry.snippet?.toLowerCase().includes(query)) {
      return true;
    }
    return false;
  });
}

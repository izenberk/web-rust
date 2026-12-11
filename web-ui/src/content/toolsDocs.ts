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
    label: "arlog v2.2.0 CLI, MCP, Proof Policy & E2EE Sync",
    description: "Local-first execution ledger with 11 offline MCP tools, required proof suite gates, env-scrubbed git-bound OS proofs, Ed25519 machine attestation, signed E2EE ARLOGBN2 sync over Git orphan refs or zero-knowledge SSE relay, and single-writer claims.",
  },
  {
    id: "skills",
    path: "/docs/skills",
    code: "DOC_02",
    label: "Global Agent Skills",
    description: "5 packaged workflow skills (req-analyzer → jit-spec → spec-implement → redteam-review → handoff) paired with arlog's built-in arlog-ops skill.",
  },
  {
    id: "mission_control",
    path: "/docs/mission-control",
    code: "DOC_03",
    label: "Mission Control & Ops",
    description: "Dual-runtime architecture, HTTP/WS endpoints, strict CSP security headers, and VPS pull-deploy.",
  },
];

export const TOOL_DOC_ENTRIES: readonly DocEntry[] = [
  // ===================== SECTION 1: ARLOG v2.2.0 CLI, MCP, PROOF POLICY & SYNC =====================
  {
    id: "arlog-cli-read-proof",
    section: "arlog",
    code: "ARLOG_01",
    title: "CLI Reference — Read, Task Handoff, Stats, Skill, Report & OS Proofs",
    badge: "SAFE FOR AGENTS & HUMANS",
    summary:
      "Read-only task-scoped and branch projections, ledger telemetry stats, built-in slim arlog-ops v2.2 skill + CLI ref distribution, Markdown reports, BLAKE3 + Ed25519 attestation verification, deterministic replay, and deny-by-default env-scrubbed OS proof/suite execution. Global flags: --workspace <PATH>, --branch <NAME>, and --tz <OFFSET> (--branch/--tz rejected on init/update/skill/machine/key/sync/serve; --workspace rejected on update/serve; --branch rejected on allowlist).",
    tags: ["CLI", "status", "--task", "stats", "skill", "report", "md", "verify", "Ed25519", "prove", "suite", "EnvFingerprint", "replay", "tail", "--tz", "timezone"],
    tableHeaders: ["Command", "Purpose", "Key Flags / Behavior"],
    tableRows: [
      {
        col1: "arlog status --task <T> [--max-bytes 512..=8192]",
        col2: "Emit <= 2 KiB task-scoped YAML handoff or JSON TaskContextPacket",
        col3: "Includes active goal, completion_gate.required_suite, claim holder (actor@machine_id), spec_path, context_files, depends_on, pending gates/alerts, latest proof/rationale & active decisions",
      },
      {
        col1: "arlog status --handoff",
        col2: "Emit <= 16 KiB YAML A2A branch handoff projection or JSON state",
        col3: "[--tail 0..=100] [--all] | [--json] (--all includes archived completed/cancelled tasks)",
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
        col3: "[--allow-red] permits recording RED reproduction without exit 3; cross-machine proofs flag CROSS_ENV_PROOF_MISMATCH on env drift",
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
    title: "CLI Reference — Tier-2 HumanCli Governance & Claim Commands",
    badge: "HUMAN-INITIATED ONLY",
    summary:
      "Mutating governance commands reserved strictly for human operators in the local terminal. AI agents must request authorization via arlog_request_human rather than invoking these unilaterally.",
    tags: ["Tier-2", "HumanCli", "arlog claim", "TASK_CLAIM_VIOLATION", "--preset", "goal", "approve", "decide", "revoke", "fork", "unhalt", "allowlist", "session", "update"],
    tableHeaders: ["Command", "Governance Action", "Authority Boundary"],
    tableRows: [
      {
        col1: "arlog claim <T> [--release | --reclaim --reason <R>]",
        col2: "Acquire, release, or forcibly reclaim the single-writer task claim on the active branch",
        col3: "Max 1 active mutating claim per branch; unauthorized edits fail closed with TASK_CLAIM_VIOLATION",
      },
      {
        col1: "arlog init [--preset rust|node|go|python]",
        col2: "Bootstrap .arlog/ ledger, config.json, and .mcp.json",
        col3: "[--no-mcp-json] [--mcp-bin BIN]; presets populate narrow allowlist, proof_suites.default, required_completion_suite: 'default' & stack proof_env.passthrough",
      },
      {
        col1: "arlog allowlist list|add|remove",
        col2: "Manage proof execution allowlist rules in .arlog/config.json",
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
        col3: "[--version TAG] [--force] [--install-dir DIR]; rejects --workspace/--branch/--tz",
      },
    ],
  },
  {
    id: "arlog-mcp-tools",
    section: "arlog",
    code: "ARLOG_03",
    title: "MCP v2.2.0 Server — 11 Offline stdio JSON-RPC Tools & --read-only Audit Mode",
    badge: "TIER-1 OFFLINE + READ-ONLY AUDIT",
    summary:
      "Run via `arlog mcp [--read-only] [--default-actor <N>] [--model-id <M>]`. Stays 100% local/offline; enforces additionalProperties: false, <= 128 B identifiers, <= 65,536 B max event size, <= 16,384 B proof output snippet, required proof suite gates (REQUIRED_SUITE_INCOMPLETE), scrubbed proof_env, git-bound STALE_PROOF and cross-machine proof checks, and hot-reloads .arlog/config.json on every call. `--read-only` exposes only the 6 read/audit tools and rejects all writes/proofs.",
    tags: ["MCP", "JSON-RPC", "offline", "--read-only", "arlog_run_proof", "arlog_run_proof_suite", "arlog_get_audit_digest", "arlog_get_proof_detail", "env_passed_keys", "arlog_get_state", "completion_gate.required_suite", "arlog_append_event", "file_diff", "STALE_PROOF", "REQUIRED_SUITE_INCOMPLETE"],
    tableHeaders: ["MCP Tool", "Required / Key Parameters", "Contract & Guardrail"],
    tableRows: [
      {
        col1: "arlog_get_state",
        col2: "branch?, task?, max_bytes? (512..=8192), format? ('handoff'|'json'), tail_limit? (0..=100)",
        col3: "Returns <= 2 KiB task packet (with completion_gate.required_suite & actor@machine_id claim) or <= 16 KiB branch YAML/JSON (--read-only safe)",
      },
      {
        col1: "arlog_verify_chain",
        col2: "branch?",
        col3: "Verifies BLAKE3 chain + Ed25519 attestations from GENESIS -> { branch, verified, verified_events } (--read-only safe)",
      },
      {
        col1: "arlog_get_audit_digest",
        col2: "branch?, task?, since_seq?, max_chars? (512..=16384)",
        col3: "Inline BLAKE3 verification + severity-ranked CRITICAL..LOW risk flags for independent review (--read-only safe)",
      },
      {
        col1: "arlog_get_proof_detail",
        col2: "branch?, seq (>= 1), offset?, max_bytes? (1..=16384)",
        col3: "UTF-8-safe byte-ranged inspection of persisted Proof output with BLAKE3 provenance, env_passed_keys & diagnostic hint (--read-only safe)",
      },
      {
        col1: "arlog_append_event",
        col2: "type ('rationale'|'tool_call'|'file_diff'|'state_update'), payload, actor?, model_id?",
        col3: "file_diff accepts `paths: [...]` array or `path`; state_update supports pointers, single-writer claim, artifacts & proof-gated COMPLETED",
      },
      {
        col1: "arlog_run_proof",
        col2: "task, program, args? (<= 64 items)",
        col3: "Deny-by-default allowlist; forbids shell wrappers; captures pre-/post-run GitStateBinding",
      },
      {
        col1: "arlog_run_proof_suite",
        col2: "task, suite (named entry in config.json proof_suites)",
        col3: "Runs declared steps sequentially fail-fast (zero shell), appending one Proof event per step",
      },
      {
        col1: "arlog_request_human",
        col2: "request_id, task, intent ('INFORM'|'COLLECT'|'AUTHORIZE'|'ESCALATE'), question",
        col3: "AUTHORIZE and ESCALATE require blocking: true and pause agent until Tier-2 CLI approval",
      },
      {
        col1: "arlog_record_decision",
        col2: "decision, rationale, request_id?, task?",
        col3: "Soft Tier-1 AgentRecorded decision; cannot clear gates or waive proofs",
      },
      {
        col1: "arlog_get_recent_events",
        col2: "branch?, limit? (1..=1000), since_seq?",
        col3: "Streams structured delta events for auditing or handoff reconstruction (--read-only safe)",
      },
      {
        col1: "arlog_get_branch_state",
        col2: "branch?, switch? (default false)",
        col3: "In-memory branch switch without mutating .arlog/HEAD (--read-only safe)",
      },
    ],
  },
  {
    id: "arlog-claims-handoffs-audit",
    section: "arlog",
    code: "ARLOG_04",
    title: "Single-Writer Claims, Task Handoffs & Read-Only Audits (v2.2.0)",
    badge: "SLIM MCP CORE",
    summary:
      "arlog v2.2.0 keeps the 11-tool MCP server 100% offline while surfacing completion_gate.required_suite in task handoffs and preserving machine provenance across synced hosts: single-writer claims track actor@machine_id, <= 2 KiB task-scoped handoffs prevent context bloat, multi-path file_diff keeps diffs compact, and --read-only MCP audits separate verification from edits.",
    tags: ["claims", "arlog claim", "TASK_CLAIM_VIOLATION", "--task", "handoff", "completion_gate.required_suite", "file_diff", "--read-only", "audit", "arlog_get_audit_digest"],
    bullets: [
      "Single-Writer Claims: max 1 active mutating claim per branch via state_update (`claim: { action: 'claim' }`) or Tier-2 `arlog claim <T>`, carrying machine provenance (`actor@machine_id`) across synced hosts; unauthorized writes fail closed with TASK_CLAIM_VIOLATION and COMPLETED/CANCELLED auto-release.",
      "Task-Scoped Handoffs: call `arlog_get_state(task: '<T>', max_bytes: 512..=8192)` or `arlog status --task <T>` for a <= 2 KiB packet with active goal, completion_gate.required_suite, claim holder, spec_path, context_files, depends_on, pending gates/alerts, latest proof/rationale, and active decisions.",
      "Multi-Path file_diff Checkpoints: log 1–3 logical checkpoints per task passing either `paths: [...]` or `path` with added/removed counts and concise summary.",
      "Read-Only Audits: run an independent reviewer on `arlog mcp --read-only` (6 read/audit tools only) using `arlog_get_audit_digest` + `arlog_get_proof_detail`; the driver logs findings via `rationale` before applying fixes.",
    ],
    snippetTitle: "Task Claim, Compact Handoff & Read-Only Audit Workflow",
    snippet: `# 1. Tier-2 Human: set goal & inspect compact <= 2 KiB task-scoped handoff
arlog goal "Ship v2.2.0 verified feature slice"
arlog status --task my-feature-slice --max-bytes 2048

# 2. Manage single-writer branch claim from CLI if needed
arlog claim my-feature-slice --release
arlog claim my-feature-slice --reclaim --reason "Previous worker stalled"

# 3. Start strict read-only audit MCP server (6 read/audit tools; zero writes)
arlog mcp --read-only`,
  },
  {
    id: "arlog-e2ee-sync-relay",
    section: "arlog",
    code: "ARLOG_05",
    title: "Cross-Machine Ed25519 Identity, E2EE ARLOGBN2 Sync & Zero-Knowledge Relay (v2.2.0)",
    badge: "TIER-2 E2EE SYNC",
    summary:
      "Synchronize execution ledgers across workstations without ever exposing plaintext or private keys. External 0600 keystores (~/.arlog/keystore) hold Ed25519 and E2EE keys strictly outside the repo while signed ARLOGBN2 snapshots (<= 64 MiB) travel over Git orphan refs, a private zero-knowledge HTTP/1.1 + SSE relay (`arlog serve`), or air-gapped bundles.",
    tags: ["arlog machine", "arlog key", "arlog sync", "arlog serve", "ARLOGBN2", "Ed25519", "E2EE", "SSE", "relay", "UNTRUSTED_MACHINE_SIGNATURE", "CROSS_ENV_PROOF_MISMATCH"],
    tableHeaders: ["Command", "Sync / Key Action", "Cryptographic & Operational Guarantee"],
    tableRows: [
      {
        col1: "arlog machine init|list|trust|enroll|revoke",
        col2: "Manage per-machine Ed25519 device identity & trusted peer registry (.arlog/machines.json, max 32)",
        col3: "Keys stored strictly outside repo (0600 keystore); revoke --relay evicts live SSE before updating .arlog/machines.json",
      },
      {
        col1: "arlog key init-root | export-recovery | import-recovery | export-root | import-root",
        col2: "Manage dedicated workspace root Ed25519 authority and checksummed/Argon2id recovery tokens",
        col3: "Emits arlog-rec-v2 / arlog-rec-v2p and arlog-root-v2 / arlog-root-v2p tokens; root key governs relay admin mutations",
      },
      {
        col1: "arlog sync push|pull|status (--remote <N> | --relay <URL>)",
        col2: "Push/pull signed E2EE ARLOGBN2 snapshots (<= 64 MiB) over Git orphan refs or zero-knowledge relay",
        col3: "Linear chains fast-forward; offline divergence deterministically auto-forks (<= 64 B branch name); .arlog/config.json stays machine-local",
      },
      {
        col1: "arlog sync watch --relay <URL> [--fallback-secs 5..=300]",
        col2: "Run foreground live E2EE watcher with stat-only poller & SSE subscriber",
        col3: "250ms stat poller (2s quiet / 10s max debounce), live SSE + 30s fallback poll, per-peer quarantine & Zeroizing passphrase cleanup",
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
    snippetTitle: "Zero-Knowledge Multi-Machine Sync & Relay Bootstrap",
    snippet: `# 1. Initialize per-machine Ed25519 identity + workspace root key (Tier-2 CLI)
arlog machine init --id workstation-main --name "Primary Linux Box"
arlog key init-root

# 2. Option A: Push/pull E2EE ARLOGBN2 snapshots via Git orphan refs
arlog sync push --remote origin
arlog sync pull --remote origin

# 3. Option B: Bootstrap & run private zero-knowledge SSE relay (e.g. behind Tailscale)
arlog serve bootstrap --data-dir /var/lib/arlog-relay --workspace-id <ULID> --root-pubkey <43-CHAR-B64URL>
arlog serve run --data-dir /var/lib/arlog-relay --bind 127.0.0.1:8787
arlog machine enroll --relay http://127.0.0.1:8787 --id workstation-main
arlog sync watch --relay http://127.0.0.1:8787`,
  },
  {
    id: "arlog-allowlist-exit-codes",
    section: "arlog",
    code: "ARLOG_06",
    title: "Proof Policy, Required Suites, Env Scrubbing, Stale-Proof Guards & Exit Codes",
    badge: "DENY-BY-DEFAULT · v2.2.0",
    summary:
      "Proof execution blocks shell wrappers (sh, bash, zsh, dash, fish, env, xargs, cmd, pwsh), scrubs host environment variables by default (`proof_env`), enforces `required_completion_suite` (`REQUIRED_SUITE_INCOMPLETE`), and captures GitStateBinding + EnvFingerprint before and after each proof so post-proof edits or mid-run mutations fail closed with STALE_PROOF, while cross-machine env drift flags CROSS_ENV_PROOF_MISMATCH. Configure direct binaries, proof_suites, required_completion_suite, proof_env, and display_tz in machine-local .arlog/config.json.",
    tags: ["config.json", "allowlist", "proof_suites", "required_completion_suite", "REQUIRED_SUITE_INCOMPLETE", "proof_env", "env_passed_keys", "STALE_PROOF", "CROSS_ENV_PROOF_MISMATCH", "display_tz", "ARLOG_TZ", "--tz", "exit codes", "security", "sandbox"],
    bullets: [
      "Required Proof Suite Gate: set `required_completion_suite` (e.g. 'default') in .arlog/config.json; missing any required step fails COMPLETED closed with REQUIRED_SUITE_INCOMPLETE unless waived via Tier-2 CLI.",
      "Host Env Scrubbing: proofs scrub host env by default (`proof_env: { mode: 'scrub', passthrough: [...] }`); inspect `env_passed_keys` and diagnostic `hint` via arlog_get_proof_detail on Proof(RED).",
      "Stale-Proof Guard: finish ALL repository edits before running final proofs; post-proof edits, mid-run mutations, or truncated working-tree digests fail closed with STALE_PROOF unless waived via Tier-2 CLI.",
      "Cross-Machine Proofs: attested remote GREEN proofs on matching clean HEAD are accepted by default (unless require_local_env_proof is set), flagging CROSS_ENV_PROOF_MISMATCH on environment drift.",
      "Display Timezone: ledger events stay canonical UTC; set --tz +07:00, ARLOG_TZ=+07:00, or display_tz in .arlog/config.json for local display.",
      "Exit 0 — Success (Proof(GREEN), prove --allow-red on RED, or clean MCP EOF).",
      "Exit 1 — Runtime/I/O error, lock timeout, allowlist denial, STALE_PROOF, REQUIRED_SUITE_INCOMPLETE, claim violation, workspace git unavailable, sync transport/timeout, or domain failure.",
      "Exit 2 — CLI usage error, invalid flags/identifiers/timezone, or ambiguous approve --task.",
      "Exit 3 — Integrity failure (BLAKE3 mismatch, corrupt log, halted branch, Ed25519 signature failure, sync crypto/tamper failure) or Proof(RED) without --allow-red.",
    ],
    snippetTitle: ".arlog/config.json (v2.2 Proof Policy) & Antigravity MCP Config Example",
    snippet: `# 1. .arlog/config.json (allowlist + required_completion_suite + scrubbed proof_env)
{
  "schema_version": 1,
  "display_tz": "+07:00",
  "allowlist": [
    { "program": "cargo", "allowed_arg_prefixes": ["fmt", "clippy", "test", "check"], "timeout_secs": 300 },
    { "program": "npm", "allowed_arg_prefixes": ["--prefix", "run"], "timeout_secs": 180 }
  ],
  "proof_suites": {
    "default": [
      { "program": "cargo", "args": ["fmt", "--all", "--", "--check"], "timeout_secs": 60 },
      { "program": "cargo", "args": ["test", "--workspace"], "timeout_secs": 300 }
    ]
  },
  "required_completion_suite": "default",
  "proof_env": {
    "mode": "scrub",
    "passthrough": ["CARGO_TARGET_DIR", "RUSTUP_TOOLCHAIN", "SCCACHE_DIR"]
  },
  "custom_redact_patterns": [],
  "lock_timeout_secs": 5,
  "log_rotation_bytes": 5242880
}

# 2. ~/.gemini/config/mcp_config.json (Antigravity CLI global MCP server)
{
  "mcpServers": {
    "arlog": { "command": "/home/izenberk/.local/bin/arlog", "args": ["mcp"] }
  }
}`,
  },

  // ===================== SECTION 2: GLOBAL AGENT SKILLS =====================
  {
    id: "skills-pipeline-overview",
    section: "skills",
    code: "SKILLS_01",
    title: "Closed-Loop Engineering Pipeline (5 Workflow Skills + Built-In arlog-ops)",
    badge: "SPEC-DRIVEN WORKFLOW",
    summary:
      "Every non-trivial change flows through a strict 5-phase pipeline backed continuously by arlog-ops so requirements, specs, implementation, red-team findings, and OS proofs never drift.",
    tags: ["workflow", "pipeline", "req-analyzer", "jit-spec", "spec-implement", "redteam-review"],
    snippetTitle: "End-to-End Agent Workflow Topology",
    snippet: `[Session Start] arlog-ops -> read handoff + verify BLAKE3 chain
       |
       v
1. req-analyzer   -> Interrogate 5 axes -> Freeze Requirements Brief (docs/briefs/)
       |             (arlog-ops logs brief path + settled trade-offs)
       v
2. jit-spec       -> Audit mechanisms -> Emit Falsifiable Spec (docs/specs/ -> LOCKED)
       |             (arlog-ops logs locked spec + compile-time caps)
       v
3. spec-implement -> Implement strictly inside AGENTS.md boundaries + quality gates
       |             (arlog-ops runs OS-verified Proof(GREEN) before COMPLETED)
       v
4. redteam-review -> Adversarial audit on diff, bounds, concurrency, missing oracles
       |             (arlog-ops logs verdict + verification evidence)
       v
5. session-handoff -> Compress state + rejected dead-ends into 40-70 line handoff`,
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
    title: "Installing & Updating Global Skills Across CLI Tools",
    badge: "PORTABLE MARKDOWN",
    summary:
      "The packaged bundle installs clean Markdown skills (with Rust reference sheets and zero OS metadata artifacts) into your global config directory so every repository inherits them without duplicating local .agents/ folders.",
    tags: ["install", "skills", "global", "antigravity", "codex", "claude"],
    bullets: [
      "Default install target: ~/.gemini/config/skills/<skill-name>/SKILL.md (override with --skills-dir).",
      "5 workflow skills ship via agent-skills-v2.2.0.tar.gz across Linux, macOS, and WSL; arlog-ops v2.2 (SKILL.md + references/cli.md) ships inside the static-PIE arlog binary via `arlog skill install`.",
      "Remove shadowed repo-local .agents/skills/ copies once global skills are installed so updates propagate everywhere.",
    ],
    snippetTitle: "Install Global Workflow Skills & Built-In arlog-ops",
    snippet: `# Linux x86_64 full bundle (static-PIE arlog binary + 5 workflow skills + auto arlog skill install)
./install.sh --bin-dir "$HOME/.local/bin" --skills-dir "$HOME/.gemini/config/skills"

# Portable workflow skills-only install (macOS / ARM64 / custom agents dir)
./install.sh --skills-only --skills-dir "$HOME/.agents/skills"

# Install arlog-ops v2.2 (SKILL.md + references/cli.md) directly from arlog v2.2.0
arlog skill install --gemini --force`,
  },

  // ===================== SECTION 3: MISSION CONTROL & OPS =====================
  {
    id: "mc-http-ws-surface",
    section: "mission_control",
    code: "OPS_01",
    title: "HTTP & WebSocket v1 Surface (Single Static Binary)",
    badge: "STRICT CSP + FAIL-CLOSED",
    summary:
      "Axum serves the embedded Vite production bundle, explicit SPA routes, health probes, WebSocket telemetry, and SHA-256-verified downloads from one static musl binary with zero disk I/O at request time.",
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
    title: "Pull-Only VPS Deploy & Quality Gate Runbook",
    badge: "ZERO SSH IN CI",
    summary:
      "GitHub Actions verifies the tooling bundle, builds web-ui + static x86_64-unknown-linux-musl binary, runs smoke tests on /, /arlog, /docs, /downloads/manifest.json, and publishes to GitHub Releases. The VPS pulls outbound-only via deploy-pull.sh.",
    tags: ["deploy-pull.sh", "quality-gates.sh", "musl", "SHA-256", "Cloudflare Tunnel"],
    snippetTitle: "Local Verification & VPS Pull-Deploy Commands",
    snippet: `# Run full repository quality gates (bundle verify + TS + Rust + deploy tests)
./scripts/quality-gates.sh

# Refresh packaged arlog v2.2.0 + workflow skills bundle after updating tools
bash scripts/package-arlog-bundle.sh --build

# Pull and atomically swap latest verified release on VPS (with rollback backup)
/opt/mission-control/deploy-pull.sh latest`,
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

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
    label: "arlog v1.3.1 CLI & MCP",
    description: "Multi-agent orchestration (arlog mode, arlog mode mcp-config, single-writer claims, unified autonomous budgets, Step Contracts, dedicated arlog_submit_audit_verdict & --role), task-scoped handoffs, 12 stdio MCP tools, STALE_PROOF guard, and BLAKE3 integrity.",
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
  // ===================== SECTION 1: ARLOG v1.3.1 CLI & MCP =====================
  {
    id: "arlog-cli-read-proof",
    section: "arlog",
    code: "ARLOG_01",
    title: "CLI Reference — Read, Task Handoff, Stats, Skill, Report & OS Proofs",
    badge: "SAFE FOR AGENTS & HUMANS",
    summary:
      "Read-only task-scoped and branch projections, ledger telemetry stats, built-in slim arlog-ops v1.3.1 skill + CLI ref distribution, Markdown reports, BLAKE3 chain verification, deterministic replay, and deny-by-default OS proof/suite execution. Global flags: --workspace <PATH>, --branch <NAME>, and --tz <OFFSET> (--branch/--tz rejected on init/update/skill; --branch rejected on allowlist, mode set, and mode mcp-config).",
    tags: ["CLI", "status", "--task", "stats", "skill", "report", "md", "verify", "prove", "suite", "replay", "tail", "--tz", "timezone"],
    tableHeaders: ["Command", "Purpose", "Key Flags / Behavior"],
    tableRows: [
      {
        col1: "arlog status --task <T> [--max-bytes 512..=8192]",
        col2: "Emit <= 2 KiB task-scoped YAML handoff or JSON TaskContextPacket",
        col3: "Includes orchestration mode, phase, claim holder, audit rounds, spec_path, depends_on, and lineage",
      },
      {
        col1: "arlog status --handoff",
        col2: "Emit <= 16 KiB YAML A2A branch handoff projection or JSON state",
        col3: "[--tail 0..=100] [--all] | [--json] (--all includes archived completed/cancelled tasks)",
      },
      {
        col1: "arlog report (alias: arlog md)",
        col2: "Render full-fidelity Markdown report or atomically write branch session.md",
        col3: "[-w|--write] [--stdout] [--summary|--no-proof-output|--expand-proofs]; includes mode, grant, phases & lineage",
      },
      {
        col1: "arlog stats [--json]",
        col2: "Inspect read-only event/byte breakdown, proof health, and handoff budget",
        col3: "Reports stale open tasks and session.md freshness without mutating ledger",
      },
      {
        col1: "arlog verify",
        col2: "Verify BLAKE3 cryptographic hash chain from GENESIS to tip",
        col3: "Exits 0 on intact chain, 3 on tamper/corruption or halted branch",
      },
      {
        col1: "arlog prove --task <T> (--suite <N> | -- <BIN> [ARGS])",
        col2: "Execute allowlisted binary or named proof suite directly with GitStateBinding",
        col3: "[--allow-red] permits recording RED reproduction without exit 3",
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
    title: "CLI Reference — Tier-2 HumanCli Governance, Mode & Claim Commands",
    badge: "HUMAN-INITIATED ONLY",
    summary:
      "Mutating governance commands reserved strictly for human operators in the local terminal. AI agents must request authorization via arlog_request_human rather than invoking these unilaterally.",
    tags: ["Tier-2", "HumanCli", "arlog mode", "arlog mode mcp-config", "arlog claim", "master_autonomous", "master_supervised", "goal", "approve", "decide", "revoke", "fork", "unhalt", "allowlist", "session", "update"],
    tableHeaders: ["Command", "Governance Action", "Authority Boundary"],
    tableRows: [
      {
        col1: "arlog mode show | set | grant | revoke-grant",
        col2: "Configure orchestration mode, audit/budget bounds, and branch autonomous run grants",
        col3: "set <human_manual|master_supervised|master_autonomous> [--max-audit-rounds 1..=10] [--autonomous-max-tasks 1..=20]; grant --tasks 1..=20 covers both feature Step Contract + chore tasks",
      },
      {
        col1: "arlog mode mcp-config [--binary <PATH>] [--<role>-model <ID>]",
        col2: "Print a ready-to-paste multi-role .mcp.json snippet to stdout (read-only; modifies zero files)",
        col3: "Emits arlog-orchestrator, arlog-architect, arlog-implementer, and arlog-auditor entries; supports --orchestrator-model/--architect-model/--implementer-model/--auditor-model; rejects --branch",
      },
      {
        col1: "arlog claim <T> [--release | --reclaim --reason <R>]",
        col2: "Acquire, release, or forcibly reclaim the single-writer task claim on the active branch",
        col3: "Max 1 active mutating claim per branch; unauthorized edits fail closed with TASK_CLAIM_VIOLATION",
      },
      {
        col1: "arlog init [--preset rust|node|go|python]",
        col2: "Bootstrap .arlog/ ledger, config.json, and .mcp.json",
        col3: "[--no-mcp-json] [--mcp-bin BIN]; never run without explicit human approval",
      },
      {
        col1: "arlog allowlist list|add|remove",
        col2: "Manage proof execution allowlist rules in .arlog/config.json",
        col3: "add <PROG> (--prefix <P>... | --allow-any-args) [--timeout SECS] [--replace]",
      },
      {
        col1: "arlog session new [--carry-open]",
        col2: "Roll over to a fresh session boundary cleanly",
        col3: "--carry-open preserves unfinished tasks, task_class, step_contract & pointers without stale claims or old grants",
      },
      {
        col1: 'arlog goal "<TEXT>" | --clear',
        col2: "Commit an Intent event updating or clearing the active branch objective",
        col3: "Sets top-level target displayed in status --handoff",
      },
      {
        col1: "arlog approve (--req ID | --task T)",
        col2: "Resolve pending blocking gates (spec-lock gates and audit circuit-breaker ESCALATE gates)",
        col3: "Unblocks workflow and resets remediation window on audit circuit-breaker approval",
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
    title: "MCP v1.3.1 Server — 12 stdio JSON-RPC Tools & --role Enforcement",
    badge: "TIER-1 + ROLE-SCOPED AUDIT",
    summary:
      "Run via `arlog mcp [--read-only | --role <orchestrator|architect|implementer|auditor>] [--default-actor <N>] [--model-id <M>]`. Enforces additionalProperties: false, <= 128 B identifiers, <= 65,536 B max event size, <= 16,384 B proof output snippet, git-bound STALE_PROOF checks, and hot-reloads .arlog/config.json on every call. `--read-only` exposes 6 read/audit tools; `--role auditor` advertises those 6 + dedicated `arlog_submit_audit_verdict` (7 tools total; safe to pre-approve in host CLIs; legacy verdict-only `arlog_append_event` remains accepted).",
    tags: ["MCP", "JSON-RPC", "--role auditor", "ROLE_VIOLATION", "arlog_submit_audit_verdict", "arlog_run_proof", "arlog_run_proof_suite", "arlog_get_audit_digest", "arlog_get_proof_detail", "arlog_get_state", "arlog_append_event", "file_diff", "STALE_PROOF"],
    tableHeaders: ["MCP Tool", "Required / Key Parameters", "Contract & Guardrail"],
    tableRows: [
      {
        col1: "arlog_get_state",
        col2: "branch?, task?, max_bytes? (512..=8192), format? ('handoff'|'json'), tail_limit? (0..=100)",
        col3: "Returns <= 2 KiB task packet (with task) or <= 16 KiB branch YAML/JSON (read-only & auditor safe)",
      },
      {
        col1: "arlog_verify_chain",
        col2: "branch?",
        col3: "Verifies BLAKE3 chain from GENESIS -> { branch, verified, verified_events } (read-only & auditor safe)",
      },
      {
        col1: "arlog_get_audit_digest",
        col2: "branch?, task?, since_seq?, max_chars? (512..=16384)",
        col3: "Inline BLAKE3 verification + severity-ranked CRITICAL..LOW risk flags for cross-model review",
      },
      {
        col1: "arlog_get_proof_detail",
        col2: "branch?, seq (>= 1), offset?, max_bytes? (1..=16384)",
        col3: "UTF-8-safe byte-ranged inspection of persisted Proof output with BLAKE3 capture provenance",
      },
      {
        col1: "arlog_submit_audit_verdict",
        col2: "task, outcome ('PASS'|'NEEDS_REMEDIATION'), summary (<= 2,048 B), actor?, model_id?, branch?",
        col3: "Sole write tool advertised on --role auditor (7 tools total; safe to pre-approve); blocks self-audits (SELF_AUDIT_FORBIDDEN)",
      },
      {
        col1: "arlog_append_event",
        col2: "type ('rationale'|'tool_call'|'file_diff'|'state_update'), payload, actor?, model_id?",
        col3: "file_diff accepts `paths: [...]` array or `path`; state_update supports claim, pointers, task_class, step_contract, phase (SPEC_LOCKED/IMPLEMENTED/AUDITED), and legacy audit_verdict",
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
        col3: "Streams structured delta events for auditing or handoff reconstruction (read-only & auditor safe)",
      },
      {
        col1: "arlog_get_branch_state",
        col2: "branch?, switch? (default false)",
        col3: "In-memory branch switch without mutating .arlog/HEAD (read-only & auditor safe)",
      },
    ],
  },
  {
    id: "arlog-orchestration-governance",
    section: "arlog",
    code: "ARLOG_04",
    title: "Orchestration Modes, Step Contracts & Distinct-Actor Audit Circuit Breaker (v1.3.1)",
    badge: "MULTI-AGENT GOVERNANCE",
    summary:
      "arlog v1.3.1 enforces fail-closed multi-agent choreography directly in the ledger: single-writer claims prevent conflicting writers, Step Contracts gate every feature task through SPEC_LOCKED → IMPLEMENTED → AUDITED → COMPLETED, unified autonomous grants bound feature + chore execution, and dedicated arlog_submit_audit_verdict reviews with a circuit breaker prevent self-approval or infinite retry loops.",
    tags: ["orchestration", "master_autonomous", "master_supervised", "human_manual", "SPEC_LOCKED", "IMPLEMENTED", "AUDITED", "SELF_AUDIT_FORBIDDEN", "TASK_CLAIM_VIOLATION", "AUTONOMOUS_BUDGET_EXHAUSTED", "--role auditor", "arlog_submit_audit_verdict", "arlog mode mcp-config", "circuit breaker"],
    bullets: [
      "Modes & Unified Grant Budget: human_manual (opt-in step_contract: true), master_supervised (feature tasks require Tier-2 spec-lock approval + Proof(GREEN) + distinct-actor PASS), and master_autonomous (Tier-2 run grant `arlog mode grant --tasks <1..=20>`, default 5, pre-authorizes up to N total tasks where both feature Step Contract and chore tasks consume 1 slot, failing closed at N + 1 with AUTONOMOUS_BUDGET_EXHAUSTED).",
      "Single-Writer Claims & Subagent Delegation: max 1 active mutating claim per branch; when delegating to a separate implementer subagent, let the implementer claim after SPEC_LOCKED instead of pre-claiming under the orchestrator actor. Phase handoffs (SPEC_LOCKED / IMPLEMENTED) and terminal COMPLETED / CANCELLED auto-release claims; unauthorized mutations fail closed with TASK_CLAIM_VIOLATION.",
      "Distinct-Actor Audit & Circuit Breaker: dedicated arlog_submit_audit_verdict (task, outcome: PASS | NEEDS_REMEDIATION, summary <= 2,048 B) is the sole write tool advertised on --role auditor (7 tools total; legacy verdict-only arlog_append_event remains accepted). Core rejects self-audits (SELF_AUDIT_FORBIDDEN). Each NEEDS_REMEDIATION rolls back to SPEC_LOCKED (requiring fresh post-rollback Proof(GREEN)); hitting max_audit_rounds (default 3, 1..=10) auto-blocks with an ESCALATE gate until Tier-2 arlog approve --task <T>.",
      "Process-Level Role Isolation & Config Generator: generate a ready-to-paste multi-role .mcp.json snippet via `arlog mode mcp-config` (arlog-orchestrator, arlog-architect, arlog-implementer, arlog-auditor; rejects --branch) so unauthorized tool or phase transitions fail closed with ROLE_VIOLATION.",
    ],
    snippetTitle: "Arm master_autonomous & Generate Multi-Role .mcp.json",
    snippet: `# 1. Tier-2 Human: enable master_autonomous and issue a unified run grant (feature + chore)
arlog mode set master_autonomous --max-audit-rounds 3 --autonomous-max-tasks 5
arlog mode grant --tasks 2 --rationale "Approve 2-task autonomous feature + chore release"
arlog mode show

# 2. Print a ready-to-paste 4-role .mcp.json snippet (read-only; rejects --branch)
arlog mode mcp-config --binary /home/izenberk/.local/bin/arlog --auditor-model claude-sonnet-4-6

# 3. Inspect compact <= 2 KiB task-scoped handoff & lineage
arlog status --task my-feature-slice --max-bytes 2048

# 4. Run an independent process-isolated auditor MCP server (6 read tools + arlog_submit_audit_verdict)
arlog mcp --role auditor --default-actor redteam-auditor`,
  },
  {
    id: "arlog-allowlist-exit-codes",
    section: "arlog",
    code: "ARLOG_05",
    title: "Proof Allowlist, Stale-Proof Guard, Display Timezone & Exit Codes",
    badge: "DENY-BY-DEFAULT",
    summary:
      "Proof execution blocks shell wrappers (sh, bash, zsh, dash, fish, env, xargs, cmd, pwsh) and captures git HEAD + BLAKE3 working-tree digest before and after each proof so post-proof edits, mid-run mutations, or digest truncations fail closed with STALE_PROOF. Configure direct binaries, proof_suites, orchestration bounds, and display_tz in .arlog/config.json.",
    tags: ["config.json", "allowlist", "proof_suites", "STALE_PROOF", "display_tz", "ARLOG_TZ", "--tz", "exit codes", "security", "sandbox"],
    bullets: [
      "Stale-Proof Guard: finish ALL repository edits before running final proofs; post-proof edits, mid-run mutations, or truncated working-tree digests fail closed with STALE_PROOF unless waived via Tier-2 CLI.",
      "Display Timezone: ledger events stay canonical UTC; set --tz +07:00, ARLOG_TZ=+07:00, or display_tz in .arlog/config.json for local display.",
      "Exit 0 — Success (Proof(GREEN), prove --allow-red on RED, or clean MCP EOF).",
      "Exit 1 — Runtime/I/O error, lock timeout, allowlist denial, STALE_PROOF, claim/step-contract/role/budget violation, workspace git unavailable, or domain failure.",
      "Exit 2 — CLI usage error, invalid flags/identifiers/timezone, or ambiguous approve --task.",
      "Exit 3 — Integrity failure (BLAKE3 mismatch, corrupt log, halted branch) or Proof(RED) without --allow-red.",
    ],
    snippetTitle: ".arlog/config.json & Antigravity MCP Config Example",
    snippet: `# 1. .arlog/config.json (direct binary allowlist + optional display_tz)
{
  "schema_version": 1,
  "display_tz": "+07:00",
  "allowlist": [
    { "program": "cargo", "allowed_arg_prefixes": ["fmt", "clippy", "test", "check"], "timeout_secs": 300 },
    { "program": "npm", "allowed_arg_prefixes": ["--prefix", "run"], "timeout_secs": 180 }
  ],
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
      "5 workflow skills ship via agent-skills-v1.3.1.tar.gz across Linux, macOS, and WSL; arlog-ops v1.3.1 (SKILL.md + references/cli.md) ships inside the arlog binary via `arlog skill install`.",
      "Remove shadowed repo-local .agents/skills/ copies once global skills are installed so updates propagate everywhere.",
    ],
    snippetTitle: "Install Global Workflow Skills & Built-In arlog-ops",
    snippet: `# Linux x86_64 full bundle (arlog binary + 5 workflow skills + auto arlog skill install)
./install.sh --bin-dir "$HOME/.local/bin" --skills-dir "$HOME/.gemini/config/skills"

# Portable workflow skills-only install (macOS / ARM64 / custom agents dir)
./install.sh --skills-only --skills-dir "$HOME/.agents/skills"

# Install arlog-ops v1.3.1 (SKILL.md + references/cli.md) directly from arlog v1.3.1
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

# Refresh packaged arlog v1.3.1 + workflow skills bundle after updating tools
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

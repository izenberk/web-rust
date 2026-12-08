/**
 * Typed data model, fail-closed manifest validator, and static catalog for `/arlog`.
 */

export const MAX_MANIFEST_BYTES = 65_536;
export const MAX_SINGLE_ARCHIVE_BYTES = 3_145_728;
export const MAX_MANIFEST_ARTIFACTS = 16;
export const MAX_MANIFEST_SKILLS = 32;

export type BundleArtifactKind = "full_bundle" | "skills_only" | "installer";

export interface BundleArtifact {
  readonly id: string;
  readonly filename: string;
  readonly url: string;
  readonly platform: string;
  readonly kind: BundleArtifactKind;
  readonly size_bytes: number;
  readonly sha256: string;
}

export interface ManifestSkillEntry {
  readonly name: string;
  readonly stage: string;
  readonly files: number;
}

export interface BundleManifest {
  readonly schema_version: 1;
  readonly bundle_version: string;
  readonly arlog_version: string;
  readonly generated_utc: string;
  readonly artifacts: readonly BundleArtifact[];
  readonly skills: readonly ManifestSkillEntry[];
}

export interface SkillDetailCard {
  readonly name: string;
  readonly stage: string;
  readonly role: string;
  readonly triggers: string;
  readonly invariants: readonly string[];
}

export interface TrustTierCard {
  readonly tier: string;
  readonly authority: string;
  readonly transport: string;
  readonly summary: string;
  readonly guarantees: readonly string[];
}

export interface QuickStartCommand {
  readonly step: string;
  readonly title: string;
  readonly command: string;
  readonly note: string;
}

const SAFE_DOWNLOAD_URL_RE = /^\/downloads\/[A-Za-z0-9._-]+$/;
const SAFE_FILENAME_RE = /^[A-Za-z0-9._-]+$/;
const SHA256_HEX_RE = /^[0-9a-f]{64}$/;

/**
 * Compile-time defaults matching the committed verified artifacts in `web-ui/public/downloads/`.
 * Reconciled live with `/downloads/manifest.json` on `/arlog` mount.
 */
export const DEFAULT_BUNDLE_MANIFEST: BundleManifest = {
  schema_version: 1,
  bundle_version: "1.3.1",
  arlog_version: "1.3.1",
  generated_utc: "2026-12-08T04:39:03Z",
  artifacts: [
    {
      id: "arlog-bundle-linux-x86_64",
      filename: "arlog-v1.3.1-linux-x86_64-bundle.tar.gz",
      url: "/downloads/arlog-v1.3.1-linux-x86_64-bundle.tar.gz",
      platform: "linux-x86_64 (static-pie)",
      kind: "full_bundle",
      size_bytes: 2_208_925,
      sha256: "a029497db5922268a87585e19aea9b0308d60289151434f9d51eb446e989a607",
    },
    {
      id: "agent-skills-portable",
      filename: "agent-skills-v1.3.1.tar.gz",
      url: "/downloads/agent-skills-v1.3.1.tar.gz",
      platform: "any OS (Linux / macOS / WSL)",
      kind: "skills_only",
      size_bytes: 11_298,
      sha256: "12f70bd8ecb81d1beaa39773d52388f1a0d4b1d15c602e9bdf16618d729d3fae",
    },
    {
      id: "arlog-installer-sh",
      filename: "install.sh",
      url: "/downloads/install.sh",
      platform: "POSIX bash + curl + sha256sum",
      kind: "installer",
      size_bytes: 3_802,
      sha256: "3483e2b1d534a0a46aa0c0d0b1f8fad13b003c531b4dc39edf66d410aa939782",
    },
  ],
  skills: [
    { name: "req-analyzer", stage: "Phase 1 · Requirements Brief", files: 1 },
    { name: "jit-spec", stage: "Phase 2 · Technical Spec", files: 2 },
    { name: "spec-implement", stage: "Phase 3 · Fail-Closed Implement", files: 2 },
    { name: "redteam-review", stage: "Phase 4 · Adversarial Audit", files: 2 },
    { name: "session-handoff", stage: "Phase 5 · Context Handoff", files: 1 },
  ],
};

export const ARLOG_TRUST_TIERS: readonly TrustTierCard[] = [
  {
    tier: "TIER 1 · AGENT_RECORDED",
    authority: "AI Coding Agents (MCP stdio)",
    transport: "12 strict JSON-RPC 2.0 MCP tools (incl. arlog_submit_audit_verdict, --read-only & --role <ROLE>)",
    summary:
      "Agents read task-scoped or branch handoffs, claim tasks under single-writer locks (implementer claims after SPEC_LOCKED), log single- or multi-path file_diff checkpoints, progress Step Contract phases (SPEC_LOCKED → IMPLEMENTED → AUDITED → COMPLETED), run allowlisted OS proof suites, and submit distinct-actor verdicts via arlog_submit_audit_verdict.",
    guarantees: [
      "Strict deny_unknown_fields schema validation and optional --role least privilege (ROLE_VIOLATION); --role auditor advertises 6 read tools + arlog_submit_audit_verdict (7 total)",
      "Single-writer branch claims (TASK_CLAIM_VIOLATION) and distinct-actor audit enforcement (SELF_AUDIT_FORBIDDEN)",
      "Task COMPLETED strictly requires fresh prior OS-verified proof/proof_set seq(s) (plus AUDITED PASS under Step Contract) or Tier-2 waiver",
    ],
  },
  {
    tier: "TIER 2 · HUMAN_CLI",
    authority: "Human Engineer (Local Terminal)",
    transport: "arlog mode (show|set|grant|revoke-grant|mcp-config) / goal / decide / approve / revoke / claim / fork / unhalt / allowlist / session / update",
    summary:
      "Humans own orchestration modes (human_manual, master_supervised, master_autonomous), unified autonomous run grants, multi-role .mcp.json generation (arlog mode mcp-config), top-level goals, blocking gate approvals, claim takeovers, allowlist governance, session rollover, forks, and halted-ledger recovery.",
    guarantees: [
      "Explicit CLI boundary separates human governance & run grants from autonomous agent execution",
      "Unified master_autonomous run grants pre-authorize up to N total tasks (feature Step Contract + chore both consume 1 slot) and fail closed at N + 1 (AUTONOMOUS_BUDGET_EXHAUSTED)",
      "Cryptographic BLAKE3 hash chain links every event from GENESIS to branch tip (exit code 3 on tamper until arlog unhalt)",
    ],
  },
  {
    tier: "OS PROOF SANDBOX",
    authority: "Deny-by-Default Verifier",
    transport: "arlog_run_proof_suite / arlog_run_proof / arlog prove (--suite <N> | -- <PROG>)",
    summary:
      "Verification executes directly via OS process spawn against .arlog/config.json allowlist and proof_suites rules with pre-/post-execution git state binding.",
    guarantees: [
      "Forbids shell wrappers (sh, bash, zsh, env, xargs, pwsh, cmd) at binary level",
      "Fails closed with STALE_PROOF if tracked/untracked files or HEAD change after/during proof execution or digest truncates",
      "Records exit code, RED/GREEN stage, GitStateBinding, and bounded <= 16 KiB redacted output snippet",
    ],
  },
];

export const ARLOG_SKILL_DETAILS: readonly SkillDetailCard[] = [
  {
    name: "arlog-ops",
    stage: "BUILT INTO ARLOG v1.3.1 · SLIM MCP CORE",
    role: "Single source of truth for interacting with an active arlog v1.3.1 execution ledger (task handoffs, delegated subagent claims, Step Contracts, multi-path file_diff, proofs, and arlog_submit_audit_verdict audits); installed with references/cli.md via `arlog skill install`.",
    triggers: "Session start handoff, single-writer claims, frozen briefs, locked specs, milestone file_diffs (path/paths), OS proof suites, distinct-actor audits, blocking human escalations.",
    invariants: [
      "Ships directly inside the arlog v1.3.1 binary (`arlog skill print [--cli-ref]` / `arlog skill install --gemini|--claude|--codex|--project|--dir`)",
      "Enforces Tier-1 vs Tier-2 authority, delegated implementer claims after SPEC_LOCKED, unified master_autonomous budgets, Halt Safety, and Git-bound STALE_PROOF freshness",
      "Non-negotiable Verification Gate: no COMPLETED status without fresh Proof(GREEN) proof/proof_set seq(s) (and distinct-actor arlog_submit_audit_verdict PASS under Step Contract)",
    ],
  },
  {
    name: "req-analyzer",
    stage: "PHASE 1 · REQUIREMENTS BRIEF",
    role: "Interrogates vague ideas across 5 systems axes (Goals, Trust, Invariants, Bounds, Failure Policy) into a locked brief.",
    triggers: "Before designing APIs or writing code whenever requirements are fuzzy or incomplete.",
    invariants: [
      "Zero premature code blocks, struct definitions, or crate picks",
      "Surfaces every durability/latency/memory/security trade-off with explicit Cost Accepted",
      "Records frozen brief path and settled trade-offs in arlog via arlog-ops",
    ],
  },
  {
    name: "jit-spec",
    stage: "PHASE 2 · TECHNICAL SPEC",
    role: "Converts a settled brief into a dense, falsifiable slice spec with compile-time caps, failure matrix, and deterministic oracles.",
    triggers: "After req-analyzer freezes a brief and before touching any implementation code.",
    invariants: [
      "Honors every settled decision and accepted cost from the Requirements Brief",
      "Bounds every buffer, queue, timeout, and payload before allocation",
      "Includes Rust ownership, zero-panic, and sync-core/async-shell rules",
    ],
  },
  {
    name: "spec-implement",
    stage: "PHASE 3 · FAIL-CLOSED IMPLEMENT",
    role: "Implements an agent-delegated slice strictly from a LOCKED spec while enforcing AGENTS.md ownership boundaries.",
    triggers: "Only after a slice spec is explicitly marked LOCKED.",
    invariants: [
      "Never modifies src/ inside human-crafted paths or adds unapproved dependencies",
      "Keeps modules focused (soft cap ~300–400 LOC) with zero TODOs or weakened lints",
      "Runs full repository quality gates before handing off to redteam-review",
    ],
  },
  {
    name: "redteam-review",
    stage: "PHASE 4 · ADVERSARIAL AUDIT",
    role: "Adversarially audits diffs against the locked spec, boundary caps, concurrency hazards, and missing edge-case oracles.",
    triggers: "After spec-implement finishes a slice and before merging or starting the next slice.",
    invariants: [
      "Assumes hostile inputs, truncation, overflow, traversal, and stalled consumers",
      "Evidence-driven findings tied to exact file paths, triggers, and remedies",
      "Logs audit verdict and verification evidence through arlog-ops",
    ],
  },
  {
    name: "session-handoff",
    stage: "PHASE 5 · CONTEXT COMPRESSOR",
    role: "Compresses state, verified proofs, settled invariants, rejected approaches, and next resume command into 40–70 lines.",
    triggers: "At session end, machine switches, or between slices when context grows long.",
    invariants: [
      "Zero raw code dumps; preserves dead ends so fresh sessions never retry them",
      "Strictly separates actually-run verified checks from unverified gaps",
      "Pairs with arlog status --handoff for zero-drift multi-session continuity",
    ],
  },
];

export const ARLOG_QUICKSTART_STEPS: readonly QuickStartCommand[] = [
  {
    step: "01",
    title: "Initialize workspace ledger & install built-in arlog-ops skill",
    command: "arlog init && arlog skill install --gemini --force",
    note: "Creates .arlog/ + .mcp.json and installs embedded arlog-ops/SKILL.md + references/cli.md (also supports --claude, --codex, --project, or --dir).",
  },
  {
    step: "02",
    title: "Set Tier-2 goal, unified run grant & print multi-role .mcp.json",
    command: 'arlog goal "Implement slice with Step Contract" && arlog mode set master_autonomous && arlog mode grant --tasks 3 && arlog mode mcp-config',
    note: "Records an authoritative Intent event, pre-approves up to N total tasks (feature Step Contract + chore) in master_autonomous mode, and prints a ready-to-paste 4-role .mcp.json snippet.",
  },
  {
    step: "03",
    title: "Verify chain integrity, inspect stats/task handoff & export report",
    command: "arlog verify && arlog stats && arlog status --task slice-14 && arlog report --write",
    note: "Replays BLAKE3 chain from GENESIS, checks ledger health, emits <= 2 KiB task-scoped YAML handoff, and writes session.md.",
  },
  {
    step: "04",
    title: "Record an OS-verified proof & submit independent --role auditor verdict",
    command: "arlog prove --task slice-14 -- cargo test --workspace",
    note: "Spawns the allowlisted binary directly with GitStateBinding (STALE_PROOF guard) before distinct-actor arlog_submit_audit_verdict review.",
  },
];

function isNonEmptyString(v: unknown, maxLen = 256): v is string {
  return typeof v === "string" && v.length > 0 && v.length <= maxLen;
}

function isValidKind(v: unknown): v is BundleArtifactKind {
  return v === "full_bundle" || v === "skills_only" || v === "installer";
}

/**
 * Fail-closed runtime validator for `/downloads/manifest.json`.
 */
export function parseBundleManifest(raw: unknown): BundleManifest | null {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) {
    return null;
  }
  const obj = raw as Record<string, unknown>;
  if (obj.schema_version !== 1) {
    return null;
  }
  if (
    !isNonEmptyString(obj.bundle_version, 32) ||
    !isNonEmptyString(obj.arlog_version, 32) ||
    !isNonEmptyString(obj.generated_utc, 64)
  ) {
    return null;
  }
  if (!Array.isArray(obj.artifacts) || obj.artifacts.length === 0 || obj.artifacts.length > MAX_MANIFEST_ARTIFACTS) {
    return null;
  }
  if (!Array.isArray(obj.skills) || obj.skills.length === 0 || obj.skills.length > MAX_MANIFEST_SKILLS) {
    return null;
  }

  const artifacts: BundleArtifact[] = [];
  for (const item of obj.artifacts) {
    if (!item || typeof item !== "object" || Array.isArray(item)) {
      return null;
    }
    const a = item as Record<string, unknown>;
    if (
      !isNonEmptyString(a.id, 64) ||
      !isNonEmptyString(a.filename, 128) ||
      !SAFE_FILENAME_RE.test(a.filename) ||
      !isNonEmptyString(a.url, 160) ||
      !SAFE_DOWNLOAD_URL_RE.test(a.url) ||
      a.url !== `/downloads/${a.filename}` ||
      !isNonEmptyString(a.platform, 96) ||
      !isValidKind(a.kind) ||
      typeof a.size_bytes !== "number" ||
      !Number.isInteger(a.size_bytes) ||
      a.size_bytes <= 0 ||
      a.size_bytes > MAX_SINGLE_ARCHIVE_BYTES ||
      typeof a.sha256 !== "string" ||
      !SHA256_HEX_RE.test(a.sha256)
    ) {
      return null;
    }
    artifacts.push({
      id: a.id,
      filename: a.filename,
      url: a.url,
      platform: a.platform,
      kind: a.kind,
      size_bytes: a.size_bytes,
      sha256: a.sha256,
    });
  }

  const skills: ManifestSkillEntry[] = [];
  for (const item of obj.skills) {
    if (!item || typeof item !== "object" || Array.isArray(item)) {
      return null;
    }
    const s = item as Record<string, unknown>;
    if (
      !isNonEmptyString(s.name, 64) ||
      !isNonEmptyString(s.stage, 96) ||
      typeof s.files !== "number" ||
      !Number.isInteger(s.files) ||
      s.files <= 0 ||
      s.files > 128
    ) {
      return null;
    }
    skills.push({
      name: s.name,
      stage: s.stage,
      files: s.files,
    });
  }

  return {
    schema_version: 1,
    bundle_version: obj.bundle_version,
    arlog_version: obj.arlog_version,
    generated_utc: obj.generated_utc,
    artifacts,
    skills,
  };
}

/**
 * Formats a safe one-liner curl command bound to the active origin.
 */
export function buildInstallCommand(
  origin: string,
  mode: "auto" | "full" | "skills-only" = "auto",
): string {
  const safeOrigin = /^https?:\/\/[A-Za-z0-9._:-]+$/.test(origin)
    ? origin
    : "https://mission-control.example";
  const modeFlag = mode === "auto" ? "" : ` --mode ${mode}`;
  return `curl -fsSL ${safeOrigin}/downloads/install.sh | bash -s -- --base-url ${safeOrigin}${modeFlag}`;
}

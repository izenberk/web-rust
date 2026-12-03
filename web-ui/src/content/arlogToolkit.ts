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
  bundle_version: "1.1.2",
  arlog_version: "1.1.2",
  generated_utc: "2026-12-03T06:43:41Z",
  artifacts: [
    {
      id: "arlog-bundle-linux-x86_64",
      filename: "arlog-v1.1.2-linux-x86_64-bundle.tar.gz",
      url: "/downloads/arlog-v1.1.2-linux-x86_64-bundle.tar.gz",
      platform: "linux-x86_64 (static-pie)",
      kind: "full_bundle",
      size_bytes: 1_656_993,
      sha256: "ac0da0333fc2c481bfe3f8b0aa55382ffc3d1eb056299ed1674eb88d132c0f7a",
    },
    {
      id: "agent-skills-portable",
      filename: "agent-skills-v1.1.2.tar.gz",
      url: "/downloads/agent-skills-v1.1.2.tar.gz",
      platform: "any OS (Linux / macOS / WSL)",
      kind: "skills_only",
      size_bytes: 15_066,
      sha256: "2df3024fa3a19c785303a565e31f093737055f22a7ef28b64d990f4cde3b9a46",
    },
    {
      id: "arlog-installer-sh",
      filename: "install.sh",
      url: "/downloads/install.sh",
      platform: "POSIX bash + curl + sha256sum",
      kind: "installer",
      size_bytes: 3_802,
      sha256: "7c162aa0e5fc2370ed9ad0e2b5aa399a8b712269213326b12146baeb306e7656",
    },
  ],
  skills: [
    { name: "arlog-ops", stage: "Ledger & Proof Gate", files: 1 },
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
    authority: "AI Coding Agent (MCP stdio)",
    transport: "8 strict JSON-RPC 2.0 MCP tools",
    summary:
      "Agents read handoff projections, log high-signal rationale and state transitions, run allowlisted OS proofs, and escalate blocking human gates.",
    guarantees: [
      "Strict deny_unknown_fields schema validation on every tool call",
      "Cannot self-approve blocking gates, issue proof waivers, or unhalt branches",
      "Task COMPLETED strictly requires a prior OS-verified Proof(GREEN) seq or Tier-2 waiver",
    ],
  },
  {
    tier: "TIER 2 · HUMAN_CLI",
    authority: "Human Engineer (Local Terminal)",
    transport: "arlog goal / decide / approve / revoke / fork / unhalt / update",
    summary:
      "Humans own top-level goals, blocking gate approvals, decision revocations, copy-on-write branch forks, halted-ledger recovery, and checksum-verified CLI self-updates.",
    guarantees: [
      "Explicit CLI boundary separates human authority from autonomous agent execution",
      "Cryptographic BLAKE3 hash chain links every event from GENESIS to branch tip",
      "Any integrity mismatch halts mutations immediately (exit code 3) until arlog unhalt",
    ],
  },
  {
    tier: "OS PROOF SANDBOX",
    authority: "Deny-by-Default Verifier",
    transport: "arlog_run_proof / arlog prove -- <PROGRAM> [ARGS]",
    summary:
      "Verification executes directly via OS process spawn against .arlog/config.json allowlist rules—never self-reported agent claims.",
    guarantees: [
      "Forbids shell wrappers (sh, bash, zsh, env, xargs, pwsh, cmd) at binary level",
      "Records exit code, RED/GREEN stage, and bounded <= 16 KiB redacted output snippet",
      "Hot-reloads .arlog/config.json before every MCP call with zero daemon state",
    ],
  },
];

export const ARLOG_SKILL_DETAILS: readonly SkillDetailCard[] = [
  {
    name: "arlog-ops",
    stage: "CROSS-CUTTING · LEDGER ADAPTER",
    role: "Single source of truth for interacting with an active arlog v1.1 execution ledger via MCP-first or CLI fallback.",
    triggers: "Session start handoff, frozen briefs, locked specs, OS proof gates, blocking human escalations, session end.",
    invariants: [
      "Silent pre-flight no-op when no .arlog/ ledger or MCP tool is active",
      "Enforces Tier-1 vs Tier-2 authority boundaries and Halt Safety",
      "Non-negotiable Verification Gate: no COMPLETED status without Proof(GREEN) seq",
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
    title: "Initialize workspace ledger & MCP config",
    command: "arlog init",
    note: "Creates .arlog/ (BLAKE3 hash-chained ledger + config.json) and bootstraps .mcp.json for stdio MCP clients.",
  },
  {
    step: "02",
    title: "Set the active Tier-2 human goal",
    command: 'arlog goal "Implement slice with strict invariants and OS-verified proofs"',
    note: "Records an authoritative Intent event on the active branch.",
  },
  {
    step: "03",
    title: "Verify chain integrity, inspect handoff & export report",
    command: "arlog verify && arlog status --handoff && arlog report --write",
    note: "Replays BLAKE3 chain from GENESIS, emits <= 16 KiB YAML handoff, and writes full Markdown session.md.",
  },
  {
    step: "04",
    title: "Record an OS-verified proof (after allowlisting binary in .arlog/config.json)",
    command: "arlog prove --task slice-07 -- cargo test --workspace",
    note: "Spawns the allowlisted binary directly (zero shell wrappers) and commits Proof(GREEN) with verified_by_os: true.",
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

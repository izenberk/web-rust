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
  bundle_version: "2.3.2",
  arlog_version: "2.3.2",
  generated_utc: "2026-12-15T04:53:14Z",
  artifacts: [
    {
      id: "agent-skills-portable",
      filename: "agent-skills-v2.3.2.tar.gz",
      url: "/downloads/agent-skills-v2.3.2.tar.gz",
      platform: "any OS (Linux / macOS / WSL)",
      kind: "skills_only",
      size_bytes: 18_209,
      sha256: "4c4feedc4cc154f0ac9f6cd14f2eb98464510c4d742541fd3fbef8b01577aab7",
    },
    {
      id: "agent-skills-installer-sh",
      filename: "install.sh",
      url: "/downloads/install.sh",
      platform: "Bash (Linux / macOS / WSL) + curl + sha256sum",
      kind: "installer",
      size_bytes: 4_512,
      sha256: "00906ef27f0d86a8a4370d39667dff9466be452ea246a852b4773a2adc7e6479",
    },
  ],
  skills: [
    { name: "req-analyzer", stage: "Phase 1 · Requirements Brief", files: 1 },
    { name: "jit-spec", stage: "Phase 2 · Technical Spec", files: 2 },
    { name: "spec-implement", stage: "Phase 3 · Fail-Closed Implement", files: 2 },
    { name: "redteam-review", stage: "Phase 4 · Adversarial Audit", files: 2 },
    { name: "session-handoff", stage: "Phase 5 · Context Handoff", files: 1 },
    { name: "arlog-ops", stage: "Cross-Cutting · arlog v2.3 Ledger Ops", files: 2 },
  ],
};

export const ARLOG_TRUST_TIERS: readonly TrustTierCard[] = [
  {
    tier: "TIER 1 · AGENT_RECORDED",
    authority: "AI Coding Agents (Offline MCP stdio)",
    transport: "11 strict JSON-RPC 2.0 offline MCP tools (6 read-only; --read-only audit mode)",
    summary:
      "MCP stays 100% local and offline: agents read <= 2 KiB task packets or <= 16 KiB branch handoffs, acquire single-writer claims (actor@machine), log multi-path file_diff checkpoints, run allowlisted OS proof suites, and inspect read-only audit digests with prompt-injection framing (UNTRUSTED_DATA_NOT_INSTRUCTIONS).",
    guarantees: [
      "100% local/offline stdio server with deny_unknown_fields validation and --read-only audit mode (6 read/audit tools, zero ledger write surface)",
      "Single-writer branch claims with machine provenance (actor@machine; fails closed with TASK_CLAIM_VIOLATION)",
      "Task COMPLETED strictly requires fresh OS-verified proof/proof_set satisfying completion_gate.required_suite (REQUIRED_SUITE_INCOMPLETE) or a Tier-2 waiver; non-blocking INFORM stays out of pending_gates",
    ],
  },
  {
    tier: "TIER 2 · HUMAN_CLI",
    authority: "Human Engineer (Local Terminal)",
    transport:
      "arlog init / goal / decide / approve / revoke / claim / fork / unhalt / allowlist / policy / session / machine / key / sync / serve / update",
    summary:
      "Humans exclusively own goals, blocking gate approvals, proof waivers, allowlists, out-of-workspace Tier-2 policy seals (arlog policy seal|status), Ed25519 machine identity, root/recovery keys, E2EE ARLOGBN2 sync, remembered sync remotes, and relay administration.",
    guarantees: [
      "Out-of-workspace Tier-2 policy seal auto-seals .arlog/config.json on init and allowlist add|remove; tampered configs fail closed with CONFIG_SEAL_MISMATCH",
      "External 0600 keystore (~/.arlog/keystore or %APPDATA%\\arlog\\ on Windows) keeps Ed25519/E2EE secrets outside .arlog/ and the Git repo",
      "BLAKE3 hash chain + Ed25519 event attestation links every event from GENESIS to tip (exit code 3 on tamper or UNTRUSTED_MACHINE_SIGNATURE)",
    ],
  },
  {
    tier: "OS PROOF SANDBOX",
    authority: "Deny-by-Default Verifier",
    transport: "arlog_run_proof_suite / arlog_run_proof / arlog prove (--suite <N> | -- <PROG>)",
    summary:
      "Verification executes directly via OS process spawn against Tier-2 sealed .arlog/config.json allowlist, proof_suites, required_completion_suite, denied_arg_patterns, and scrubbed proof_env (mode: 'scrub' + NO_COLOR=1) with GitStateBinding, EnvFingerprint, and Windows/Node hardening.",
    guarantees: [
      "Forbids shell wrappers (sh, bash, zsh, env, xargs, pwsh, cmd), enforces safe .exe/.cmd/.bat PATH resolution + cmd.exe metacharacter checks on Windows, and strips ANSI in O(n)",
      "Fails closed on STALE_PROOF, REQUIRED_SUITE_INCOMPLETE, CONFIG_SEAL_MISMATCH, Vitest zero-test runs, and narrowed TEST_SUITE_MODIFIED; flags CROSS_ENV_PROOF_MISMATCH on env drift",
      "Records exit code, RED/GREEN stage, GitStateBinding, EnvFingerprint, env_passed_keys, and bounded <= 16 KiB redacted output snippet",
    ],
  },
];

export const ARLOG_SKILL_DETAILS: readonly SkillDetailCard[] = [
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
      "Pairs with `arlog mcp --read-only` (`arlog_get_audit_digest` + `arlog_get_proof_detail`)",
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
  {
    name: "arlog-ops",
    stage: "CROSS-CUTTING · ARLOG v2.3 LEDGER OPS",
    role: "Compact MCP-first operational guide for arlog v2.3.2 (11 offline MCP tools, Tier-2 policy seals, env-scrubbed OS proofs, single-writer claims, and E2EE sync); bundled in agent-skills-v2.3.2.tar.gz and re-syncable anytime via `arlog skill install --gemini --force`.",
    triggers:
      "Session start handoff, single-writer claims, frozen briefs, locked specs, milestone file_diffs, required OS proof suites, read-only audits, and human/sync escalations.",
    invariants: [
      "Includes SKILL.md + references/cli.md matching arlog v2.3; re-sync to any installed binary with `arlog skill install --gemini --force` (or `--claude` | `--codex` | `--project`)",
      "Enforces Tier-1 offline-only MCP vs. Tier-2 CLI (policy/allowlist/machine/key/sync/serve), Halt Safety (`CONFIG_SEAL_MISMATCH`, `UNTRUSTED_MACHINE_SIGNATURE`), and prompt-injection defense (`UNTRUSTED_DATA_NOT_INSTRUCTIONS`)",
      "Non-negotiable Verification Gate: no COMPLETED status without fresh env-scrubbed Proof(GREEN) proof/proof_set satisfying completion_gate.required_suite or a Tier-2 waiver",
    ],
  },
];

export const ARLOG_QUICKSTART_STEPS: readonly QuickStartCommand[] = [
  {
    step: "01",
    title: "Install arlog v2.3.2 pre-built binary (GitHub Releases, POSIX sh)",
    command: "curl -fsSL https://raw.githubusercontent.com/izenberk/arlog/main/install.sh | sh",
    note: "Or build from source with Rust 1.88+ (Edition 2024): `cargo install --git https://github.com/izenberk/arlog --tag v2.3.2`.",
  },
  {
    step: "02",
    title: "Initialize workspace ledger with preset & auto-sealed Tier-2 policy",
    command: "arlog init --preset rust && arlog policy status",
    note: "Bootstraps .arlog/ + .mcp.json with narrow allowlist, proof_suites.default, required_completion_suite & scrubbed proof_env (NO_COLOR=1), and auto-seals policy outside the workspace.",
  },
  {
    step: "03",
    title: "Install the 6 Global Agent Skills & keep arlog-ops synced",
    command: "arlog skill install --gemini --force",
    note: "Supports --gemini, --claude, --codex, --project, or --dir to keep arlog-ops (SKILL.md + references/cli.md) aligned with your binary.",
  },
  {
    step: "04",
    title: "Verify chain, run proof suite & push to remembered E2EE remote",
    command: "arlog verify && arlog prove --task slice-18 --suite default && arlog sync push",
    note: "Configure default remote once via `arlog sync remote set --relay <URL>` (or `-u` / `ARLOG_RELAY` / `--disable-git-fallback`).",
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
 * Formats a safe one-liner curl command bound to the active origin for installing the 6 Global Agent Skills.
 */
export function buildInstallCommand(
  origin: string,
  mode: "auto" | "skills-only" = "skills-only",
): string {
  const safeOrigin = /^https?:\/\/[A-Za-z0-9._:-]+$/.test(origin)
    ? origin
    : "https://mission-control.example";
  const modeFlag = mode === "skills-only" ? "" : ` --mode ${mode}`;
  return `curl -fsSL ${safeOrigin}/downloads/install.sh | bash -s -- --base-url ${safeOrigin}${modeFlag}`;
}

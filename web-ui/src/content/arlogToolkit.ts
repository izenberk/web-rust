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
  bundle_version: "2.2.0",
  arlog_version: "2.2.0",
  generated_utc: "2026-12-11T08:59:56Z",
  artifacts: [
    {
      id: "arlog-bundle-linux-x86_64",
      filename: "arlog-v2.2.0-linux-x86_64-bundle.tar.gz",
      url: "/downloads/arlog-v2.2.0-linux-x86_64-bundle.tar.gz",
      platform: "linux-x86_64 (static-pie)",
      kind: "full_bundle",
      size_bytes: 3_058_033,
      sha256: "7989139accbfd4414b5eb70d99122037f4c7a645b681fa13e4b4bd766dbc9281",
    },
    {
      id: "agent-skills-portable",
      filename: "agent-skills-v2.2.0.tar.gz",
      url: "/downloads/agent-skills-v2.2.0.tar.gz",
      platform: "any OS (Linux / macOS / WSL)",
      kind: "skills_only",
      size_bytes: 11_662,
      sha256: "51502f816cf2f2fa2e50eb8fa6603b44629d9aaa6922239840aaf45520e92a1a",
    },
    {
      id: "arlog-installer-sh",
      filename: "install.sh",
      url: "/downloads/install.sh",
      platform: "POSIX bash + curl + sha256sum",
      kind: "installer",
      size_bytes: 3_802,
      sha256: "736c323b414e19f5b7dd702990e27d473a2679379e07f6e2f64a2a00f4bac7ec",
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
    authority: "AI Coding Agents (Offline MCP stdio)",
    transport: "11 strict JSON-RPC 2.0 offline MCP tools (incl. --read-only audit mode)",
    summary:
      "MCP stays 100% local and offline: agents read task-scoped or branch handoffs, acquire single-writer claims with machine provenance (actor@machine_id), log multi-path file_diff checkpoints, run allowlisted OS proof suites, and inspect read-only audit digests.",
    guarantees: [
      "100% local/offline stdio server with deny_unknown_fields validation and --read-only audit mode (6 read/audit tools, zero writes)",
      "Single-writer branch claims with machine provenance (max 1 active mutating claim per branch; fails closed with TASK_CLAIM_VIOLATION)",
      "Task COMPLETED strictly requires fresh prior OS-verified proof/proof_set satisfying completion_gate.required_suite (REQUIRED_SUITE_INCOMPLETE) or a Tier-2 waiver",
    ],
  },
  {
    tier: "TIER 2 · HUMAN_CLI",
    authority: "Human Engineer (Local Terminal)",
    transport: "arlog init / goal / decide / approve / revoke / claim / fork / unhalt / allowlist / session / machine / key / sync / serve / update",
    summary:
      "Humans exclusively own top-level goals, blocking gate approvals, proof waivers, claim takeovers, allowlists, session rollovers, Ed25519 machine identity, root/recovery keys, E2EE ARLOGBN2 sync, and zero-knowledge relay administration.",
    guarantees: [
      "Explicit CLI boundary separates human governance and network/key operations from offline autonomous agent recording",
      "External 0600 keystore (~/.arlog/keystore) keeps Ed25519/E2EE secrets outside .arlog/ and the Git repository",
      "BLAKE3 hash chain + Ed25519 event attestation links every event from GENESIS to tip (exit code 3 on tamper or UNTRUSTED_MACHINE_SIGNATURE)",
    ],
  },
  {
    tier: "OS PROOF SANDBOX",
    authority: "Deny-by-Default Verifier",
    transport: "arlog_run_proof_suite / arlog_run_proof / arlog prove (--suite <N> | -- <PROG>)",
    summary:
      "Verification executes directly via OS process spawn against machine-local .arlog/config.json allowlist, proof_suites, required_completion_suite, and scrubbed proof_env rules with pre-/post-execution GitStateBinding and EnvFingerprint.",
    guarantees: [
      "Forbids shell wrappers (sh, bash, zsh, env, xargs, pwsh, cmd) at binary level and scrubs host env by default (proof_env + env_passed_keys)",
      "Fails closed with STALE_PROOF on post-proof edits/mid-run mutations and REQUIRED_SUITE_INCOMPLETE on missing suite steps; flags CROSS_ENV_PROOF_MISMATCH on cross-machine env drift",
      "Records exit code, RED/GREEN stage, GitStateBinding, EnvFingerprint, env_passed_keys, and bounded <= 16 KiB redacted output snippet",
    ],
  },
];

export const ARLOG_SKILL_DETAILS: readonly SkillDetailCard[] = [
  {
    name: "arlog-ops",
    stage: "BUILT INTO ARLOG v2.2 · MCP CORE, PROOF POLICY & RELAY SYNC",
    role: "Single source of truth for interacting with an active arlog v2.2.0 execution ledger (offline 11-tool MCP core, required proof suite gates, env-scrubbed OS proofs, machine-provenance claims, and Tier-2 sync/relay escalations); installed with references/cli.md via `arlog skill install`.",
    triggers: "Session start handoff, single-writer claims, frozen briefs, locked specs, milestone file_diffs (path/paths), required OS proof suites, read-only audits, blocking human & sync escalations.",
    invariants: [
      "Ships directly inside the static-PIE arlog v2.2.0 binary (`arlog skill print [--cli-ref]` / `arlog skill install --gemini|--claude|--codex|--project|--dir`)",
      "Enforces Tier-1 offline-only MCP vs. Tier-2 CLI (machine/key/sync/serve), single-writer claims (TASK_CLAIM_VIOLATION), Halt Safety (UNTRUSTED_MACHINE_SIGNATURE), and STALE_PROOF / REQUIRED_SUITE_INCOMPLETE / CROSS_ENV_PROOF_MISMATCH guards",
      "Non-negotiable Verification Gate: no COMPLETED status without fresh env-scrubbed Proof(GREEN) proof/proof_set satisfying completion_gate.required_suite or a Tier-2 waiver",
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
    title: "Initialize workspace ledger with preset & install built-in arlog-ops skill",
    command: "arlog init --preset rust && arlog skill install --gemini --force",
    note: "Bootstraps .arlog/ + .mcp.json with narrow allowlist, proof_suites.default, required_completion_suite & scrubbed proof_env, and installs embedded arlog-ops/SKILL.md + references/cli.md.",
  },
  {
    step: "02",
    title: "Set Tier-2 goal & initialize Ed25519 machine identity",
    command: 'arlog goal "Implement slice with OS-verified proof" && arlog machine init --id workstation-main',
    note: "Records an authoritative Intent event and creates external 0600 Ed25519/E2EE keys in ~/.arlog/keystore (outside the repo).",
  },
  {
    step: "03",
    title: "Verify BLAKE3 + Ed25519 chain, inspect task handoff & sync",
    command: "arlog verify && arlog status --task slice-17 && arlog sync push --remote origin",
    note: "Verifies hash chain and machine signatures, emits <= 2 KiB task-scoped YAML handoff (incl. completion_gate.required_suite), and pushes signed E2EE ARLOGBN2 snapshot.",
  },
  {
    step: "04",
    title: "Run required env-scrubbed proof suite & watch zero-knowledge relay",
    command: "arlog prove --task slice-17 --suite default",
    note: "Executes declared proof_suites steps directly under scrubbed proof_env with GitStateBinding + EnvFingerprint before read-only audit or `arlog sync watch --relay <URL>`.",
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

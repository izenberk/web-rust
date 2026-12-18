import type { LoadBenchmarkMode } from "./generated/protocol/LoadBenchmarkMode";
import type { LoadJobRequest } from "./generated/protocol/LoadJobRequest";
import type { SympathyJobRequest } from "./generated/protocol/SympathyJobRequest";
import { validateLoadJobRequest, validateSympathyJobRequest } from "./protocol/codec";
import type { ActiveTab, DocsSection } from "./state/store";

export interface ResolvedRoute {
  readonly tab: ActiveTab;
  readonly docsSection: DocsSection;
}

export type LabPresetParseResult =
  | { readonly kind: "none" }
  | { readonly kind: "valid"; readonly request: LoadJobRequest }
  | { readonly kind: "invalid"; readonly detail: string };

export type SympathyDeepLinkResult =
  | { readonly kind: "none" }
  | { readonly kind: "tab_only" }
  | { readonly kind: "valid"; readonly request: SympathyJobRequest }
  | { readonly kind: "invalid"; readonly detail: string };

const ALLOWED_MODES: ReadonlySet<string> = new Set<LoadBenchmarkMode>([
  "contention_mutex",
  "contention_rw_lock",
  "contention_lock_free",
  "serialization_json",
  "serialization_rkyv",
]);

/**
 * Resolves an incoming URL pathname to a deterministic Mission Control tab & docs section.
 */
export function resolveRoute(pathname: string): ResolvedRoute {
  const normalized = pathname.length > 1 && pathname.endsWith("/")
    ? pathname.slice(0, -1)
    : pathname;

  switch (normalized) {
    case "/lab":
      return { tab: "load_arena", docsSection: "arlog" };
    case "/arlog":
      return { tab: "arlog", docsSection: "arlog" };
    case "/docs":
    case "/docs/arlog":
      return { tab: "docs", docsSection: "arlog" };
    case "/docs/skills":
      return { tab: "docs", docsSection: "skills" };
    case "/docs/mission-control":
      return { tab: "docs", docsSection: "mission_control" };
    case "/":
    default:
      return { tab: "overview", docsSection: "arlog" };
  }
}

/**
 * Maps an active tab & docs section back to a canonical browser pathname.
 */
export function routeToPathname(tab: ActiveTab, docsSection: DocsSection): string {
  switch (tab) {
    case "arlog":
      return "/arlog";
    case "docs":
      switch (docsSection) {
        case "arlog":
          return "/docs/arlog";
        case "skills":
          return "/docs/skills";
        case "mission_control":
          return "/docs/mission-control";
      }
    case "load_arena":
    case "sympathy_lab":
    case "binary_wal":
    case "raft_chaos":
    case "overview":
      return "/lab";
  }
}

/**
 * Parses optional `/lab?mode=...&concurrency=...&duration_ms=...&payload_bytes=...` deep-link
 * presets, strictly validating every parameter against protocol bounds.
 */
export function parseLabPresetQuery(search: string): LabPresetParseResult {
  const params = new URLSearchParams(search);
  const rawMode = params.get("mode");
  const rawConcurrency = params.get("concurrency");
  const rawDuration = params.get("duration_ms");
  const rawPayload = params.get("payload_bytes");

  if (!rawMode && !rawConcurrency && !rawDuration && !rawPayload) {
    return { kind: "none" };
  }

  const modeStr = (rawMode ?? "contention_mutex").trim();
  if (!ALLOWED_MODES.has(modeStr)) {
    return {
      kind: "invalid",
      detail: `Ignored unsupported preset mode '${modeStr.slice(0, 40)}'.`,
    };
  }

  const candidate: LoadJobRequest = {
    mode: modeStr as LoadBenchmarkMode,
    concurrency: rawConcurrency ? Number(rawConcurrency) : 16,
    duration_ms: rawDuration ? Number(rawDuration) : 2500,
    payload_bytes: rawPayload ? Number(rawPayload) : 512,
  };

  const checked = validateLoadJobRequest(candidate);
  if (!checked.ok) {
    return { kind: "invalid", detail: `Ignored invalid lab preset: ${checked.error.detail}` };
  }
  return { kind: "valid", request: checked.value };
}

/**
 * Parses optional `/lab?tab=sympathy&mode=false_sharing|aos_vs_soa&...` deep-link URLs,
 * validating every parameter strictly against Sympathy protocol bounds.
 */
export function parseSympathyDeepLink(search: string): SympathyDeepLinkResult {
  const params = new URLSearchParams(search);
  const rawTab = params.get("tab")?.trim().toLowerCase() ?? "";
  const rawMode = params.get("mode")?.trim().toLowerCase() ?? "";
  const wantsSympathy =
    rawTab === "sympathy" ||
    rawTab === "sympathy_lab" ||
    rawMode === "false_sharing" ||
    rawMode === "aos_vs_soa";

  if (!wantsSympathy) {
    return { kind: "none" };
  }

  const rawThreads = params.get("threads");
  const rawIters = params.get("iterations") ?? params.get("iterations_per_thread");
  const rawEntities = params.get("entities") ?? params.get("entity_count");
  const rawPasses = params.get("passes");

  if (!rawMode && !rawThreads && !rawIters && !rawEntities && !rawPasses) {
    return { kind: "tab_only" };
  }

  const resolvedMode = rawMode || (rawEntities || rawPasses ? "aos_vs_soa" : "false_sharing");
  let candidate: SympathyJobRequest;
  if (resolvedMode === "false_sharing") {
    candidate = {
      mode: "false_sharing",
      threads: rawThreads ? Number(rawThreads) : 4,
      iterations_per_thread: rawIters ? Number(rawIters) : 10_000_000,
    };
  } else if (resolvedMode === "aos_vs_soa") {
    candidate = {
      mode: "aos_vs_soa",
      entity_count: rawEntities ? Number(rawEntities) : 262_144,
      passes: rawPasses ? Number(rawPasses) : 4,
    };
  } else {
    return {
      kind: "invalid",
      detail: `Ignored unsupported Sympathy mode '${resolvedMode.slice(0, 40)}'.`,
    };
  }

  const checked = validateSympathyJobRequest(candidate);
  if (!checked.ok) {
    return {
      kind: "invalid",
      detail: `Ignored invalid Sympathy preset: ${checked.error.detail}`,
    };
  }
  return { kind: "valid", request: checked.value };
}

/**
 * Returns `true` when `/lab?tab=wal` or `/lab?tab=binary_wal` deep-links directly to Module 03.
 */
export function parseWalDeepLink(search: string): boolean {
  const params = new URLSearchParams(search);
  const rawTab = params.get("tab")?.trim().toLowerCase() ?? "";
  return rawTab === "wal" || rawTab === "binary_wal" || rawTab === "storage";
}

/**
 * Returns `true` when `/lab?tab=raft`, `raft_chaos`, or `consensus` deep-links directly to Module 04.
 */
export function parseRaftDeepLink(search: string): boolean {
  const params = new URLSearchParams(search);
  const rawTab = params.get("tab")?.trim().toLowerCase() ?? "";
  return rawTab === "raft" || rawTab === "raft_chaos" || rawTab === "consensus";
}

import type { ActiveTab, DocsSection } from "./state/store";

export interface ResolvedRoute {
  readonly tab: ActiveTab;
  readonly docsSection: DocsSection;
}

/**
 * Resolves an incoming URL pathname to a deterministic Mission Control tab & docs section.
 * Mirrors the server-side explicit SPA route allowlist in `crates/server-control/src/server.rs`.
 */
export function resolveRoute(pathname: string): ResolvedRoute {
  const normalized = pathname.length > 1 && pathname.endsWith("/")
    ? pathname.slice(0, -1)
    : pathname;

  switch (normalized) {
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
    case "overview":
    case "load_arena":
      return "/";
  }
}

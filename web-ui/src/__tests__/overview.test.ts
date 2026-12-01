import { describe, expect, it } from "vitest";
import { PROJECT_OVERVIEW, isSafeExternalUrl } from "../content/projectOverview";

describe("Mission Control Demo Project Overview Config & URL Safety", () => {
  it("exposes live Phase 1 module, roadmap modules, metrics, and guardrails", () => {
    expect(PROJECT_OVERVIEW.title).toContain("Mission Control");
    expect(PROJECT_OVERVIEW.metrics.length).toBeGreaterThanOrEqual(4);
    expect(PROJECT_OVERVIEW.modules.some((m) => m.status === "live" && m.launchTab === "load_arena")).toBe(true);
    expect(PROJECT_OVERVIEW.modules.length).toBe(4);
    expect(PROJECT_OVERVIEW.guardrails.length).toBeGreaterThanOrEqual(4);
    for (const link of PROJECT_OVERVIEW.links) {
      expect(isSafeExternalUrl(link.href)).toBe(true);
    }
  });

  it("allows only https:// URLs and rejects unsafe schemes", () => {
    expect(isSafeExternalUrl("https://github.com/izenberk/web-rust")).toBe(true);
    expect(isSafeExternalUrl(null)).toBe(false);
    expect(isSafeExternalUrl("")).toBe(false);
    expect(isSafeExternalUrl("http://insecure.example.com")).toBe(false);
    expect(isSafeExternalUrl("javascript:alert(1)")).toBe(false);
    expect(isSafeExternalUrl("data:text/html,<script>alert(1)</script>")).toBe(false);
  });
});

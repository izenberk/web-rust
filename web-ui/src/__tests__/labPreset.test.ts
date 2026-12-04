import { describe, expect, it } from "vitest";
import { parseLabPresetQuery, resolveRoute, routeToPathname } from "../router";
import { DEFAULT_SLOT_A_BASELINE, createInitialState } from "../state/store";

describe("Spec 09 /lab routing, baseline Slot A, and preset query parsing", () => {
  it("routes /lab directly to load_arena and maps load_arena back to /lab", () => {
    expect(resolveRoute("/lab")).toEqual({ tab: "load_arena", docsSection: "arlog" });
    expect(resolveRoute("/lab/")).toEqual({ tab: "load_arena", docsSection: "arlog" });
    expect(routeToPathname("load_arena", "arlog")).toBe("/lab");
  });

  it("parses valid article preset query parameters", () => {
    const res = parseLabPresetQuery(
      "?mode=serialization_rkyv&concurrency=16&duration_ms=2500&payload_bytes=2048",
    );
    expect(res).toEqual({
      kind: "valid",
      request: {
        mode: "serialization_rkyv",
        concurrency: 16,
        duration_ms: 2500,
        payload_bytes: 2048,
      },
    });
  });

  it("rejects out-of-bounds or unknown preset query parameters fail-closed", () => {
    const badMode = parseLabPresetQuery("?mode=evil_mode");
    expect(badMode.kind).toBe("invalid");

    const badConcurrency = parseLabPresetQuery("?mode=contention_mutex&concurrency=9999");
    expect(badConcurrency.kind).toBe("invalid");

    expect(parseLabPresetQuery("")).toEqual({ kind: "none" });
  });

  it("supports seeding Slot A with the deterministic VPS baseline without mutating default state", () => {
    const bare = createInitialState();
    expect(bare.slotA).toBeNull();

    const seeded = createInitialState({
      tab: "load_arena",
      docsSection: "arlog",
      initialSlotA: DEFAULT_SLOT_A_BASELINE,
    });
    expect(seeded.slotA?.summary.ops_per_sec).toBe(142_800);
    expect(seeded.slotAAutoFill).toBe(false);
    expect(seeded.slotBAutoFill).toBe(true);
  });
});

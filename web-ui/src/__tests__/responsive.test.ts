/// <reference types="vite/client" />
import { describe, expect, it } from "vitest";
import indexHtml from "../../index.html?raw";
import { AB_COMPARE_EMPTY_PROMPT, LATENCY_EMPTY_PROMPT } from "../charts/canvasCharts";
import { createInitialState, reduceState } from "../state/store";
import {
  COMPACT_CANVAS_MAX_PX,
  COMPACT_VIEWPORT_MAX_PX,
  MAX_CANVAS_WRAP_LINES,
  MIN_CANVAS_CHARS_PER_LINE,
  computeChartMetrics,
  initialTraceDrawerOpenForViewport,
  isCompactViewport,
  wrapCanvasText,
} from "../ui/responsive";

interface NodeFsSubset {
  readonly readFileSync: (path: URL, encoding: "utf8") => string;
}

const NODE_FS_SPECIFIER = "node:fs";
const nodeFs = (await import(/* @vite-ignore */ NODE_FS_SPECIFIER)) as NodeFsSubset;

const INDEX_HTML = indexHtml;
const MAIN_CSS = nodeFs.readFileSync(new URL("../styles/main.css", import.meta.url), "utf8");

describe("Spec 08 Oracle 1: Viewport Classification & Initial Trace Drawer", () => {
  it("classifies compact viewports (<= 980px) and fails safely to desktop on invalid widths", () => {
    expect(isCompactViewport(320)).toBe(true);
    expect(isCompactViewport(375)).toBe(true);
    expect(isCompactViewport(640)).toBe(true);
    expect(isCompactViewport(COMPACT_VIEWPORT_MAX_PX)).toBe(true);

    expect(isCompactViewport(COMPACT_VIEWPORT_MAX_PX + 1)).toBe(false);
    expect(isCompactViewport(1280)).toBe(false);
    expect(isCompactViewport(0)).toBe(false);
    expect(isCompactViewport(-320)).toBe(false);
    expect(isCompactViewport(Number.NaN)).toBe(false);
    expect(isCompactViewport(Number.POSITIVE_INFINITY)).toBe(false);
  });

  it("defaults trace drawer collapsed on compact viewports and open on desktop", () => {
    expect(initialTraceDrawerOpenForViewport(375)).toBe(false);
    expect(initialTraceDrawerOpenForViewport(980)).toBe(false);
    expect(initialTraceDrawerOpenForViewport(981)).toBe(true);
    expect(initialTraceDrawerOpenForViewport(1440)).toBe(true);
  });
});

describe("Spec 08 Oracle 2: Nav Drawer State Machine & Auto-Close", () => {
  it("initializes navDrawerOpen false and preserves backwards-compatible traceDrawerOpen defaults", () => {
    const defaultState = createInitialState();
    expect(defaultState.navDrawerOpen).toBe(false);
    expect(defaultState.traceDrawerOpen).toBe(true);

    const mobileState = createInitialState({
      tab: "overview",
      docsSection: "arlog",
      traceDrawerOpen: false,
    });
    expect(mobileState.navDrawerOpen).toBe(false);
    expect(mobileState.traceDrawerOpen).toBe(false);
  });

  it("toggles, explicitly sets, and auto-closes nav drawer across all route transitions", () => {
    let state = createInitialState();
    state = reduceState(state, { type: "toggle_nav_drawer" });
    expect(state.navDrawerOpen).toBe(true);

    state = reduceState(state, { type: "select_tab", tab: "load_arena" });
    expect(state.activeTab).toBe("load_arena");
    expect(state.navDrawerOpen).toBe(false);

    state = reduceState(state, { type: "set_nav_drawer", open: true });
    expect(state.navDrawerOpen).toBe(true);
    state = reduceState(state, { type: "select_docs_section", section: "skills" });
    expect(state.activeTab).toBe("docs");
    expect(state.docsSection).toBe("skills");
    expect(state.navDrawerOpen).toBe(false);

    state = reduceState(state, { type: "set_nav_drawer", open: true });
    state = reduceState(state, { type: "sync_route", tab: "arlog", docsSection: "arlog" });
    expect(state.activeTab).toBe("arlog");
    expect(state.navDrawerOpen).toBe(false);

    const sameRef = reduceState(state, { type: "set_nav_drawer", open: false });
    expect(sameRef).toBe(state);
  });
});

describe("Spec 08 Oracle 3: Narrow Canvas Text Wrapping & Chart Metrics", () => {
  it("computes compact vs desktop chart layout metrics safely", () => {
    const mobile = computeChartMetrics(320);
    expect(mobile.compact).toBe(true);
    expect(mobile.stackedLegend).toBe(true);
    expect(mobile.padL).toBe(50);
    expect(mobile.padR).toBe(10);
    expect(mobile.fontSizePx).toBe(10);
    expect(mobile.maxPromptChars).toBeGreaterThanOrEqual(MIN_CANVAS_CHARS_PER_LINE);

    const desktop = computeChartMetrics(640);
    expect(desktop.compact).toBe(false);
    expect(desktop.stackedLegend).toBe(false);
    expect(desktop.padL).toBe(64);
    expect(desktop.padR).toBe(16);
    expect(desktop.fontSizePx).toBe(11);

    const fallback = computeChartMetrics(Number.NaN);
    expect(fallback.compact).toBe(false);
    expect(COMPACT_CANVAS_MAX_PX).toBe(420);
  });

  it("wraps Load Arena and A/B empty prompts cleanly at 280px width without line overflow", () => {
    const narrow = computeChartMetrics(280);
    for (const prompt of [LATENCY_EMPTY_PROMPT, AB_COMPARE_EMPTY_PROMPT]) {
      const lines = wrapCanvasText(prompt, narrow.maxPromptChars);
      expect(lines.length).toBeGreaterThanOrEqual(2);
      expect(lines.length).toBeLessThanOrEqual(MAX_CANVAS_WRAP_LINES);
      for (const line of lines) {
        expect(line.length).toBeLessThanOrEqual(narrow.maxPromptChars);
      }
    }
  });

  it("handles adversarial long unbroken strings and empty strings deterministically", () => {
    expect(wrapCanvasText("   ", 24)).toEqual([]);

    const adversarial = "X".repeat(1000);
    const lines = wrapCanvasText(adversarial, 20);
    expect(lines.length).toBe(MAX_CANVAS_WRAP_LINES);
    for (const line of lines) {
      expect(line.length).toBeLessThanOrEqual(20);
    }

    const tinyCap = wrapCanvasText("short words here", 2, 99);
    expect(tinyCap.length).toBeLessThanOrEqual(MAX_CANVAS_WRAP_LINES);
  });
});

describe("Spec 08/09 Oracle 4: Strict CSP, Clean /lab Isolation & Responsive Landmarks", () => {
  it("declares responsive viewport & dark color-scheme meta with zero inline styles or event handlers", () => {
    expect(INDEX_HTML).toContain('content="width=device-width, initial-scale=1.0, viewport-fit=cover"');
    expect(INDEX_HTML).toContain('<meta name="color-scheme" content="dark" />');
    expect(INDEX_HTML).not.toMatch(/\sstyle\s*=/i);
    expect(INDEX_HTML).not.toMatch(/\son[a-z]+\s*=/i);
  });

  it("isolates /lab strictly to lab modules (zero legacy /arlog, /docs, or 00_OVERVIEW panels) and uses accessible regions", () => {
    expect(INDEX_HTML).toContain('role="tablist"');
    expect(INDEX_HTML).toContain('id="mod-load-arena"');
    expect(INDEX_HTML).toContain('role="region"');
    expect(INDEX_HTML).toContain('tabindex="0"');
    expect(INDEX_HTML).toContain('href="/tools"');
    expect(INDEX_HTML).toContain('href="/articles"');

    // Legacy duplicated panels must be completely removed from /lab.
    expect(INDEX_HTML).not.toContain('id="panel-arlog"');
    expect(INDEX_HTML).not.toContain('id="panel-docs"');
    expect(INDEX_HTML).not.toContain('id="panel-overview"');
    expect(INDEX_HTML).not.toContain('id="nav-arlog"');
    expect(INDEX_HTML).not.toContain('id="nav-docs"');
  });
});

describe("Spec 08/09 Oracle 5: CSS Overflow Guards & Breakpoint Cascade", () => {
  it("enforces responsive breakpoints, dvh viewport handling, and overflow guards", () => {
    expect(MAIN_CSS).toContain("@media (max-width: 1080px)");
    expect(MAIN_CSS).toContain("@media (max-width: 980px)");
    expect(MAIN_CSS).toContain("@media (max-width: 640px)");
    expect(MAIN_CSS).toContain("@media (max-width: 480px)");
    expect(MAIN_CSS).toContain("@media (pointer: coarse)");
    expect(MAIN_CSS).toContain("@media (prefers-reduced-motion: reduce)");

    expect(MAIN_CSS).toContain("100dvh");
    expect(MAIN_CSS).toContain("45dvh");
    expect(MAIN_CSS).toContain("min-width: 0;");
    expect(MAIN_CSS).toContain("max-width: 100%;");
    expect(MAIN_CSS).toContain("grid-template-columns: minmax(0, 1fr);");
    expect(MAIN_CSS).toContain("minmax(min(100%, 320px)");
    expect(MAIN_CSS).not.toContain("minmax(340px, 1fr)");
    expect(MAIN_CSS).toContain("font-size: 16px;");
  });
});

describe("Tab Switching & Hidden Attribute CSS Cascade Guard", () => {
  it("enforces [hidden] { display: none !important; } so flex/grid lab tab panels never stack visibly", () => {
    expect(MAIN_CSS).toMatch(/\[hidden\]\s*\{\s*display:\s*none\s*!important;\s*\}/);
    expect(INDEX_HTML).toContain('id="panel-load-arena"');
    expect(INDEX_HTML).toContain('id="panel-sympathy-lab"');
    expect(INDEX_HTML).toContain('id="panel-binary-wal"');
    expect(INDEX_HTML).toContain('id="panel-raft-chaos"');
  });
});

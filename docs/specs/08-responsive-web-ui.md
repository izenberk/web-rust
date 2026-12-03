# Technical Spec 08: Responsive Web UI (`web-ui`)

## 1. Metadata & Ownership Mode
- **Status:** `LOCKED` (user-delegated full automation)
- **Owner Mode:** `agent-delegated`
- **Target Paths:**
  - `web-ui/index.html`
  - `web-ui/src/main.ts`
  - `web-ui/src/state/store.ts`
  - `web-ui/src/ui/responsive.ts` (new pure layout & canvas-text helper module)
  - `web-ui/src/ui/missionControlView.ts`
  - `web-ui/src/charts/canvasCharts.ts`
  - `web-ui/src/styles/main.css`
  - `web-ui/src/__tests__/responsive.test.ts` (new deterministic acceptance suite)
- **Linked Brief:** [03-responsive-web-ui.md](../briefs/03-responsive-web-ui.md)
- **Dependencies Added:** None (`0` Cargo crates, `0` npm packages).

## 2. Scope & Explicit Non-Goals
**In Scope:**
1. Responsive 4-zone shell and breakpoint cascade in `web-ui/src/styles/main.css` eliminating the mobile `100vh` scroll trap (`<= 980 px`), preventing page-level horizontal overflow down to `320 px` width (`min-width: 0` on all grid/flex containers, `minmax(min(100%, ...), 1fr)` fluid grids, wrapping headers/banners), enforcing `>= 16 px` mobile inputs (`<= 640 px`), touch-friendly targets, `:focus-visible` outlines, and `prefers-reduced-motion` support.
2. Compact single-row horizontally scrollable Runtime HUD metrics ticker (`<= 980 px`) so live 10 Hz telemetry remains always-on without consuming vertical screen space.
3. Compact primary route tab bar (`#mobile-tab-bar`, visible `<= 980 px`) plus accessible off-canvas slide-over navigation drawer (`#nav-rail` + `#nav-backdrop` + `#btn-nav-toggle` + `#btn-nav-close`) exposing full System Tree descriptions, P2/P3 roadmap items, and live sequence metadata on mobile/tablet without orphaned headings.
4. Viewport-aware initial trace drawer state (`traceDrawerOpen: false` when initial `window.innerWidth <= 980`, `true` when `> 980`), mobile-friendly 2-line trace log stacking (`<= 640 px`), and bounded drawer height (`max-height: 45dvh`).
5. Narrow-screen HiDPI canvas adaptation (`< 420 px` CSS width): pure bounded multi-line empty-state text wrapping (`wrapCanvasText`), tightened axis margins (`computeChartMetrics`), stacked A/B legends, and rAF-coalesced `ResizeObserver` + `orientationchange` redraws.

**Explicit Non-Goals:**
- Any edits to Rust crates (`crates/*`), WebSocket protocol `v1`, `scripts/package-arlog-bundle.sh`, or embedded downloads.
- Visual redesign of desktop (`> 1080 px`) aesthetics or adding third-party CSS/UI dependencies.
- Touch swipe gesture recognizers or PWA/service-worker features.

## 3. Public Contracts & Constants

### 3.1 Pure Responsive Helpers (`web-ui/src/ui/responsive.ts`)
```ts
export const COMPACT_VIEWPORT_MAX_PX = 980;
export const MOBILE_VIEWPORT_MAX_PX = 640;
export const COMPACT_CANVAS_MAX_PX = 420;
export const MAX_CANVAS_WRAP_LINES = 4;
export const MIN_CANVAS_CHARS_PER_LINE = 18;
export const MAX_CANVAS_TEXT_CHARS = 512;

export interface ChartLayoutMetrics {
  readonly compact: boolean;
  readonly padL: number;
  readonly padR: number;
  readonly fontSizePx: number;
  readonly stackedLegend: boolean;
  readonly maxPromptChars: number;
}

export function isCompactViewport(viewportWidthPx: number): boolean;
export function initialTraceDrawerOpenForViewport(viewportWidthPx: number): boolean;
export function computeChartMetrics(canvasWidthPx: number): ChartLayoutMetrics;
export function wrapCanvasText(
  text: string,
  maxCharsPerLine: number,
  maxLines?: number,
): readonly string[];
```
- **Contract Guarantees:**
  - `isCompactViewport(w)` returns `true` iff `Number.isFinite(w) && w > 0 && w <= COMPACT_VIEWPORT_MAX_PX` (returns `false` on `0`, negative, `NaN`, or `Infinity` so headless/SSR defaults cleanly to desktop).
  - `initialTraceDrawerOpenForViewport(w)` returns `!isCompactViewport(w)`.
  - `computeChartMetrics(w)`:
    - Clamps invalid/non-positive `w` to `COMPACT_CANVAS_MAX_PX` (desktop fallback).
    - When `w < COMPACT_CANVAS_MAX_PX`: `{ compact: true, padL: 50, padR: 10, fontSizePx: 10, stackedLegend: true, maxPromptChars: clamp(Math.floor((w - 28) / 6.5), MIN_CANVAS_CHARS_PER_LINE, 48) }`.
    - Otherwise: `{ compact: false, padL: 64, padR: 16, fontSizePx: 11, stackedLegend: false, maxPromptChars: clamp(Math.floor((w - 40) / 7.2), 36, 96) }`.
  - `wrapCanvasText(text, maxCharsPerLine, maxLines = MAX_CANVAS_WRAP_LINES)`:
    - Truncates input to `MAX_CANVAS_TEXT_CHARS` before scanning.
    - Clamps `maxCharsPerLine >= MIN_CANVAS_CHARS_PER_LINE` and `1 <= maxLines <= MAX_CANVAS_WRAP_LINES`.
    - Never throws, never loops infinitely on unbroken tokens longer than `maxCharsPerLine` (slices long tokens cleanly), and caps output length strictly to `<= maxLines`.

### 3.2 Store Extensions (`web-ui/src/state/store.ts`)
- Extend `MissionControlState` with:
  - `readonly navDrawerOpen: boolean;` (initial `false`)
- Extend `createInitialState` options parameter (strictly backwards-compatible):
  ```ts
  export function createInitialState(initialRoute?: {
    readonly tab: ActiveTab;
    readonly docsSection: DocsSection;
    readonly traceDrawerOpen?: boolean;
  }): MissionControlState
  ```
  - Defaults `traceDrawerOpen` to `true` when omitted so all existing tests retain exact behavior.
- Extend `StoreEvent` union with:
  - `{ readonly type: "toggle_nav_drawer" }`
  - `{ readonly type: "set_nav_drawer"; readonly open: boolean }`

### 3.3 DOM & Accessibility Contract (`web-ui/index.html` + `web-ui/src/styles/main.css`)
- `<meta name="viewport" content="width=device-width, initial-scale=1.0, viewport-fit=cover" />`
- Required new element IDs:
  - `#btn-nav-toggle`: button in `.hud-bar` (`aria-controls="nav-rail"`, `aria-expanded="false"`, `aria-label="Toggle navigation menu"`)
  - `#nav-rail`: existing `<aside>` gains `id="nav-rail"` and mobile drawer header containing `#btn-nav-close` (`aria-label="Close navigation menu"`)
  - `#nav-backdrop`: `<div id="nav-backdrop" class="nav-backdrop" hidden aria-hidden="true"></div>`
  - `#mobile-tab-bar`: `<nav id="mobile-tab-bar" class="mobile-tab-bar" aria-label="Primary Sections">` containing 4 buttons with `data-mobile-tab="overview" | "load_arena" | "arlog" | "docs"`
- **Strict CSP Invariant:** Zero inline `style` attributes in `index.html`, zero `element.style.*` assignments in TypeScript, zero `innerHTML` calls.

## 4. Data Layout / Execution Mechanics

### 4.1 Pure State Transition Table
| Current State | Event | Next State | Side Effects (View) |
| :--- | :--- | :--- | :--- |
| `navDrawerOpen: false` | `toggle_nav_drawer` | `navDrawerOpen: true` | Add `.nav-rail-open` + `body.nav-drawer-open`, unhide `#nav-backdrop`, `aria-expanded="true"` |
| `navDrawerOpen: true` | `toggle_nav_drawer` | `navDrawerOpen: false` | Remove `.nav-rail-open` + `body.nav-drawer-open`, hide `#nav-backdrop`, `aria-expanded="false"` |
| `navDrawerOpen: any` | `set_nav_drawer(open)` | `navDrawerOpen: open` | Sync classes, backdrop, and `aria-expanded` |
| `navDrawerOpen: true` | `select_tab` / `select_docs_section` / `sync_route` | `navDrawerOpen: false` + route updated | Auto-close drawer cleanly upon navigation |
| `navDrawerOpen: true` | Window resized to `> 980 px` | `set_nav_drawer(false)` dispatched | Never traps desktop layout behind mobile backdrop |
| `navDrawerOpen: true` | Keydown `Escape` or `#nav-backdrop` click | `set_nav_drawer(false)` dispatched | Close drawer and return focus to `#btn-nav-toggle` |

### 4.2 Responsive Breakpoint Cascade (`web-ui/src/styles/main.css`)
1. **Wide Desktop (`> 1080 px`):** Unchanged 4-zone `100dvh` (`100vh` fallback) shell (`235 px` left rail, scrollable center stage, open bottom trace drawer). `#btn-nav-toggle`, `.nav-drawer-head`, `#mobile-tab-bar`, and `#nav-backdrop` remain hidden.
2. **Compact Desktop (`981 px`–`1080 px`):** 4-zone shell preserved; `.arena-top-grid` stacks to `1fr` so the live latency canvas maintains full readable width; `.nav-rail` narrows slightly (`215 px`).
3. **Tablet & Mobile Shell (`<= 980 px`):**
   - `.mc-shell` switches to `height: auto; min-height: 100dvh; overflow: visible;` and `.mc-workspace` / `.stage-main` release overflow locks (`overflow: visible`) for natural document scrolling.
   - `.hud-bar` arranges Row 1 (`#btn-nav-toggle` + `.hud-brand` left, `.hud-conn` right) and Row 2 (`.hud-metrics` single-row `flex-wrap: nowrap; overflow-x: auto; scroll-snap-type: x proximity;` ticker).
   - `#mobile-tab-bar` becomes visible as a sticky/compact 4-column primary switcher directly below `.hud-bar`.
   - `#nav-rail` transforms into a fixed off-canvas drawer (`width: min(300px, 86vw)`, `z-index: 40`), showing ALL sections including Roadmap P2/P3 and `nav-footer`.
   - Multi-column content grids (`.arena-top-grid`, `.compare-grid`, `.bento-grid`, `.tiers-grid`, `.quickstart-grid`, `.docs-tabs`) collapse to `1fr`; `.bento-card-featured` spans `1`.
   - `.trace-body` bounds open height via `max-height: 45dvh` (`45vh` fallback).
4. **Mobile Phones (`<= 640 px`):**
   - `.stage-main` padding tightens (`12px`), `.portfolio-hero` padding tightens (`18px 14px 16px`), fluid `clamp()` hero headings, `.field-row` and `.crate-row` collapse to `1fr`, `.input` / `select` floor at `16px` font-size (preventing iOS focus zoom), `.docs-search-wrap` drops `min-width: 240px` to `min-width: 0; width: 100%`, `.doc-col-primary` narrows to `min-width: 120px`, and `.trace-row` stacks cleanly with full-width message wrapping.
5. **Extra-Compact Phones (`<= 480 px`, down to `320 px`):**
   - `.hud-spark` canvases hide in the HUD ticker (keeping numeric `HEAP IN-USE` and `ALLOC / FREE` values crisp and fast to scan), `.hud-subtitle` hides or compacts, primary hero CTA expands cleanly to `width: 100%`, and `.live-kpis` uses `repeat(2, minmax(0, 1fr))` for balanced 2-column KPI tiles.
6. **Accessibility & Motion (`@media (pointer: coarse)`, `@media (prefers-reduced-motion: reduce)`):**
   - Coarse pointers enforce comfortable tap heights (`>= 40px` nav/primary actions, `>= 34px` micro-controls); `:focus-visible` shows a `2px solid var(--cyan)` outline; reduced motion disables `.pulse-dot` animation and CSS transitions.

### 4.3 Canvas Resize & Drawing Mechanics (`web-ui/src/charts/canvasCharts.ts` + `missionControlView.ts`)
- `drawLatencyTrend` and `drawAbComparisonChart` call `computeChartMetrics(width)` and render wrapped multi-line centered empty-state prompts via `wrapCanvasText(...)` so zero characters clip off narrow viewports.
- `MissionControlView` listens to `window` `resize` and `orientationchange`, and attaches a feature-detected `ResizeObserver` on `.stage-main` (when `typeof ResizeObserver !== "undefined"`), coalescing all redraws through `scheduleRender` (single pending rAF).

## 5. Failure & Safety Matrix
| Adversarial Input / Fault | Detection Mechanism | Required Behavior | Max Resource Impact |
| :--- | :--- | :--- | :--- |
| Viewport width `0`, negative, or `NaN` | `Number.isFinite(w) && w > 0` check in `isCompactViewport` | Default safely to desktop (`false`, trace drawer open) without throwing | `O(1)` |
| Extremely long unbroken string in `wrapCanvasText` (`> 512` chars) | Prefix slice at `MAX_CANVAS_TEXT_CHARS` + hard slice on overlong token + `maxLines` cap | Return `<= 4` bounded lines with zero infinite loop | `<= 512` chars |
| Drawer open when rotating/resizing from mobile to desktop (`> 980 px`) | Resize listener checks `!isCompactViewport(window.innerWidth)` | Auto-dispatch `set_nav_drawer(false)` and clear `body.nav-drawer-open` | `O(1)` |
| Rapid resize / orientation storm (`100+` events/sec) | `this.rafScheduled` guard in `scheduleRender` | Coalesce to at most 1 DOM + canvas paint per animation frame | Bounded `1` pending rAF |
| Missing `ResizeObserver` in older browsers or Vitest Node runtime | `typeof ResizeObserver !== "undefined"` guard | Fall back cleanly to `window` `resize` listener without throwing | `0` extra allocations |
| Grid child containing wide `<pre>` or `<table>` on `320 px` phone | `min-width: 0` on all grid/flex ancestors + `.table-wrap` / `.arch-diagram` `overflow-x: auto` | Wide content scrolls inside its card; page root width stays `<= 100%` | `O(1)` CSS layout |

## 6. Falsifiable Acceptance Oracles
1. **Oracle 1 (Viewport Classification & Initial Drawer State):** `isCompactViewport` returns `true` for `320`, `375`, `640`, `980`; returns `false` for `981`, `1280`, `0`, `-1`, `NaN`, `Infinity`. `initialTraceDrawerOpenForViewport` returns `false` at `375` and `980`, and `true` at `981` and `1440`.
2. **Oracle 2 (Nav Drawer State Machine & Auto-Close):** `createInitialState` defaults `navDrawerOpen: false` and `traceDrawerOpen: true`, while honoring explicit `{ traceDrawerOpen: false }`. `toggle_nav_drawer` toggles state; `set_nav_drawer` sets explicit boolean; `select_tab`, `select_docs_section`, and `sync_route` unconditionally close an open `navDrawerOpen`.
3. **Oracle 3 (Bounded Canvas Text Wrapping & Chart Metrics):** `wrapCanvasText` wraps the actual Load Arena and A/B empty-state prompts into `>= 2` and `<= 4` lines at `280 px` width where every line length is `<= maxCharsPerLine`; handles unbroken 1000-char strings without throwing or exceeding `MAX_CANVAS_WRAP_LINES`. `computeChartMetrics(320)` returns `compact: true, stackedLegend: true, padL: 50`; `computeChartMetrics(640)` returns `compact: false, stackedLegend: false, padL: 64`.
4. **Oracle 4 (Strict CSP & HTML Responsive Structure):** Static assertions against `web-ui/index.html` verify `<meta name="viewport"` includes `width=device-width, initial-scale=1.0`, zero inline `style=` or `on*=` attributes exist, and all responsive landmarks (`#btn-nav-toggle`, `#nav-rail`, `#btn-nav-close`, `#nav-backdrop`, `#mobile-tab-bar` with all 4 `data-mobile-tab` routes) are present with proper ARIA attributes.
5. **Oracle 5 (CSS Overflow & Breakpoint Invariants):** Static assertions against `web-ui/src/styles/main.css` verify `@media (max-width: 980px)`, `@media (max-width: 640px)`, `@media (max-width: 480px)`, `@media (prefers-reduced-motion: reduce)`, `100dvh`, `min-width: 0` grid guards, `min(100%,` fluid grid bounds (no raw `minmax(340px, 1fr)` overflow trap), and `font-size: 16px` mobile input floor.
6. **Oracle 6 (Zero Regressions & Full Quality Gate):** All existing Vitest suites (`codec`, `scale`, `store`, `wsClient`, `overview`, `arlogDocs`) plus the new `responsive.test.ts` pass, `tsc --noEmit` and `vite build` succeed cleanly, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass, and `./scripts/quality-gates.sh` exits `0`.

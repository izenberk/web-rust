# Requirements Brief: Responsive Web UI (`web-ui`)

- **Status:** `LOCKED` (user-delegated full automation)
- **Source Goal:** `arlog` ledger `main` @ seq `17` ("Make website responsive")
- **Preserves:** [01-phase1-mvp.md](./01-phase1-mvp.md) & [02-arlog-tooling-and-docs.md](./02-arlog-tooling-and-docs.md) guardrails

## 1. Problem & Success Criteria
Make the Rust Systems Mission Control web interface cleanly usable, readable, and interactive across mobile phones (`320 px`–`480 px`), tablets (`481 px`–`980 px`), laptops (`981 px`–`1279 px`), and wide desktops (`>= 1280 px`) across all four active panels (`00_OVERVIEW.md`, `01_LOAD_ARENA`, `/arlog`, and `/docs`). This slice succeeds when:
1. Small and medium viewports (`<= 980 px`) eliminate the viewport-height scroll trap (where stacked HUD, navigation, and an open trace drawer previously left virtually zero height for main content) and allow natural vertical scrolling with zero unintended page-level horizontal overflow down to `320 px` width.
2. Navigation remains one-tap reachable on mobile and tablet viewports via a compact primary route bar plus an accessible slide-over system drawer for full module descriptions, roadmap status, and sequence metadata, while preserving the persistent left sidebar on desktop (`> 980 px`).
3. The Always-On 100 ms Runtime HUD stays continuously observable on compact screens in a single-row horizontally scrollable telemetry ticker rather than exploding into 4–5 vertical rows, and the Live Trace Drawer defaults collapsed on compact viewports (`<= 980 px`) while remaining one-tap expandable.
4. All interactive forms, benchmark presets, HiDPI canvas charts (including empty-state messages and legends), A/B comparison cards, data tables, code/command blocks, and documentation filters adapt cleanly to narrow viewports with accessible touch targets and zero clipped text.

## 2. Explicit Non-Goals
- Visual redesign of the desktop (`> 1280 px`) 4-zone dark mission-control aesthetic, color palette, or information architecture.
- Adding CSS frameworks, component libraries, icon packs, or runtime frontend dependencies.
- Modifying backend routes, WebSocket protocol frames, telemetry sampling rates, or embedded download artifacts.
- Native mobile app packaging, PWA service workers, offline caching, or custom touch gestures (such as swipe-to-open drawers).
- Implementing Phase 2 or Phase 3 lab views beyond keeping their locked roadmap entries accessible in the navigation drawer.

## 3. Actors & Trust Model
- **Actors:** Anonymous visitors on mobile phones (iOS Safari, Android Chrome), tablets (portrait and landscape), laptops, and desktop monitors, including keyboard-only and reduced-motion users.
- **Trust Boundary:** Browser viewport dimensions, orientation changes, device pixel ratios, and resize events are untrusted runtime inputs (can report `0`, `NaN`, extreme aspect ratios, or rapid resize bursts). User-supplied form values and documentation search strings remain untrusted and must continue rendering strictly via text nodes without raw HTML injection.
- **Concurrency Profile:** High-frequency 10 Hz HUD telemetry and live benchmark progress frames continue arriving during viewport resize, orientation changes, drawer toggles, and scrolling; rendering must remain rAF-coalesced without layout thrashing or unbounded event queues.

## 4. Core Invariants & Hard Bounds
1. **Zero Page-Level Horizontal Overflow:** Across `320 px` to `2560 px` viewports on all four active tabs, the document root must not exhibit unintended horizontal scrolling; wide tabular data, ASCII architecture diagrams, and telemetry tickers scroll strictly within their own bounded containers.
2. **Strict CSP & Zero Inline Style Compliance:** All responsive layout, visibility, drawer state, and breakpoint transitions must operate via external stylesheet classes, semantic attributes, and safe DOM APIs—zero inline style attributes, zero inline scripts, and zero raw HTML interpolation.
3. **Desktop Ergonomics Preserved:** At viewports wider than `980 px`, the 4-zone desktop grid shell (top HUD, left system rail, scrollable center stage, bottom trace drawer defaulting open) behaves identically to Phase 1 and Slice 07.
4. **Always-On Telemetry Visibility:** Even at `320 px` width, the live connection badge, reconnect control, and live runtime metrics remain accessible in the header without blocking primary content scrolling.
5. **Hard Numeric Bounds:**
   - Minimum supported viewport width without horizontal page overflow: `320 px`
   - Compact/mobile-tablet shell breakpoint: `<= 980 px`
   - Mobile single-column form & card breakpoint: `<= 640 px`
   - Extra-compact phone density breakpoint: `<= 480 px`
   - Compact canvas layout & wrapped empty-state threshold: `< 420 px` canvas CSS width
   - Canvas device pixel ratio clamp: `1.0` to `2.0` (unchanged)
   - Minimum touch target height for primary mobile nav/action controls (`<= 768 px` / coarse pointers): `40 px` (toolbar micro-controls `>= 34 px`)
   - Maximum mobile input font size floor to prevent iOS Safari focus zoom (`<= 640 px`): `16 px`
   - Maximum open trace drawer height on compact viewports (`<= 980 px`): `45 dvh` (fallback `45 vh`)
   - New runtime frontend or backend dependencies added: `0`

## 5. Failure & Edge-Case Policy
- **Zero or Non-Finite Viewport / Canvas Dimensions (e.g., hidden tab or headless test environment):** Fall back safely to positive default dimensions without throwing, dividing by zero, or producing blank unrecoverable canvases.
- **Drawer Left Open Across Viewport Resize (`<= 980 px` to `> 980 px`):** Automatically close the mobile drawer overlay and restore body scroll state so desktop layout is never stuck behind an invisible backdrop.
- **Keyboard Escape or Backdrop Tap While Drawer Open:** Close the drawer immediately, update expanded/hidden accessibility attributes, and return focus cleanly to the menu toggle button.
- **Rapid Orientation Changes or Window Resize Bursts:** Coalesce canvas redraws through the existing animation-frame scheduler so rapid resize events never starve WebSocket frame processing or spike CPU.
- **Very Narrow Canvas (`260 px`–`380 px`) With Empty or Populated Series:** Wrap empty-state prompt text across multiple centered lines, tighten axis padding, and stack A/B legends vertically so zero characters clip past canvas edges.
- **Reduced Motion Preference Active:** Disable pulsing indicators and slide transitions cleanly while keeping all layout transitions functional.

## 6. Open Risks / Deferred Decisions
- **Real-Device Visual Regression Suite (Playwright/Chromium Screenshots):** Automated multi-viewport pixel-diffing in CI is `DEFERRED` because adding headless browser runners exceeds the zero-new-dependency scope; verification relies on deterministic DOM/state/layout-helper unit tests, strict CSS/HTML invariant checks, and production build/quality gates.
- **Collapsible Secondary HUD Drawer Mode:** Letting users completely hide the HUD ticker on ultra-short landscape phones (`< 400 px` height) is `DEFERRED` unless field usage shows the single-row scrollable ticker (`~48 px`) is still too tall.

## 7. Settled Trade-Off Decisions
| Decision | Chosen Option | Rejected Alternative(s) | Cost Accepted |
| :--- | :--- | :--- | :--- |
| Mobile Shell Scroll Model | Switch from locked `100vh` grid to natural document scroll (`min-height: 100dvh`) at `<= 980 px` | Keep `height: 100vh; overflow: hidden` with smaller inner scroll regions | On mobile, the HUD and trace drawer scroll naturally (or stay compact) rather than pinning all 4 zones simultaneously inside one viewport frame |
| Mobile Navigation Pattern | Single-row 4-tab quick switcher bar plus accessible slide-over full navigation drawer (`<= 980 px`) | Hamburger-only hidden navigation or stacked multi-row inline nav list | Adds a compact 4-button switcher strip in HTML/CSS and drawer state management in the store/view, in exchange for 1-tap route switching plus full roadmap access |
| Compact Runtime HUD Layout | Single-row horizontally scrollable metrics ticker with snap points (`<= 768 px`) | Hide runtime metrics on mobile or wrap into 4 vertical rows | Users must horizontally swipe the ticker to inspect later metrics (`UPTIME`, `WS RTT`), but the header stays compact and live telemetry stays always-on |
| Initial Trace Drawer State | Default collapsed (`false`) when initial viewport width `<= 980 px`, open (`true`) on desktop (`> 980 px`) | Default open on all viewports or remove trace drawer on mobile | Mobile visitors must tap once to inspect live trace logs, preventing the drawer from consuming screen height on first paint |
| Canvas Narrow-Screen Readability | Dynamic padding, wrapped multi-line empty-state prompts, and stacked A/B legends below `420 px` width | Scale canvas via CSS transform (blurry text) or force horizontal scrolling around charts | Slightly shorter chart legend/axis margins on tiny phones in exchange for crisp HiDPI rendering and zero clipped text |

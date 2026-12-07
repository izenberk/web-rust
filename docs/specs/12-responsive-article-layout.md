# Spec 12 — Responsive Article Width & Editorial Layout (PC, Tablet, Mobile)

- **Status:** `LOCKED`
- **Owner Mode:** `agent-delegated` (user-approved full auto mode + minor release `v0.2.3`)
- **Target Crates / Paths:** `crates/web-ssr/`, `crates/server-control/src/editorial.rs`, `crates/server-control/tests/slice09_oracles.rs`
- **Dependencies Added:** None (`0` Cargo crates, `0` npm packages)

---

## 1. Problem & Layout Contract

Previously, `crates/web-ssr/assets/editorial.css` constrained `.article-layout`, `.about-layout`, and `.prose-column` to `68ch` (~580–615 px in system sans-serif at `16px`), paired with `justify-content: space-between` inside `.ed-main` (`1180px`, `1140px` inner width). This produced:
1. A ~300 px dead void between the article body and the sticky TOC on desktop, while squeezing code blocks and tables into ~600 px.
2. Left-aligned ~600 px prose with 150–320 px of blank right-hand space on tablets (`721px–960px`) after the TOC rail collapsed.
3. Desktop-sized container padding (`2.5rem 1.25rem 4rem`) persisting on small mobile screens (`<= 640px`).

---

## 2. Responsive Layout Targets

1. **PC / Desktop (`> 960px`):**
   - Preserve the shared `1180px` shell width across `.site-header-inner`, `.ed-main`, `.site-footer-inner`, and `/lab` (zero header/footer shift across routes).
   - `.article-layout`: `grid-template-columns: minmax(0, 1fr) 240px; gap: 3rem; align-items: start;` (fills **852 px** prose width at `>= 1180px`, fluidly scaling down to ~633 px at `961px` with a clean `48px` TOC gap and zero dead void).
   - `.article-layout:not(:has(.toc-rail))`: `grid-template-columns: minmax(0, 860px);` so articles without headings/TOC align cleanly with breadcrumbs/headers at `860px` without reserving an empty right rail or shifting horizontally relative to TOC-enabled pages.
   - `.prose-column`: `min-width: 0; width: 100%; max-width: 860px;`
   - `.about-layout`: `grid-template-columns: minmax(0, 1fr) 280px; gap: 3rem; align-items: start;` (~812 px prose width beside the sticky profile card).
   - `.page-header, .tool-header`: `max-width: 860px;` to align with `.prose-column`.
   - `.toc-sticky`: add `max-block-size: calc(100dvh - 6.5rem); overflow-y: auto; overscroll-behavior: contain;` so long TOCs remain scrollable without clipping.
   - `/admin` Studio parity: `.studio-doc-col` (blocks/markdown mode) and `.studio-preview-col` (preview mode) expand to `max-width: 860px` to match the published article column width.
2. **Tablet (`<= 960px`):**
   - Single-column layout (`grid-template-columns: minmax(0, 1fr)`), hidden `.toc-rail`, visible `.toc-mobile`.
   - `.prose-column`: `max-width: 100%;` so tablet viewports (`721px–960px`) use the full readable width aligned cleanly with breadcrumbs and headers (no stranded right whitespace).
   - `.ed-main`: tighten vertical spacing to `padding: 2rem 1.25rem 3.25rem;`.
3. **Mobile (`<= 640px` and `<= 480px`):**
   - `<= 640px`: `.ed-main { padding: 1.5rem 1rem 3rem; }`, `.site-header-inner` & `.site-footer` `padding-inline: 1rem`, `.prose { font-size: 1rem; }`.
   - `<= 480px`: `.site-header-inner { padding: 0.6rem 0.85rem; }` and `.ed-main { padding: 1.25rem 0.85rem 2.5rem; }` matching `/lab`.
4. **Typography & Reflow Hygiene (Modern Web Guidance):**
   - `text-wrap: balance` on major headings (`.hero-title`, `.page-title`, `.article-title`, `.prose h1/h2/h3`).
   - `text-wrap: pretty` on `.prose p` and `.prose blockquote`.
   - `overflow-wrap: break-word` on `.prose` to prevent horizontal overflow from long URLs down to `320px`.
5. **Immutable Asset Cache Busting:**
   - Bump `EDITORIAL_CSS_PATH` in `crates/web-ssr/src/lib.rs` from `"/assets/editorial-v5.css"` to `"/assets/editorial-v6.css"` and update route docs and acceptance tests accordingly.

---

## 3. Falsifiable Acceptance Oracles

1. `EDITORIAL_CSS` contains `.article-layout` with `minmax(0, 1fr) 240px`, `.prose-column` with `max-width: 860px`, zero legacy `68ch` constraints, tablet `.prose-column` `max-width: 100%` override under `@media (max-width: 960px)`, mobile padding tightenings under `@media (max-width: 640px)` and `@media (max-width: 480px)`, and `overflow-wrap: break-word` on `.prose`.
2. `GET /assets/editorial-v6.css` returns `200 OK` with `Cache-Control: public, max-age=31536000, immutable` and the updated responsive layout rules; SSR HTML references `/assets/editorial-v6.css`.
3. `./scripts/quality-gates.sh` passes completely (`package-arlog-bundle.sh --verify`, `web-ui` typecheck/test/build, `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `test-deploy-pull.sh`).

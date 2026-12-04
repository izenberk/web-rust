# Spec 10 — Brand Identity, Geometric Logo & Theme Alignment

- **Status:** `LOCKED`
- **Owner:** User-approved (`logo_design.jpg` → handcrafted geometric SVG, aligned palette, `[mark] izenberk` navbar)
- **Target Crates / Paths:** `web-ui/public/`, `web-ui/index.html`, `web-ui/src/styles/main.css`, `web-ui/src/ui/missionControlView.ts`, `crates/web-ssr/`, `crates/server-control/tests/`

---

## 1. Brand Mark & Asset Deliverables

1. **Core Geometric Mark** (derived from `IZENBERK BRAND IDENTITY & DESIGN SHEET`):
   - Flat 2D geometric vector (`viewBox="0 0 128 128"`), vertically split at `x = 64`:
     - **5-Tooth Semicircular Gear** arching over the mountain (left half Matte Gold `#C5A880`, right half Midnight Blue `#1E355A` / optically lifted `#2E5288` at small UI sizes).
     - **The Berk (Mountain)** centered inside the gear arch with left shoulder peak, main central peak, diagonal negative-space slash, sunlit Matte Gold inner ridge, and Midnight Blue right mountain slope.
2. **Embedded Static Brand Assets** (`web-ui/public/` → `web-ui/dist/` via Vite → `rust-embed` in `server-control`):
   - `/favicon.svg` — Scalable vector favicon on a rounded Dark Space Navy (`#121926`) tile.
   - `/favicon.ico` — Multi-size (`16×16`, `32×32`) ICO fallback.
   - `/apple-touch-icon.png` — `180×180` rounded App Icon variation.
   - `/icon-192.png` & `/icon-512.png` — Standard web app icons.
   - `/manifest.json` — Web App Manifest (`theme_color: "#121926"`, `background_color: "#0c111b"`).
   - `/og-image.png` — `1200×630` OpenGraph / Twitter social preview card featuring the core mark and `izenberk.com` identity.
3. **Zero New Dependencies**: No additions to `Cargo.toml` or `package.json`.

---

## 2. UI Placement & HTML Metadata

1. **Persistent Top Navigation (`site-brand`)** across both SSR (`crates/web-ssr/src/layout.rs`) and Systems Lab (`web-ui/index.html`):
   - Render `[mark] izenberk` (inline geometric `<svg class="brand-mark">` + `<span class="brand-name">izenberk</span>`; remove the `.brand-tag` suffix).
2. **Document `<head>`** across both SSR (`layout.rs`) and `/lab` (`web-ui/index.html`):
   - Include `<meta name="theme-color" content="#121926">`, `favicon.svg`, `favicon.ico`, `apple-touch-icon.png`, `manifest.json`, `og:image`, and `twitter:image` (`summary_large_image`).
3. **Footer & Owner Studio**:
   - Render compact brand mark beside the footer brand in `layout.rs` and `web-ui/index.html`.
   - Render brand emblem header on `/admin/login` (`crates/web-ssr/src/admin.rs`).

---

## 3. Brand-Aligned Color System (WCAG AA+)

Align both `crates/web-ssr/assets/editorial.css` (bumped to `/assets/editorial-v5.css` for immutable cache busting) and `web-ui/src/styles/main.css` to the logo palette while preserving semantic Lab telemetry hues:

| Token | Value | Purpose |
| :--- | :--- | :--- |
| `--bg` | `#0c111b` | Primary deep Dark Space Navy canvas |
| `--surface` | `#121926` | Exact logo Dark Space Navy card/panel surface |
| `--surface-elevated` | `#182235` | Elevated navy controls & hover surfaces |
| `--surface-inset` | `#090d15` | Inset code/log/table wells (`/lab`) |
| `--border` | `#223049` | Midnight Blue hairline borders |
| `--border-strong` | `#314568` | Interactive/strong borders |
| `--brand-navy` | `#1e355a` | Exact logo Midnight Blue accent surface |
| `--accent` | `#c5a880` | Exact logo Matte Gold primary accent (>7:1 contrast on `#121926` and with `#0c111b` button text) |
| `--accent-hover` | `#d6bc98` | Matte Gold hover highlight |
| `--accent-soft` | `rgba(197, 168, 128, 0.14)` | Soft gold highlight tint |
| `--text` | `#f1f5f9` | Primary foreground |
| `--text-muted` | `#a3b0c4` | Secondary body copy |
| `--text-dim` | `#8896ad` | Monospace metadata (WCAG AA >5.4:1) |
| `--emerald` / `--cyan` / `--amber` / `--rose` | Preserved | Live HUD & latency percentile semantics (`/lab`) |

---

## 4. Falsifiable Acceptance Oracles

1. `GET /favicon.svg`, `GET /favicon.ico`, `GET /apple-touch-icon.png`, `GET /icon-192.png`, `GET /icon-512.png`, `GET /manifest.json`, and `GET /og-image.png` all return `200 OK` with exact `Content-Type` headers and full security headers (`nosniff`, CSP).
2. Both SSR pages (`/`, `/articles`, `/tools`, `/about`) and `/lab` include `<link rel="icon" type="image/svg+xml" href="/favicon.svg">`, `og:image`, inline `<svg class="brand-mark"`, and `[mark] izenberk` without `.brand-tag`.
3. `GET /assets/editorial-v5.css` returns `200 OK` containing `#c5a880` and `#121926`.
4. `./scripts/quality-gates.sh` passes completely (TypeScript typecheck/lint/test/build + `cargo fmt` + `cargo clippy -D warnings` + `cargo test --workspace` + ops deploy check).

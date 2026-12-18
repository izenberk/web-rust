# Requirements Brief 08 — Bilingual (`EN` / `TH`) Article Versioning, Lab Guides & Home UI Sync

- **Status:** `FROZEN` (user-approved full-automation mode)
- **Target Crates / Paths:** `crates/content-store`, `crates/web-ssr`, `crates/server-control`, `content/articles/`, `web-ui/`
- **Architecture References:** `docs/BLUEPRINT.md`, `docs/specs/09-platform-redesign.md`, `AGENTS.md`, `ADR-0001`
- **New Dependencies:** **None** (zero additions to `Cargo.toml` or `web-ui/package.json`).

---

## 1. Problem Statement & Core Goals

All 4 interactive Systems Lab modules (`01 Load Arena`, `02 Sympathy Lab`, `03 Binary WAL`, `04 Raft Chaos`) are now live on `/lab`, but:
1. Articles on `/articles` only support a single language (`EN`) per slug, preventing bilingual (`EN` + `TH`) versions of the same article without creating duplicate cards or disconnected URLs.
2. `ContentStore::load_or_seed` only seeds `SEED_ARTICLES` when `/opt/mission-control/data/articles/` has zero `.md` files—meaning newly shipped Git-tracked articles (such as the 4 Lab Guides) never appear on an already-bootstrapped VPS without manual copying.
3. The Home page (`/`) featured Systems Lab card and `/lab` meta copy still only mention `01 Load Arena`, and `/lab` has no direct link to each lab's explanatory guide.

### Success Criteria
1. **Single-Slug Bilingual Articles (`EN` / `TH`):** An article slug (e.g., `lab-04-raft-chaos`) can hold an English version (`{slug}.md`, served at `/articles/{slug}`) and/or a Thai version (`{slug}.th.md`, served at `/articles/{slug}/th`) with zero breaking changes to existing single-language `.md` files.
2. **Clean Editorial UX & SEO:** `/articles` displays **1 canonical card per slug** (no duplicates) with language availability badges (`EN · ไทย`, `EN`, or `ไทย`) and `?lang=en|th` + `?tag=...` filtering; article detail pages render a pure-HTML **`EN | ไทย`** language switcher, accurate `<html lang="en|th">`, `<link rel="alternate" hreflang="en|th|x-default">`, and Thai-aware reading-time estimation.
3. **Owner Studio Bilingual Workflow:** `/admin` displays language badges, lets the owner edit or delete `(slug, lang)` independently without clobbering sibling translations, and offers one-click **`+ Add ไทย`** / **`+ Add EN`** creation.
4. **Safe Additive VPS Seeding:** A bounded `.seeded-manifest` in `CONTENT_DATA_DIR` ensures newly added Git seed articles automatically populate an already-running VPS on upgrade while **never overwriting owner edits** and **never resurrecting owner-deleted articles**.
5. **All 4 Lab Guides Live in Both EN & TH + UI Sync:** Ship 8 published non-technical-friendly Lab Guides (`4` EN + `4` TH, preserving English technical keywords) linking directly into `/lab?tab=...`, update the Home page `/` featured card to showcase all 4 live labs, and add guide links on `/lab`.

---

## 2. Settled Trade-Offs & Boundaries

| Axis | Decision | Rationale |
| :--- | :--- | :--- |
| **Language Set** | Strict closed enum `ArticleLang::{En, Th}` (`en` default) | Fail-closed input validation; no arbitrary locale strings or path injection |
| **Disk Persistence** | `{slug}.md` (`En`) and `{slug}.th.md` (`Th`) | 100% backward compatible with existing VPS files; atomic temp+fsync+rename unchanged |
| **URL Routing** | `/articles/{slug}` (default `En`, or `Th` if Thai-only), `/articles/{slug}/th` (`Th`), `/articles/{slug}/en` (`308` -> `/articles/{slug}`) | Zero duplicate canonical URLs; pure SSR links; clean SEO `hreflang` |
| **VPS Seed Idempotency** | `.seeded-manifest` (max `16 KiB`, `<= 500` keys) | Legacy VPS without manifest records legacy 3 slugs as already seeded so deleted legacy articles never resurrect; new slugs seed once if absent on disk |
| **Resource Caps** | Shared `MAX_ARTICLES = 500` total `(slug, lang)` files; `256 KiB` Markdown cap; zero runtime JS deps (`ADR-0001`) | Preserves tight `VmRSS` and bounded disk guarantees |

## 3. Explicit Non-Goals
- Full-site UI chrome translation (nav bar / footer stay English; article prose, titles, summaries, `<html lang>`, and switcher reflect `EN` / `TH`).
- Machine translation APIs or client-side language-switching JavaScript.
- More than `EN` and `TH` locales in v1.

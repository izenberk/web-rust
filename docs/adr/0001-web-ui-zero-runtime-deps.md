# ADR-0001: Zero-Runtime-Dependency Mission Control Frontend (`web-ui/`)

- **Status:** `ACCEPTED` (Phase 1 Audit Decision 2 — Option A)
- **Date:** `2026-12-01`
- **Linked Spec:** [05-web-ui-mvp.md](../archive/specs/05-web-ui-mvp.md) (archived; superseded by [09-platform-redesign.md](../specs/09-platform-redesign.md))
- **Diverges From:** [BLUEPRINT.md](../BLUEPRINT.md) §5 ("Vanilla TypeScript + Tailwind + `uPlot`")

## Context
`docs/BLUEPRINT.md` recommends Vanilla TypeScript with Tailwind CSS and `uPlot` for 60 fps real-time charts embedded into the Rust binary via `rust-embed`. Phase 1 MVP requires 10 Hz Runtime HUD sparklines (Heap In-Use & Alloc Rate) and Load Arena tail-latency charts (`p50`/`p95`/`p99`/`p99.9`) with strict memory bounds, strict `Content-Security-Policy` (`script-src 'self'; style-src 'self'`), and minimal binary size for a static `x86_64-unknown-linux-musl` VPS release.

## Decision
Build `web-ui/` with **Vite + Vanilla TypeScript + custom zero-dependency HiDPI `<canvas>` chart renderers + handcrafted dark terminal CSS**, keeping `dependencies` in `web-ui/package.json` completely empty (`typescript`, `vite`, and `vitest` in `devDependencies` only).

## Consequences
- **Positive:** Smaller embedded static binary payload (~15–25 KiB gzipped UI bundle), zero third-party runtime JS supply-chain surface, deterministic fixed-capacity ring-buffer canvas rendering with zero DOM/inline-style CSP conflicts, and no Tailwind build pipeline overhead.
- **Negative:** Chart axis scaling, gridlines, and hover/legend readouts are maintained in-repo (with dedicated unit tests for scale math) rather than delegated to `uPlot`. Re-introducing `uPlot` remains possible in Phase 2/3 if multi-axis interactive zooming becomes necessary.

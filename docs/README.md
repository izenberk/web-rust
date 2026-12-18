# Documentation Index

Architecture, deployment runbooks, non-technical Thai lab guides, active requirements briefs, locked technical specs, and historical archive for `izenberk.com` (**Rust Systems Mission Control**).

---

## Core Architecture & Operations

| Document | Purpose |
| :--- | :--- |
| [BLUEPRINT.md](BLUEPRINT.md) | Master architecture blueprint, dual-runtime isolation, and 5 core systems modules |
| [DEPLOY_SPEC.md](DEPLOY_SPEC.md) | Production VPS bootstrap, `systemd` sandboxing, Cloudflare Tunnel, and Zero-SSH pull-only CI/CD runbook |
| [adr/0001-web-ui-zero-runtime-deps.md](adr/0001-web-ui-zero-runtime-deps.md) | **ADR-0001:** Zero runtime frontend dependencies (`web-ui/`) |

---

## Lab Guides (ภาษาไทย — สำหรับผู้อ่านทั่วไป)

Plain-language Thai guides explaining each interactive `/lab` module while preserving English technical keywords:

| Lab | Guide | Core Concepts |
| :--- | :--- | :--- |
| **01 Load Arena** | [01-load-arena.th.md](labs/01-load-arena.th.md) | `Tail Latency` (`p99`/`p99.9`), `Mutex` vs `RwLock` vs `Lock-Free`, `serde_json` vs `rkyv` `Zero-Copy` |
| **02 Sympathy Lab** | [02-sympathy-lab.th.md](labs/02-sympathy-lab.th.md) | `Mechanical Sympathy`, `64-Byte Cache Line`, `False Sharing` vs `Padded`, `AoS` vs `SoA` |
| **03 Binary WAL** | [03-binary-wal.th.md](labs/03-binary-wal.th.md) | `Write-Ahead Log (WAL)`, `OS fsync`, `IEEE CRC32`, `Bloom Filter`, `Bit-Flip` & `Torn Write` recovery |
| **04 Raft Chaos** | [04-raft-chaos.th.md](labs/04-raft-chaos.th.md) | `Raft Consensus`, `Quorum (3/5)`, `3-vs-2 Split-Brain & Rollback`, `Deterministic Seed Replay` |

---

## Active Requirements Briefs (`docs/briefs/`)

| Brief | Scope |
| :--- | :--- |
| [01-phase1-mvp.md](briefs/01-phase1-mvp.md) | Phase 1 core platform, telemetry HUD, and Load Arena |
| [04-platform-redesign.md](briefs/04-platform-redesign.md) | Editorial platform (`/`, `/articles`, `/tools`, `/about`), Article Studio, and `/lab` isolation |
| [05-sympathy-lab.md](briefs/05-sympathy-lab.md) | Module 02 — Mechanical Sympathy Lab |
| [06-binary-wal.md](briefs/06-binary-wal.md) | Module 03 — Custom Binary WAL & Storage Inspector |
| [07-raft-chaos.md](briefs/07-raft-chaos.md) | Module 04 — Consensus & Chaos in a Box (5-Node Raft) |
| [08-bilingual-articles-and-lab-guides.md](briefs/08-bilingual-articles-and-lab-guides.md) | Bilingual (`EN`/`TH`) article versioning, additive VPS seeding, 4 Lab Guides & Home/Lab UI sync |

---

## Active Technical Specs (`docs/specs/`)

Authoritative `LOCKED` contracts governing the live codebase:

| Spec | Target Crate / Surface |
| :--- | :--- |
| [01-protocol-schema.md](specs/01-protocol-schema.md) | `crates/protocol-schema` — WebSocket v1 wire contracts & `ts-rs` parity |
| [02-telemetry-alloc.md](specs/02-telemetry-alloc.md) | `crates/telemetry-alloc` — Global `TrackingAllocator` & Linux `VmRSS` HUD |
| [03-lab-loadtest.md](specs/03-lab-loadtest.md) | `crates/lab-loadtest` — Module 01 Load Arena & HDR tail-latency engine |
| [04-server-control.md](specs/04-server-control.md) | `crates/server-control` — Dual Tokio runtime control plane & multiplayer queue |
| [09-platform-redesign.md](specs/09-platform-redesign.md) | `crates/content-store`, `crates/web-ssr`, `web-ui/` — Editorial SSR, Article Studio & `/lab` split |
| [18-arlog-v2-3-2-and-skills-update.md](specs/18-arlog-v2-3-2-and-skills-update.md) | Latest embedded Global Agent Skills (`v2.3.2`) & `arlog` tooling docs |
| [19-automated-pull-cicd.md](specs/19-automated-pull-cicd.md) | Zero-SSH GitHub Releases + unattended VPS pull updater & auto-rollback |
| [20-sympathy-lab.md](specs/20-sympathy-lab.md) | `crates/lab-sympathy` — Module 02 Mechanical Sympathy (`32 MiB` fixed arena) |
| [21-binary-wal.md](specs/21-binary-wal.md) | `crates/lab-storage` — Module 03 Binary WAL, CRC32, Bloom filter & isolated replay |
| [22-raft-chaos.md](specs/22-raft-chaos.md) | `crates/lab-consensus` — Module 04 5-Node Raft simulator & deterministic seed replay |
| [23-bilingual-articles-and-lab-guides.md](specs/23-bilingual-articles-and-lab-guides.md) | `crates/content-store`, `crates/web-ssr`, `crates/server-control`, `web-ui/` — Bilingual `EN`/`TH` articles, `.seeded-manifest` & Lab Guides |

---

## Historical Archive (`docs/archive/`)

Completed one-off design passes and superseded incremental specs are preserved in `docs/archive/` for auditability:

- **[archive/REDESIGN.md](archive/REDESIGN.md)** — Completed editorial redesign proposal (superseded by live implementation & Spec 09)
- **[archive/briefs/](archive/briefs/)** — Early `arlog` v1.0 tooling brief (`02`) and Phase 1 responsive UI brief (`03`)
- **[archive/specs/](archive/specs/)** — Phase 1 single-page UI (`05`), initial VPS bootstrap (`06`), responsive/brand polish passes (`08`, `10`, `12`), and superseded incremental `arlog` version-bump specs (`07`, `11`, `13`–`17`)

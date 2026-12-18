---
slug: lab-03-binary-wal
lang: en
title: "Lab 03 Guide: Binary WAL — Power-Loss Durability, IEEE CRC32 & Bloom Filters"
summary: See how modern databases actually write to disk on /lab: sequential Write-Ahead Log (WAL) framing, real OS fsync cost, 0-disk-read Bloom Filter lookups, and non-destructive Bit-Flip & Torn-Write crash recovery.
tags: lab-guide, rust, storage, wal
lab_preset_url: /lab?tab=wal
published: true
published_at: 2026-12-18T08:20:00Z
updated_at: 2026-12-18T08:20:00Z
---

> **In one sentence:** Lab 03 opens the hood of a real storage engine so you can watch how databases protect data from sudden power loss (`WAL` + `OS fsync`), catch even a **single flipped bit** (`IEEE CRC32`), and skip unnecessary disk reads (`Bloom Filter`).

## 1. The Bank Ledger Analogy

Instead of erasing and overwriting numbers in the middle of a ledger page (which leaves a mess if the power cuts mid-write), databases like `PostgreSQL`, `SQLite`, and `RocksDB` use an append-only **`Write-Ahead Log (WAL)`**:

- **Append-Only (`Sequential Append`):** Every write goes to the end of the active segment file (`<= 256 KiB` per segment, rotating cleanly within a `2 MiB` ring cap of `8` segments).
- **Real Durability (`OS fsync` / `sync_data`):** Operating systems love buffering writes in RAM; calling `sync_data()` forces the storage medium to commit bytes permanently before acknowledging success.
- **Tamper-Evident Seal (`IEEE CRC32`):** Every binary frame begins with a `4-byte` `CRC32` checksum covering its timestamp, lengths, key, and value (`18 B` little-endian header + ASCII payload). Flip even **1 bit** and verification catches it immediately.
- **Fast Front-Door Bouncer (`Bloom Filter`):** An `8,192-bit`, `5-hash` in-memory `Bloom Filter` checks whether a key might exist before touching disk—answering missing keys in **`0 Disk Reads`**.

## 2. Three Quick Experiments on `/lab`

1. **Append & Measure Real `fsync` Cost:**
   - Open **03 Binary WAL**, click **`Guest Entry`**, and press **`Append & Fsync to Disk`**.
   - Compare **`LAST WRITE`** (fast OS buffer write) with **`LAST OS FSYNC`** (real durability flush), then inspect the color-coded bytes in the **Binary Hex Inspector**.
2. **Test the `Bloom Filter`:**
   - Click **`Absent Key (Bloom Reject)`** and press **`Probe Bloom Filter & Read`** -> instant **`Bloom Rejected`** with **`disk_reads = 0`**.
   - Click **`Seed Key (Disk Hit)`** and probe again -> **`1 Disk Read`**, verified live against its `CRC32`.
3. **Simulate Disk Rot & Power Failure (Non-Destructive):**
   - In **Bit-Flip & Crash Recovery Simulator (`ISOLATED COPY`)**, choose **`Single-Bit Flip — Payload Byte`** or **`Torn Write — Truncated Tail Mid-Frame`** and click **`Inject Fault & Run WAL Replay`**.
   - Watch the exact boot-recovery verifier mark prior frames **`VALID`**, catch **`CORRUPT CRC`** / **`TORN TAIL`**, highlight the damaged byte in red, and safely truncate the corrupt tail without harming live data.

## 3. Dedicated Disk Lane

Lab 03 runs on its own serialized I/O worker lane on `rt-workload`—completely separate from the `5 s` CPU benchmark queue—so writes and lookups remain responsive even while someone runs a heavy Load Arena test.

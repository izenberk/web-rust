---
slug: lab-01-load-arena
lang: en
title: "Lab 01 Guide: Load Arena — Concurrency Contention & Tail Latency Explained"
summary: A plain-language walkthrough of Lab 01 on /lab: why average latency hides p99/p99.9 spikes, how Mutex vs. RwLock vs. Lock-Free behave under load, and why rkyv zero-copy allocates 0 bytes.
tags: lab-guide, rust, tail-latency, concurrency
lab_preset_url: /lab?mode=contention_lock_free&concurrency=16&duration_ms=2500&payload_bytes=512
published: true
published_at: 2026-12-18T08:00:00Z
updated_at: 2026-12-18T08:00:00Z
---

> **In one sentence:** Lab 01 lets you simulate a crowd hitting a server at the exact same moment and watch live how different coordination strategies affect **Tail Latency** (`p99` and `p99.9`) and **Heap Allocations**.

## 1. The Real-World Analogy

Imagine a busy coffee shop where baristas share a single order notebook:

- **`std::sync::Mutex` (One Key for Everyone):** Only one barista can hold the notebook at a time—even if someone only wants to glance at an order. Under heavy traffic, the queue grows fast.
- **`std::sync::RwLock` (Shared Readers, Exclusive Writer):** Multiple baristas can read the notebook simultaneously, which helps read-heavy traffic (`80%` reads / `20%` writes), but any write still pauses everyone.
- **`Lock-Free` Sharded Atomics (Separate Lanes):** Instead of fighting over one notebook, each counter lives on its own isolated `64-byte` lane (`AlignedAtomicU64`). Workers make progress concurrently with far smoother tail latency.

Lab 01 also compares two ways servers unpack data (**`Serialization`**):

- **`serde_json` (Allocating):** Like copying and translating a letter onto fresh paper on every read—costing CPU and heap memory (`Alloc Δ > 0`).
- **`rkyv` (`Zero-Copy` bytecheck):** Validates a pre-aligned binary buffer in place and reads fields directly with **`0 B` heap allocations**.

## 2. Why Tail Latency (`p99` / `p99.9`) Matters

Average response time often looks healthy even while `1 in 100` (`p99`) or `1 in 1,000` (`p99.9`) customers sit staring at a spinner. During flash sales, ticket drops, or checkout bursts, those tail outliers are what users actually complain about.

## 3. Two Hands-On Experiments on `/lab`

Open **01 Load Arena** via the button above and try these two A/B comparisons:

1. **Contention Showdown (`Mutex` vs. `Lock-Free`):**
   - Click preset **`Mutex Heavy`** and run **`Run Load Benchmark ->`**.
   - Once complete, pin it to **Slot A**, then click **`Lock-Free Heavy`** and run again.
   - Compare **B vs A DELTA** to see the throughput (`OPS / SEC`) jump and `p99` / `p99.9` drop.
2. **Zero-Copy Showdown (`JSON` vs. `rkyv`):**
   - Run **`JSON 2 KiB`** and watch the top **ALLOC / FREE** sparkline and the **`Alloc Δ`** column climb.
   - Run **`rkyv 2 KiB`** immediately after: same payload size, dramatically lower latency, and **`Alloc Δ = 0 B`**.

## 4. Why Heavy Runs Never Freeze the Website

The server splits work across two isolated Tokio runtimes: **`rt-control`** keeps HTTP pages and `10 Hz` WebSocket telemetry responsive, while **`rt-workload`** runs at most **1 active benchmark** at a time in a bounded FIFO queue (`<= 5 s` hard timeout, `1 job / IP / 5 s`, pre-allocated fixed memory arena).

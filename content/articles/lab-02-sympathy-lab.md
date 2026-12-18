---
slug: lab-02-sympathy-lab
lang: en
title: "Lab 02 Guide: Sympathy Lab — 64-Byte Cache Lines, False Sharing & AoS vs. SoA"
summary: A non-technical guide to Mechanical Sympathy on /lab: how CPU 64-byte cache lines work, why two independent threads can fight over the same line (False Sharing), and how SoA memory layout achieves 4x cache efficiency.
tags: lab-guide, rust, mechanical-sympathy, performance
lab_preset_url: /lab?tab=sympathy&mode=false_sharing
published: true
published_at: 2026-12-18T08:10:00Z
updated_at: 2026-12-18T08:10:00Z
---

> **In one sentence:** Lab 02 proves that doing the *exact same math* can run several times faster simply by arranging data in memory the way a modern **`CPU`** prefers (**`Mechanical Sympathy`**).

## 1. The One Hardware Habit Everyone Should Know

A modern **`CPU`** never fetches one tiny variable from `RAM` by itself. It always grabs an entire **`64-Byte Cache Line`** tray at once.

Lab 02 runs two back-to-back **Paired A/B Showdowns** inside a pre-allocated **`32 MiB Fixed Arena`** (`0 B` hot-loop allocations):

1. **`False Sharing` (`Packed` vs. `#[repr(align(64))]` Padded):**
   - Imagine 4 workers sitting at separate desks (`CPU Cores`) writing tallies onto **the same sheet of paper** (`1` shared `64 B` cache line).
   - Even though each worker writes to their own column, the hardware forces the entire sheet to bounce back and forth between cores (`Cache Line Ping-Pong`).
   - Giving each worker their own `64 B` padded sheet eliminates the bouncing completely.
2. **Memory Layout (`AoS` vs. `SoA`):**
   - Suppose you need to scan `262,144` records, reading only `16 B` of hot math fields while ignoring `48 B` of cold metadata per record.
   - **`AoS` (`Array of Structures`):** Every `64 B` tray fetched from memory contains `25%` useful data and `75%` dead weight.
   - **`SoA` (`Structure of Arrays`):** Hot columns are packed contiguously so every `64 B` cache line delivers **`100%` useful data**.

## 2. Hands-On Walkthrough on `/lab`

1. Open **02 Sympathy Lab** and leave **False Sharing** selected.
2. Watch the **64-Byte Cache Line Visualizer** show how `PackedCounters` crowd all threads into one line while `PaddedCounters` isolate each thread on its own `64 B` line.
3. Click **`Standard`** -> **`Run Paired A/B Showdown`** and read the **MEASURED SPEEDUP** card (`ns/op` and `x faster`).
4. Switch the dropdown to **Memory Layout — AoS vs. SoA** and run again. Notice both halves produce the exact same mathematical **`Checksum`**—confirming honest work with zero shortcuts.

## 3. Honest Measurements on Shared Cloud Hardware

Each half receives an equal `2,250 ms` cap inside the shared global queue so nothing distorts timings. If a noisy cloud neighbor or 1-core host narrows the ratio (`<= 1.05x`), the lab displays raw honest numbers alongside a neutral **Host Variance Advisory** rather than faking a speedup.

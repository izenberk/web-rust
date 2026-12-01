/**
 * Single-source product overview & live lab catalog for `00_OVERVIEW.md`.
 */

export interface ExternalLink {
  readonly label: string;
  readonly href: string;
  readonly hint: string;
}

export interface SystemMetric {
  readonly value: string;
  readonly label: string;
  readonly detail: string;
}

export interface LabModuleCard {
  readonly code: string;
  readonly title: string;
  readonly status: "live" | "phase2" | "phase3";
  readonly badge: string;
  readonly launchTab?: "load_arena";
  readonly summary: string;
  readonly highlights: readonly string[];
  readonly tags: readonly string[];
}

export interface GuardrailItem {
  readonly label: string;
  readonly bound: string;
  readonly detail: string;
}

export interface ProjectOverviewConfig {
  readonly statusLabel: string;
  readonly metaLabel: string;
  readonly title: string;
  readonly subtitle: string;
  readonly description: string;
  readonly authorCredit: string;
  readonly links: readonly ExternalLink[];
  readonly metrics: readonly SystemMetric[];
  readonly modules: readonly LabModuleCard[];
  readonly guardrails: readonly GuardrailItem[];
}

export const PROJECT_OVERVIEW: ProjectOverviewConfig = {
  statusLabel: "LIVE PRODUCTION DEMO • RUST 2024",
  metaLabel: "SINGLE STATIC MUSL BINARY • DUAL TOKIO RUNTIMES • 10 Hz HUD",
  title: "Rust Systems Mission Control",
  subtitle: "Interactive live telemetry, runtime isolation, and tail-latency benchmarking on a compact Linux VPS.",
  description:
    "Watch real process heap allocations and Linux VmRSS stream every 100 ms in the Always-On HUD while submitting lock-contention and zero-copy serialization workloads to an isolated Tokio runtime under a fair multiplayer queue.",
  authorCredit: "Built by Korn-aphichit Ngaopan (@izenberk)",
  links: [
    {
      label: "Source Code",
      href: "https://github.com/izenberk/web-rust",
      hint: "github.com/izenberk/web-rust",
    },
    {
      label: "Architecture Blueprint",
      href: "https://github.com/izenberk/web-rust/blob/main/docs/BLUEPRINT.md",
      hint: "docs/BLUEPRINT.md",
    },
    {
      label: "Portfolio",
      href: "https://korn-portfolio-website.vercel.app/",
      hint: "korn-portfolio-website.vercel.app",
    },
    {
      label: "GitHub",
      href: "https://github.com/izenberk",
      hint: "github.com/izenberk",
    },
    {
      label: "LinkedIn",
      href: "https://www.linkedin.com/in/korn-aphichit-ngaopan/",
      hint: "linkedin.com/in/korn-aphichit-ngaopan",
    },
  ],
  metrics: [
    {
      value: "2 Runtimes",
      label: "Control vs Workload",
      detail: "rt-control HUD and WS stay responsive even while rt-workload saturates",
    },
    {
      value: "100 ms",
      label: "Live Allocator HUD",
      detail: "Custom GlobalAlloc Relaxed atomics + zero-alloc Linux /proc/self VmRSS",
    },
    {
      value: "<= 64 MiB",
      label: "Pre-Allocated Arena",
      detail: "Fixed startup buffers; monotonic p50/p95/p99/p99.9 HDR tail latencies",
    },
    {
      value: "~24 KiB",
      label: "Zero-Dep Embedded UI",
      detail: "Vanilla TypeScript + HiDPI Canvas baked into the static binary via rust-embed",
    },
  ],
  modules: [
    {
      code: "01",
      title: "Concurrency & Internal Load Arena",
      status: "live",
      badge: "LIVE • PHASE 1",
      launchTab: "load_arena",
      summary:
        "Run high-throughput internal benchmarks directly against pre-allocated Rust targets and compare tail-latency curves side-by-side without browser or network bottlenecks.",
      highlights: [
        "Contention Showdown: std::sync::Mutex vs std::sync::RwLock vs Lock-Free 64 B cache-padded atomics.",
        "Serialization Showdown: allocating serde_json vs bytecheck-validated zero-copy rkyv access.",
        "Multiplayer FIFO queue (1 active slot, 32 waiting) with live shared spectating and 5 s hard watchdog.",
      ],
      tags: ["Tokio", "HDR Histogram", "rkyv", "serde_json", "Lock-Free", "Live Spectating"],
    },
    {
      code: "02",
      title: "Mechanical Sympathy Lab",
      status: "phase2",
      badge: "PLANNED • PHASE 2",
      summary:
        "Hardware-level microbenchmarks visualizing CPU L1/L2 cache-line contention (MESI invalidation) and memory-layout prefetch/SIMD throughput differences.",
      highlights: [
        "False Sharing: packed AtomicU64 counters vs #[repr(align(64))] padded counters.",
        "Memory Layout: Array-of-Structs (Vec<Entity>) vs Struct-of-Arrays (EntityColumns).",
      ],
      tags: ["64 B Cache Line", "False Sharing", "AoS vs SoA", "SIMD"],
    },
    {
      code: "03",
      title: "Custom Binary WAL & Hex Inspector",
      status: "phase2",
      badge: "PLANNED • PHASE 2",
      summary:
        "Append-only Write-Ahead Log storage engine with color-coded live Hex Drawer inspection, Bloom filter O(1) negative lookups, and 1-bit corruption recovery.",
      highlights: [
        "CRC32-framed binary records with bounded 10 MiB segment ring rotation.",
        "Interactive Bit-Flip simulator demonstrating safe checksum rejection & WAL replay.",
      ],
      tags: ["Binary WAL", "CRC32", "Bloom Filter", "Hex Drawer"],
    },
    {
      code: "04",
      title: "5-Node Raft Consensus & Chaos Simulator",
      status: "phase3",
      badge: "PLANNED • PHASE 3",
      summary:
        "In-memory 5-node Raft state machine over a seed-replayable virtual network with interactive fault injection.",
      highlights: [
        "Chaos triggers: Kill Leader, Inject 300 ms Delay, and 3-vs-2 Split-Brain Partition.",
        "64-bit deterministic seed mode for exact election & log-healing replay.",
      ],
      tags: ["Raft Consensus", "Deterministic Sim", "Chaos Testing", "State Machine"],
    },
  ],
  guardrails: [
    {
      label: "Active Heavy Job",
      bound: "1 global slot",
      detail: "Prevents concurrent runs from distorting microsecond latency histograms.",
    },
    {
      label: "Multiplayer Queue",
      bound: "32 FIFO / 1 per IP",
      detail: "Immediate QueueFull rejection on saturation; 1 job / 5 s per-IP cooldown.",
    },
    {
      label: "Viewer & Ingress Caps",
      bound: "200 total / 5 per IP",
      detail: "16 KiB client WS frame cap, CF-Connecting-IP extraction, 10 s slow-viewer cutoff.",
    },
    {
      label: "Execution & Cgroup Bounds",
      bound: "5 s timeout / 1 GiB max",
      detail: "Cooperative workload stop flag + systemd MemoryMax=1G, CPUQuota=180%, TasksMax=64.",
    },
  ],
};

/**
 * Strict URL protocol allowlist for external project links.
 */
export function isSafeExternalUrl(href: string | null): href is string {
  if (!href) {
    return false;
  }
  return href.startsWith("https://");
}

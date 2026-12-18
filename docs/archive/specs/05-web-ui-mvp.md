# Spec 05: Mission Control Web UI MVP, Embedded Serving & VPS Deploy Hooks

## 1. Metadata & Ownership Mode
- **Target Paths:** `Cargo.toml` (add `rust-embed`), `crates/server-control/` (`Cargo.toml`, `src/assets.rs`, `src/config.rs`, `src/ip.rs`, `src/server.rs`, `src/ws.rs`, `src/lib.rs`, `tests/`), `web-ui/` (Vite + Vanilla TypeScript SPA, `src/generated/protocol/`, Vitest suite), `scripts/quality-gates.sh`, `docs/adr/0001-web-ui-zero-runtime-deps.md`
- **Status:** `LOCKED`
- **Owner Mode:** `agent-delegated` (implement strictly from `LOCKED` spec + Rust concept walkthrough for `crates/server-control` changes)
- **Linked Requirements Brief:** [01-phase1-mvp.md](../briefs/01-phase1-mvp.md) (`LOCKED`) + [01-protocol-schema.md](01-protocol-schema.md) (`LOCKED`) + [04-server-control.md](04-server-control.md) (`LOCKED`) + [DEPLOY_SPEC.md](../DEPLOY_SPEC.md) + Phase 1 Audit (`A, A, A, A`)
- **Approved New Dependencies:**
  - Rust (`Cargo.toml` / `crates/server-control`): `rust-embed = { version = "8" }` (embeds `../../web-ui/dist` in `--release`; reads from disk in debug; no `mime_guess`, no `tower-http`).
  - TypeScript (`web-ui/package.json` — **zero** runtime `dependencies`): `devDependencies` only: `typescript` (`^5.7`), `vite` (`^6.1`), `vitest` (`^3.0`). See [ADR-0001](../adr/0001-web-ui-zero-runtime-deps.md).

## 2. Scope & Explicit Non-Goals
- **In Scope:**
  - **`crates/server-control` Deploy & Static UI Hooks:**
    - `CF-Connecting-IP` highest-precedence trusted-proxy IP extraction (fail-closed, no fallthrough to `XFF`/`X-Real-IP`) wired into `ws_upgrade_handler`.
    - `APP_HOST` / `APP_PORT` bind-address env parsing (`BIND_ADDR` overrides if non-empty; else `APP_HOST` default `127.0.0.1` + `APP_PORT` default `8080`, port `1..=65535`).
    - `GET /health` route alias sharing the exact handler/JSON payload of `GET /healthz`.
    - Embedded static UI serving (`src/assets.rs`) via `rust-embed` on `../../web-ui/dist` (with committed `web-ui/dist/.gitkeep` so cold `cargo check` compiles and serves `503` if `index.html` is absent), static MIME allowlist, `Cache-Control`, strict security headers, and fail-closed `404`/`405`.
  - **`web-ui/` Mission Control SPA (4 Layout Zones):**
    - Committed 17 `ts-rs` bindings in `web-ui/src/generated/protocol/` verified byte-for-byte by `protocol-schema` `oracle_8`.
    - Fail-closed browser protocol codec, bounded exponential-backoff WS client with `Ping` RTT monitor, and pure deterministic ring-buffer store (`store.ts`).
    - **Top (Always-On Runtime HUD):** `Heap In-Use`, `OS RSS` (or `N/A`), `Alloc/Dealloc ops/s`, `Active Tasks`, `Uptime`, `Connected Peers`, `WS RTT`, connection badge, and 10 Hz HiDPI `<canvas>` sparklines.
    - **Left (System Tree):** `00_OVERVIEW.md` (2-minute Recruiter Fast-Track Profile + architecture overview), `01_LOAD_ARENA`, and clearly labeled disabled Phase 2/3 roadmap entries.
    - **Center (Interactive Stage):** Overview stage + Load Arena stage (all 5 `LoadBenchmarkMode`s, bounded inputs, Submit/Cancel, live Multiplayer Queue/Spectator banner, live throughput & monotonic `p50/p95/p99/p99.9/max` readouts, HiDPI `<canvas>` latency chart, and Side-by-Side A/B Compare panel with `TimeoutClamped` badge).
    - **Bottom (Collapsible Live Trace Drawer):** Live `TraceEvent` stream (`ts_us`, level badge, target, message), level filter, pause/resume, and clear — rendered strictly via `textContent`.
  - **`scripts/quality-gates.sh`:** Run `web-ui` (`typecheck`, `test`, `build`) prior to `cargo test` when `web-ui/package.json` exists so embedded UI oracles test the freshly built bundle.
- **Explicit Non-Goals (Deferred):**
  - CI/VPS packaging files (`.github/workflows/release.yml`, `ops/systemd/`, `ops/scripts/deploy-pull.sh`, `.env.example`) → Slice 06 (`06-vps-deploy`).
  - Phase 2 labs (`lab-sympathy`, `lab-storage` Binary WAL & Hex Inspector) and Phase 3 lab (`lab-consensus`).
  - Authentication, browser storage persistence, external CDN assets, or third-party runtime JS libraries.

## 3. Public Contracts & Constants

### Rust Additions (`crates/server-control`)
```rust
pub const MAX_ASSET_PATH_BYTES: usize = 256;
pub const DEFAULT_APP_PORT: u16 = 8080;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ForwardingHeaders<'a> {
    pub cf_connecting_ip: Option<&'a str>,
    pub x_forwarded_for: Option<&'a str>,
    pub x_real_ip: Option<&'a str>,
}

// Non-breaking extension: existing `extract_client_ip(peer, xff, x_real_ip, trusted)` delegates here.
pub fn extract_client_ip_from_headers(
    peer: IpAddr, headers: ForwardingHeaders<'_>, trusted: &[IpCidr],
) -> IpAddr;

// Pure testable env parser used by ServerConfig::from_env()
pub fn parse_bind_env(
    bind_addr: Option<&str>, app_host: Option<&str>, app_port: Option<&str>,
) -> Result<SocketAddr, ServerControlError>;

// Static UI asset helpers (`src/assets.rs`)
pub fn sanitize_asset_path(raw_path: &str) -> Option<&str>;
pub fn content_type_for_path(path: &str) -> Option<&'static str>;
pub fn cache_control_for_path(path: &str) -> &'static str;
```
*Ownership justification:* `ForwardingHeaders<'a>`, `sanitize_asset_path`, `content_type_for_path`, `cache_control_for_path`, and `parse_bind_env` borrow `&str` with zero heap allocation; `rust-embed` returns `Cow<'static, [u8]>` (zero-copy static slice in `--release`).

### TypeScript Contracts & Bounds (`web-ui/src/`)
```ts
// protocol/constants.ts (exact parity with crates/protocol-schema)
export const PROTOCOL_VERSION = 1;
export const MAX_CLIENT_FRAME_BYTES = 16_384;
export const MAX_SERVER_FRAME_BYTES = 65_536;
export const MAX_QUEUE_DEPTH = 32;
export const MIN_LOAD_CONCURRENCY = 1;  export const MAX_LOAD_CONCURRENCY = 64;
export const MIN_LOAD_DURATION_MS = 250; export const MAX_LOAD_DURATION_MS = 5_000;
export const MIN_LOAD_PAYLOAD_BYTES = 64; export const MAX_LOAD_PAYLOAD_BYTES = 4_096;

// state/store.ts (hard UI memory & network bounds)
export const TELEMETRY_HISTORY_CAP = 300;   // 30 s @ 10 Hz
export const TRACE_BUFFER_CAP = 200;
export const PROGRESS_POINTS_CAP = 120;
export const RUN_HISTORY_CAP = 20;
export const RECONNECT_BASE_MS = 500;
export const RECONNECT_MAX_MS = 10_000;
export const RECONNECT_JITTER_MS = 250;
export const PING_INTERVAL_MS = 2_000;

export type CodecErrorCode =
  | "frame_too_large" | "malformed_json" | "unsupported_version"
  | "invalid_schema" | "out_of_bounds" | "invalid_latency_order";
export type Result<T, E> = { ok: true; value: T } | { ok: false; error: E };
export function encodeClientCommand(msg: ClientMessage): Result<string, CodecError>;
export function decodeServerEnvelope(raw: string): Result<ServerEnvelope, CodecError>;
export function reduceState(state: MissionControlState, event: StoreEvent): MissionControlState;
```

## 4. Data Layout / Execution Mechanics
- **Trusted-Proxy IP Extraction (`ip.rs`):**
  1. Canonicalize `peer`. If `!is_trusted(peer, trusted)` → return `peer` (ignore all headers).
  2. If `headers.cf_connecting_ip` is `Some(raw)`: validate `raw.len() <= MAX_HEADER_VALUE_BYTES`, parse as `IpAddr`, canonicalize, and verify `!is_trusted(ip, trusted)`. On any failure, return `peer` immediately (**no fallthrough** to `XFF`/`X-Real-IP`).
  3. Else if `headers.x_forwarded_for` is `Some(raw)` → walk right-to-left (`<= MAX_XFF_HOPS`), fail closed to `peer` on oversize or malformed hop.
  4. Else if `headers.x_real_ip` is `Some(raw)` → parse non-trusted IP within cap, else `peer`.
- **Bind Address Resolution (`config.rs`):**
  - If `BIND_ADDR` is `Some` and non-empty after trim → parse `SocketAddr` (error → `InvalidConfig { field: "bind_addr", .. }`).
  - Else resolve `host = APP_HOST` (if non-empty, parse `IpAddr`, else `127.0.0.1`; error → `InvalidConfig { field: "app_host", .. }`) and `port = APP_PORT` (if non-empty, parse `u16` and reject `0`, else `8080`; error → `InvalidConfig { field: "app_port", actual: 0, min: 1, max: 65_535 }`).
- **Static Asset Router (`server.rs`, `assets.rs`):**
  - Routes: `GET /` → `serve_embedded_index`, `GET /health` & `GET /healthz` → `healthz_handler`, `GET /ws` → `ws_upgrade_handler`, `GET /{*path}` → `serve_embedded_asset`.
  - `sanitize_asset_path` strips a single leading `/` (if present), rejects empty, `len > MAX_ASSET_PATH_BYTES`, `\`, NUL/ASCII control bytes (`< 0x20 || == 0x7f`), any segment equal to `.`, `..`, empty, or starting with `.` (blocks `.gitkeep` / hidden files).
  - MIME allowlist: `.html` (`text/html; charset=utf-8`), `.js` (`application/javascript; charset=utf-8`), `.css` (`text/css; charset=utf-8`), `.svg` (`image/svg+xml`), `.json` (`application/json`), `.ico` (`image/x-icon`), `.png` (`image/png`), `.woff2` (`font/woff2`). Any other extension → `404`.
  - Cache headers: `assets/*` → `public, max-age=31536000, immutable`; all other files (`index.html`) → `no-cache`.
  - Security headers on all static responses: `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, `X-Frame-Options: DENY`, `Content-Security-Policy: default-src 'self'; connect-src 'self' ws: wss:; style-src 'self'; script-src 'self'; img-src 'self' data:; object-src 'none'; base-uri 'self'; frame-ancestors 'none'`. Zero inline `<script>` or `element.style` mutations in `web-ui/`.
- **Frontend State & Render Loop (`web-ui/`):**
  - WS connection state machine: `connecting + Open -> connected (reset backoff)` | `connected + ServerFrame -> reduce(msg)` | `any + Close/Error -> disconnected(backoff = min(500 * 2^attempt, 10_000) + jitter)` | `disconnected + RetryTimer|ManualReconnect -> connecting`.
  - `RingBuffer<T>` overwrites oldest slot in `O(1)` at capacity; all UI buffers stay strictly bounded.
  - Render loop uses `requestAnimationFrame` dirty flags so 10 Hz HUD & progress frames coalesce to `<= 60 fps` with zero layout thrash. All server/trace text renders via `textContent`.

## 5. Failure & Safety Matrix
| Adversarial Input / Fault | Detection Mechanism | Required Behavior | Max Resource Impact |
| :--- | :--- | :--- | :--- |
| Spoofed `CF-Connecting-IP` from untrusted peer | `trusted_proxies` CIDR check | Ignore header; enforce caps on peer IP | `0` cap/rate bypass |
| Malformed / `> 1_024 B` / trusted `CF-Connecting-IP` | Pre-parse len + `IpAddr` + `!is_trusted` | Fail closed to `peer`; do **not** read `XFF` | `0 B` heap allocated |
| Invalid `APP_HOST` or `APP_PORT=0`/garbage | `parse_bind_env` strict parse | Startup fails with `InvalidConfig` | Process exits cleanly |
| Static path traversal (`..`, `\`, `.gitkeep`, `> 256 B`) | `sanitize_asset_path` + MIME allowlist | Return `404 Not Found` (no fallback HTML) | `0 B` heap allocated |
| Non-GET request to `/` or `/assets/*` | Axum `get(...)` routing | Return `405 Method Not Allowed` | Bounded request handling |
| Missing `web-ui/dist/index.html` (unbuilt debug) | `EmbeddedUiAssets::get("index.html")` | Return `503 Service Unavailable` text | Zero panics |
| Malformed / wrong-`v` / `> 64 KiB` WS frame in UI | `decodeServerEnvelope` pre-check + schema | Drop frame, increment bad-frame counter, show notice | `<= 64 KiB` checked |
| Out-of-bounds form values or `> 16 KiB` send | `encodeClientCommand` guard | Block send locally, surface inline error | `0` invalid WS frames |
| Long session (hours of 10 Hz HUD + trace flood) | Fixed `RingBuffer` caps (`300/200/120/20`) | Evict oldest entries in `O(1)` | Bounded browser heap |
| XSS payload in `TraceEvent` or `ServerError.detail` | `textContent`-only DOM + strict CSP | Rendered verbatim as inert plain text | `0` script execution |

## 6. Falsifiable Acceptance Oracles
1. **`CF-Connecting-IP` Precedence & Fail-Closed No-Fallthrough:** Untrusted peer sending `CF-Connecting-IP: 1.2.3.4` resolves to peer; trusted peer sending both `CF-Connecting-IP: 198.51.100.9` and `X-Forwarded-For: 203.0.113.5` resolves to `198.51.100.9`; trusted peer sending malformed, `> 1_024 B`, or trusted-CIDR `CF-Connecting-IP` alongside valid `X-Forwarded-For: 203.0.113.5` fails closed to `peer`.
2. **`APP_HOST` / `APP_PORT` & `BIND_ADDR` Precedence:** `BIND_ADDR="127.0.0.1:9090"` overrides `APP_HOST`/`APP_PORT`; unset `BIND_ADDR` with `APP_HOST="127.0.0.1"` + `APP_PORT="3000"` yields `127.0.0.1:3000`; unset all yields `127.0.0.1:8080`; `APP_PORT="0"`, `APP_PORT="70000"`, and `APP_HOST="not-an-ip"` return `Err(ServerControlError::InvalidConfig { .. })`.
3. **`/health` Alias Parity:** `GET /health` and `GET /healthz` both return `200 application/json` with identical schema (`status == "ok"`, `protocol_version == 1`, `connected_peers`, `queued_count`, `active_job_id`).
4. **Static Asset Sanitization & Security Headers:** `sanitize_asset_path` accepts `"assets/index-abc.js"` and rejects `""`, `"../etc/passwd"`, `"assets/../../x.js"`, `"a\\b.js"`, `".gitkeep"`, `"assets/.env"`, `"a".repeat(257)`, and NUL bytes; `GET /.gitkeep`, `GET /../Cargo.toml`, and `GET /unknown.txt` return `404`; `POST /` returns `405`.
5. **Embedded UI Bundle E2E Oracle:** After `npm run build` in `web-ui/`, `GET /` returns `200 text/html; charset=utf-8` with `Cache-Control: no-cache`, `X-Content-Type-Options: nosniff`, and strict `Content-Security-Policy`; each hashed `/assets/*.js` and `/assets/*.css` referenced in `index.html` returns `200` with `Cache-Control: public, max-age=31536000, immutable`.
6. **TypeScript Binding Parity Oracle:** `web-ui/src/generated/protocol/` contains all 17 `ts-rs` files and `cargo test -p protocol-schema` (`oracle_8_typescript_export_completeness_and_parity`) passes with exact byte-for-byte equality.
7. **Browser Codec Validation Oracle:** `encodeClientCommand` encodes all 3 `ClientMessage` variants with `v: 1`, rejects out-of-bounds `LoadJobRequest` (`concurrency: 0|65`, `duration_ms: 249|5001`, `payload_bytes: 63|4097`) and `> 16_384 B` frames; `decodeServerEnvelope` parses all 10 `ServerMessage` variants and rejects `v !== 1`, `> 65_536 B`, invalid JSON, unknown tag, and non-monotonic latency (`p95_us < p50_us`).
8. **RingBuffer & Store Memory Ceiling Oracle:** Feeding `10_000` `TelemetryTick`, `5_000` `TraceEvent`, `1_000` `LoadProgress`, and `100` `LoadCompleted` events into `reduceState` keeps buffer lengths strictly `<= 300 / 200 / 120 / 20` respectively with exact newest ordering and zero exceptions.
9. **Queue/Spectator, Reconnect & Side-by-Side A/B Oracle:** `reduceState` derives exact spectator/queue badges (`Active`, `Queued #N`, `Spectating`), flags `TimeoutClamped` runs, computes exact throughput/p99 comparison ratios between pinned `slotA` and `slotB`, and bounds reconnect backoff strictly within `[500, 10_250] ms` across 20 consecutive disconnects.
10. **Full Quality Gate Oracle:** `./scripts/quality-gates.sh` exits `0` running `web-ui` (`typecheck`, `test`, `build`), `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`.

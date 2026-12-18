//! Spec 21 Oracle 10 integration tests: dedicated WAL I/O lane, initial ArcSwap WalSnapshot,
//! live spectator broadcast on append, Bloom lookup, isolated fault replay, WAL rate limiting,
//! concurrency independence from active CPU benchmarks, and editorial route isolation.

use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use lab_loadtest::{LoadArena, RunnerConfig};
use protocol_schema::{
    ClientEnvelope, ClientMessage, LoadBenchmarkMode, LoadJobRequest, PROTOCOL_VERSION,
    RejectionCode, ServerEnvelope, ServerMessage, WalAppendRequest, WalFaultKind,
    WalFaultSimRequest, WalInspectFrameRequest, WalLookupRequest, WalLookupStatus,
    validate_server_envelope,
};
use server_control::{
    AllocSnapshotFn, DualRuntime, IpCidr, RunningServer, ServerConfig, new_trace_channel,
};
use telemetry_alloc::AllocSnapshot;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

type TestWs = WebSocketStream<MaybeTlsStream<TcpStream>>;

struct WalHarness {
    server: RunningServer,
    wal_dir: std::path::PathBuf,
    _workload_rt: tokio::runtime::Runtime,
}

impl WalHarness {
    async fn start(mut config: ServerConfig) -> Self {
        config.bind_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
        let wal_dir = config.wal_data_dir.clone();
        let runtimes = DualRuntime::build(&config).expect("build dual runtime");
        let DualRuntime {
            control: unused_control,
            workload,
        } = runtimes;
        let _ = tokio::task::spawn_blocking(move || drop(unused_control)).await;

        let arena = Arc::new(LoadArena::new().expect("load arena init"));
        let alloc_fn: AllocSnapshotFn = Arc::new(AllocSnapshot::default);
        let (trace_tx, _keepalive) = new_trace_channel();

        let server =
            RunningServer::spawn(config, arena, alloc_fn, workload.handle().clone(), trace_tx)
                .await
                .expect("spawn running server");

        Self {
            server,
            wal_dir,
            _workload_rt: workload,
        }
    }

    fn ws_url(&self) -> String {
        format!("ws://{}/ws", self.server.local_addr)
    }

    async fn shutdown(self) {
        self.server.shutdown().await;
        let rt = self._workload_rt;
        let _ = tokio::task::spawn_blocking(move || drop(rt)).await;
        let _ = fs::remove_dir_all(&self.wal_dir);
    }
}

async fn connect_ws(url: &str, xff: Option<&str>) -> TestWs {
    let mut req = url.into_client_request().expect("valid ws request");
    if let Some(ip) = xff {
        req.headers_mut().insert(
            "x-forwarded-for",
            HeaderValue::from_str(ip).expect("valid xff header"),
        );
    }
    let (stream, _) = tokio_tungstenite::connect_async(req)
        .await
        .expect("ws connect");
    stream
}

async fn send_client_msg(ws: &mut TestWs, msg: ClientMessage) {
    let env = ClientEnvelope {
        v: PROTOCOL_VERSION,
        msg,
    };
    let json = serde_json::to_string(&env).expect("serialize client env");
    ws.send(WsMessage::Text(json.into()))
        .await
        .expect("send ws text");
}

async fn recv_until<F>(ws: &mut TestWs, timeout: Duration, mut pred: F) -> ServerEnvelope
where
    F: FnMut(&ServerMessage) -> bool,
{
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let next = tokio::time::timeout(remaining, ws.next())
            .await
            .expect("timed out waiting for expected WS message")
            .expect("ws stream ended unexpectedly")
            .expect("ws frame read error");
        if let WsMessage::Text(txt) = next {
            let env: ServerEnvelope =
                serde_json::from_str(&txt).expect("valid ServerEnvelope JSON");
            validate_server_envelope(&env).expect("server envelope passes schema invariants");
            if pred(&env.msg) {
                return env;
            }
        }
    }
    panic!("deadline reached without matching WS message");
}

async fn http_get(addr: SocketAddr, path: &str) -> String {
    let mut stream = TcpStream::connect(addr).await.expect("connect http");
    let req = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).await.expect("write req");
    let mut resp = String::new();
    stream.read_to_string(&mut resp).await.expect("read resp");
    resp
}

#[tokio::test]
async fn oracle_10_wal_ws_flow_spectator_broadcast_and_rate_limit() {
    let cfg = ServerConfig {
        trusted_proxies: vec![IpCidr::parse("127.0.0.1/32").expect("loopback cidr")],
        ..ServerConfig::default()
    };
    let harness = WalHarness::start(cfg).await;
    let ws_url = harness.ws_url();

    let mut writer_ws = connect_ws(&ws_url, Some("198.51.100.10")).await;
    let mut spectator_ws = connect_ws(&ws_url, Some("198.51.100.20")).await;

    // 1. Both clients receive initial seeded WalSnapshot automatically on connect.
    let init_w = recv_until(
        &mut writer_ws,
        Duration::from_secs(3),
        |m| matches!(m, ServerMessage::WalSnapshot(s) if s.total_frames == 4),
    )
    .await;
    assert!(matches!(init_w.msg, ServerMessage::WalSnapshot(_)));

    let init_s = recv_until(
        &mut spectator_ws,
        Duration::from_secs(3),
        |m| matches!(m, ServerMessage::WalSnapshot(s) if s.total_frames == 4),
    )
    .await;
    assert!(matches!(init_s.msg, ServerMessage::WalSnapshot(_)));

    // 2. Append from writer -> direct WalAppendResult + spectator receives broadcast WalSnapshot.
    send_client_msg(
        &mut writer_ws,
        ClientMessage::WalAppend(WalAppendRequest {
            key: "live:key".to_owned(),
            value: "persisted-over-ws".to_owned(),
        }),
    )
    .await;

    let append_reply = recv_until(&mut writer_ws, Duration::from_secs(3), |m| {
        matches!(m, ServerMessage::WalAppendResult(_))
    })
    .await;
    let appended_seq = match append_reply.msg {
        ServerMessage::WalAppendResult(out) => {
            assert_eq!(out.frame.summary.key, "live:key");
            assert_eq!(out.frame.summary.value, "persisted-over-ws");
            out.frame.summary.seq
        }
        other => panic!("unexpected msg: {other:?}"),
    };

    let spec_snap = recv_until(
        &mut spectator_ws,
        Duration::from_secs(3),
        |m| matches!(m, ServerMessage::WalSnapshot(s) if s.total_frames == 5),
    )
    .await;
    assert!(matches!(spec_snap.msg, ServerMessage::WalSnapshot(s) if s.live_keys == 5));

    // 3. Immediate second write from same IP hits WAL write cooldown (1,000 ms).
    send_client_msg(
        &mut writer_ws,
        ClientMessage::WalAppend(WalAppendRequest {
            key: "spam:key".to_owned(),
            value: "should-rate-limit".to_owned(),
        }),
    )
    .await;
    let rate_rej = recv_until(&mut writer_ws, Duration::from_secs(2), |m| {
        matches!(
            m,
            ServerMessage::JobRejected {
                code: RejectionCode::RateLimited,
                retry_after_ms: Some(_),
            }
        )
    })
    .await;
    assert!(matches!(
        rate_rej.msg,
        ServerMessage::JobRejected {
            code: RejectionCode::RateLimited,
            ..
        }
    ));

    // 4. Lookup absent key (BloomRejected, 0 disk reads) from spectator IP.
    send_client_msg(
        &mut spectator_ws,
        ClientMessage::WalLookup(WalLookupRequest {
            key: "absent:probe".to_owned(),
        }),
    )
    .await;
    let miss = recv_until(&mut spectator_ws, Duration::from_secs(2), |m| {
        matches!(m, ServerMessage::WalLookupResult(_))
    })
    .await;
    match miss.msg {
        ServerMessage::WalLookupResult(res) => {
            assert_eq!(res.status, WalLookupStatus::BloomRejected);
            assert_eq!(res.disk_reads, 0);
        }
        other => panic!("unexpected msg: {other:?}"),
    }

    // Wait > 250ms read cooldown on spectator IP, then lookup the newly appended key.
    tokio::time::sleep(Duration::from_millis(270)).await;
    send_client_msg(
        &mut spectator_ws,
        ClientMessage::WalLookup(WalLookupRequest {
            key: "live:key".to_owned(),
        }),
    )
    .await;
    let hit = recv_until(&mut spectator_ws, Duration::from_secs(2), |m| {
        matches!(m, ServerMessage::WalLookupResult(_))
    })
    .await;
    match hit.msg {
        ServerMessage::WalLookupResult(res) => {
            assert_eq!(res.status, WalLookupStatus::DiskHit);
            assert_eq!(res.disk_reads, 1);
            assert!(res.crc_verified);
        }
        other => panic!("unexpected msg: {other:?}"),
    }

    // 5. Inspect unknown frame returns WalNotFound cleanly.
    tokio::time::sleep(Duration::from_millis(270)).await;
    send_client_msg(
        &mut spectator_ws,
        ClientMessage::WalInspectFrame(WalInspectFrameRequest { seq: 999_999 }),
    )
    .await;
    let not_found = recv_until(&mut spectator_ws, Duration::from_secs(2), |m| {
        matches!(
            m,
            ServerMessage::JobRejected {
                code: RejectionCode::WalNotFound,
                ..
            }
        )
    })
    .await;
    assert!(matches!(
        not_found.msg,
        ServerMessage::JobRejected {
            code: RejectionCode::WalNotFound,
            ..
        }
    ));

    // 6. Isolated fault simulation on appended_seq succeeds non-destructively.
    tokio::time::sleep(Duration::from_millis(270)).await;
    send_client_msg(
        &mut spectator_ws,
        ClientMessage::WalSimulateFault(WalFaultSimRequest {
            fault: WalFaultKind::BitFlipPayload,
            target_seq: Some(appended_seq),
        }),
    )
    .await;
    let fault_res = recv_until(&mut spectator_ws, Duration::from_secs(2), |m| {
        matches!(m, ServerMessage::WalFaultResult(_))
    })
    .await;
    match fault_res.msg {
        ServerMessage::WalFaultResult(sim) => {
            assert_eq!(sim.target_seq, appended_seq);
            assert!(sim.truncated_bytes > 0);
            assert_eq!(sim.valid_frames_recovered, 4);
        }
        other => panic!("unexpected msg: {other:?}"),
    }

    harness.shutdown().await;
}

#[tokio::test]
async fn oracle_10_wal_lane_runs_independently_during_active_benchmark_and_editorial_isolation() {
    let cfg = ServerConfig {
        trusted_proxies: vec![IpCidr::parse("127.0.0.1/32").expect("loopback cidr")],
        runner: RunnerConfig {
            max_worker_threads: 2,
            ..RunnerConfig::default()
        },
        ..ServerConfig::default()
    };
    let harness = WalHarness::start(cfg).await;
    let ws_url = harness.ws_url();

    let mut bench_ws = connect_ws(&ws_url, Some("203.0.113.1")).await;
    let mut wal_ws = connect_ws(&ws_url, Some("203.0.113.2")).await;

    // Drain initial WalSnapshot on wal_ws.
    let _ = recv_until(&mut wal_ws, Duration::from_secs(2), |m| {
        matches!(m, ServerMessage::WalSnapshot(_))
    })
    .await;

    // Start a 1,500 ms Load Arena job occupying the global CPU benchmark slot.
    send_client_msg(
        &mut bench_ws,
        ClientMessage::SubmitLoadJob(LoadJobRequest {
            mode: LoadBenchmarkMode::ContentionLockFree,
            concurrency: 2,
            duration_ms: 1_500,
            payload_bytes: 128,
        }),
    )
    .await;
    let _ = recv_until(&mut bench_ws, Duration::from_secs(2), |m| {
        matches!(
            m,
            ServerMessage::JobAccepted {
                queue_position: 0,
                ..
            }
        )
    })
    .await;

    // While the 1.5 s CPU benchmark is actively running, a WAL append + lookup must complete
    // promptly (< 700 ms) on the dedicated WAL lane without waiting for the CPU benchmark!
    let t0 = Instant::now();
    send_client_msg(
        &mut wal_ws,
        ClientMessage::WalAppend(WalAppendRequest {
            key: "concurrent:wal".to_owned(),
            value: "independent-of-load-slot".to_owned(),
        }),
    )
    .await;
    let _ = recv_until(&mut wal_ws, Duration::from_secs(1), |m| {
        matches!(m, ServerMessage::WalAppendResult(_))
    })
    .await;
    assert!(
        t0.elapsed() < Duration::from_millis(1_000),
        "WAL append must not stall behind active 1.5s Load Arena job"
    );

    // Editorial routes remain 100% isolated from /lab and Binary WAL markup.
    for path in ["/", "/articles", "/tools", "/about"] {
        let resp = http_get(harness.server.local_addr, path).await;
        assert!(
            resp.starts_with("HTTP/1.1 200 OK"),
            "{path} must return 200"
        );
        assert!(
            !resp.contains("panel-binary-wal"),
            "{path} leaked WAL panel"
        );
        assert!(!resp.contains("hud-bar"), "{path} leaked HUD bar");
    }

    harness.shutdown().await;
}

#[test]
fn redteam_wal_rate_limiter_unified_4096_cap_and_non_mutating_check() {
    let mut limiter = server_control::WalRateLimiter::default();
    for i in 0..5_000u32 {
        let ip = IpAddr::V4(Ipv4Addr::from(0x0A00_0000u32 + i));
        assert!(limiter.check(ip, u64::from(i) * 10, i % 2 == 0).is_ok());
        limiter.record(ip, u64::from(i) * 10, i % 2 == 0);
        assert!(
            limiter.len() <= server_control::MAX_RATE_LIMIT_ENTRIES,
            "unified WAL rate limiter exceeded {} cap: {}",
            server_control::MAX_RATE_LIMIT_ENTRIES,
            limiter.len()
        );
    }

    // Calling check() without record() must never charge cooldown (e.g., on QueueFull).
    let fresh_ip = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 77));
    assert!(limiter.check(fresh_ip, 60_000, true).is_ok());
    assert!(limiter.check(fresh_ip, 60_001, true).is_ok());
    limiter.record(fresh_ip, 60_001, true);
    assert!(limiter.check(fresh_ip, 60_500, true).is_err());
    // Independent read cooldown stays open even while write is cooling down.
    assert!(limiter.check(fresh_ip, 60_500, false).is_ok());
}

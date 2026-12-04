use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use lab_loadtest::{LoadArena, RunnerConfig};
use protocol_schema::{
    ClientEnvelope, ClientMessage, ErrorCode, LoadBenchmarkMode, LoadJobRequest,
    MAX_CLIENT_FRAME_BYTES, PROTOCOL_VERSION, RejectionCode, RunTerminationReason, ServerEnvelope,
    ServerMessage, validate_server_envelope,
};
use server_control::{
    AllocSnapshotFn, DualRuntime, RunningServer, ServerConfig, new_trace_channel,
};
use telemetry_alloc::AllocSnapshot;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::{HeaderValue, StatusCode};
use tokio_tungstenite::tungstenite::{Error as WsError, Message as WsMessage};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

type TestWs = WebSocketStream<MaybeTlsStream<TcpStream>>;

struct TestHarness {
    server: RunningServer,
    _workload_rt: tokio::runtime::Runtime,
}

impl TestHarness {
    async fn start(mut config: ServerConfig) -> Self {
        config.bind_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
        let runtimes = DualRuntime::build(&config).expect("build dual runtime");
        let DualRuntime {
            control: unused_control,
            workload,
        } = runtimes;
        // Shutdown unused control runtime off the async runtime thread cleanly.
        let _ = tokio::task::spawn_blocking(move || drop(unused_control)).await;

        let arena = Arc::new(LoadArena::new().expect("arena init"));
        let alloc_fn: AllocSnapshotFn = Arc::new(|| AllocSnapshot {
            heap_in_use_bytes: 1_048_576,
            total_alloc_ops: 1_000,
            total_dealloc_ops: 900,
            total_alloc_bytes: 2_097_152,
            total_dealloc_bytes: 1_048_576,
        });
        let (trace_tx, _keepalive) = new_trace_channel();

        let server =
            RunningServer::spawn(config, arena, alloc_fn, workload.handle().clone(), trace_tx)
                .await
                .expect("spawn running server");

        Self {
            server,
            _workload_rt: workload,
        }
    }

    fn ws_url(&self) -> String {
        format!("ws://{}/ws", self.server.local_addr)
    }

    async fn shutdown(self) {
        self.server.shutdown().await;
        // Drop workload runtime off the async runtime thread cleanly.
        let rt = self._workload_rt;
        let _ = tokio::task::spawn_blocking(move || drop(rt)).await;
    }
}

async fn connect_ws(url: &str, xff: Option<&str>) -> Result<TestWs, Box<WsError>> {
    let mut req = url.into_client_request().expect("valid ws request");
    if let Some(ip) = xff {
        req.headers_mut().insert(
            "x-forwarded-for",
            HeaderValue::from_str(ip).expect("valid header"),
        );
    }
    let (stream, _resp) = tokio_tungstenite::connect_async(req)
        .await
        .map_err(Box::new)?;
    Ok(stream)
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

async fn recv_server_env(ws: &mut TestWs, timeout: Duration) -> ServerEnvelope {
    let deadline = Instant::now() + timeout;
    loop {
        let rem = deadline.saturating_duration_since(Instant::now());
        assert!(!rem.is_zero(), "timed out waiting for server envelope");
        let item = tokio::time::timeout(rem, ws.next())
            .await
            .expect("recv timeout")
            .expect("stream open")
            .expect("ws frame ok");
        match item {
            WsMessage::Text(txt) => {
                let env: ServerEnvelope =
                    serde_json::from_str(txt.as_ref()).expect("valid server envelope json");
                validate_server_envelope(&env).expect("every server frame must pass schema check");
                return env;
            }
            WsMessage::Ping(payload) => {
                let _ = ws.send(WsMessage::Pong(payload)).await;
            }
            WsMessage::Pong(_) => {}
            other => panic!("unexpected ws message: {other:?}"),
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn oracle_2_connection_caps_and_slot_release() {
    let cfg = ServerConfig {
        max_viewers: 6,
        max_connections_per_ip: 5,
        ..ServerConfig::default()
    };
    let harness = TestHarness::start(cfg).await;
    let url = harness.ws_url();

    // Open 5 connections from the same forwarded IP.
    let mut same_ip = Vec::new();
    for _ in 0..5 {
        let ws = connect_ws(&url, Some("198.51.100.10"))
            .await
            .expect("within per-ip cap");
        same_ip.push(ws);
    }

    // 6th connection from the same IP is rejected with HTTP 429 before WS upgrade.
    match connect_ws(&url, Some("198.51.100.10")).await {
        Err(err) => match *err {
            WsError::Http(resp) => assert_eq!(resp.status(), StatusCode::TOO_MANY_REQUESTS),
            other => panic!("expected HTTP 429, got {other:?}"),
        },
        other => panic!("expected HTTP 429, got {other:?}"),
    }

    // 6th global connection from a distinct IP succeeds.
    let ws6 = connect_ws(&url, Some("198.51.100.11"))
        .await
        .expect("6th global viewer");

    // 7th global connection from another IP is rejected with HTTP 503.
    match connect_ws(&url, Some("198.51.100.12")).await {
        Err(err) => match *err {
            WsError::Http(resp) => assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE),
            other => panic!("expected HTTP 503, got {other:?}"),
        },
        other => panic!("expected HTTP 503, got {other:?}"),
    }

    // Closing one connection frees the slot immediately.
    drop(ws6);
    tokio::time::sleep(Duration::from_millis(80)).await;
    let ws_after = connect_ws(&url, Some("198.51.100.12"))
        .await
        .expect("slot released after close");
    drop(ws_after);
    drop(same_ip);

    harness.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn oracle_5_and_6_ws_disconnect_and_cancel_behavior() {
    let cfg = ServerConfig {
        runner: RunnerConfig {
            max_worker_threads: 1,
            hard_timeout_ms: 5_000,
            progress_interval_ms: 100,
            ..RunnerConfig::default()
        },
        ..ServerConfig::default()
    };
    let harness = TestHarness::start(cfg).await;
    let url = harness.ws_url();

    let mut owner_active = connect_ws(&url, Some("198.51.100.21")).await.expect("a");
    let mut owner_queued = connect_ws(&url, Some("198.51.100.22")).await.expect("b");
    let mut spectator = connect_ws(&url, Some("198.51.100.23")).await.expect("c");

    // Drain initial QueueStatus frames.
    let _ = recv_server_env(&mut owner_active, Duration::from_secs(2)).await;
    let _ = recv_server_env(&mut owner_queued, Duration::from_secs(2)).await;
    let _ = recv_server_env(&mut spectator, Duration::from_secs(2)).await;

    // Submit active job (500 ms) from owner_active.
    send_client_msg(
        &mut owner_active,
        ClientMessage::SubmitLoadJob(LoadJobRequest {
            mode: LoadBenchmarkMode::ContentionLockFree,
            concurrency: 1,
            duration_ms: 500,
            payload_bytes: 256,
        }),
    )
    .await;

    let active_job_id = loop {
        let env = recv_server_env(&mut owner_active, Duration::from_secs(2)).await;
        if let ServerMessage::JobAccepted {
            job_id,
            queue_position: 0,
        } = env.msg
        {
            break job_id;
        }
    };

    // Submit queued job from owner_queued.
    send_client_msg(
        &mut owner_queued,
        ClientMessage::SubmitLoadJob(LoadJobRequest {
            mode: LoadBenchmarkMode::SerializationRkyv,
            concurrency: 1,
            duration_ms: 500,
            payload_bytes: 256,
        }),
    )
    .await;

    let queued_job_id = loop {
        let env = recv_server_env(&mut owner_queued, Duration::from_secs(2)).await;
        if let ServerMessage::JobAccepted {
            job_id,
            queue_position: 1,
        } = env.msg
        {
            break job_id;
        }
    };

    // Spectator trying to cancel owner_queued's job gets JobNotCancellable.
    send_client_msg(
        &mut spectator,
        ClientMessage::CancelQueuedJob {
            job_id: queued_job_id,
        },
    )
    .await;
    loop {
        let env = recv_server_env(&mut spectator, Duration::from_secs(2)).await;
        if let ServerMessage::JobRejected {
            code: RejectionCode::JobNotCancellable,
            ..
        } = env.msg
        {
            break;
        }
    }

    // Disconnect BOTH owner_queued (its queued job must be cancelled) AND owner_active
    // (its active job must finish normally for the remaining spectator!).
    drop(owner_queued);
    drop(owner_active);

    // Spectator must receive LoadCompleted for active_job_id, and queued_job_id must NOT run.
    let mut saw_active_completed = false;
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        let env = recv_server_env(&mut spectator, Duration::from_secs(2)).await;
        if let ServerMessage::LoadCompleted(summary) = env.msg {
            assert_eq!(summary.job_id, active_job_id);
            assert_eq!(summary.terminated_reason, RunTerminationReason::Completed);
            saw_active_completed = true;
            break;
        }
    }
    assert!(saw_active_completed, "spectator must receive LoadCompleted");

    // Verify queue is now idle (queued_job_id was cancelled when owner_queued disconnected).
    tokio::time::sleep(Duration::from_millis(120)).await;
    let (_, queued_count, active_now) = harness.server.hub().health_summary();
    assert_eq!(queued_count, 0);
    assert_eq!(active_now, None);

    drop(spectator);
    harness.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn oracle_7_dual_runtime_control_plane_isolation() {
    let cfg = ServerConfig {
        telemetry_interval_ms: 100,
        runner: RunnerConfig {
            max_worker_threads: 2,
            hard_timeout_ms: 5_000,
            progress_interval_ms: 150,
            ..RunnerConfig::default()
        },
        ..ServerConfig::default()
    };
    let harness = TestHarness::start(cfg).await;
    let url = harness.ws_url();

    let mut runner_ws = connect_ws(&url, Some("198.51.100.31")).await.expect("r");
    let mut spectator = connect_ws(&url, Some("198.51.100.32")).await.expect("s");

    // Start a 1_000 ms ContentionMutex job requesting concurrency=64 (clamped downstream).
    send_client_msg(
        &mut runner_ws,
        ClientMessage::SubmitLoadJob(LoadJobRequest {
            mode: LoadBenchmarkMode::ContentionMutex,
            concurrency: 64,
            duration_ms: 1_000,
            payload_bytes: 512,
        }),
    )
    .await;

    let mut last_seq = 0u64;
    let mut telemetry_times: Vec<Instant> = Vec::new();
    let mut saw_progress = false;
    let mut saw_completed = false;
    let mut ping_sent_at: Option<Instant> = None;
    let mut pong_rtt: Option<Duration> = None;

    let overall_deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < overall_deadline && !saw_completed {
        let env = recv_server_env(&mut spectator, Duration::from_secs(2)).await;
        assert!(env.seq > last_seq, "server seq must strictly increase");
        last_seq = env.seq;

        match env.msg {
            ServerMessage::TelemetryTick(_) => {
                telemetry_times.push(Instant::now());
                if ping_sent_at.is_none() && telemetry_times.len() >= 2 {
                    ping_sent_at = Some(Instant::now());
                    send_client_msg(
                        &mut spectator,
                        ClientMessage::Ping {
                            client_ts_ms: 12345,
                        },
                    )
                    .await;
                }
            }
            ServerMessage::Pong { client_ts_ms, .. } => {
                assert_eq!(client_ts_ms, 12345);
                if let Some(sent) = ping_sent_at {
                    pong_rtt = Some(sent.elapsed());
                }
            }
            ServerMessage::LoadProgress(tick) => {
                assert!(tick.total_ops > 0);
                saw_progress = true;
            }
            ServerMessage::LoadCompleted(summary) => {
                assert_eq!(summary.mode, LoadBenchmarkMode::ContentionMutex);
                assert!(summary.total_ops > 0);
                assert_eq!(summary.terminated_reason, RunTerminationReason::Completed);
                saw_completed = true;
            }
            _ => {}
        }
    }

    assert!(saw_completed, "must receive LoadCompleted");
    assert!(saw_progress, "must receive at least one LoadProgress tick");
    assert!(
        telemetry_times.len() >= 5,
        "expected >= 5 telemetry ticks during 1s run, got {}",
        telemetry_times.len()
    );
    let max_gap = telemetry_times
        .windows(2)
        .map(|w| w[1].saturating_duration_since(w[0]))
        .max()
        .unwrap_or(Duration::ZERO);
    assert!(
        max_gap <= Duration::from_millis(350),
        "control-plane telemetry stalled: max gap {max_gap:?}"
    );
    let rtt = pong_rtt.expect("must receive Pong during heavy load");
    assert!(
        rtt < Duration::from_millis(200),
        "control-plane Ping->Pong RTT too high under load: {rtt:?}"
    );

    drop(runner_ws);
    drop(spectator);
    harness.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn oracle_8_hard_timeout_watchdog_clamps_run() {
    let cfg = ServerConfig {
        runner: RunnerConfig {
            max_worker_threads: 2,
            hard_timeout_ms: 250,
            progress_interval_ms: 50,
            ..RunnerConfig::default()
        },
        ..ServerConfig::default()
    };
    let harness = TestHarness::start(cfg).await;
    let url = harness.ws_url();

    let mut ws = connect_ws(&url, Some("198.51.100.41")).await.expect("ws");
    let started = Instant::now();
    send_client_msg(
        &mut ws,
        ClientMessage::SubmitLoadJob(LoadJobRequest {
            mode: LoadBenchmarkMode::SerializationJson,
            concurrency: 2,
            duration_ms: 5_000,
            payload_bytes: 256,
        }),
    )
    .await;

    let summary = loop {
        let env = recv_server_env(&mut ws, Duration::from_secs(2)).await;
        if let ServerMessage::LoadCompleted(s) = env.msg {
            break s;
        }
    };

    assert!(
        started.elapsed() < Duration::from_millis(1_000),
        "hard timeout took too long: {:?}",
        started.elapsed()
    );
    assert_eq!(
        summary.terminated_reason,
        RunTerminationReason::TimeoutClamped
    );
    assert!(summary.total_ops > 0);

    drop(ws);
    harness.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn oracle_9_slow_unresponsive_viewer_disconnected_without_affecting_healthy_viewer() {
    let cfg = ServerConfig {
        telemetry_interval_ms: 50,
        slow_viewer_timeout_ms: 400,
        ..ServerConfig::default()
    };
    let harness = TestHarness::start(cfg).await;
    let url = harness.ws_url();

    // Unresponsive client connects and intentionally NEVER reads or replies to WS Ping.
    let _stalled_ws = connect_ws(&url, Some("198.51.100.51"))
        .await
        .expect("stalled");
    let mut healthy_ws = connect_ws(&url, Some("198.51.100.52"))
        .await
        .expect("healthy");

    assert_eq!(harness.server.hub().health_summary().0, 2);

    // Keep healthy client actively reading while waiting for server to drop the stalled client.
    let started = Instant::now();
    let mut healthy_ticks = 0u32;
    let mut stalled_dropped = false;
    while started.elapsed() < Duration::from_millis(1_500) {
        let env = recv_server_env(&mut healthy_ws, Duration::from_millis(500)).await;
        if matches!(env.msg, ServerMessage::TelemetryTick(_)) {
            healthy_ticks += 1;
        }
        if harness.server.hub().health_summary().0 == 1 {
            stalled_dropped = true;
            break;
        }
    }

    assert!(
        stalled_dropped,
        "unresponsive viewer was not disconnected within 1.5s (peers={})",
        harness.server.hub().health_summary().0
    );
    assert!(
        healthy_ticks >= 3,
        "healthy viewer must keep receiving ticks"
    );

    drop(healthy_ws);
    harness.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn oracle_10_hostile_ingress_and_graceful_shutdown() {
    let cfg = ServerConfig {
        runner: RunnerConfig {
            max_worker_threads: 1,
            hard_timeout_ms: 5_000,
            progress_interval_ms: 100,
            ..RunnerConfig::default()
        },
        ..ServerConfig::default()
    };
    let harness = TestHarness::start(cfg).await;
    let url = harness.ws_url();

    // 1. Oversized frame (> 16 KiB) must be rejected/closed by server without crashing server.
    let mut oversized_ws = connect_ws(&url, Some("198.51.100.61"))
        .await
        .expect("oversized");
    let _ = recv_server_env(&mut oversized_ws, Duration::from_secs(1)).await;
    let big = "a".repeat(MAX_CLIENT_FRAME_BYTES + 64);
    let _ = oversized_ws.send(WsMessage::Text(big.into())).await;
    let mut oversized_rejected = false;
    let oversize_deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < oversize_deadline {
        match tokio::time::timeout(Duration::from_millis(400), oversized_ws.next()).await {
            Ok(Some(Ok(WsMessage::Close(_)))) | Ok(None) | Ok(Some(Err(_))) => {
                oversized_rejected = true;
                break;
            }
            Ok(Some(Ok(WsMessage::Text(txt)))) => {
                let env: ServerEnvelope = serde_json::from_str(txt.as_ref()).expect("json");
                validate_server_envelope(&env).expect("valid envelope");
                if matches!(
                    env.msg,
                    ServerMessage::ServerError(ref f) if f.code == ErrorCode::FrameTooLarge
                ) {
                    oversized_rejected = true;
                    break;
                }
            }
            _ => {}
        }
    }
    assert!(
        oversized_rejected,
        "server must reject or close oversized (> 16 KiB) WebSocket frames"
    );
    drop(oversized_ws);

    // 2. Five consecutive protocol errors produce structured ServerError frames and close socket.
    let mut hostile_ws = connect_ws(&url, Some("198.51.100.62"))
        .await
        .expect("hostile");
    let _ = recv_server_env(&mut hostile_ws, Duration::from_secs(1)).await; // initial QueueStatus

    // Invalid UTF-8 binary frame
    hostile_ws
        .send(WsMessage::Binary(vec![0xFF, 0xFE, 0xFD].into()))
        .await
        .expect("send invalid utf8");
    // Wrong protocol version
    hostile_ws
        .send(WsMessage::Text(
            r#"{"v":2,"msg":{"type":"ping","payload":{"client_ts_ms":1}}}"#.into(),
        ))
        .await
        .expect("send bad version");
    // Unknown extra field
    hostile_ws
        .send(WsMessage::Text(
            r#"{"v":1,"extra":true,"msg":{"type":"ping","payload":{"client_ts_ms":1}}}"#.into(),
        ))
        .await
        .expect("send unknown field");
    // Out-of-bounds concurrency (65 > 64)
    hostile_ws
        .send(WsMessage::Text(
            r#"{"v":1,"msg":{"type":"submit_load_job","payload":{"mode":"contention_mutex","concurrency":65,"duration_ms":500,"payload_bytes":256}}}"#.into(),
        ))
        .await
        .expect("send oob");
    // 5th bad frame triggers disconnect
    hostile_ws
        .send(WsMessage::Text("not json at all".into()))
        .await
        .expect("send malformed");

    let mut error_codes = Vec::new();
    let mut closed = false;
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        match tokio::time::timeout(Duration::from_millis(500), hostile_ws.next()).await {
            Ok(Some(Ok(WsMessage::Text(txt)))) => {
                let env: ServerEnvelope = serde_json::from_str(txt.as_ref()).expect("json");
                validate_server_envelope(&env).expect("valid error envelope");
                if let ServerMessage::ServerError(err_frame) = env.msg {
                    error_codes.push(err_frame.code);
                }
            }
            Ok(Some(Ok(WsMessage::Close(_)))) | Ok(None) | Ok(Some(Err(_))) => {
                closed = true;
                break;
            }
            _ => {}
        }
    }
    assert!(
        error_codes.contains(&ErrorCode::UnsupportedVersion),
        "expected UnsupportedVersion in {error_codes:?}"
    );
    assert!(
        error_codes.contains(&ErrorCode::MalformedJson),
        "expected MalformedJson in {error_codes:?}"
    );
    assert!(
        error_codes.contains(&ErrorCode::OutOfBounds),
        "expected OutOfBounds in {error_codes:?}"
    );
    assert!(
        closed,
        "hostile client should be closed after 5 protocol errors"
    );

    // 3. Start a 5_000 ms run and immediately call graceful shutdown -> must finish quickly (< 1s).
    let mut ws = connect_ws(&url, Some("198.51.100.63")).await.expect("ws");
    send_client_msg(
        &mut ws,
        ClientMessage::SubmitLoadJob(LoadJobRequest {
            mode: LoadBenchmarkMode::ContentionMutex,
            concurrency: 1,
            duration_ms: 5_000,
            payload_bytes: 256,
        }),
    )
    .await;
    loop {
        let env = recv_server_env(&mut ws, Duration::from_secs(2)).await;
        if matches!(
            env.msg,
            ServerMessage::JobAccepted {
                queue_position: 0,
                ..
            }
        ) {
            break;
        }
    }

    let shutdown_start = Instant::now();
    harness.shutdown().await;
    assert!(
        shutdown_start.elapsed() < Duration::from_secs(1),
        "graceful shutdown must cancel active 5s job promptly (took {:?})",
        shutdown_start.elapsed()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn redteam_half_duplex_ping_flooder_still_disconnected_as_slow_consumer() {
    let cfg = ServerConfig {
        telemetry_interval_ms: 50,
        slow_viewer_timeout_ms: 400,
        ..ServerConfig::default()
    };
    let harness = TestHarness::start(cfg).await;
    let url = harness.ws_url();

    let (mut flood_sink, _flood_stream_ignored) = connect_ws(&url, Some("198.51.100.71"))
        .await
        .expect("flooder")
        .split();
    let mut healthy_ws = connect_ws(&url, Some("198.51.100.72"))
        .await
        .expect("healthy");

    // Hostile client keeps writing JSON Ping frames every 40 ms while NEVER reading outbound frames.
    let flooder_task = tokio::spawn(async move {
        let ping_json = serde_json::to_string(&ClientEnvelope {
            v: PROTOCOL_VERSION,
            msg: ClientMessage::Ping { client_ts_ms: 1 },
        })
        .expect("ping json");
        for _ in 0..40 {
            if flood_sink
                .send(WsMessage::Text(ping_json.clone().into()))
                .await
                .is_err()
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
    });

    let started = Instant::now();
    let mut flooder_dropped = false;
    while started.elapsed() < Duration::from_millis(1_500) {
        let _ = recv_server_env(&mut healthy_ws, Duration::from_millis(400)).await;
        if harness.server.hub().health_summary().0 == 1 {
            flooder_dropped = true;
            break;
        }
    }

    assert!(
        flooder_dropped,
        "half-duplex Ping flooder that never reads must still be disconnected (peers={})",
        harness.server.hub().health_summary().0
    );

    flooder_task.abort();
    drop(healthy_ws);
    harness.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn redteam_http_healthz_ws_cancel_happy_path_and_trace_streaming() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let cfg = ServerConfig {
        runner: RunnerConfig {
            max_worker_threads: 1,
            hard_timeout_ms: 5_000,
            progress_interval_ms: 100,
            ..RunnerConfig::default()
        },
        ..ServerConfig::default()
    };
    let harness = TestHarness::start(cfg).await;
    let addr = harness.server.local_addr;
    let url = harness.ws_url();

    // 1. Verify GET / and GET /healthz HTTP responses directly over TCP.
    let mut tcp = TcpStream::connect(addr).await.expect("tcp connect");
    tcp.write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .await
        .expect("write healthz");
    let mut raw_resp = String::new();
    tcp.read_to_string(&mut raw_resp)
        .await
        .expect("read healthz");
    assert!(raw_resp.starts_with("HTTP/1.1 200 OK"), "resp={raw_resp}");
    assert!(raw_resp.contains("\"status\":\"ok\""));
    assert!(raw_resp.contains("\"protocol_version\":1"));

    let mut tcp_root = TcpStream::connect(addr).await.expect("tcp root");
    tcp_root
        .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .await
        .expect("write root");
    let mut root_resp = String::new();
    tcp_root
        .read_to_string(&mut root_resp)
        .await
        .expect("read root");
    assert!(root_resp.starts_with("HTTP/1.1 200 OK"));
    assert!(root_resp.contains("izenberk"));

    let mut tcp_lab = TcpStream::connect(addr).await.expect("tcp lab");
    tcp_lab
        .write_all(b"GET /lab HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .await
        .expect("write lab");
    let mut lab_resp = String::new();
    tcp_lab
        .read_to_string(&mut lab_resp)
        .await
        .expect("read lab");
    assert!(lab_resp.starts_with("HTTP/1.1 200 OK"));
    assert!(lab_resp.contains("MISSION CONTROL"));

    // 2. Verify CancelQueuedJob happy path broadcasts shifted QueueStatus to spectator.
    let mut active_owner = connect_ws(&url, Some("198.51.100.81")).await.expect("a");
    let mut queued_owner = connect_ws(&url, Some("198.51.100.82")).await.expect("b");
    let mut queued_second = connect_ws(&url, Some("198.51.100.83")).await.expect("c");
    let _ = recv_server_env(&mut active_owner, Duration::from_secs(1)).await;
    let _ = recv_server_env(&mut queued_owner, Duration::from_secs(1)).await;
    let _ = recv_server_env(&mut queued_second, Duration::from_secs(1)).await;

    send_client_msg(
        &mut active_owner,
        ClientMessage::SubmitLoadJob(LoadJobRequest {
            mode: LoadBenchmarkMode::ContentionLockFree,
            concurrency: 1,
            duration_ms: 800,
            payload_bytes: 256,
        }),
    )
    .await;
    loop {
        let env = recv_server_env(&mut active_owner, Duration::from_secs(2)).await;
        if matches!(
            env.msg,
            ServerMessage::JobAccepted {
                queue_position: 0,
                ..
            }
        ) {
            break;
        }
    }

    send_client_msg(
        &mut queued_owner,
        ClientMessage::SubmitLoadJob(LoadJobRequest {
            mode: LoadBenchmarkMode::SerializationRkyv,
            concurrency: 1,
            duration_ms: 250,
            payload_bytes: 256,
        }),
    )
    .await;
    let q1_id = loop {
        let env = recv_server_env(&mut queued_owner, Duration::from_secs(2)).await;
        if let ServerMessage::JobAccepted {
            job_id,
            queue_position: 1,
        } = env.msg
        {
            break job_id;
        }
    };

    send_client_msg(
        &mut queued_second,
        ClientMessage::SubmitLoadJob(LoadJobRequest {
            mode: LoadBenchmarkMode::SerializationRkyv,
            concurrency: 1,
            duration_ms: 250,
            payload_bytes: 256,
        }),
    )
    .await;
    let q2_id = loop {
        let env = recv_server_env(&mut queued_second, Duration::from_secs(2)).await;
        if let ServerMessage::JobAccepted {
            job_id,
            queue_position: 2,
        } = env.msg
        {
            break job_id;
        }
    };

    // queued_owner cancels q1_id -> receives JobCancelled, queued_second shifts to position 1!
    send_client_msg(
        &mut queued_owner,
        ClientMessage::CancelQueuedJob { job_id: q1_id },
    )
    .await;
    loop {
        let env = recv_server_env(&mut queued_owner, Duration::from_secs(2)).await;
        if matches!(env.msg, ServerMessage::JobCancelled { job_id } if job_id == q1_id) {
            break;
        }
    }
    loop {
        let env = recv_server_env(&mut queued_second, Duration::from_secs(2)).await;
        if let ServerMessage::QueueStatus(qs) = env.msg
            && qs.your_job_id == Some(q2_id)
            && qs.your_position == Some(1)
            && qs.queued_count == 1
        {
            break;
        }
    }

    drop(active_owner);
    drop(queued_owner);
    drop(queued_second);
    harness.shutdown().await;
}

#[test]
fn redteam_real_dual_runtime_control_and_workload_execution() {
    let cfg = ServerConfig {
        bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
        runner: RunnerConfig {
            max_worker_threads: 1,
            hard_timeout_ms: 5_000,
            progress_interval_ms: 100,
            ..RunnerConfig::default()
        },
        ..ServerConfig::default()
    };

    let runtimes = DualRuntime::build(&cfg).expect("build real DualRuntime");
    let workload_handle = runtimes.workload.handle().clone();
    let arena = Arc::new(LoadArena::new().expect("arena"));
    let alloc_fn: AllocSnapshotFn = Arc::new(AllocSnapshot::default);
    let (trace_tx, _keepalive) = new_trace_channel();
    let trace_sender = trace_tx.clone();

    runtimes.control.block_on(async move {
        let server = RunningServer::spawn(cfg, arena, alloc_fn, workload_handle, trace_tx)
            .await
            .expect("spawn on real rt-control");
        let url = format!("ws://{}/ws", server.local_addr);
        let mut ws = connect_ws(&url, Some("198.51.100.91")).await.expect("ws");
        let _ = recv_server_env(&mut ws, Duration::from_secs(1)).await;

        let _ = trace_sender.send(protocol_schema::TraceLogEvent {
            ts_us: 42_000,
            level: protocol_schema::TraceLevel::Info,
            target: String::from("server_control::test"),
            message: String::from("dual-runtime trace check"),
        });

        let mut saw_trace = false;
        send_client_msg(
            &mut ws,
            ClientMessage::SubmitLoadJob(LoadJobRequest {
                mode: LoadBenchmarkMode::SerializationRkyv,
                concurrency: 1,
                duration_ms: 250,
                payload_bytes: 256,
            }),
        )
        .await;

        let summary = loop {
            let env = recv_server_env(&mut ws, Duration::from_secs(3)).await;
            match env.msg {
                ServerMessage::TraceEvent(ev) if ev.message == "dual-runtime trace check" => {
                    saw_trace = true;
                }
                ServerMessage::LoadCompleted(s) => break s,
                _ => {}
            }
        };
        assert!(saw_trace, "spectator must receive live TraceEvent over WS");
        assert_eq!(summary.terminated_reason, RunTerminationReason::Completed);
        assert!(summary.total_ops > 0);

        drop(ws);
        server.shutdown().await;
    });
}

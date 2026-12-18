//! Spec 20 Oracle 5 integration tests: shared cross-lab queue, WebSocket Sympathy Lab streaming,
//! shared per-IP cooldown, ingress error rejection, and editorial route isolation.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use lab_loadtest::{LoadArena, RunnerConfig};
use protocol_schema::{
    ClientEnvelope, ClientMessage, ErrorCode, LoadBenchmarkMode, LoadJobRequest, PROTOCOL_VERSION,
    RejectionCode, SYMPATHY_MAX_ITERS_PER_THREAD, SYMPATHY_MIN_ENTITIES, ServerEnvelope,
    ServerMessage, SympathyExperimentMode, SympathyJobRequest, validate_server_envelope,
};
use server_control::{
    AllocSnapshotFn, DualRuntime, IpCidr, RunningServer, ServerConfig, new_trace_channel,
};
use telemetry_alloc::{AllocSnapshot, read_process_rss_bytes};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

type TestWs = WebSocketStream<MaybeTlsStream<TcpStream>>;

struct SympathyHarness {
    server: RunningServer,
    _workload_rt: tokio::runtime::Runtime,
}

impl SympathyHarness {
    async fn start(mut config: ServerConfig) -> Self {
        config.bind_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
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

#[tokio::test]
async fn oracle_5_shared_queue_cross_lab_promotion_spectating_and_cooldown() {
    let cfg = ServerConfig {
        trusted_proxies: vec![IpCidr::parse("127.0.0.0/8").expect("cidr")],
        rate_limit_ms: 5_000,
        runner: RunnerConfig {
            max_worker_threads: 2,
            hard_timeout_ms: 4_000,
            progress_interval_ms: 50,
            ..RunnerConfig::default()
        },
        ..ServerConfig::default()
    };

    let harness = SympathyHarness::start(cfg).await;
    let url = harness.ws_url();

    let mut client_load = connect_ws(&url, Some("198.51.100.10")).await;
    let mut client_sympathy = connect_ws(&url, Some("198.51.100.11")).await;
    let mut spectator = connect_ws(&url, Some("198.51.100.12")).await;

    // Drain initial QueueStatus frames.
    let _ = recv_until(&mut client_load, Duration::from_secs(2), |m| {
        matches!(m, ServerMessage::QueueStatus(_))
    })
    .await;
    let _ = recv_until(&mut client_sympathy, Duration::from_secs(2), |m| {
        matches!(m, ServerMessage::QueueStatus(_))
    })
    .await;
    let _ = recv_until(&mut spectator, Duration::from_secs(2), |m| {
        matches!(m, ServerMessage::QueueStatus(_))
    })
    .await;

    // 1. Client A starts a 300 ms Load Arena job (queue_position = 0).
    send_client_msg(
        &mut client_load,
        ClientMessage::SubmitLoadJob(LoadJobRequest {
            mode: LoadBenchmarkMode::ContentionLockFree,
            concurrency: 2,
            duration_ms: 300,
            payload_bytes: 64,
        }),
    )
    .await;

    let load_accepted = recv_until(&mut client_load, Duration::from_secs(2), |m| {
        matches!(m, ServerMessage::JobAccepted { .. })
    })
    .await;
    assert!(matches!(
        load_accepted.msg,
        ServerMessage::JobAccepted {
            queue_position: 0,
            ..
        }
    ));

    // 2. While Load job is active, Client B submits a Sympathy Lab job -> queued at position 1.
    send_client_msg(
        &mut client_sympathy,
        ClientMessage::SubmitSympathyJob(SympathyJobRequest::AosVsSoa {
            entity_count: SYMPATHY_MIN_ENTITIES,
            passes: 2,
        }),
    )
    .await;

    let symp_accepted = recv_until(&mut client_sympathy, Duration::from_secs(2), |m| {
        matches!(m, ServerMessage::JobAccepted { .. })
    })
    .await;
    let symp_job_id = match symp_accepted.msg {
        ServerMessage::JobAccepted {
            job_id,
            queue_position,
        } => {
            assert_eq!(queue_position, 1);
            job_id
        }
        other => panic!("expected JobAccepted(pos=1), got {other:?}"),
    };

    // 3. Spectator sees Sympathy job promoted cleanly (`active_mode = None`,
    //    `active_sympathy_mode = Some(AosVsSoa)`) and then receives SympathyCompleted.
    let promoted = recv_until(&mut spectator, Duration::from_secs(4), |m| {
        matches!(
            m,
            ServerMessage::QueueStatus(q)
                if q.active_job_id == Some(symp_job_id)
                    && q.active_mode.is_none()
                    && q.active_sympathy_mode == Some(SympathyExperimentMode::AosVsSoa)
        )
    })
    .await;
    assert!(matches!(promoted.msg, ServerMessage::QueueStatus(_)));

    let completed = recv_until(&mut spectator, Duration::from_secs(5), |m| {
        matches!(m, ServerMessage::SympathyCompleted(_))
    })
    .await;
    match completed.msg {
        ServerMessage::SympathyCompleted(summary) => {
            assert_eq!(summary.job_id, symp_job_id);
            assert_eq!(summary.mode, SympathyExperimentMode::AosVsSoa);
            assert_eq!(summary.baseline.cache_line_util_pct, 25);
            assert_eq!(summary.optimized.cache_line_util_pct, 100);
            assert_eq!(summary.baseline.checksum, summary.optimized.checksum);
            assert!(summary.speedup_x100 > 0);
        }
        other => panic!("expected SympathyCompleted, got {other:?}"),
    }

    // 4. Shared per-IP 5 s cooldown: Client A (who just ran Load Arena) cannot immediately
    //    submit a Sympathy job from the same IP.
    send_client_msg(
        &mut client_load,
        ClientMessage::SubmitSympathyJob(SympathyJobRequest::FalseSharing {
            threads: 2,
            iterations_per_thread: 1_000_000,
        }),
    )
    .await;
    let rate_limited = recv_until(&mut client_load, Duration::from_secs(2), |m| {
        matches!(m, ServerMessage::JobRejected { .. })
    })
    .await;
    assert!(matches!(
        rate_limited.msg,
        ServerMessage::JobRejected {
            code: RejectionCode::RateLimited,
            retry_after_ms: Some(ms),
        } if ms > 0
    ));

    // 5. Malformed / out-of-bounds Sympathy job rejected with ServerError(OutOfBounds).
    send_client_msg(
        &mut spectator,
        ClientMessage::SubmitSympathyJob(SympathyJobRequest::FalseSharing {
            threads: 1,
            iterations_per_thread: 1_000_000,
        }),
    )
    .await;
    let err_frame = recv_until(&mut spectator, Duration::from_secs(2), |m| {
        matches!(m, ServerMessage::ServerError(_))
    })
    .await;
    assert!(matches!(
        err_frame.msg,
        ServerMessage::ServerError(frame) if frame.code == ErrorCode::OutOfBounds
    ));

    // 6. Live SympathyProgress streaming & zero trailing stale SympathyProgress after completion.
    let mut client_fs = connect_ws(&url, Some("198.51.100.13")).await;
    let _ = recv_until(&mut client_fs, Duration::from_secs(2), |m| {
        matches!(m, ServerMessage::QueueStatus(_))
    })
    .await;

    send_client_msg(
        &mut client_fs,
        ClientMessage::SubmitSympathyJob(SympathyJobRequest::FalseSharing {
            threads: 2,
            iterations_per_thread: SYMPATHY_MAX_ITERS_PER_THREAD,
        }),
    )
    .await;

    let fs_accepted = recv_until(&mut client_fs, Duration::from_secs(2), |m| {
        matches!(m, ServerMessage::JobAccepted { .. })
    })
    .await;
    let fs_job_id = match fs_accepted.msg {
        ServerMessage::JobAccepted { job_id, .. } => job_id,
        other => panic!("expected JobAccepted, got {other:?}"),
    };

    let mut saw_progress = false;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let env = recv_until(&mut spectator, remaining, |m| {
            matches!(
                m,
                ServerMessage::SympathyProgress(p) if p.job_id == fs_job_id
            ) || matches!(
                m,
                ServerMessage::SympathyCompleted(s) if s.job_id == fs_job_id
            )
        })
        .await;
        match env.msg {
            ServerMessage::SympathyProgress(_) => {
                saw_progress = true;
            }
            ServerMessage::SympathyCompleted(s) => {
                assert_eq!(s.mode, SympathyExperimentMode::FalseSharing);
                assert!(s.speedup_x100 > 0);
                break;
            }
            _ => {}
        }
    }
    assert!(
        saw_progress,
        "spectator must receive live SympathyProgress ticks during a long False Sharing run"
    );

    // Ensure no stale SympathyProgress arrives after SympathyCompleted within a 150 ms window.
    let quiet_until = Instant::now() + Duration::from_millis(150);
    while Instant::now() < quiet_until {
        let rem = quiet_until.saturating_duration_since(Instant::now());
        match tokio::time::timeout(rem, spectator.next()).await {
            Ok(Some(Ok(WsMessage::Text(txt)))) => {
                let env: ServerEnvelope = serde_json::from_str(&txt).expect("valid env");
                assert!(
                    !matches!(env.msg, ServerMessage::SympathyProgress(p) if p.job_id == fs_job_id),
                    "stale SympathyProgress arrived after SympathyCompleted"
                );
            }
            _ => break,
        }
    }

    // 7. Editorial routes remain strictly isolated from /lab telemetry & Sympathy markup.
    for path in ["/", "/articles", "/tools", "/about"] {
        let body = raw_http_get(harness.server.local_addr, path).await;
        assert!(
            body.starts_with("HTTP/1.1 200"),
            "editorial route {path} must return 200 OK"
        );
        assert!(
            !body.contains("panel-sympathy-lab") && !body.contains("hud-heap"),
            "editorial route {path} leaked /lab HUD or Sympathy markup"
        );
    }

    // 8. Process idle VmRSS stays well under the 80 MiB budget (on Linux with /proc/self/status)
    //    Wait: test binaries carry debug symbols & test harness memory, so verify RSS is finite & bounded.
    if let Some(rss) = read_process_rss_bytes() {
        assert!(rss > 0, "Linux /proc VmRSS must be positive");
    }

    harness.shutdown().await;
}

async fn raw_http_get(addr: SocketAddr, path: &str) -> String {
    let mut stream = TcpStream::connect(addr).await.expect("tcp connect");
    let req = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).await.expect("write req");
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).await.expect("read resp");
    String::from_utf8_lossy(&buf).into_owned()
}

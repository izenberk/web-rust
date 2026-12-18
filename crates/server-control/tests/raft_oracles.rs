//! Spec 22 Oracle 9 integration tests: dedicated async Raft Consensus lane on `rt-workload`,
//! zero-CPU auto-pause when 0 viewers are connected, initial ArcSwap RaftSnapshot, live spectator
//! broadcast on chaos actions, private isolated deterministic seed replay, per-IP rate limiting,
//! independence from active 5 s CPU benchmarks, and editorial route isolation.

use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use lab_loadtest::{LoadArena, RunnerConfig};
use protocol_schema::{
    ClientEnvelope, ClientMessage, LoadBenchmarkMode, LoadJobRequest, PROTOCOL_VERSION,
    RAFT_DEFAULT_SEED, RaftChaosAction, RaftReplayRequest, RaftResetRequest, RaftScenarioPreset,
    RejectionCode, ServerEnvelope, ServerMessage, validate_server_envelope,
};
use server_control::{
    AllocSnapshotFn, DualRuntime, IpCidr, MAX_RATE_LIMIT_ENTRIES, RaftLimitKind, RaftRateLimiter,
    RunningServer, ServerConfig, new_trace_channel,
};
use telemetry_alloc::AllocSnapshot;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

type TestWs = WebSocketStream<MaybeTlsStream<TcpStream>>;

struct RaftHarness {
    server: RunningServer,
    wal_dir: std::path::PathBuf,
    _workload_rt: tokio::runtime::Runtime,
}

impl RaftHarness {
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
    panic!("timed out waiting for matching WS frame");
}

async fn http_get(addr: SocketAddr, path: &str) -> String {
    let mut stream = TcpStream::connect(addr).await.expect("tcp connect");
    let req = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).await.expect("write req");
    let mut resp = Vec::new();
    stream.read_to_end(&mut resp).await.expect("read resp");
    String::from_utf8_lossy(&resp).into_owned()
}

#[tokio::test]
async fn oracle_9_raft_auto_pause_broadcast_private_replay_and_rate_limit() {
    let config = ServerConfig {
        trusted_proxies: vec![IpCidr::parse("127.0.0.1/32").expect("cidr")],
        ..ServerConfig::default()
    };
    let harness = RaftHarness::start(config).await;

    // 1. With 0 viewers connected, Raft worker must remain idle-paused (tick_ms does not advance).
    let tick_idle_0 = harness.server.hub().latest_raft_snapshot().tick_ms;
    tokio::time::sleep(Duration::from_millis(250)).await;
    let tick_idle_1 = harness.server.hub().latest_raft_snapshot().tick_ms;
    assert_eq!(
        tick_idle_0, tick_idle_1,
        "raft cluster must auto-pause with 0 connected viewers"
    );

    // 2. Connect actor + spectator: both immediately receive warmed RaftSnapshot (leader + 2 committed entries).
    let mut actor = connect_ws(&harness.ws_url(), Some("198.51.100.31")).await;
    let mut spectator = connect_ws(&harness.ws_url(), Some("198.51.100.32")).await;

    let init_a = recv_until(&mut actor, Duration::from_secs(2), |m| {
        matches!(m, ServerMessage::RaftSnapshot(_))
    })
    .await;
    let init_snap = match init_a.msg {
        ServerMessage::RaftSnapshot(s) => s,
        _ => unreachable!(),
    };
    assert_eq!(init_snap.seed, RAFT_DEFAULT_SEED);
    assert!(init_snap.current_leader.is_some());
    assert_eq!(init_snap.committed_count, 2);

    let _init_s = recv_until(&mut spectator, Duration::from_secs(2), |m| {
        matches!(m, ServerMessage::RaftSnapshot(_))
    })
    .await;

    // 3. While viewers are connected, tick_ms advances automatically at 10 Hz.
    let ticked = recv_until(
        &mut spectator,
        Duration::from_secs(2),
        |m| matches!(m, ServerMessage::RaftSnapshot(s) if s.tick_ms > init_snap.tick_ms),
    )
    .await;
    assert!(matches!(ticked.msg, ServerMessage::RaftSnapshot(_)));

    // 4. Actor triggers Partition3v2 -> receives RaftActionResult, spectator receives partitioned RaftSnapshot.
    send_client_msg(
        &mut actor,
        ClientMessage::RaftAction(RaftChaosAction::Partition3v2),
    )
    .await;
    let ack = recv_until(&mut actor, Duration::from_secs(2), |m| {
        matches!(m, ServerMessage::RaftActionResult(_))
    })
    .await;
    assert!(matches!(
        ack.msg,
        ServerMessage::RaftActionResult(ref a) if a.action_label.starts_with("partition_3v2")
    ));

    let spec_part = recv_until(
        &mut spectator,
        Duration::from_secs(2),
        |m| matches!(m, ServerMessage::RaftSnapshot(s) if s.partition_active),
    )
    .await;
    assert!(matches!(
        spec_part.msg,
        ServerMessage::RaftSnapshot(s) if s.partition_active
    ));

    // 5. Immediate second RaftAction from same IP within 500 ms cooldown -> RateLimited.
    send_client_msg(
        &mut actor,
        ClientMessage::RaftAction(RaftChaosAction::HealNetwork),
    )
    .await;
    let rl = recv_until(&mut actor, Duration::from_secs(2), |m| {
        matches!(
            m,
            ServerMessage::JobRejected {
                code: RejectionCode::RateLimited,
                ..
            }
        )
    })
    .await;
    assert!(matches!(
        rl.msg,
        ServerMessage::JobRejected {
            code: RejectionCode::RateLimited,
            retry_after_ms: Some(_),
        }
    ));

    // 6. Private isolated deterministic seed replay returns RaftReplayResult ONLY to requester
    //    and leaves the shared live cluster partitioned & untouched.
    send_client_msg(
        &mut actor,
        ClientMessage::RaftReplay(RaftReplayRequest {
            seed: 99_123,
            preset: RaftScenarioPreset::SplitBrainRollback,
            horizon_ms: 3_000,
            schedule: vec![],
        }),
    )
    .await;
    let replay_env = recv_until(&mut actor, Duration::from_secs(2), |m| {
        matches!(m, ServerMessage::RaftReplayResult(_))
    })
    .await;
    match replay_env.msg {
        ServerMessage::RaftReplayResult(out) => {
            assert_eq!(out.seed, 99_123);
            assert!(out.safety_verified);
            assert!(out.rollbacks_count >= 1);
            assert!(out.committed_count >= 2);
        }
        _ => unreachable!(),
    }
    let live_after_replay = harness.server.hub().latest_raft_snapshot();
    assert_eq!(live_after_replay.seed, RAFT_DEFAULT_SEED);
    assert!(live_after_replay.partition_active);

    // 7. Reset shared cluster with new seed broadcasts new seed to spectator.
    send_client_msg(
        &mut spectator,
        ClientMessage::RaftReset(RaftResetRequest { seed: 77_077 }),
    )
    .await;
    let _reset_ack = recv_until(&mut spectator, Duration::from_secs(2), |m| {
        matches!(m, ServerMessage::RaftActionResult(_))
    })
    .await;
    let actor_reset = recv_until(
        &mut actor,
        Duration::from_secs(2),
        |m| matches!(m, ServerMessage::RaftSnapshot(s) if s.seed == 77_077),
    )
    .await;
    assert!(matches!(
        actor_reset.msg,
        ServerMessage::RaftSnapshot(s) if s.seed == 77_077 && !s.partition_active
    ));

    // 8. Disconnect all viewers and confirm Raft worker auto-pauses cleanly.
    let _ = actor.close(None).await;
    let _ = spectator.close(None).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let paused_a = harness.server.hub().latest_raft_snapshot().tick_ms;
    tokio::time::sleep(Duration::from_millis(250)).await;
    let paused_b = harness.server.hub().latest_raft_snapshot().tick_ms;
    assert_eq!(
        paused_a, paused_b,
        "raft worker must stop ticking once all viewers disconnect"
    );

    // 9. Editorial routes remain strictly isolated from Raft / Lab HUD markup.
    for route in ["/", "/articles", "/tools", "/about"] {
        let body = http_get(harness.server.local_addr, route).await;
        assert!(body.starts_with("HTTP/1.1 200"));
        assert!(
            !body.contains("panel-raft-chaos") && !body.contains("hud-bar"),
            "editorial route {route} leaked Lab/Raft markup"
        );
    }

    harness.shutdown().await;
}

#[tokio::test]
async fn oracle_9_raft_lane_independent_of_active_load_benchmark_and_limiter_bounded() {
    let config = ServerConfig {
        trusted_proxies: vec![IpCidr::parse("127.0.0.1/32").expect("cidr")],
        runner: RunnerConfig::default(),
        ..ServerConfig::default()
    };
    let harness = RaftHarness::start(config).await;

    let mut bench_ws = connect_ws(&harness.ws_url(), Some("198.51.100.41")).await;
    let mut raft_ws = connect_ws(&harness.ws_url(), Some("198.51.100.42")).await;

    let _ = recv_until(&mut raft_ws, Duration::from_secs(2), |m| {
        matches!(m, ServerMessage::RaftSnapshot(_))
    })
    .await;

    // Occupy the global 5-second CPU benchmark slot with a 2,500 ms Load Arena job.
    send_client_msg(
        &mut bench_ws,
        ClientMessage::SubmitLoadJob(LoadJobRequest {
            mode: LoadBenchmarkMode::ContentionMutex,
            concurrency: 2,
            duration_ms: 2_500,
            payload_bytes: 256,
        }),
    )
    .await;
    let _accepted = recv_until(&mut bench_ws, Duration::from_secs(2), |m| {
        matches!(m, ServerMessage::JobAccepted { .. })
    })
    .await;

    // Raft action must complete well below 1 second even while the CPU benchmark slot is busy!
    let started = Instant::now();
    send_client_msg(
        &mut raft_ws,
        ClientMessage::RaftAction(RaftChaosAction::Propose {
            command: "live:during-bench".to_owned(),
            target_node: None,
        }),
    )
    .await;
    let ack = recv_until(&mut raft_ws, Duration::from_secs(1), |m| {
        matches!(m, ServerMessage::RaftActionResult(_))
    })
    .await;
    assert!(started.elapsed() < Duration::from_millis(800));
    assert!(matches!(
        ack.msg,
        ServerMessage::RaftActionResult(a) if a.log_index == Some(3)
    ));

    // Verify bounded RaftRateLimiter memory ceiling (<= 4,096 IPs under rotating-IP flood).
    let mut limiter = RaftRateLimiter::default();
    for i in 0..(MAX_RATE_LIMIT_ENTRIES + 250) {
        let ip = IpAddr::V4(Ipv4Addr::from(0x0A00_0000u32 + (i as u32)));
        limiter.record(ip, i as u64, RaftLimitKind::Action);
        assert!(limiter.len() <= MAX_RATE_LIMIT_ENTRIES);
    }

    let _ = bench_ws.close(None).await;
    let _ = raft_ws.close(None).await;
    harness.shutdown().await;
}

#[tokio::test]
async fn redteam_concurrent_same_ip_burst_no_toctou_and_ticks_never_starve_under_replays() {
    let config = ServerConfig {
        trusted_proxies: vec![IpCidr::parse("127.0.0.1/32").expect("cidr")],
        ..ServerConfig::default()
    };
    let harness = RaftHarness::start(config).await;

    // 1. Open 5 concurrent WS connections from the exact same client IP and fire simultaneous
    //    RaftReplay commands: atomic rate-limit check+reserve+record must allow strictly 1.
    let mut conns = Vec::with_capacity(5);
    for _ in 0..5 {
        let mut ws = connect_ws(&harness.ws_url(), Some("198.51.100.77")).await;
        let _ = recv_until(&mut ws, Duration::from_secs(2), |m| {
            matches!(m, ServerMessage::RaftSnapshot(_))
        })
        .await;
        conns.push(ws);
    }

    let send_futs = conns.iter_mut().map(|ws| {
        send_client_msg(
            ws,
            ClientMessage::RaftReplay(RaftReplayRequest {
                seed: 55_055,
                preset: RaftScenarioPreset::LeaderFailover,
                horizon_ms: 2_000,
                schedule: vec![],
            }),
        )
    });
    futures_util::future::join_all(send_futs).await;

    let mut accepted_replays = 0usize;
    let mut rate_limited = 0usize;
    for ws in &mut conns {
        let env = recv_until(ws, Duration::from_secs(2), |m| {
            matches!(
                m,
                ServerMessage::RaftReplayResult(_)
                    | ServerMessage::JobRejected {
                        code: RejectionCode::RateLimited,
                        ..
                    }
            )
        })
        .await;
        match env.msg {
            ServerMessage::RaftReplayResult(_) => accepted_replays += 1,
            ServerMessage::JobRejected {
                code: RejectionCode::RateLimited,
                ..
            } => rate_limited += 1,
            _ => {}
        }
    }
    assert_eq!(
        accepted_replays, 1,
        "atomic rate limiter must allow strictly 1 replay per IP per cooldown window"
    );
    assert_eq!(rate_limited, 4);

    // 2. Sustained multi-IP RaftReplay traffic must NOT starve live cluster ticks.
    let tick_before = harness.server.hub().latest_raft_snapshot().tick_ms;
    let mut replay_conns = Vec::with_capacity(6);
    for idx in 0..6u8 {
        let ip = format!("198.51.100.{}", 100 + idx);
        let mut ws = connect_ws(&harness.ws_url(), Some(&ip)).await;
        let _ = recv_until(&mut ws, Duration::from_secs(2), |m| {
            matches!(m, ServerMessage::RaftSnapshot(_))
        })
        .await;
        replay_conns.push(ws);
    }
    for (idx, ws) in replay_conns.iter_mut().enumerate() {
        send_client_msg(
            ws,
            ClientMessage::RaftReplay(RaftReplayRequest {
                seed: 1000 + (idx as u64),
                preset: RaftScenarioPreset::SplitBrainRollback,
                horizon_ms: 10_000,
                schedule: vec![],
            }),
        )
        .await;
    }
    for ws in &mut replay_conns {
        let _ = recv_until(ws, Duration::from_secs(3), |m| {
            matches!(m, ServerMessage::RaftReplayResult(_))
        })
        .await;
    }
    tokio::time::sleep(Duration::from_millis(220)).await;
    let tick_after = harness.server.hub().latest_raft_snapshot().tick_ms;
    assert!(
        tick_after > tick_before,
        "live cluster ticks must advance cleanly despite sustained 10,000 ms replay traffic"
    );

    for mut ws in conns {
        let _ = ws.close(None).await;
    }
    for mut ws in replay_conns {
        let _ = ws.close(None).await;
    }
    harness.shutdown().await;
}

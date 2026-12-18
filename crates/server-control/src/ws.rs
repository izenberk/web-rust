//! WebSocket upgrade gate, split-priority outbound mailbox, and slow-consumer watchdog.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use protocol_schema::{
    ErrorCode, MAX_CLIENT_FRAME_BYTES, MAX_ERROR_DETAIL_BYTES, PROTOCOL_VERSION, ProtocolError,
    ProtocolErrorFrame, ServerEnvelope, ServerMessage, ValidatedClientCommand, decode_client_frame,
    encode_server_frame,
};
use tokio::sync::{broadcast, mpsc};
use tokio::time::MissedTickBehavior;

use crate::hub::ControlHub;
use crate::ip::{ForwardingHeaders, extract_client_ip_from_headers};
use crate::raft_worker::RaftCommand;
use crate::scheduler::{ConnectionId, ConnectionRejectReason};
use crate::trace::truncate_utf8;
use crate::wal_worker::WalCommand;
use crate::{CONTROL_MAILBOX_CAPACITY, MAX_CONSECUTIVE_PROTOCOL_ERRORS};

/// RAII guard guaranteeing connection slot cleanup even if an HTTP upgrade aborts early.
struct ConnectionGuard {
    hub: Arc<ControlHub>,
    conn_id: ConnectionId,
    client_ip: IpAddr,
}

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        self.hub.release_connection(self.conn_id);
    }
}

/// Axum handler for `GET /ws`.
///
/// Enforces trusted-proxy client IP extraction and global/per-IP connection caps *before*
/// accepting the WebSocket upgrade handshake.
pub async fn ws_upgrade_handler(
    ws: WebSocketUpgrade,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    State(hub): State<Arc<ControlHub>>,
) -> Response {
    let forwarding = ForwardingHeaders {
        cf_connecting_ip: extract_single_header(&headers, "cf-connecting-ip"),
        x_forwarded_for: extract_single_header(&headers, "x-forwarded-for"),
        x_real_ip: extract_single_header(&headers, "x-real-ip"),
    };
    let client_ip =
        extract_client_ip_from_headers(peer_addr.ip(), forwarding, &hub.config().trusted_proxies);

    let conn_id = match hub.reserve_connection(client_ip) {
        Ok(id) => id,
        Err(ConnectionRejectReason::ServerFull) => {
            return (StatusCode::SERVICE_UNAVAILABLE, "viewer limit reached").into_response();
        }
        Err(ConnectionRejectReason::PerIpLimitReached) => {
            return (
                StatusCode::TOO_MANY_REQUESTS,
                "per-ip connection limit reached",
            )
                .into_response();
        }
    };

    let guard = ConnectionGuard {
        hub: Arc::clone(&hub),
        conn_id,
        client_ip,
    };

    ws.max_message_size(MAX_CLIENT_FRAME_BYTES)
        .max_frame_size(MAX_CLIENT_FRAME_BYTES)
        .on_upgrade(move |socket| handle_ws_connection(socket, guard))
}

/// Extracts a single valid UTF-8 header value; returns `Some("")` on duplicate header lines
/// (including duplicate `X-Forwarded-For` lines) or non-UTF-8 bytes so downstream IP resolution
/// fails closed to the proxy peer IP rather than falling through to weaker headers or permitting
/// header-splitting spoofing.
fn extract_single_header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    let first = values.next()?;
    if values.next().is_some() {
        return Some("");
    }
    match first.to_str() {
        Ok(s) => Some(s),
        Err(_) => Some(""),
    }
}

async fn handle_ws_connection(socket: WebSocket, guard: ConnectionGuard) {
    let hub = Arc::clone(&guard.hub);
    let conn_id = guard.conn_id;
    let client_ip = guard.client_ip;

    let (direct_tx, direct_rx) = mpsc::channel::<ServerMessage>(CONTROL_MAILBOX_CAPACITY);
    let mailbox_dropped = Arc::new(AtomicBool::new(false));
    let last_pong_ms = Arc::new(AtomicU64::new(hub.uptime_ms()));

    hub.attach_viewer(conn_id, direct_tx.clone(), Arc::clone(&mailbox_dropped));

    let (ws_sink, ws_stream) = socket.split();

    let mut reader = tokio::spawn(run_ws_reader(
        ws_stream,
        Arc::clone(&hub),
        conn_id,
        client_ip,
        direct_tx,
        Arc::clone(&mailbox_dropped),
        Arc::clone(&last_pong_ms),
    ));

    let mut writer = tokio::spawn(run_ws_writer(
        ws_sink,
        Arc::clone(&hub),
        client_ip,
        direct_rx,
        mailbox_dropped,
        last_pong_ms,
    ));

    // Exit as soon as either half finishes (client disconnect, error cap, slow consumer, or shutdown).
    tokio::select! {
        _ = &mut reader => {
            writer.abort();
            let _ = writer.await;
        }
        _ = &mut writer => {
            reader.abort();
            let _ = reader.await;
        }
    }

    drop(guard);
}

async fn run_ws_reader(
    mut ws_stream: SplitStream<WebSocket>,
    hub: Arc<ControlHub>,
    conn_id: ConnectionId,
    client_ip: IpAddr,
    direct_tx: mpsc::Sender<ServerMessage>,
    mailbox_dropped: Arc<AtomicBool>,
    last_pong_ms: Arc<AtomicU64>,
) {
    let mut shutdown_rx = hub.subscribe_shutdown();
    let mut consecutive_errors: u8 = 0;

    loop {
        let next_msg = tokio::select! {
            biased;
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
                continue;
            }
            maybe = ws_stream.next() => maybe,
        };

        let Some(msg_res) = next_msg else {
            break;
        };

        let Ok(msg) = msg_res else {
            break;
        };

        let raw_bytes: &[u8] = match &msg {
            Message::Text(text) => text.as_bytes(),
            Message::Binary(bytes) => bytes.as_ref(),
            Message::Pong(_) => {
                // Only RFC 6455 Pong replies prove the peer is actually reading outbound frames.
                last_pong_ms.store(hub.uptime_ms(), Ordering::Release);
                continue;
            }
            Message::Ping(_) => continue,
            Message::Close(_) => break,
        };

        match decode_client_frame(raw_bytes) {
            Ok(cmd) => {
                consecutive_errors = 0;
                match cmd {
                    ValidatedClientCommand::Ping { client_ts_ms } => {
                        try_enqueue_direct(
                            &direct_tx,
                            &mailbox_dropped,
                            ServerMessage::Pong {
                                client_ts_ms,
                                server_ts_ms: ControlHub::now_unix_ms(),
                            },
                        );
                    }
                    ValidatedClientCommand::SubmitLoadJob(job) => {
                        let _ = hub.handle_submit(conn_id, client_ip, job);
                    }
                    ValidatedClientCommand::SubmitSympathyJob(job) => {
                        let _ = hub.handle_submit_sympathy(conn_id, client_ip, job);
                    }
                    ValidatedClientCommand::CancelQueuedJob { job_id } => {
                        let _ = hub.handle_cancel(conn_id, client_ip, job_id);
                    }
                    ValidatedClientCommand::WalAppend(req) => {
                        hub.handle_wal_command(conn_id, client_ip, WalCommand::Append(req));
                    }
                    ValidatedClientCommand::WalLookup(req) => {
                        hub.handle_wal_command(conn_id, client_ip, WalCommand::Lookup(req));
                    }
                    ValidatedClientCommand::WalInspectFrame(req) => {
                        hub.handle_wal_command(conn_id, client_ip, WalCommand::InspectFrame(req));
                    }
                    ValidatedClientCommand::WalSimulateFault(req) => {
                        hub.handle_wal_command(conn_id, client_ip, WalCommand::SimulateFault(req));
                    }
                    ValidatedClientCommand::RaftAction(req) => {
                        hub.handle_raft_command(conn_id, client_ip, RaftCommand::Action(req));
                    }
                    ValidatedClientCommand::RaftReset(req) => {
                        hub.handle_raft_command(conn_id, client_ip, RaftCommand::Reset(req));
                    }
                    ValidatedClientCommand::RaftReplay(req) => {
                        hub.handle_raft_command(conn_id, client_ip, RaftCommand::Replay(req));
                    }
                }
            }
            Err(proto_err) => {
                consecutive_errors = consecutive_errors.saturating_add(1);
                let frame = protocol_error_frame(&proto_err);
                try_enqueue_direct(
                    &direct_tx,
                    &mailbox_dropped,
                    ServerMessage::ServerError(frame),
                );
                if consecutive_errors >= MAX_CONSECUTIVE_PROTOCOL_ERRORS {
                    tracing::warn!(
                        conn_id = conn_id.0,
                        "closing connection after repeated protocol errors"
                    );
                    // Allow writer a brief window to flush the final ServerError frame.
                    tokio::time::sleep(Duration::from_millis(25)).await;
                    break;
                }
            }
        }
    }
}

fn try_enqueue_direct(
    direct_tx: &mpsc::Sender<ServerMessage>,
    mailbox_dropped: &AtomicBool,
    msg: ServerMessage,
) {
    if let Err(mpsc::error::TrySendError::Full(_)) = direct_tx.try_send(msg) {
        mailbox_dropped.store(true, Ordering::Release);
    }
}

enum SendOutcome {
    Sent { slow_send: bool },
    Disconnected,
    TimedOut,
}

async fn run_ws_writer(
    mut ws_sink: SplitSink<WebSocket, Message>,
    hub: Arc<ControlHub>,
    client_ip: IpAddr,
    mut direct_rx: mpsc::Receiver<ServerMessage>,
    mailbox_dropped: Arc<AtomicBool>,
    last_pong_ms: Arc<AtomicU64>,
) {
    let slow_timeout_ms = hub.config().slow_viewer_timeout_ms;
    let slow_timeout = Duration::from_millis(slow_timeout_ms);
    let telemetry_budget = Duration::from_millis(hub.config().telemetry_interval_ms);
    let ping_every = Duration::from_millis((slow_timeout_ms / 2).max(50));

    let mut telemetry_rx = hub.subscribe_telemetry();
    let mut progress_rx = hub.subscribe_progress();
    let mut sympathy_progress_rx = hub.subscribe_sympathy_progress();
    let mut wal_snapshot_rx = hub.subscribe_wal_snapshot();
    let mut raft_snapshot_rx = hub.subscribe_raft_snapshot();
    let mut queue_gen_rx = hub.subscribe_queue_gen();
    let mut trace_rx = hub.subscribe_trace();
    let mut shutdown_rx = hub.subscribe_shutdown();

    let mut seq: u64 = 0;
    let mut encode_buf: Vec<u8> = Vec::with_capacity(2_048);
    let mut lag_since: Option<Instant> = None;

    // Initialize watch generations before entering select loop.
    let mut last_telemetry_gen = telemetry_rx.borrow_and_update().0;
    let mut last_progress_gen = progress_rx.borrow_and_update().0;
    let mut last_sympathy_progress_gen = sympathy_progress_rx.borrow_and_update().0;
    let _ = wal_snapshot_rx.borrow_and_update();
    let mut last_raft_gen = raft_snapshot_rx.borrow_and_update().0;
    let _ = queue_gen_rx.borrow_and_update();

    // Send initial personalized QueueStatus immediately on connect.
    let initial_queue = hub.queue_status_for(client_ip);
    if !matches!(
        send_server_message(
            &mut ws_sink,
            &mut encode_buf,
            &mut seq,
            ServerMessage::QueueStatus(initial_queue),
            slow_timeout,
            telemetry_budget,
        )
        .await,
        SendOutcome::Sent { .. }
    ) {
        return;
    }

    // Send initial Binary WAL snapshot immediately from lock-free ArcSwap (zero disk I/O).
    let initial_wal = hub.latest_wal_snapshot();
    if !matches!(
        send_server_message(
            &mut ws_sink,
            &mut encode_buf,
            &mut seq,
            ServerMessage::WalSnapshot(initial_wal),
            slow_timeout,
            telemetry_budget,
        )
        .await,
        SendOutcome::Sent { .. }
    ) {
        return;
    }

    // Send initial Raft Consensus snapshot immediately from lock-free ArcSwap.
    let initial_raft = hub.latest_raft_snapshot();
    if !matches!(
        send_server_message(
            &mut ws_sink,
            &mut encode_buf,
            &mut seq,
            ServerMessage::RaftSnapshot(initial_raft),
            slow_timeout,
            telemetry_budget,
        )
        .await,
        SendOutcome::Sent { .. }
    ) {
        return;
    }

    let mut ping_interval = tokio::time::interval(ping_every);
    ping_interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    // Skip immediate zero-delay tick so first Ping goes out at `ping_every`.
    ping_interval.tick().await;

    loop {
        if mailbox_dropped.swap(false, Ordering::AcqRel) {
            lag_since.get_or_insert_with(Instant::now);
        }

        if let Some(since) = lag_since
            && since.elapsed() >= slow_timeout
        {
            disconnect_slow_consumer(&mut ws_sink, &mut encode_buf, &mut seq).await;
            return;
        }

        let send_budget = remaining_budget(lag_since, slow_timeout);

        tokio::select! {
            biased;

            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    let _ = tokio::time::timeout(
                        Duration::from_millis(150),
                        ws_sink.send(Message::Close(None)),
                    ).await;
                    return;
                }
            }

            // 1. Highest priority: direct discrete replies & LoadCompleted.
            maybe_direct = direct_rx.recv() => {
                let Some(msg) = maybe_direct else {
                    return;
                };
                match send_server_message(
                    &mut ws_sink,
                    &mut encode_buf,
                    &mut seq,
                    msg,
                    send_budget,
                    telemetry_budget,
                ).await {
                    SendOutcome::Sent { slow_send } => {
                        if slow_send {
                            lag_since.get_or_insert_with(Instant::now);
                        }
                    }
                    SendOutcome::Disconnected => return,
                    SendOutcome::TimedOut => {
                        disconnect_slow_consumer(&mut ws_sink, &mut encode_buf, &mut seq).await;
                        return;
                    }
                }
            }

            // 2. Latest-wins personalized QueueStatus on any queue state mutation.
            res = queue_gen_rx.changed() => {
                if res.is_err() {
                    return;
                }
                let _ = queue_gen_rx.borrow_and_update();
                let snapshot = hub.queue_status_for(client_ip);
                match send_server_message(
                    &mut ws_sink,
                    &mut encode_buf,
                    &mut seq,
                    ServerMessage::QueueStatus(snapshot),
                    send_budget,
                    telemetry_budget,
                ).await {
                    SendOutcome::Sent { slow_send } => {
                        if slow_send {
                            lag_since.get_or_insert_with(Instant::now);
                        }
                    }
                    SendOutcome::Disconnected => return,
                    SendOutcome::TimedOut => {
                        disconnect_slow_consumer(&mut ws_sink, &mut encode_buf, &mut seq).await;
                        return;
                    }
                }
            }

            // 3. Latest-wins active LoadProgress ticks.
            res = progress_rx.changed() => {
                if res.is_err() {
                    return;
                }
                let (generation, maybe_tick) = progress_rx.borrow_and_update().clone();
                let skipped = generation.wrapping_sub(last_progress_gen) > 1;
                last_progress_gen = generation;
                if skipped {
                    lag_since.get_or_insert_with(Instant::now);
                }
                if let Some(tick) = maybe_tick {
                    match send_server_message(
                        &mut ws_sink,
                        &mut encode_buf,
                        &mut seq,
                        ServerMessage::LoadProgress(tick),
                        send_budget,
                        telemetry_budget,
                    ).await {
                        SendOutcome::Sent { slow_send } => {
                            if slow_send {
                                lag_since.get_or_insert_with(Instant::now);
                            }
                        }
                        SendOutcome::Disconnected => return,
                        SendOutcome::TimedOut => {
                            disconnect_slow_consumer(&mut ws_sink, &mut encode_buf, &mut seq).await;
                            return;
                        }
                    }
                }
            }

            // 3b. Latest-wins active SympathyProgress ticks.
            res = sympathy_progress_rx.changed() => {
                if res.is_err() {
                    return;
                }
                let (generation, maybe_tick) = sympathy_progress_rx.borrow_and_update().clone();
                let skipped = generation.wrapping_sub(last_sympathy_progress_gen) > 1;
                last_sympathy_progress_gen = generation;
                if skipped {
                    lag_since.get_or_insert_with(Instant::now);
                }
                if let Some(tick) = maybe_tick {
                    match send_server_message(
                        &mut ws_sink,
                        &mut encode_buf,
                        &mut seq,
                        ServerMessage::SympathyProgress(tick),
                        send_budget,
                        telemetry_budget,
                    ).await {
                        SendOutcome::Sent { slow_send } => {
                            if slow_send {
                                lag_since.get_or_insert_with(Instant::now);
                            }
                        }
                        SendOutcome::Disconnected => return,
                        SendOutcome::TimedOut => {
                            disconnect_slow_consumer(&mut ws_sink, &mut encode_buf, &mut seq).await;
                            return;
                        }
                    }
                }
            }

            // 3c. Latest-wins Binary WAL snapshot updates broadcast after committed appends.
            res = wal_snapshot_rx.changed() => {
                if res.is_err() {
                    return;
                }
                let (_, snap) = wal_snapshot_rx.borrow_and_update().clone();
                match send_server_message(
                    &mut ws_sink,
                    &mut encode_buf,
                    &mut seq,
                    ServerMessage::WalSnapshot(snap),
                    send_budget,
                    telemetry_budget,
                ).await {
                    SendOutcome::Sent { slow_send } => {
                        if slow_send {
                            lag_since.get_or_insert_with(Instant::now);
                        }
                    }
                    SendOutcome::Disconnected => return,
                    SendOutcome::TimedOut => {
                        disconnect_slow_consumer(&mut ws_sink, &mut encode_buf, &mut seq).await;
                        return;
                    }
                }
            }

            // 3d. Latest-wins Raft Consensus snapshot updates (10 Hz while viewers connected).
            res = raft_snapshot_rx.changed() => {
                if res.is_err() {
                    return;
                }
                let (generation, snap) = raft_snapshot_rx.borrow_and_update().clone();
                let skipped = generation.wrapping_sub(last_raft_gen) > 1;
                last_raft_gen = generation;
                if skipped {
                    lag_since.get_or_insert_with(Instant::now);
                }
                match send_server_message(
                    &mut ws_sink,
                    &mut encode_buf,
                    &mut seq,
                    ServerMessage::RaftSnapshot(snap),
                    send_budget,
                    telemetry_budget,
                ).await {
                    SendOutcome::Sent { slow_send } => {
                        if slow_send {
                            lag_since.get_or_insert_with(Instant::now);
                        }
                    }
                    SendOutcome::Disconnected => return,
                    SendOutcome::TimedOut => {
                        disconnect_slow_consumer(&mut ws_sink, &mut encode_buf, &mut seq).await;
                        return;
                    }
                }
            }

            // 4. Latest-wins 100 ms TelemetryTick snapshots.
            res = telemetry_rx.changed() => {
                if res.is_err() {
                    return;
                }
                let (generation, maybe_snap) = telemetry_rx.borrow_and_update().clone();
                let skipped = generation.wrapping_sub(last_telemetry_gen) > 1;
                last_telemetry_gen = generation;
                if skipped {
                    lag_since.get_or_insert_with(Instant::now);
                }
                if let Some(snap) = maybe_snap {
                    match send_server_message(
                        &mut ws_sink,
                        &mut encode_buf,
                        &mut seq,
                        ServerMessage::TelemetryTick(snap),
                        send_budget,
                        telemetry_budget,
                    ).await {
                        SendOutcome::Sent { slow_send } => {
                            if slow_send {
                                lag_since.get_or_insert_with(Instant::now);
                            } else if !skipped
                                && direct_rx.is_empty()
                                && !mailbox_dropped.load(Ordering::Acquire)
                            {
                                lag_since = None;
                            }
                        }
                        SendOutcome::Disconnected => return,
                        SendOutcome::TimedOut => {
                            disconnect_slow_consumer(&mut ws_sink, &mut encode_buf, &mut seq).await;
                            return;
                        }
                    }
                }
            }

            // 5. Bounded Live Trace broadcast ring.
            trace_res = trace_rx.recv() => {
                match trace_res {
                    Ok(ev) => {
                        match send_server_message(
                            &mut ws_sink,
                            &mut encode_buf,
                            &mut seq,
                            ServerMessage::TraceEvent(ev),
                            send_budget,
                            telemetry_budget,
                        ).await {
                            SendOutcome::Sent { slow_send } => {
                                if slow_send {
                                    lag_since.get_or_insert_with(Instant::now);
                                }
                            }
                            SendOutcome::Disconnected => return,
                            SendOutcome::TimedOut => {
                                disconnect_slow_consumer(&mut ws_sink, &mut encode_buf, &mut seq).await;
                                return;
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        lag_since.get_or_insert_with(Instant::now);
                    }
                    Err(broadcast::error::RecvError::Closed) => return,
                }
            }

            // 6. Periodic WS Ping + outbound-read liveness cutoff (requires RFC 6455 Pong).
            _ = ping_interval.tick() => {
                let last_pong = last_pong_ms.load(Ordering::Acquire);
                let pong_age_ms = hub.uptime_ms().saturating_sub(last_pong);
                if pong_age_ms >= slow_timeout_ms {
                    disconnect_slow_consumer(&mut ws_sink, &mut encode_buf, &mut seq).await;
                    return;
                }
                match tokio::time::timeout(
                    send_budget,
                    ws_sink.send(Message::Ping(Bytes::from_static(b"mc"))),
                ).await {
                    Ok(Ok(())) => {}
                    Ok(Err(_)) => return,
                    Err(_) => {
                        disconnect_slow_consumer(&mut ws_sink, &mut encode_buf, &mut seq).await;
                        return;
                    }
                }
            }
        }
    }
}

async fn send_server_message(
    ws_sink: &mut SplitSink<WebSocket, Message>,
    encode_buf: &mut Vec<u8>,
    seq: &mut u64,
    msg: ServerMessage,
    send_timeout: Duration,
    slow_threshold: Duration,
) -> SendOutcome {
    *seq = seq.saturating_add(1);
    let env = ServerEnvelope {
        v: PROTOCOL_VERSION,
        seq: *seq,
        ts_ms: ControlHub::now_unix_ms(),
        msg,
    };

    if encode_server_frame(&env, encode_buf).is_err() {
        let fallback = ServerEnvelope {
            v: PROTOCOL_VERSION,
            seq: *seq,
            ts_ms: ControlHub::now_unix_ms(),
            msg: ServerMessage::ServerError(ProtocolErrorFrame {
                code: ErrorCode::InternalEncodingError,
                detail: String::from("failed to encode server frame"),
            }),
        };
        if encode_server_frame(&fallback, encode_buf).is_err() {
            return SendOutcome::Sent { slow_send: false };
        }
    }

    let Ok(text) = std::str::from_utf8(encode_buf) else {
        return SendOutcome::Sent { slow_send: false };
    };
    let payload = Message::Text(text.into());

    let started = Instant::now();
    match tokio::time::timeout(send_timeout, ws_sink.send(payload)).await {
        Ok(Ok(())) => SendOutcome::Sent {
            slow_send: started.elapsed() > slow_threshold,
        },
        Ok(Err(_)) => SendOutcome::Disconnected,
        Err(_) => SendOutcome::TimedOut,
    }
}

async fn disconnect_slow_consumer(
    ws_sink: &mut SplitSink<WebSocket, Message>,
    encode_buf: &mut Vec<u8>,
    seq: &mut u64,
) {
    let brief = Duration::from_millis(150);
    let _ = send_server_message(
        ws_sink,
        encode_buf,
        seq,
        ServerMessage::ServerError(ProtocolErrorFrame {
            code: ErrorCode::SlowConsumer,
            detail: String::from("disconnected due to sustained lag or unresponsiveness"),
        }),
        brief,
        brief,
    )
    .await;
    let _ = tokio::time::timeout(brief, ws_sink.send(Message::Close(None))).await;
}

fn remaining_budget(lag_since: Option<Instant>, slow_timeout: Duration) -> Duration {
    match lag_since {
        None => slow_timeout,
        Some(since) => slow_timeout
            .saturating_sub(since.elapsed())
            .max(Duration::from_millis(10)),
    }
}

fn protocol_error_frame(err: &ProtocolError) -> ProtocolErrorFrame {
    let code = match err {
        ProtocolError::FrameTooLarge { .. } => ErrorCode::FrameTooLarge,
        ProtocolError::UnsupportedVersion { .. } => ErrorCode::UnsupportedVersion,
        ProtocolError::InvalidUtf8 | ProtocolError::MalformedJson => ErrorCode::MalformedJson,
        ProtocolError::FieldOutOfBounds { .. }
        | ProtocolError::InvalidLatencyOrder
        | ProtocolError::InvalidQueueState
        | ProtocolError::ArchiveTooLarge { .. }
        | ProtocolError::InvalidArchive => ErrorCode::OutOfBounds,
        ProtocolError::SerializationFailed => ErrorCode::InternalEncodingError,
    };
    ProtocolErrorFrame {
        code,
        detail: truncate_utf8(&err.to_string(), MAX_ERROR_DETAIL_BYTES),
    }
}

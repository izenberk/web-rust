use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use protocol_schema::{
    LoadBenchmarkMode, LoadJobRequest, MAX_QUEUE_DEPTH as SCHEMA_MAX_QUEUE_DEPTH,
    MAX_TRACE_MESSAGE_BYTES, PROTOCOL_VERSION, RejectionCode, ServerEnvelope, ServerMessage,
    ValidatedLoadJob, validate_server_envelope,
};
use server_control::config::parse_trusted_proxies;
use server_control::trace::truncate_utf8;
use server_control::{
    CancelOutcome, ConnectionRejectReason, IpCidr, MAX_HEADER_VALUE_BYTES, MAX_QUEUE_DEPTH,
    MAX_RATE_LIMIT_ENTRIES, MAX_TRUSTED_PROXIES, Scheduler, ServerConfig, ServerControlError,
    SubmitOutcome, extract_client_ip,
};

fn valid_job(mode: LoadBenchmarkMode) -> ValidatedLoadJob {
    ValidatedLoadJob::try_from(LoadJobRequest {
        mode,
        concurrency: 2,
        duration_ms: 250,
        payload_bytes: 256,
    })
    .expect("valid job")
}

fn ip_v4(a: u8, b: u8, c: u8, d: u8) -> IpAddr {
    IpAddr::V4(Ipv4Addr::new(a, b, c, d))
}

fn assert_queue_status_wire_valid(sched: &Scheduler, ip: IpAddr) {
    let snap = sched.queue_status_for(ip);
    let env = ServerEnvelope {
        v: PROTOCOL_VERSION,
        seq: 1,
        ts_ms: 1_000,
        msg: ServerMessage::QueueStatus(snap),
    };
    validate_server_envelope(&env).expect("QueueStatusSnapshot must pass protocol validation");
}

#[test]
fn oracle_1_trusted_proxy_and_cidr_extraction() {
    let trusted = vec![
        IpCidr::parse("127.0.0.1/32").expect("loopback v4"),
        IpCidr::parse("::1/128").expect("loopback v6"),
        IpCidr::parse("10.0.0.0/8").expect("private proxy cidr"),
    ];

    // Untrusted peer cannot spoof XFF or X-Real-IP.
    let untrusted_peer = ip_v4(203, 0, 113, 5);
    assert_eq!(
        extract_client_ip(untrusted_peer, Some("1.2.3.4"), Some("5.6.7.8"), &trusted),
        untrusted_peer
    );

    // Trusted peer walks rightmost-untrusted XFF hop.
    assert_eq!(
        extract_client_ip(
            ip_v4(127, 0, 0, 1),
            Some("198.51.100.7, 127.0.0.1"),
            None,
            &trusted
        ),
        ip_v4(198, 51, 100, 7)
    );

    // Spoofed leftmost client IP cannot bypass rightmost real hop added by trusted proxy.
    assert_eq!(
        extract_client_ip(
            ip_v4(10, 0, 0, 2),
            Some("1.1.1.1, 198.51.100.9, 10.0.0.1"),
            None,
            &trusted
        ),
        ip_v4(198, 51, 100, 9)
    );

    // IPv4-mapped IPv6 peer matches IPv4 trusted proxy CIDR canonically.
    let mapped_loopback = IpAddr::V6(Ipv4Addr::LOCALHOST.to_ipv6_mapped());
    assert_eq!(
        extract_client_ip(mapped_loopback, Some("198.51.100.42"), None, &trusted),
        ip_v4(198, 51, 100, 42)
    );

    // Malformed XFF fails closed directly to peer (never falls through to spoofable X-Real-IP).
    assert_eq!(
        extract_client_ip(
            ip_v4(127, 0, 0, 1),
            Some("1.2.3.4, not-an-ip, 127.0.0.1"),
            Some("198.51.100.77"),
            &trusted
        ),
        ip_v4(127, 0, 0, 1)
    );
    // When XFF is absent, valid untrusted X-Real-IP is honored (trusted X-Real-IP falls back to peer).
    assert_eq!(
        extract_client_ip(ip_v4(127, 0, 0, 1), None, Some("198.51.100.77"), &trusted),
        ip_v4(198, 51, 100, 77)
    );
    assert_eq!(
        extract_client_ip(ip_v4(127, 0, 0, 1), None, Some("10.0.0.9"), &trusted),
        ip_v4(127, 0, 0, 1)
    );
    assert_eq!(
        extract_client_ip(
            ip_v4(127, 0, 0, 1),
            Some("garbage"),
            Some("also-garbage"),
            &trusted
        ),
        ip_v4(127, 0, 0, 1)
    );

    // Oversized XFF (> MAX_HEADER_VALUE_BYTES) fails closed to peer even with spoofed X-Real-IP.
    let huge_xff = "198.51.100.1,".repeat(MAX_HEADER_VALUE_BYTES / 10 + 10);
    assert!(huge_xff.len() > MAX_HEADER_VALUE_BYTES);
    assert_eq!(
        extract_client_ip(
            ip_v4(127, 0, 0, 1),
            Some(&huge_xff),
            Some("203.0.113.99"),
            &trusted
        ),
        ip_v4(127, 0, 0, 1)
    );

    // Invalid CIDRs are rejected cleanly.
    for bad in [
        "",
        "not-an-ip",
        "127.0.0.1/33",
        "::1/129",
        "127.0.0.1/16/8",
        "::ffff:127.0.0.1/95",
    ] {
        assert!(matches!(
            IpCidr::parse(bad),
            Err(ServerControlError::InvalidCidr { .. })
        ));
    }

    // IPv6 subnet containment check.
    let v6_cidr = IpCidr::parse("2001:db8::1/64").expect("valid v6 cidr");
    assert!(v6_cidr.contains(IpAddr::V6(
        "2001:db8::abcd".parse::<Ipv6Addr>().expect("v6")
    )));
    assert!(!v6_cidr.contains(IpAddr::V6("2001:db9::1".parse::<Ipv6Addr>().expect("v6"))));
}

#[test]
fn oracle_3_queue_fairness_saturation_and_rate_limit() {
    let mut sched = Scheduler::new(200, 5, MAX_QUEUE_DEPTH, 5_000);
    let job = valid_job(LoadBenchmarkMode::ContentionMutex);

    // 1 active + 32 waiting from 33 distinct IPs => positions 0..=32.
    let mut active_id = 0u64;
    let mut queued_ids = Vec::new();
    for i in 0..=(MAX_QUEUE_DEPTH as u16) {
        let ip = ip_v4(10, 1, 0, (i + 1) as u8);
        let conn = sched.register_connection(ip).expect("conn accepted");
        let outcome = sched.submit_job(conn, ip, job, 1_000);
        if i == 0 {
            match outcome {
                SubmitOutcome::StartedImmediately { job: q } => active_id = q.job_id,
                other => panic!("expected StartedImmediately, got {other:?}"),
            }
        } else {
            match outcome {
                SubmitOutcome::Queued {
                    job_id,
                    queue_position,
                } => {
                    assert_eq!(queue_position, i);
                    queued_ids.push(job_id);
                }
                other => panic!("expected Queued at pos {i}, got {other:?}"),
            }
        }
        assert_queue_status_wire_valid(&sched, ip);
    }

    assert_eq!(sched.waiting_len(), MAX_QUEUE_DEPTH);
    assert_eq!(MAX_QUEUE_DEPTH, usize::from(SCHEMA_MAX_QUEUE_DEPTH));

    // 34th distinct IP receives QueueFull (must NOT consume rate limit).
    let ip34 = ip_v4(10, 1, 1, 1);
    let conn34 = sched.register_connection(ip34).expect("conn34");
    assert_eq!(
        sched.submit_job(conn34, ip34, job, 1_000),
        SubmitOutcome::Rejected {
            code: RejectionCode::QueueFull,
            retry_after_ms: None,
        }
    );

    // Duplicate submission from an IP already active or queued receives ClientAlreadyQueued.
    let ip1 = ip_v4(10, 1, 0, 1);
    let conn1_tab2 = sched.register_connection(ip1).expect("tab2");
    assert_eq!(
        sched.submit_job(conn1_tab2, ip1, job, 1_000),
        SubmitOutcome::Rejected {
            code: RejectionCode::ClientAlreadyQueued,
            retry_after_ms: None,
        }
    );

    // Complete active job -> promotes first FIFO waiting job; ip34 can now enqueue immediately
    // (proving its earlier QueueFull did not burn its 5s rate-limit token).
    let promoted = sched.complete_active_job(active_id).expect("promoted");
    assert_eq!(promoted.job_id, queued_ids[0]);
    assert!(matches!(
        sched.submit_job(conn34, ip34, job, 1_000),
        SubmitOutcome::Queued {
            queue_position: 32,
            ..
        }
    ));

    // ip1 tries to resubmit 1_000 ms later (within 5_000 ms cooldown) => RateLimited with retry_after_ms.
    match sched.submit_job(conn1_tab2, ip1, job, 2_000) {
        SubmitOutcome::Rejected {
            code: RejectionCode::RateLimited,
            retry_after_ms: Some(rem),
        } => assert_eq!(rem, 4_000),
        other => panic!("expected RateLimited(4000), got {other:?}"),
    }

    // After 5_000 ms cooldown expires, ip1 can submit again once queue has space.
    let _ = sched.cancel_queued_job(ip34, queued_ids[queued_ids.len() - 1] + 1);
    assert!(matches!(
        sched.submit_job(conn1_tab2, ip1, job, 6_000),
        SubmitOutcome::Queued { .. }
    ));
}

#[test]
fn oracle_4_rate_limit_table_strictly_bounded() {
    let mut sched = Scheduler::new(200, 5, 32, 5_000);
    let job = valid_job(LoadBenchmarkMode::ContentionLockFree);

    // Simulate 10_000 distinct rotating IPs submitting & completing within a single 5s burst.
    for i in 0u32..10_000 {
        let b1 = ((i >> 16) & 0xFF) as u8;
        let b2 = ((i >> 8) & 0xFF) as u8;
        let b3 = (i & 0xFF) as u8;
        let ip = ip_v4(100, b1, b2, b3);
        let conn = sched.register_connection(ip).expect("conn");
        if let SubmitOutcome::StartedImmediately { job: active } =
            sched.submit_job(conn, ip, job, 1_000 + u64::from(i % 100))
        {
            let _ = sched.complete_active_job(active.job_id);
        }
        let _ = sched.unregister_connection(conn);
        assert!(
            sched.rate_limit_entry_count() <= MAX_RATE_LIMIT_ENTRIES,
            "rate-limit table exceeded cap: {}",
            sched.rate_limit_entry_count()
        );
    }
    assert_eq!(sched.rate_limit_entry_count(), MAX_RATE_LIMIT_ENTRIES);
}

#[test]
fn oracle_5_and_6_disconnect_and_explicit_cancel_semantics() {
    let mut sched = Scheduler::new(200, 5, 32, 5_000);
    let job = valid_job(LoadBenchmarkMode::SerializationRkyv);

    let ip_a = ip_v4(192, 0, 2, 1);
    let ip_b = ip_v4(192, 0, 2, 2);
    let ip_c = ip_v4(192, 0, 2, 3);

    let conn_a = sched.register_connection(ip_a).expect("a");
    let conn_b1 = sched.register_connection(ip_b).expect("b1");
    let conn_b2 = sched.register_connection(ip_b).expect("b2");
    let conn_c = sched.register_connection(ip_c).expect("c");

    let active_id = match sched.submit_job(conn_a, ip_a, job, 1_000) {
        SubmitOutcome::StartedImmediately { job: q } => q.job_id,
        other => panic!("expected active, got {other:?}"),
    };
    let queued_b = match sched.submit_job(conn_b1, ip_b, job, 1_000) {
        SubmitOutcome::Queued {
            job_id,
            queue_position: 1,
        } => job_id,
        other => panic!("expected queued b, got {other:?}"),
    };
    let queued_c = match sched.submit_job(conn_c, ip_c, job, 1_000) {
        SubmitOutcome::Queued {
            job_id,
            queue_position: 2,
        } => job_id,
        other => panic!("expected queued c, got {other:?}"),
    };

    // Another IP cannot cancel ip_b's queued job; nobody can cancel the active job.
    assert_eq!(
        sched.cancel_queued_job(ip_c, queued_b),
        CancelOutcome::Rejected {
            code: RejectionCode::JobNotCancellable
        }
    );
    assert_eq!(
        sched.cancel_queued_job(ip_a, active_id),
        CancelOutcome::Rejected {
            code: RejectionCode::JobNotCancellable
        }
    );

    // Closing ip_b's second tab (which did not submit queued_b) keeps queued_b intact.
    assert_eq!(sched.unregister_connection(conn_b2), None);
    assert_eq!(sched.waiting_len(), 2);

    // Closing ip_b's submitting connection cancels queued_b and shifts ip_c to position 1.
    assert_eq!(sched.unregister_connection(conn_b1), Some(queued_b));
    assert_eq!(sched.waiting_len(), 1);
    let status_c = sched.queue_status_for(ip_c);
    assert_eq!(status_c.your_job_id, Some(queued_c));
    assert_eq!(status_c.your_position, Some(1));
    assert_queue_status_wire_valid(&sched, ip_c);

    // Explicit CancelQueuedJob by owning IP removes queued_c.
    assert_eq!(
        sched.cancel_queued_job(ip_c, queued_c),
        CancelOutcome::Cancelled { job_id: queued_c }
    );
    assert_eq!(sched.waiting_len(), 0);

    // Disconnecting the owner of the ACTIVE job leaves the active job running for spectators.
    assert_eq!(sched.unregister_connection(conn_a), None);
    assert_eq!(sched.active_job().map(|j| j.job_id), Some(active_id));
    assert_queue_status_wire_valid(&sched, ip_c);
}

#[test]
fn connection_cap_rejections_and_config_validation() {
    let mut sched = Scheduler::new(6, 5, 32, 5_000);
    let ip1 = ip_v4(198, 51, 100, 1);
    let mut conns = Vec::new();
    for _ in 0..5 {
        conns.push(sched.register_connection(ip1).expect("within per-ip cap"));
    }
    assert_eq!(
        sched.register_connection(ip1),
        Err(ConnectionRejectReason::PerIpLimitReached)
    );
    let ip2 = ip_v4(198, 51, 100, 2);
    let _c6 = sched.register_connection(ip2).expect("6th global slot");
    let ip3 = ip_v4(198, 51, 100, 3);
    assert_eq!(
        sched.register_connection(ip3),
        Err(ConnectionRejectReason::ServerFull)
    );
    let _ = sched.unregister_connection(conns[0]);
    assert!(sched.register_connection(ip3).is_ok());

    // ServerConfig validation bounds
    let mut cfg = ServerConfig::default();
    assert!(cfg.validate().is_ok());
    cfg.max_viewers = 0;
    assert!(matches!(
        cfg.validate(),
        Err(ServerControlError::InvalidConfig {
            field: "max_viewers",
            ..
        })
    ));
    cfg = ServerConfig::default();
    cfg.control_worker_threads = 3;
    assert!(matches!(
        cfg.validate(),
        Err(ServerControlError::InvalidConfig {
            field: "control_worker_threads",
            ..
        })
    ));

    // Trusted proxy count cap
    let too_many = (0..=MAX_TRUSTED_PROXIES)
        .map(|i| format!("10.0.0.{}/32", i % 255))
        .collect::<Vec<_>>()
        .join(",");
    assert!(matches!(
        parse_trusted_proxies(&too_many),
        Err(ServerControlError::TooManyTrustedProxies { .. })
    ));

    // UTF-8 safe truncation on multi-byte Thai + emoji text
    let sample = "ระบบทดสอบความหน่วง 🚀".repeat(20);
    let clipped = truncate_utf8(&sample, MAX_TRACE_MESSAGE_BYTES);
    assert!(clipped.len() <= MAX_TRACE_MESSAGE_BYTES);
    assert!(sample.starts_with(&clipped));
}

#[test]
fn property_sweep_scheduler_cidr_and_bounded_trace_visitor() {
    use server_control::{TraceForwardLayer, new_trace_channel};
    use tracing_subscriber::layer::SubscriberExt;

    // 1. Bounded TraceForwardLayer captures huge multi-byte Debug values within wire bounds.
    let (trace_tx, mut trace_rx) = new_trace_channel();
    let subscriber = tracing_subscriber::registry().with(TraceForwardLayer::new(trace_tx));
    let huge_debug = "ทดสอบ-🚀-".repeat(512);
    tracing::subscriber::with_default(subscriber, || {
        tracing::info!(
            target: "server_control::redteam",
            payload = ?huge_debug,
            "oversized debug payload"
        );
    });
    let ev = trace_rx.try_recv().expect("trace event forwarded");
    assert!(ev.message.len() <= MAX_TRACE_MESSAGE_BYTES);
    assert!(ev.target.len() <= protocol_schema::MAX_TRACE_TARGET_BYTES);
    validate_server_envelope(&ServerEnvelope {
        v: PROTOCOL_VERSION,
        seq: 1,
        ts_ms: 1_000,
        msg: ServerMessage::TraceEvent(ev),
    })
    .expect("TraceEvent must pass protocol validation");

    // 2. Deterministic randomized sweep over Scheduler state transitions & IpCidr parsing.
    let mut seed: u64 = 0xDEAD_BEEF_CAFE_BABE;
    let mut next_u64 = || -> u64 {
        seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };

    let mut sched = Scheduler::new(200, 5, MAX_QUEUE_DEPTH, 5_000);
    let mut live_conns: Vec<(server_control::ConnectionId, IpAddr)> = Vec::new();
    let mut now_ms: u64 = 1_000;
    let modes = [
        LoadBenchmarkMode::ContentionMutex,
        LoadBenchmarkMode::ContentionRwLock,
        LoadBenchmarkMode::ContentionLockFree,
        LoadBenchmarkMode::SerializationJson,
        LoadBenchmarkMode::SerializationRkyv,
    ];

    for _ in 0..2_000 {
        let r = next_u64();
        now_ms = now_ms.saturating_add(r % 250);
        match r % 5 {
            0 => {
                // Connect random IP from pool of 64 IPs
                let ip = ip_v4(198, 51, 100, (r % 64) as u8);
                if let Ok(cid) = sched.register_connection(ip) {
                    live_conns.push((cid, ip));
                }
            }
            1 => {
                // Disconnect random live connection
                if !live_conns.is_empty() {
                    let idx = (r as usize) % live_conns.len();
                    let (cid, _) = live_conns.swap_remove(idx);
                    let _ = sched.unregister_connection(cid);
                }
            }
            2 => {
                // Submit random job
                if !live_conns.is_empty() {
                    let idx = (r as usize) % live_conns.len();
                    let (cid, ip) = live_conns[idx];
                    let mode = modes[(r as usize) % modes.len()];
                    let _ = sched.submit_job(cid, ip, valid_job(mode), now_ms);
                }
            }
            3 => {
                // Cancel random job_id from random IP
                let ip = ip_v4(198, 51, 100, (r % 64) as u8);
                let _ = sched.cancel_queued_job(ip, (r % 500) + 1);
            }
            _ => {
                // Complete active job if any
                if let Some(active) = sched.active_job() {
                    let _ = sched.complete_active_job(active.job_id);
                }
            }
        }

        // Invariants must hold at every single step.
        assert!(sched.waiting_len() <= MAX_QUEUE_DEPTH);
        assert!(sched.rate_limit_entry_count() <= MAX_RATE_LIMIT_ENTRIES);
        let probe_ip = ip_v4(198, 51, 100, (r % 64) as u8);
        assert_queue_status_wire_valid(&sched, probe_ip);

        // Adversarial CIDR / header fuzz sample
        let weird = format!("{}.{}.{}.{}/{}", r & 0xFF, (r >> 8) & 0xFF, 0, 1, r % 140);
        let _ = IpCidr::parse(&weird);
    }
}

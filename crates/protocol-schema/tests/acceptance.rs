//! Acceptance & property-invariant tests matching Spec 01 (`docs/specs/01-protocol-schema.md`).

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use protocol_schema::{
    BenchPayload, ClientEnvelope, ClientMessage, ErrorCode, LatencyPercentilesUs,
    LoadBenchmarkMode, LoadJobRequest, LoadProgressTick, LoadRunSummary, MAX_BENCH_ARCHIVE_BYTES,
    MAX_BENCH_DATA_BYTES, MAX_BENCH_TAG_BYTES, MAX_BENCH_TAGS, MAX_CLIENT_FRAME_BYTES,
    MAX_ERROR_DETAIL_BYTES, MAX_LOAD_CONCURRENCY, MAX_LOAD_DURATION_MS, MAX_LOAD_PAYLOAD_BYTES,
    MAX_QUEUE_DEPTH, MAX_SAFE_JS_INT, MAX_TRACE_MESSAGE_BYTES, MAX_TRACE_TARGET_BYTES,
    MIN_LOAD_CONCURRENCY, MIN_LOAD_DURATION_MS, MIN_LOAD_PAYLOAD_BYTES, PROTOCOL_VERSION,
    ProtocolError, ProtocolErrorFrame, QueueStatusSnapshot, RAFT_DEFAULT_SEED,
    RAFT_MAX_COMMAND_BYTES, RAFT_MAX_DELAY_MS, RAFT_MAX_DROP_RATE_PCT, RAFT_MAX_LOG_ENTRIES,
    RAFT_MAX_REPLAY_ACTIONS, RAFT_MAX_REPLAY_EVENTS, RAFT_MAX_REPLAY_HORIZON_MS, RAFT_NODE_COUNT,
    RAFT_RECENT_EVENTS_CAP, RAFT_SNAPSHOT_PACKETS_CAP, RaftActionAck, RaftChaosAction,
    RaftEventKind, RaftEventRecord, RaftLogEntry, RaftNodeView, RaftPacketView, RaftReplayOutcome,
    RaftReplayRequest, RaftResetRequest, RaftRole, RaftRpcKind, RaftScenarioPreset,
    RaftScheduledFault, RaftStateSnapshot, RejectionCode, RunTerminationReason,
    SYMPATHY_MAX_ENTITIES, SYMPATHY_MAX_ITERS_PER_THREAD, SYMPATHY_MAX_PASSES,
    SYMPATHY_MAX_SPEEDUP_X100, SYMPATHY_MAX_THREADS, SYMPATHY_MIN_ENTITIES,
    SYMPATHY_MIN_ITERS_PER_THREAD, SYMPATHY_MIN_PASSES, SYMPATHY_MIN_THREADS, ServerEnvelope,
    ServerMessage, SympathyExperimentMode, SympathyHalfMetrics, SympathyJobRequest, SympathyPhase,
    SympathyProgressTick, SympathyRunSummary, TelemetrySnapshot, TraceLevel, TraceLogEvent,
    ValidatedClientCommand, ValidatedLoadJob, ValidatedSympathyJob, WAL_BLOOM_BITS,
    WAL_BLOOM_HASHES, WAL_MAX_KEY_BYTES, WAL_MAX_SEGMENTS, WAL_MAX_VALUE_BYTES,
    WAL_SEGMENT_MAX_BYTES, WalAppendOutcome, WalAppendRequest, WalFaultKind, WalFaultSimRequest,
    WalFaultSimulation, WalFrameDetail, WalFrameSummary, WalInspectFrameRequest, WalLookupOutcome,
    WalLookupRequest, WalLookupStatus, WalReplayStep, WalReplayStepStatus, WalStateSnapshot,
    access_bench_payload, archive_bench_payload, decode_client_frame, encode_server_frame,
    validate_bench_payload, validate_server_envelope,
};
use ts_rs::TS;

fn submit_json(v: u16, concurrency: u16, duration_ms: u32, payload_bytes: u16) -> Vec<u8> {
    let env = ClientEnvelope {
        v,
        msg: ClientMessage::SubmitLoadJob(LoadJobRequest {
            mode: LoadBenchmarkMode::ContentionLockFree,
            concurrency,
            duration_ms,
            payload_bytes,
        }),
    };
    serde_json::to_vec(&env).expect("client envelope serializes")
}

#[test]
fn oracle_1_ingress_size_gate() {
    let oversized = vec![b' '; MAX_CLIENT_FRAME_BYTES + 1];
    assert_eq!(
        decode_client_frame(&oversized),
        Err(ProtocolError::FrameTooLarge {
            actual: MAX_CLIENT_FRAME_BYTES + 1,
            max: MAX_CLIENT_FRAME_BYTES,
        })
    );

    // Exact cap passes the size check (fails later as malformed JSON, not FrameTooLarge).
    let at_cap = vec![b' '; MAX_CLIENT_FRAME_BYTES];
    assert_eq!(
        decode_client_frame(&at_cap),
        Err(ProtocolError::MalformedJson)
    );
}

#[test]
fn oracle_2_utf8_and_json_rejection() {
    assert_eq!(
        decode_client_frame(&[0xFF, 0xFE, 0xFD]),
        Err(ProtocolError::InvalidUtf8)
    );

    assert_eq!(
        decode_client_frame(br#"{"v":1,"msg": "#),
        Err(ProtocolError::MalformedJson)
    );

    // Deeply nested JSON (1,000 levels, well under 16 KiB) hits serde_json depth limit without stack overflow.
    let mut deeply_nested = Vec::with_capacity(2_000);
    deeply_nested.resize(1_000, b'[');
    deeply_nested.resize(2_000, b']');
    assert_eq!(
        decode_client_frame(&deeply_nested),
        Err(ProtocolError::MalformedJson)
    );

    // Unknown top-level field rejected by deny_unknown_fields.
    let unknown_top = br#"{"v":1,"extra":1,"msg":{"type":"ping","payload":{"client_ts_ms":10}}}"#;
    assert_eq!(
        decode_client_frame(unknown_top),
        Err(ProtocolError::MalformedJson)
    );

    // Unknown nested field rejected by deny_unknown_fields.
    let unknown_nested = br#"{"v":1,"msg":{"type":"submit_load_job","payload":{"mode":"contention_mutex","concurrency":4,"duration_ms":1000,"payload_bytes":256,"smuggled":true}}}"#;
    assert_eq!(
        decode_client_frame(unknown_nested),
        Err(ProtocolError::MalformedJson)
    );

    // Unknown field alongside adjacently-tagged enum keys and inside Ping payload.
    let unknown_enum_outer =
        br#"{"v":1,"msg":{"type":"ping","payload":{"client_ts_ms":10},"extra":1}}"#;
    assert_eq!(
        decode_client_frame(unknown_enum_outer),
        Err(ProtocolError::MalformedJson)
    );

    let unknown_ping_field =
        br#"{"v":1,"msg":{"type":"ping","payload":{"client_ts_ms":10,"extra":1}}}"#;
    assert_eq!(
        decode_client_frame(unknown_ping_field),
        Err(ProtocolError::MalformedJson)
    );
}

#[test]
fn oracle_3_version_gate() {
    let v2 = br#"{"v":2,"msg":{"type":"ping","payload":{"client_ts_ms":42}}}"#;
    assert_eq!(
        decode_client_frame(v2),
        Err(ProtocolError::UnsupportedVersion {
            actual: 2,
            expected: PROTOCOL_VERSION,
        })
    );

    // Future v2 command unknown to v1 still returns UnsupportedVersion (not MalformedJson).
    let v2_future = br#"{"v":2,"msg":{"type":"wal_append","payload":{"key":"k"}}}"#;
    assert_eq!(
        decode_client_frame(v2_future),
        Err(ProtocolError::UnsupportedVersion {
            actual: 2,
            expected: PROTOCOL_VERSION,
        })
    );

    let v0 = br#"{"v":0,"msg":{"type":"cancel_queued_job","payload":{"job_id":9}}}"#;
    assert_eq!(
        decode_client_frame(v0),
        Err(ProtocolError::UnsupportedVersion {
            actual: 0,
            expected: PROTOCOL_VERSION,
        })
    );
}

#[test]
fn oracle_4_load_job_boundary_matrix_and_commands() {
    // Exact min bounds succeed.
    let min_cmd = decode_client_frame(&submit_json(
        PROTOCOL_VERSION,
        MIN_LOAD_CONCURRENCY,
        MIN_LOAD_DURATION_MS,
        MIN_LOAD_PAYLOAD_BYTES,
    ))
    .expect("min bounds must pass");
    match min_cmd {
        ValidatedClientCommand::SubmitLoadJob(job) => {
            assert_eq!(job.mode(), LoadBenchmarkMode::ContentionLockFree);
            assert_eq!(job.concurrency(), MIN_LOAD_CONCURRENCY);
            assert_eq!(job.duration_ms(), MIN_LOAD_DURATION_MS);
            assert_eq!(job.payload_bytes(), MIN_LOAD_PAYLOAD_BYTES);
        }
        other => panic!("unexpected command: {other:?}"),
    }

    // Exact max bounds succeed.
    let max_cmd = decode_client_frame(&submit_json(
        PROTOCOL_VERSION,
        MAX_LOAD_CONCURRENCY,
        MAX_LOAD_DURATION_MS,
        MAX_LOAD_PAYLOAD_BYTES,
    ))
    .expect("max bounds must pass");
    match max_cmd {
        ValidatedClientCommand::SubmitLoadJob(job) => {
            assert_eq!(job.concurrency(), MAX_LOAD_CONCURRENCY);
            assert_eq!(job.duration_ms(), MAX_LOAD_DURATION_MS);
            assert_eq!(job.payload_bytes(), MAX_LOAD_PAYLOAD_BYTES);
        }
        other => panic!("unexpected command: {other:?}"),
    }

    // Min - 1 / Max + 1 fail with exact field names.
    let cases = [
        (
            0,
            MIN_LOAD_DURATION_MS,
            MIN_LOAD_PAYLOAD_BYTES,
            "concurrency",
        ),
        (
            MAX_LOAD_CONCURRENCY + 1,
            MIN_LOAD_DURATION_MS,
            MIN_LOAD_PAYLOAD_BYTES,
            "concurrency",
        ),
        (
            MIN_LOAD_CONCURRENCY,
            MIN_LOAD_DURATION_MS - 1,
            MIN_LOAD_PAYLOAD_BYTES,
            "duration_ms",
        ),
        (
            MIN_LOAD_CONCURRENCY,
            MAX_LOAD_DURATION_MS + 1,
            MIN_LOAD_PAYLOAD_BYTES,
            "duration_ms",
        ),
        (
            MIN_LOAD_CONCURRENCY,
            MIN_LOAD_DURATION_MS,
            MIN_LOAD_PAYLOAD_BYTES - 1,
            "payload_bytes",
        ),
        (
            MIN_LOAD_CONCURRENCY,
            MIN_LOAD_DURATION_MS,
            MAX_LOAD_PAYLOAD_BYTES + 1,
            "payload_bytes",
        ),
    ];

    for (concurrency, duration_ms, payload_bytes, expected_field) in cases {
        let res = decode_client_frame(&submit_json(
            PROTOCOL_VERSION,
            concurrency,
            duration_ms,
            payload_bytes,
        ));
        match res {
            Err(ProtocolError::FieldOutOfBounds { field, .. }) => {
                assert_eq!(field, expected_field);
            }
            other => panic!("expected FieldOutOfBounds({expected_field}), got {other:?}"),
        }
    }

    // Ping & CancelQueuedJob round-trip cleanly within JS safe-int bounds.
    let ping = format!(
        r#"{{"v":1,"msg":{{"type":"ping","payload":{{"client_ts_ms":{MAX_SAFE_JS_INT}}}}}}}"#
    );
    assert_eq!(
        decode_client_frame(ping.as_bytes()),
        Ok(ValidatedClientCommand::Ping {
            client_ts_ms: MAX_SAFE_JS_INT
        })
    );

    let cancel = br#"{"v":1,"msg":{"type":"cancel_queued_job","payload":{"job_id":77}}}"#;
    assert_eq!(
        decode_client_frame(cancel),
        Ok(ValidatedClientCommand::CancelQueuedJob { job_id: 77 })
    );

    // Above JS safe-integer cap (2^53) fails closed.
    let unsafe_job_id = MAX_SAFE_JS_INT + 1;
    let bad_cancel = format!(
        r#"{{"v":1,"msg":{{"type":"cancel_queued_job","payload":{{"job_id":{unsafe_job_id}}}}}}}"#
    );
    assert_eq!(
        decode_client_frame(bad_cancel.as_bytes()),
        Err(ProtocolError::FieldOutOfBounds {
            field: "job_id",
            actual: unsafe_job_id,
            min: 0,
            max: MAX_SAFE_JS_INT,
        })
    );

    let bad_ping = format!(
        r#"{{"v":1,"msg":{{"type":"ping","payload":{{"client_ts_ms":{}}}}}}}"#,
        u64::MAX
    );
    assert_eq!(
        decode_client_frame(bad_ping.as_bytes()),
        Err(ProtocolError::FieldOutOfBounds {
            field: "client_ts_ms",
            actual: u64::MAX,
            min: 0,
            max: MAX_SAFE_JS_INT,
        })
    );
}

#[test]
fn oracle_5_egress_validation_and_buffer_reuse() {
    let valid_latency = LatencyPercentilesUs {
        p50_us: 10,
        p95_us: 25,
        p99_us: 80,
        p999_us: 200,
        max_us: 450,
    };

    let messages = vec![
        ServerMessage::Pong {
            client_ts_ms: 100,
            server_ts_ms: 105,
        },
        ServerMessage::TelemetryTick(TelemetrySnapshot {
            heap_in_use_bytes: 2_097_152,
            rss_bytes: Some(12_582_912),
            alloc_ops_per_sec: 15_000,
            dealloc_ops_per_sec: 14_990,
            active_workload_tasks: 4,
            connected_peers: 12,
            uptime_ms: 90_000,
        }),
        ServerMessage::QueueStatus(QueueStatusSnapshot {
            active_job_id: Some(7),
            active_mode: Some(LoadBenchmarkMode::SerializationRkyv),
            active_sympathy_mode: None,
            queued_count: 3,
            max_queue_depth: MAX_QUEUE_DEPTH,
            spectator_count: 12,
            your_job_id: Some(9),
            your_position: Some(2),
        }),
        ServerMessage::JobAccepted {
            job_id: 9,
            queue_position: 2,
        },
        ServerMessage::JobCancelled { job_id: 9 },
        ServerMessage::JobRejected {
            code: RejectionCode::RateLimited,
            retry_after_ms: Some(4_500),
        },
        ServerMessage::LoadProgress(LoadProgressTick {
            job_id: 7,
            mode: LoadBenchmarkMode::ContentionMutex,
            elapsed_ms: 1_000,
            total_ops: 250_000,
            ops_per_sec: 250_000,
            latency: valid_latency,
        }),
        ServerMessage::LoadCompleted(LoadRunSummary {
            job_id: 7,
            mode: LoadBenchmarkMode::SerializationJson,
            elapsed_ms: 5_000,
            terminated_reason: RunTerminationReason::TimeoutClamped,
            total_ops: 1_250_000,
            ops_per_sec: 250_000,
            latency: valid_latency,
            alloc_bytes_delta: -4096,
            alloc_count_delta: 12_000,
        }),
        ServerMessage::TraceEvent(TraceLogEvent {
            ts_us: 1_700_000_000_000_000,
            level: TraceLevel::Info,
            target: "server_control::queue".to_owned(),
            message: "job 7 started".to_owned(),
        }),
        ServerMessage::ServerError(ProtocolErrorFrame {
            code: ErrorCode::SlowConsumer,
            detail: "sustained lag exceeded 10s".to_owned(),
        }),
    ];

    let mut buf = Vec::with_capacity(1024);
    for (idx, msg) in messages.into_iter().enumerate() {
        let env = ServerEnvelope {
            v: PROTOCOL_VERSION,
            seq: idx as u64,
            ts_ms: 1_700_000_000_000 + idx as u64,
            msg,
        };
        encode_server_frame(&env, &mut buf).expect("valid server message encodes");
        let decoded: ServerEnvelope =
            serde_json::from_slice(&buf).expect("encoded server frame is valid JSON");
        assert_eq!(decoded, env);
    }

    // All 4 non-monotonic adjacent latency pairs fail on both LoadProgress and LoadCompleted.
    let invalid_latencies = [
        LatencyPercentilesUs {
            p50_us: 50,
            p95_us: 40,
            p99_us: 60,
            p999_us: 70,
            max_us: 80,
        },
        LatencyPercentilesUs {
            p50_us: 10,
            p95_us: 50,
            p99_us: 40,
            p999_us: 70,
            max_us: 80,
        },
        LatencyPercentilesUs {
            p50_us: 10,
            p95_us: 20,
            p99_us: 70,
            p999_us: 60,
            max_us: 80,
        },
        LatencyPercentilesUs {
            p50_us: 10,
            p95_us: 20,
            p99_us: 30,
            p999_us: 90,
            max_us: 80,
        },
    ];

    for bad_lat in invalid_latencies {
        buf.extend_from_slice(b"stale bytes that must be cleared");
        let progress_env = ServerEnvelope {
            v: PROTOCOL_VERSION,
            seq: 99,
            ts_ms: 1_000,
            msg: ServerMessage::LoadProgress(LoadProgressTick {
                job_id: 1,
                mode: LoadBenchmarkMode::ContentionRwLock,
                elapsed_ms: 500,
                total_ops: 100,
                ops_per_sec: 200,
                latency: bad_lat,
            }),
        };
        assert_eq!(
            encode_server_frame(&progress_env, &mut buf),
            Err(ProtocolError::InvalidLatencyOrder)
        );
        assert!(buf.is_empty(), "out buffer must be cleared on failure");

        let completed_env = ServerEnvelope {
            v: PROTOCOL_VERSION,
            seq: 100,
            ts_ms: 1_000,
            msg: ServerMessage::LoadCompleted(LoadRunSummary {
                job_id: 1,
                mode: LoadBenchmarkMode::ContentionRwLock,
                elapsed_ms: 500,
                terminated_reason: RunTerminationReason::Completed,
                total_ops: 100,
                ops_per_sec: 200,
                latency: bad_lat,
                alloc_bytes_delta: 0,
                alloc_count_delta: 0,
            }),
        };
        assert_eq!(
            validate_server_envelope(&completed_env),
            Err(ProtocolError::InvalidLatencyOrder)
        );
    }

    // Wrong version, elapsed_ms > cap, JobAccepted cap, and JS safe-int overflow fail closed.
    let wrong_v = ServerEnvelope {
        v: 2,
        seq: 1,
        ts_ms: 1,
        msg: ServerMessage::JobCancelled { job_id: 1 },
    };
    assert_eq!(
        validate_server_envelope(&wrong_v),
        Err(ProtocolError::UnsupportedVersion {
            actual: 2,
            expected: PROTOCOL_VERSION
        })
    );

    let bad_elapsed_progress = ServerEnvelope {
        v: PROTOCOL_VERSION,
        seq: 1,
        ts_ms: 1,
        msg: ServerMessage::LoadProgress(LoadProgressTick {
            job_id: 1,
            mode: LoadBenchmarkMode::ContentionMutex,
            elapsed_ms: MAX_LOAD_DURATION_MS + 1,
            total_ops: 1,
            ops_per_sec: 1,
            latency: valid_latency,
        }),
    };
    assert!(matches!(
        validate_server_envelope(&bad_elapsed_progress),
        Err(ProtocolError::FieldOutOfBounds {
            field: "elapsed_ms",
            ..
        })
    ));

    let bad_alloc_delta = ServerEnvelope {
        v: PROTOCOL_VERSION,
        seq: 1,
        ts_ms: 1,
        msg: ServerMessage::LoadCompleted(LoadRunSummary {
            job_id: 1,
            mode: LoadBenchmarkMode::ContentionMutex,
            elapsed_ms: 1_000,
            terminated_reason: RunTerminationReason::Completed,
            total_ops: 1,
            ops_per_sec: 1,
            latency: valid_latency,
            alloc_bytes_delta: i64::MIN,
            alloc_count_delta: 0,
        }),
    };
    assert!(matches!(
        validate_server_envelope(&bad_alloc_delta),
        Err(ProtocolError::FieldOutOfBounds {
            field: "alloc_bytes_delta",
            ..
        })
    ));

    let bad_job_accepted = ServerEnvelope {
        v: PROTOCOL_VERSION,
        seq: 1,
        ts_ms: 1,
        msg: ServerMessage::JobAccepted {
            job_id: 1,
            queue_position: MAX_QUEUE_DEPTH + 1,
        },
    };
    assert!(matches!(
        validate_server_envelope(&bad_job_accepted),
        Err(ProtocolError::FieldOutOfBounds {
            field: "queue_position",
            ..
        })
    ));

    // QueueStatus bounds & cross-field invariants.
    let bad_max_depth = QueueStatusSnapshot {
        active_job_id: None,
        active_mode: None,
        active_sympathy_mode: None,
        queued_count: 0,
        max_queue_depth: MAX_QUEUE_DEPTH + 1,
        spectator_count: 1,
        your_job_id: None,
        your_position: None,
    };
    assert!(matches!(
        validate_server_envelope(&ServerEnvelope {
            v: PROTOCOL_VERSION,
            seq: 1,
            ts_ms: 1,
            msg: ServerMessage::QueueStatus(bad_max_depth),
        }),
        Err(ProtocolError::FieldOutOfBounds {
            field: "max_queue_depth",
            ..
        })
    ));

    let contradictory_queues = [
        // active_job_id present without active_mode or active_sympathy_mode
        QueueStatusSnapshot {
            active_job_id: Some(1),
            active_mode: None,
            active_sympathy_mode: None,
            queued_count: 0,
            max_queue_depth: MAX_QUEUE_DEPTH,
            spectator_count: 1,
            your_job_id: None,
            your_position: None,
        },
        // both active_mode and active_sympathy_mode present simultaneously
        QueueStatusSnapshot {
            active_job_id: Some(1),
            active_mode: Some(LoadBenchmarkMode::ContentionMutex),
            active_sympathy_mode: Some(SympathyExperimentMode::FalseSharing),
            queued_count: 0,
            max_queue_depth: MAX_QUEUE_DEPTH,
            spectator_count: 1,
            your_job_id: None,
            your_position: None,
        },
        // your_position present without your_job_id
        QueueStatusSnapshot {
            active_job_id: Some(1),
            active_mode: Some(LoadBenchmarkMode::ContentionMutex),
            active_sympathy_mode: None,
            queued_count: 2,
            max_queue_depth: MAX_QUEUE_DEPTH,
            spectator_count: 1,
            your_job_id: None,
            your_position: Some(1),
        },
        // your_position == 0 (running) with no active job
        QueueStatusSnapshot {
            active_job_id: None,
            active_mode: None,
            active_sympathy_mode: None,
            queued_count: 0,
            max_queue_depth: MAX_QUEUE_DEPTH,
            spectator_count: 1,
            your_job_id: Some(1),
            your_position: Some(0),
        },
        // your_position exceeds queued_count
        QueueStatusSnapshot {
            active_job_id: Some(1),
            active_mode: Some(LoadBenchmarkMode::ContentionMutex),
            active_sympathy_mode: None,
            queued_count: 2,
            max_queue_depth: MAX_QUEUE_DEPTH,
            spectator_count: 1,
            your_job_id: Some(5),
            your_position: Some(5),
        },
    ];
    for q in contradictory_queues {
        assert_eq!(
            validate_server_envelope(&ServerEnvelope {
                v: PROTOCOL_VERSION,
                seq: 1,
                ts_ms: 1,
                msg: ServerMessage::QueueStatus(q),
            }),
            Err(ProtocolError::InvalidQueueState)
        );
    }

    // Oversized trace target/message and error detail fail closed.
    let bad_trace = ServerEnvelope {
        v: PROTOCOL_VERSION,
        seq: 100,
        ts_ms: 1_000,
        msg: ServerMessage::TraceEvent(TraceLogEvent {
            ts_us: 1,
            level: TraceLevel::Warn,
            target: "t".repeat(MAX_TRACE_TARGET_BYTES + 1),
            message: "ok".to_owned(),
        }),
    };
    assert!(matches!(
        encode_server_frame(&bad_trace, &mut buf),
        Err(ProtocolError::FieldOutOfBounds {
            field: "target",
            ..
        })
    ));

    let bad_trace_msg = ServerEnvelope {
        v: PROTOCOL_VERSION,
        seq: 101,
        ts_ms: 1_000,
        msg: ServerMessage::TraceEvent(TraceLogEvent {
            ts_us: 1,
            level: TraceLevel::Error,
            target: "ok".to_owned(),
            message: "m".repeat(MAX_TRACE_MESSAGE_BYTES + 1),
        }),
    };
    assert!(matches!(
        encode_server_frame(&bad_trace_msg, &mut buf),
        Err(ProtocolError::FieldOutOfBounds {
            field: "message",
            ..
        })
    ));

    let bad_err_detail = ServerEnvelope {
        v: PROTOCOL_VERSION,
        seq: 102,
        ts_ms: 1_000,
        msg: ServerMessage::ServerError(ProtocolErrorFrame {
            code: ErrorCode::OutOfBounds,
            detail: "d".repeat(MAX_ERROR_DETAIL_BYTES + 1),
        }),
    };
    assert!(matches!(
        encode_server_frame(&bad_err_detail, &mut buf),
        Err(ProtocolError::FieldOutOfBounds {
            field: "detail",
            ..
        })
    ));
}

#[test]
fn oracle_6_rkyv_roundtrip_and_fault_injection() {
    let payload = BenchPayload {
        id: 42,
        ts_ns: 9_876_543_210,
        flags: 0xDEAD_BEEF,
        tags: vec![
            "load".to_owned(),
            "rkyv".to_owned(),
            "zero-copy-marker".to_owned(),
        ],
        data: (0u8..=127u8).collect(),
    };

    let archived_bytes = archive_bench_payload(&payload).expect("valid payload archives");
    let view = access_bench_payload(&archived_bytes).expect("valid archive passes bytecheck");
    assert_eq!(view.id.to_native(), payload.id);
    assert_eq!(view.ts_ns.to_native(), payload.ts_ns);
    assert_eq!(view.flags.to_native(), payload.flags);
    assert_eq!(view.tags.len(), payload.tags.len());
    for (archived_tag, expected_tag) in view.tags.iter().zip(&payload.tags) {
        assert_eq!(archived_tag.as_str(), expected_tag.as_str());
    }
    assert_eq!(view.data.as_slice(), payload.data.as_slice());

    // Worst-case max-valid BenchPayload (16 tags * 32 B + 4,096 B data) fits within MAX_BENCH_ARCHIVE_BYTES.
    let max_payload = BenchPayload {
        id: MAX_SAFE_JS_INT,
        ts_ns: MAX_SAFE_JS_INT,
        flags: u32::MAX,
        tags: vec!["t".repeat(MAX_BENCH_TAG_BYTES); MAX_BENCH_TAGS],
        data: vec![0x5A; MAX_BENCH_DATA_BYTES],
    };
    let max_archived = archive_bench_payload(&max_payload).expect("max-valid payload must archive");
    assert!(max_archived.len() <= MAX_BENCH_ARCHIVE_BYTES);
    let max_view = access_bench_payload(&max_archived).expect("max-valid archive must verify");
    assert_eq!(max_view.tags.len(), MAX_BENCH_TAGS);
    assert_eq!(max_view.data.len(), MAX_BENCH_DATA_BYTES);

    // Oversized archive rejected before bytecheck.
    let too_big = vec![0u8; MAX_BENCH_ARCHIVE_BYTES + 1];
    assert_eq!(
        access_bench_payload(&too_big),
        Err(ProtocolError::ArchiveTooLarge {
            actual: MAX_BENCH_ARCHIVE_BYTES + 1,
            max: MAX_BENCH_ARCHIVE_BYTES,
        })
    );

    // Unaligned sub-slice rejected cleanly without panic.
    let mut padded = Vec::with_capacity(archived_bytes.len() + 1);
    padded.push(0xAA);
    padded.extend_from_slice(&archived_bytes);
    assert_eq!(
        access_bench_payload(&padded[1..]),
        Err(ProtocolError::InvalidArchive)
    );

    // Every truncation 0..len fails cleanly with zero panics.
    for trunc_len in 0..archived_bytes.len() {
        assert_eq!(
            access_bench_payload(&archived_bytes[..trunc_len]),
            Err(ProtocolError::InvalidArchive),
            "truncation at {trunc_len} must fail"
        );
    }

    // Targeted corruption #1: corrupt UTF-8 bytes inside archived tag string -> Err(InvalidArchive).
    let marker = b"zero-copy-marker";
    let marker_pos = archived_bytes
        .windows(marker.len())
        .position(|w| w == marker)
        .expect("marker tag bytes exist in archive");
    let mut bad_utf8 = archived_bytes.clone();
    bad_utf8[marker_pos] = 0xFF;
    bad_utf8[marker_pos + 1] = 0xFE;
    assert_eq!(
        access_bench_payload(&bad_utf8),
        Err(ProtocolError::InvalidArchive),
        "corrupted UTF-8 inside archived string must fail bytecheck"
    );

    // Targeted corruption #2: corrupt root struct trailing bytes (RelPtr / lengths) -> Err(InvalidArchive).
    let mut bad_root = archived_bytes.clone();
    let root_tail_start = bad_root.len().saturating_sub(16);
    for b in &mut bad_root[root_tail_start..] {
        *b ^= 0xFF;
    }
    assert_eq!(
        access_bench_payload(&bad_root),
        Err(ProtocolError::InvalidArchive),
        "corrupted root metadata/pointers must fail bytecheck"
    );

    // Exhaustive single-byte flip sweep: never panics and must reject multiple structural bytes.
    let mut rejected_count = 0usize;
    for idx in 0..archived_bytes.len() {
        let mut mutated = archived_bytes.clone();
        mutated[idx] ^= 0xFF;
        if matches!(
            access_bench_payload(&mutated),
            Err(ProtocolError::InvalidArchive)
        ) {
            rejected_count += 1;
        }
    }
    assert!(
        rejected_count > 0,
        "bytecheck must reject flipped metadata/UTF-8 bytes"
    );

    // Payload validation caps enforced prior to archiving.
    let too_many_tags = BenchPayload {
        tags: vec!["x".to_owned(); MAX_BENCH_TAGS + 1],
        ..payload.clone()
    };
    assert!(matches!(
        validate_bench_payload(&too_many_tags),
        Err(ProtocolError::FieldOutOfBounds { field: "tags", .. })
    ));

    let tag_too_long = BenchPayload {
        tags: vec!["a".repeat(MAX_BENCH_TAG_BYTES + 1)],
        ..payload.clone()
    };
    assert!(matches!(
        validate_bench_payload(&tag_too_long),
        Err(ProtocolError::FieldOutOfBounds { field: "tag", .. })
    ));

    let data_too_long = BenchPayload {
        data: vec![1u8; MAX_BENCH_DATA_BYTES + 1],
        ..payload
    };
    assert!(matches!(
        validate_bench_payload(&data_too_long),
        Err(ProtocolError::FieldOutOfBounds { field: "data", .. })
    ));
}

#[test]
fn oracle_7_property_invariants_no_panics_and_bounds_hold() {
    // Deterministic xorshift64 fuzz sweep over arbitrary bytes 0..=32_768 B.
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next_u64 = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };

    let sample_lengths = [
        0,
        1,
        7,
        16,
        64,
        255,
        1_024,
        MAX_BENCH_ARCHIVE_BYTES,
        MAX_BENCH_ARCHIVE_BYTES + 1,
        MAX_CLIENT_FRAME_BYTES,
        MAX_CLIENT_FRAME_BYTES + 1,
        32_768,
    ];

    for &len in &sample_lengths {
        for _ in 0..16 {
            let mut buf = vec![0u8; len];
            for byte in &mut buf {
                *byte = (next_u64() & 0xFF) as u8;
            }
            let _ = decode_client_frame(&buf);
            let _ = access_bench_payload(&buf);
        }
    }

    // Property: every ValidatedLoadJob that passes TryFrom satisfies all compile-time bounds.
    for _ in 0..512 {
        let req = LoadJobRequest {
            mode: LoadBenchmarkMode::ContentionMutex,
            concurrency: (next_u64() % 128) as u16,
            duration_ms: (next_u64() % 10_000) as u32,
            payload_bytes: (next_u64() % 8_192) as u16,
        };
        if let Ok(job) = ValidatedLoadJob::try_from(req) {
            assert!((MIN_LOAD_CONCURRENCY..=MAX_LOAD_CONCURRENCY).contains(&job.concurrency()));
            assert!((MIN_LOAD_DURATION_MS..=MAX_LOAD_DURATION_MS).contains(&job.duration_ms()));
            assert!(
                (MIN_LOAD_PAYLOAD_BYTES..=MAX_LOAD_PAYLOAD_BYTES).contains(&job.payload_bytes())
            );
        }
    }
}

#[test]
fn oracle_8_typescript_export_completeness_and_parity() {
    let out_dir =
        std::env::temp_dir().join(format!("web-rust-ts-export-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&out_dir);
    fs::create_dir_all(&out_dir).expect("temp ts export dir creates");

    ClientEnvelope::export_all_to(&out_dir).expect("ClientEnvelope TS export succeeds");
    ServerEnvelope::export_all_to(&out_dir).expect("ServerEnvelope TS export succeeds");

    let expected_files: BTreeSet<&str> = [
        "ClientEnvelope.ts",
        "ClientMessage.ts",
        "ErrorCode.ts",
        "LatencyPercentilesUs.ts",
        "LoadBenchmarkMode.ts",
        "LoadJobRequest.ts",
        "LoadProgressTick.ts",
        "LoadRunSummary.ts",
        "ProtocolErrorFrame.ts",
        "QueueStatusSnapshot.ts",
        "RaftActionAck.ts",
        "RaftChaosAction.ts",
        "RaftEventKind.ts",
        "RaftEventRecord.ts",
        "RaftLogEntry.ts",
        "RaftNodeView.ts",
        "RaftPacketView.ts",
        "RaftReplayOutcome.ts",
        "RaftReplayRequest.ts",
        "RaftResetRequest.ts",
        "RaftRole.ts",
        "RaftRpcKind.ts",
        "RaftScenarioPreset.ts",
        "RaftScheduledFault.ts",
        "RaftStateSnapshot.ts",
        "RejectionCode.ts",
        "RunTerminationReason.ts",
        "ServerEnvelope.ts",
        "ServerMessage.ts",
        "SympathyExperimentMode.ts",
        "SympathyHalfMetrics.ts",
        "SympathyJobRequest.ts",
        "SympathyPhase.ts",
        "SympathyProgressTick.ts",
        "SympathyRunSummary.ts",
        "TelemetrySnapshot.ts",
        "TraceLevel.ts",
        "TraceLogEvent.ts",
        "WalAppendOutcome.ts",
        "WalAppendRequest.ts",
        "WalFaultKind.ts",
        "WalFaultSimRequest.ts",
        "WalFaultSimulation.ts",
        "WalFrameDetail.ts",
        "WalFrameSummary.ts",
        "WalInspectFrameRequest.ts",
        "WalLookupOutcome.ts",
        "WalLookupRequest.ts",
        "WalLookupStatus.ts",
        "WalReplayStep.ts",
        "WalReplayStepStatus.ts",
        "WalStateSnapshot.ts",
    ]
    .into_iter()
    .collect();

    let mut actual_files = BTreeSet::new();
    for entry in fs::read_dir(&out_dir).expect("read ts export dir") {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|e| e.to_str()) == Some("ts") {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .expect("valid UTF-8 file name")
                .to_owned();
            let contents = fs::read_to_string(&path).expect("read generated .ts file");
            assert!(
                !contents.is_empty(),
                "generated TS file {name} must not be empty"
            );
            assert!(
                !contents.contains("bigint"),
                "generated TS file {name} must not contain bigint:\n{contents}"
            );
            actual_files.insert(name);
        }
    }

    let expected_owned: BTreeSet<String> = expected_files.iter().map(|s| (*s).to_owned()).collect();
    assert_eq!(
        actual_files, expected_owned,
        "exported TS bindings must match exact 52 Phase 1 + Sympathy + Binary WAL + Raft Chaos wire types"
    );

    let client_msg_ts =
        fs::read_to_string(out_dir.join("ClientMessage.ts")).expect("ClientMessage.ts exported");
    assert!(
        client_msg_ts.contains("\"type\": \"submit_load_job\"")
            && client_msg_ts.contains("\"payload\":"),
        "ClientMessage.ts must preserve adjacently-tagged snake_case wire shape:\n{client_msg_ts}"
    );

    let server_msg_ts =
        fs::read_to_string(out_dir.join("ServerMessage.ts")).expect("ServerMessage.ts exported");
    assert!(
        server_msg_ts.contains("\"type\": \"telemetry_tick\"")
            && server_msg_ts.contains("\"payload\":"),
        "ServerMessage.ts must preserve adjacently-tagged snake_case wire shape:\n{server_msg_ts}"
    );

    // If committed web-ui generated protocol bindings exist (Spec 05+), verify exact parity.
    let committed_dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web-ui/src/generated/protocol");
    if committed_dir.is_dir() {
        for file_name in &expected_owned {
            let expected = fs::read_to_string(out_dir.join(file_name)).expect("generated file");
            let committed =
                fs::read_to_string(committed_dir.join(file_name)).unwrap_or_else(|_| {
                    panic!(
                        "missing committed TS binding: {}",
                        committed_dir.join(file_name).display()
                    )
                });
            assert_eq!(
                committed, expected,
                "committed TS binding {file_name} drifted from protocol-schema"
            );
        }
    }

    let _ = fs::remove_dir_all(&out_dir);
}

#[test]
fn oracle_9_sympathy_protocol_contracts_and_validation() {
    // 1. Valid False Sharing and AoS vs SoA ingress decoding at min/max boundaries.
    let fs_valid = ClientEnvelope {
        v: PROTOCOL_VERSION,
        msg: ClientMessage::SubmitSympathyJob(SympathyJobRequest::FalseSharing {
            threads: SYMPATHY_MIN_THREADS,
            iterations_per_thread: SYMPATHY_MIN_ITERS_PER_THREAD,
        }),
    };
    let decoded_fs =
        decode_client_frame(&serde_json::to_vec(&fs_valid).expect("encode fs")).expect("decode fs");
    assert_eq!(
        decoded_fs,
        ValidatedClientCommand::SubmitSympathyJob(ValidatedSympathyJob::FalseSharing {
            threads: SYMPATHY_MIN_THREADS,
            iterations_per_thread: SYMPATHY_MIN_ITERS_PER_THREAD,
        })
    );

    let aos_valid = ClientEnvelope {
        v: PROTOCOL_VERSION,
        msg: ClientMessage::SubmitSympathyJob(SympathyJobRequest::AosVsSoa {
            entity_count: SYMPATHY_MAX_ENTITIES,
            passes: SYMPATHY_MAX_PASSES,
        }),
    };
    let decoded_aos = decode_client_frame(&serde_json::to_vec(&aos_valid).expect("encode aos"))
        .expect("decode aos");
    assert_eq!(
        decoded_aos,
        ValidatedClientCommand::SubmitSympathyJob(ValidatedSympathyJob::AosVsSoa {
            entity_count: SYMPATHY_MAX_ENTITIES,
            passes: SYMPATHY_MAX_PASSES,
        })
    );

    // 2. Reject unknown fields & cross-mode fields strictly on tagged SympathyJobRequest.
    let unknown_field = br#"{"v":1,"msg":{"type":"submit_sympathy_job","payload":{"mode":"false_sharing","threads":4,"iterations_per_thread":1000000,"evil":true}}}"#;
    assert_eq!(
        decode_client_frame(unknown_field),
        Err(ProtocolError::MalformedJson)
    );
    let cross_mode_field = br#"{"v":1,"msg":{"type":"submit_sympathy_job","payload":{"mode":"false_sharing","threads":4,"iterations_per_thread":1000000,"entity_count":65536}}}"#;
    assert_eq!(
        decode_client_frame(cross_mode_field),
        Err(ProtocolError::MalformedJson)
    );

    // 3. Reject every out-of-bounds parameter cleanly.
    let bad_requests = [
        (
            SympathyJobRequest::FalseSharing {
                threads: SYMPATHY_MIN_THREADS - 1,
                iterations_per_thread: SYMPATHY_MIN_ITERS_PER_THREAD,
            },
            "threads",
        ),
        (
            SympathyJobRequest::FalseSharing {
                threads: SYMPATHY_MAX_THREADS + 1,
                iterations_per_thread: SYMPATHY_MIN_ITERS_PER_THREAD,
            },
            "threads",
        ),
        (
            SympathyJobRequest::FalseSharing {
                threads: 4,
                iterations_per_thread: SYMPATHY_MIN_ITERS_PER_THREAD - 1,
            },
            "iterations_per_thread",
        ),
        (
            SympathyJobRequest::FalseSharing {
                threads: 4,
                iterations_per_thread: SYMPATHY_MAX_ITERS_PER_THREAD + 1,
            },
            "iterations_per_thread",
        ),
        (
            SympathyJobRequest::AosVsSoa {
                entity_count: SYMPATHY_MIN_ENTITIES - 1,
                passes: 4,
            },
            "entity_count",
        ),
        (
            SympathyJobRequest::AosVsSoa {
                entity_count: SYMPATHY_MAX_ENTITIES + 1,
                passes: 4,
            },
            "entity_count",
        ),
        (
            SympathyJobRequest::AosVsSoa {
                entity_count: SYMPATHY_MIN_ENTITIES,
                passes: SYMPATHY_MIN_PASSES - 1,
            },
            "passes",
        ),
        (
            SympathyJobRequest::AosVsSoa {
                entity_count: SYMPATHY_MIN_ENTITIES,
                passes: SYMPATHY_MAX_PASSES + 1,
            },
            "passes",
        ),
    ];

    for (req, expected_field) in bad_requests {
        let raw = serde_json::to_vec(&ClientEnvelope {
            v: PROTOCOL_VERSION,
            msg: ClientMessage::SubmitSympathyJob(req),
        })
        .expect("serialize bad req");
        assert!(
            matches!(
                decode_client_frame(&raw),
                Err(ProtocolError::FieldOutOfBounds { field, .. }) if field == expected_field
            ),
            "expected FieldOutOfBounds on {expected_field}"
        );
    }

    // 4. ServerMessage::QueueStatus with active_sympathy_mode encodes cleanly.
    let mut buf = Vec::new();
    let sympathy_queue = ServerEnvelope {
        v: PROTOCOL_VERSION,
        seq: 10,
        ts_ms: 1_700_000_000_000,
        msg: ServerMessage::QueueStatus(QueueStatusSnapshot {
            active_job_id: Some(42),
            active_mode: None,
            active_sympathy_mode: Some(SympathyExperimentMode::AosVsSoa),
            queued_count: 1,
            max_queue_depth: MAX_QUEUE_DEPTH,
            spectator_count: 3,
            your_job_id: Some(42),
            your_position: Some(0),
        }),
    };
    encode_server_frame(&sympathy_queue, &mut buf).expect("sympathy queue encodes");

    // 5. SympathyProgress and SympathyCompleted round-trip & validation bounds.
    let progress = ServerEnvelope {
        v: PROTOCOL_VERSION,
        seq: 11,
        ts_ms: 1_700_000_000_150,
        msg: ServerMessage::SympathyProgress(SympathyProgressTick {
            job_id: 42,
            mode: SympathyExperimentMode::FalseSharing,
            phase: SympathyPhase::Baseline,
            elapsed_ms: 150,
            progress_pct: 50,
            ops_completed: 2_000_000,
        }),
    };
    encode_server_frame(&progress, &mut buf).expect("sympathy progress encodes");

    let mut bad_progress = progress.clone();
    if let ServerMessage::SympathyProgress(ref mut p) = bad_progress.msg {
        p.progress_pct = 101;
    }
    assert!(matches!(
        validate_server_envelope(&bad_progress),
        Err(ProtocolError::FieldOutOfBounds {
            field: "progress_pct",
            ..
        })
    ));

    let half = SympathyHalfMetrics {
        elapsed_us: 12_500,
        total_ops: 40_000_000,
        ops_per_sec: 3_200_000_000,
        ns_per_op_x100: 31,
        bytes_processed: 320_000_000,
        cache_line_util_pct: 25,
        checksum: 40_000_000,
        terminated_reason: RunTerminationReason::Completed,
    };
    let summary = ServerEnvelope {
        v: PROTOCOL_VERSION,
        seq: 12,
        ts_ms: 1_700_000_000_500,
        msg: ServerMessage::SympathyCompleted(SympathyRunSummary {
            job_id: 42,
            mode: SympathyExperimentMode::FalseSharing,
            effective_threads: 4,
            host_available_parallelism: 2,
            elapsed_ms: 350,
            terminated_reason: RunTerminationReason::Completed,
            baseline: half,
            optimized: SympathyHalfMetrics {
                elapsed_us: 3_100,
                ns_per_op_x100: 8,
                cache_line_util_pct: 100,
                ..half
            },
            speedup_x100: 388,
            alloc_bytes_delta: 0,
            alloc_count_delta: 0,
        }),
    };
    encode_server_frame(&summary, &mut buf).expect("sympathy summary encodes");
    let decoded_summary: ServerEnvelope =
        serde_json::from_slice(&buf).expect("round-trip sympathy summary");
    assert_eq!(decoded_summary, summary);

    let mut bad_speedup = summary.clone();
    if let ServerMessage::SympathyCompleted(ref mut s) = bad_speedup.msg {
        s.speedup_x100 = SYMPATHY_MAX_SPEEDUP_X100 + 1;
    }
    assert!(matches!(
        validate_server_envelope(&bad_speedup),
        Err(ProtocolError::FieldOutOfBounds {
            field: "speedup_x100",
            ..
        })
    ));

    // Additional egress validation boundaries for SympathyProgress & SympathyCompleted.
    let mut bad_prog_elapsed = progress.clone();
    if let ServerMessage::SympathyProgress(ref mut p) = bad_prog_elapsed.msg {
        p.elapsed_ms = MAX_LOAD_DURATION_MS + 1;
    }
    assert!(matches!(
        validate_server_envelope(&bad_prog_elapsed),
        Err(ProtocolError::FieldOutOfBounds {
            field: "elapsed_ms",
            ..
        })
    ));

    for (mutate, expected_field) in [
        (
            Box::new(|s: &mut SympathyRunSummary| s.effective_threads = 0)
                as Box<dyn Fn(&mut SympathyRunSummary)>,
            "effective_threads",
        ),
        (
            Box::new(|s: &mut SympathyRunSummary| s.effective_threads = SYMPATHY_MAX_THREADS + 1),
            "effective_threads",
        ),
        (
            Box::new(|s: &mut SympathyRunSummary| s.host_available_parallelism = 0),
            "host_available_parallelism",
        ),
        (
            Box::new(|s: &mut SympathyRunSummary| s.elapsed_ms = MAX_LOAD_DURATION_MS + 1),
            "elapsed_ms",
        ),
        (
            Box::new(|s: &mut SympathyRunSummary| s.alloc_bytes_delta = i64::MIN),
            "alloc_bytes_delta",
        ),
        (
            Box::new(|s: &mut SympathyRunSummary| s.baseline.cache_line_util_pct = 0),
            "cache_line_util_pct",
        ),
        (
            Box::new(|s: &mut SympathyRunSummary| s.optimized.cache_line_util_pct = 101),
            "cache_line_util_pct",
        ),
    ] {
        let mut mutated = summary.clone();
        if let ServerMessage::SympathyCompleted(ref mut s) = mutated.msg {
            mutate(s);
        }
        assert!(
            matches!(
                validate_server_envelope(&mutated),
                Err(ProtocolError::FieldOutOfBounds { field, .. }) if field == expected_field
            ),
            "expected FieldOutOfBounds on {expected_field}"
        );
    }
}

#[test]
fn oracle_10_binary_wal_protocol_contracts_and_validation() {
    // 1. Valid WAL client commands decode cleanly with trimming.
    let append_raw = serde_json::to_vec(&ClientEnvelope {
        v: PROTOCOL_VERSION,
        msg: ClientMessage::WalAppend(WalAppendRequest {
            key: "  node:wal  ".to_owned(),
            value: "hello binary wal".to_owned(),
        }),
    })
    .expect("encode append");
    match decode_client_frame(&append_raw).expect("decode append") {
        ValidatedClientCommand::WalAppend(cmd) => {
            assert_eq!(cmd.key(), "node:wal");
            assert_eq!(cmd.value(), "hello binary wal");
        }
        other => panic!("unexpected command: {other:?}"),
    }

    let lookup_raw = serde_json::to_vec(&ClientEnvelope {
        v: PROTOCOL_VERSION,
        msg: ClientMessage::WalLookup(WalLookupRequest {
            key: "node:wal".to_owned(),
        }),
    })
    .expect("encode lookup");
    assert!(matches!(
        decode_client_frame(&lookup_raw),
        Ok(ValidatedClientCommand::WalLookup(_))
    ));

    let inspect_raw = serde_json::to_vec(&ClientEnvelope {
        v: PROTOCOL_VERSION,
        msg: ClientMessage::WalInspectFrame(WalInspectFrameRequest { seq: 1 }),
    })
    .expect("encode inspect");
    assert!(matches!(
        decode_client_frame(&inspect_raw),
        Ok(ValidatedClientCommand::WalInspectFrame(cmd)) if cmd.seq() == 1
    ));

    let fault_raw = serde_json::to_vec(&ClientEnvelope {
        v: PROTOCOL_VERSION,
        msg: ClientMessage::WalSimulateFault(WalFaultSimRequest {
            fault: WalFaultKind::BitFlipPayload,
            target_seq: Some(3),
        }),
    })
    .expect("encode fault");
    assert!(matches!(
        decode_client_frame(&fault_raw),
        Ok(ValidatedClientCommand::WalSimulateFault(cmd))
            if cmd.fault() == WalFaultKind::BitFlipPayload && cmd.target_seq() == Some(3)
    ));

    // 2. Reject unknown fields on all 4 WAL commands, control/Unicode whitespace before trim,
    // empty/oversized/non-ASCII keys/values, and seq == 0.
    for unknown in [
        br#"{"v":1,"msg":{"type":"wal_append","payload":{"key":"a","value":"b","extra":1}}}"#.as_slice(),
        br#"{"v":1,"msg":{"type":"wal_lookup","payload":{"key":"a","extra":1}}}"#.as_slice(),
        br#"{"v":1,"msg":{"type":"wal_inspect_frame","payload":{"seq":1,"extra":1}}}"#.as_slice(),
        br#"{"v":1,"msg":{"type":"wal_simulate_fault","payload":{"fault":"bit_flip_payload","target_seq":null,"extra":1}}}"#.as_slice(),
    ] {
        assert_eq!(
            decode_client_frame(unknown),
            Err(ProtocolError::MalformedJson)
        );
    }

    for bad_msg in [
        ClientMessage::WalAppend(WalAppendRequest {
            key: "   ".to_owned(),
            value: "ok".to_owned(),
        }),
        ClientMessage::WalAppend(WalAppendRequest {
            key: "\n\tfoo\r".to_owned(),
            value: "ok".to_owned(),
        }),
        ClientMessage::WalAppend(WalAppendRequest {
            key: "\u{00A0}foo".to_owned(),
            value: "ok".to_owned(),
        }),
        ClientMessage::WalAppend(WalAppendRequest {
            key: "ok".to_owned(),
            value: "val\u{2003}".to_owned(),
        }),
        ClientMessage::WalAppend(WalAppendRequest {
            key: "a".repeat(WAL_MAX_KEY_BYTES + 1),
            value: "ok".to_owned(),
        }),
        ClientMessage::WalAppend(WalAppendRequest {
            key: "bad\nkey".to_owned(),
            value: "ok".to_owned(),
        }),
        ClientMessage::WalAppend(WalAppendRequest {
            key: "ok".to_owned(),
            value: "v".repeat(WAL_MAX_VALUE_BYTES + 1),
        }),
        ClientMessage::WalAppend(WalAppendRequest {
            key: "ok".to_owned(),
            value: "non-ascii-\u{00E9}".to_owned(),
        }),
        ClientMessage::WalInspectFrame(WalInspectFrameRequest { seq: 0 }),
        ClientMessage::WalSimulateFault(WalFaultSimRequest {
            fault: WalFaultKind::TornWriteTail,
            target_seq: Some(0),
        }),
    ] {
        let raw = serde_json::to_vec(&ClientEnvelope {
            v: PROTOCOL_VERSION,
            msg: bad_msg,
        })
        .expect("serialize bad wal req");
        assert!(matches!(
            decode_client_frame(&raw),
            Err(ProtocolError::FieldOutOfBounds { .. })
        ));
    }

    // 3. All 5 WAL ServerMessage variants encode & round-trip cleanly.
    let summary = WalFrameSummary {
        seq: 1,
        segment_id: 1,
        offset: 0,
        frame_len: 26,
        crc32: 0x1234_5678,
        timestamp_ms: 1_700_000_000_000,
        key: "k1".to_owned(),
        value: "value1".to_owned(),
    };
    let detail = WalFrameDetail {
        summary: summary.clone(),
        frame_hex: "00".repeat(26),
        key_offset: 18,
        key_len: 2,
        value_offset: 20,
        value_len: 6,
    };
    let envelopes = [
        ServerMessage::WalSnapshot(WalStateSnapshot {
            active_segment_id: 1,
            active_segment_bytes: 26,
            segment_max_bytes: WAL_SEGMENT_MAX_BYTES,
            segment_count: 1,
            max_segments: WAL_MAX_SEGMENTS,
            total_disk_bytes: 26,
            total_frames: 1,
            live_keys: 1,
            rotation_count: 0,
            bloom_bits: WAL_BLOOM_BITS,
            bloom_hashes: WAL_BLOOM_HASHES,
            bloom_set_bits: 5,
            bloom_fpr_x10000: 0,
            last_write_us: 14,
            last_fsync_us: 420,
            recent_frames: vec![summary],
        }),
        ServerMessage::WalAppendResult(WalAppendOutcome {
            frame: detail.clone(),
            write_us: 14,
            fsync_us: 420,
            rotated: false,
            evicted_segments: 0,
        }),
        ServerMessage::WalLookupResult(WalLookupOutcome {
            key: "k1".to_owned(),
            status: WalLookupStatus::DiskHit,
            disk_reads: 1,
            elapsed_us: 25,
            disk_read_us: 19,
            bloom_probe_indices: vec![1, 2, 3, 4, 5],
            crc_verified: true,
            frame: Some(detail.clone()),
        }),
        ServerMessage::WalFrameInspection(detail),
        ServerMessage::WalFaultResult(WalFaultSimulation {
            fault: WalFaultKind::BitFlipPayload,
            segment_id: 1,
            target_seq: 1,
            mutated_offset: 20,
            byte_before: b'v',
            byte_after: b'v' ^ 1,
            bit_index: 0,
            total_frames_before: 1,
            valid_frames_recovered: 0,
            corrupt_offset: 0,
            truncated_bytes: 26,
            expected_crc32: Some(0x1234_5678),
            observed_crc32: Some(0xDEAD_BEEF),
            replay_us: 18,
            steps: vec![WalReplayStep {
                frame_index: 0,
                offset: 0,
                frame_len: 26,
                status: WalReplayStepStatus::CorruptCrc,
                stored_crc32: Some(0x1234_5678),
                computed_crc32: Some(0xDEAD_BEEF),
                key: Some("k1".to_owned()),
            }],
            damaged_frame_hex: "aa".repeat(26),
            damaged_rel_offset: Some(20),
        }),
    ];

    let mut buf = Vec::new();
    for (i, msg) in envelopes.into_iter().enumerate() {
        let env = ServerEnvelope {
            v: PROTOCOL_VERSION,
            seq: (i + 1) as u64,
            ts_ms: 1_700_000_000_000,
            msg,
        };
        encode_server_frame(&env, &mut buf).expect("wal server msg encodes");
        let roundtrip: ServerEnvelope = serde_json::from_slice(&buf).expect("roundtrip wal env");
        assert_eq!(roundtrip, env);
    }

    // 4. Reject malformed WalFrameDetail (empty hex, seq == 0, mismatched frame_len).
    let bad_detail = ServerEnvelope {
        v: PROTOCOL_VERSION,
        seq: 99,
        ts_ms: 1_700_000_000_000,
        msg: ServerMessage::WalFrameInspection(WalFrameDetail {
            summary: WalFrameSummary {
                seq: 1,
                segment_id: 1,
                offset: 0,
                frame_len: 26,
                crc32: 0x1234_5678,
                timestamp_ms: 1_700_000_000_000,
                key: "k1".to_owned(),
                value: "value1".to_owned(),
            },
            frame_hex: String::new(),
            key_offset: 18,
            key_len: 2,
            value_offset: 20,
            value_len: 6,
        }),
    };
    assert!(matches!(
        validate_server_envelope(&bad_detail),
        Err(ProtocolError::FieldOutOfBounds {
            field: "frame_hex",
            ..
        })
    ));

    let bad_seq = ServerEnvelope {
        v: PROTOCOL_VERSION,
        seq: 100,
        ts_ms: 1_700_000_000_000,
        msg: ServerMessage::WalFrameInspection(WalFrameDetail {
            summary: WalFrameSummary {
                seq: 0,
                segment_id: 1,
                offset: 0,
                frame_len: 20,
                crc32: 1,
                timestamp_ms: 1_700_000_000_000,
                key: "a".to_owned(),
                value: "b".to_owned(),
            },
            frame_hex: "00".repeat(20),
            key_offset: 18,
            key_len: 1,
            value_offset: 19,
            value_len: 1,
        }),
    };
    assert!(matches!(
        validate_server_envelope(&bad_seq),
        Err(ProtocolError::FieldOutOfBounds { field: "seq", .. })
    ));
}

#[test]
fn oracle_raft_wire_validation_worst_case_size_and_roundtrip() {
    // 1. Valid client frames decode cleanly.
    let valid_frames = [
        ClientEnvelope {
            v: PROTOCOL_VERSION,
            msg: ClientMessage::RaftAction(RaftChaosAction::KillLeader),
        },
        ClientEnvelope {
            v: PROTOCOL_VERSION,
            msg: ClientMessage::RaftAction(RaftChaosAction::Propose {
                command: "  tx=42  ".to_owned(),
                target_node: Some(2),
            }),
        },
        ClientEnvelope {
            v: PROTOCOL_VERSION,
            msg: ClientMessage::RaftAction(RaftChaosAction::SetNetworkFaults {
                delay_ms: RAFT_MAX_DELAY_MS,
                drop_rate_pct: RAFT_MAX_DROP_RATE_PCT,
            }),
        },
        ClientEnvelope {
            v: PROTOCOL_VERSION,
            msg: ClientMessage::RaftReset(RaftResetRequest {
                seed: RAFT_DEFAULT_SEED,
            }),
        },
        ClientEnvelope {
            v: PROTOCOL_VERSION,
            msg: ClientMessage::RaftReplay(RaftReplayRequest {
                seed: RAFT_DEFAULT_SEED,
                preset: RaftScenarioPreset::SplitBrainRollback,
                horizon_ms: 3_000,
                schedule: vec![],
            }),
        },
        ClientEnvelope {
            v: PROTOCOL_VERSION,
            msg: ClientMessage::RaftReplay(RaftReplayRequest {
                seed: 7,
                preset: RaftScenarioPreset::CustomSchedule,
                horizon_ms: 2_000,
                schedule: vec![RaftScheduledFault {
                    at_ms: 500,
                    action: RaftChaosAction::KillNode { node_id: 3 },
                }],
            }),
        },
    ];
    for env in &valid_frames {
        let raw = serde_json::to_vec(env).expect("serialize valid raft client env");
        assert!(
            decode_client_frame(&raw).is_ok(),
            "expected valid raft client frame to decode: {env:?}"
        );
    }

    // 2. Hostile / out-of-bounds inputs rejected fail-closed.
    let invalid_raws: &[&[u8]] = &[
        br#"{"v":1,"msg":{"type":"raft_action","payload":{"action":"kill_node","node_id":0}}}"#,
        br#"{"v":1,"msg":{"type":"raft_action","payload":{"action":"restart_node","node_id":6}}}"#,
        br#"{"v":1,"msg":{"type":"raft_action","payload":{"action":"set_network_faults","delay_ms":1001,"drop_rate_pct":0}}}"#,
        br#"{"v":1,"msg":{"type":"raft_action","payload":{"action":"set_network_faults","delay_ms":0,"drop_rate_pct":51}}}"#,
        br#"{"v":1,"msg":{"type":"raft_action","payload":{"action":"propose","command":"   ","target_node":null}}}"#,
        br#"{"v":1,"msg":{"type":"raft_action","payload":{"action":"propose","command":"012345678901234567890123456789012","target_node":null}}}"#,
        br#"{"v":1,"msg":{"type":"raft_action","payload":{"action":"propose","command":"bad\nline","target_node":null}}}"#,
        br#"{"v":1,"msg":{"type":"raft_action","payload":{"action":"kill_leader","extra":1}}}"#,
        br#"{"v":1,"msg":{"type":"raft_reset","payload":{"seed":9007199254740992}}}"#,
        br#"{"v":1,"msg":{"type":"raft_replay","payload":{"seed":1,"preset":"leader_failover","horizon_ms":50,"schedule":[]}}}"#,
        br#"{"v":1,"msg":{"type":"raft_replay","payload":{"seed":1,"preset":"leader_failover","horizon_ms":10001,"schedule":[]}}}"#,
        br#"{"v":1,"msg":{"type":"raft_replay","payload":{"seed":1,"preset":"leader_failover","horizon_ms":2000,"schedule":[{"at_ms":100,"action":{"action":"kill_leader"}}]}}}"#,
        br#"{"v":1,"msg":{"type":"raft_replay","payload":{"seed":1,"preset":"custom_schedule","horizon_ms":500,"schedule":[{"at_ms":600,"action":{"action":"kill_leader"}}]}}}"#,
    ];
    for raw in invalid_raws {
        assert!(
            decode_client_frame(raw).is_err(),
            "expected hostile raft frame to fail: {}",
            String::from_utf8_lossy(raw)
        );
    }

    // 3. Worst-case RaftStateSnapshot (5 nodes x 64 max-len entries + 32 packets + 48 events + 16 faults)
    //    must validate AND serialize strictly below MAX_SERVER_FRAME_BYTES (65,536 B).
    let max_cmd = "x".repeat(RAFT_MAX_COMMAND_BYTES);
    let max_log: Vec<RaftLogEntry> = (1..=RAFT_MAX_LOG_ENTRIES)
        .map(|i| RaftLogEntry {
            index: i as u32,
            term: 99,
            command: max_cmd.clone(),
        })
        .collect();
    let max_nodes: Vec<RaftNodeView> = (1..=RAFT_NODE_COUNT)
        .map(|id| RaftNodeView {
            node_id: id,
            role: if id == 1 {
                RaftRole::Leader
            } else {
                RaftRole::Follower
            },
            term: 99,
            voted_for: Some(1),
            leader_id: Some(1),
            alive: true,
            partition_group: u8::from(id > 3),
            election_elapsed_ms: 120,
            election_timeout_ms: 250,
            commit_index: RAFT_MAX_LOG_ENTRIES as u32,
            last_log_index: RAFT_MAX_LOG_ENTRIES as u32,
            last_log_term: 99,
            log: max_log.clone(),
        })
        .collect();
    let max_packets: Vec<RaftPacketView> = (1..=RAFT_SNAPSHOT_PACKETS_CAP)
        .map(|i| RaftPacketView {
            packet_id: i as u64,
            from: 1,
            to: 2,
            kind: RaftRpcKind::AppendEntries,
            term: 99,
            sent_at_ms: 9_000,
            deliver_at_ms: 9_320,
            entries_count: 64,
            granted_or_ok: Some(true),
        })
        .collect();
    let max_events: Vec<RaftEventRecord> = (1..=RAFT_RECENT_EVENTS_CAP)
        .map(|i| RaftEventRecord {
            seq: i as u64,
            at_ms: 9_000,
            term: 99,
            node_id: Some(1),
            kind: RaftEventKind::EntryCommitted,
            summary: "e".repeat(128),
        })
        .collect();
    let max_faults: Vec<RaftScheduledFault> = (0..RAFT_MAX_REPLAY_ACTIONS)
        .map(|i| RaftScheduledFault {
            at_ms: (i as u32) * 100,
            action: RaftChaosAction::Propose {
                command: max_cmd.clone(),
                target_node: Some(1),
            },
        })
        .collect();

    let worst_snapshot = ServerEnvelope {
        v: PROTOCOL_VERSION,
        seq: 1,
        ts_ms: 1_700_000_000_000,
        msg: ServerMessage::RaftSnapshot(RaftStateSnapshot {
            seed: MAX_SAFE_JS_INT,
            tick_ms: 999_990,
            state_digest_hex: "0123456789abcdef".to_owned(),
            partition_active: true,
            delay_ms: RAFT_MAX_DELAY_MS,
            drop_rate_pct: RAFT_MAX_DROP_RATE_PCT,
            alive_count: RAFT_NODE_COUNT,
            quorum_available: true,
            current_leader: Some(1),
            highest_term: 99,
            committed_count: RAFT_MAX_LOG_ENTRIES as u32,
            elections_started: 12,
            leader_changes: 5,
            rollbacks_count: 3,
            packets_sent: 100_000,
            packets_delivered: 90_000,
            packets_dropped_partition: 5_000,
            packets_dropped_fault: 4_000,
            packets_dropped_overflow: 1_000,
            inflight_count: 256,
            nodes: max_nodes.clone(),
            inflight_packets: max_packets,
            recent_events: max_events,
            recorded_faults: max_faults,
        }),
    };

    let mut buf = Vec::new();
    encode_server_frame(&worst_snapshot, &mut buf).expect("worst-case RaftSnapshot fits < 64 KiB");
    assert!(
        buf.len() < protocol_schema::MAX_SERVER_FRAME_BYTES,
        "worst-case RaftSnapshot encoded to {} B",
        buf.len()
    );
    let roundtrip: ServerEnvelope = serde_json::from_slice(&buf).expect("roundtrip RaftSnapshot");
    assert_eq!(roundtrip, worst_snapshot);

    // 4. Worst-case RaftReplayOutcome + RaftActionResult round-trip & size check.
    let max_replay_trace: Vec<RaftEventRecord> = (1..=RAFT_MAX_REPLAY_EVENTS)
        .map(|i| RaftEventRecord {
            seq: i as u64,
            at_ms: 9_000,
            term: 99,
            node_id: Some(2),
            kind: RaftEventKind::LogRolledBack,
            summary: "r".repeat(128),
        })
        .collect();
    let worst_replay = ServerEnvelope {
        v: PROTOCOL_VERSION,
        seq: 2,
        ts_ms: 1_700_000_000_000,
        msg: ServerMessage::RaftReplayResult(RaftReplayOutcome {
            seed: MAX_SAFE_JS_INT,
            preset: RaftScenarioPreset::CustomSchedule,
            horizon_ms: RAFT_MAX_REPLAY_HORIZON_MS,
            elapsed_us: 1_234,
            state_digest_hex: "fedcba9876543210".to_owned(),
            final_term: 99,
            final_leader: Some(1),
            committed_count: RAFT_MAX_LOG_ENTRIES as u32,
            elections_started: 12,
            leader_changes: 5,
            rollbacks_count: 3,
            packets_sent: 5_000,
            packets_delivered: 4_500,
            packets_dropped: 500,
            safety_verified: true,
            final_nodes: max_nodes,
            trace: max_replay_trace,
        }),
    };
    encode_server_frame(&worst_replay, &mut buf)
        .expect("worst-case RaftReplayOutcome fits < 64 KiB");
    let roundtrip_replay: ServerEnvelope =
        serde_json::from_slice(&buf).expect("roundtrip RaftReplayOutcome");
    assert_eq!(roundtrip_replay, worst_replay);

    let ack_env = ServerEnvelope {
        v: PROTOCOL_VERSION,
        seq: 3,
        ts_ms: 1_700_000_000_000,
        msg: ServerMessage::RaftActionResult(RaftActionAck {
            action_label: "kill_leader(N1)".to_owned(),
            at_ms: 700,
            term: 2,
            affected_node: Some(1),
            log_index: None,
            committed: false,
        }),
    };
    encode_server_frame(&ack_env, &mut buf).expect("RaftActionResult encodes");
    let roundtrip_ack: ServerEnvelope =
        serde_json::from_slice(&buf).expect("roundtrip RaftActionResult");
    assert_eq!(roundtrip_ack, ack_env);

    // 5. Red-Team matrix: unknown fields on every RaftChaosAction variant, nested schedule,
    //    control whitespace smuggling, and JSON-escaped worst-case printable ASCII frame cap.
    let extra_hostiles: &[&[u8]] = &[
        br#"{"v":1,"msg":{"type":"raft_action","payload":{"action":"restart_all","extra":1}}}"#,
        br#"{"v":1,"msg":{"type":"raft_action","payload":{"action":"partition3v2","extra":1}}}"#,
        br#"{"v":1,"msg":{"type":"raft_action","payload":{"action":"heal_network","extra":1}}}"#,
        br#"{"v":1,"msg":{"type":"raft_action","payload":{"action":"kill_node","node_id":1,"extra":1}}}"#,
        br#"{"v":1,"msg":{"type":"raft_action","payload":{"action":"restart_node","node_id":1,"extra":1}}}"#,
        br#"{"v":1,"msg":{"type":"raft_action","payload":{"action":"set_network_faults","delay_ms":10,"drop_rate_pct":5,"extra":1}}}"#,
        br#"{"v":1,"msg":{"type":"raft_action","payload":{"action":"propose","command":"ok","extra":1}}}"#,
        br#"{"v":1,"msg":{"type":"raft_replay","payload":{"seed":1,"preset":"custom_schedule","horizon_ms":500,"schedule":[{"at_ms":100,"action":{"action":"heal_network","extra":1}}]}}}"#,
        br#"{"v":1,"msg":{"type":"raft_action","payload":{"action":"propose","command":"tab\there"}}}"#,
        br#"{"v":1,"msg":{"type":"raft_action","payload":{"action":"propose","command":"nbsp\u00a0here"}}}"#,
    ];
    for raw in extra_hostiles {
        assert!(
            decode_client_frame(raw).is_err(),
            "expected hostile frame rejected: {}",
            String::from_utf8_lossy(raw)
        );
    }

    // Propose omitting optional target_node decodes identically to target_node: null.
    let omitted_target =
        br#"{"v":1,"msg":{"type":"raft_action","payload":{"action":"propose","command":"ok=1"}}}"#;
    assert!(decode_client_frame(omitted_target).is_ok());

    // Worst-case JSON-escaped printable ASCII (`\"` doubles every command & summary byte).
    let escaped_cmd = "\"".repeat(RAFT_MAX_COMMAND_BYTES);
    let escaped_log: Vec<RaftLogEntry> = (1..=RAFT_MAX_LOG_ENTRIES)
        .map(|i| RaftLogEntry {
            index: i as u32,
            term: u32::MAX,
            command: escaped_cmd.clone(),
        })
        .collect();
    let escaped_nodes: Vec<RaftNodeView> = (1..=RAFT_NODE_COUNT)
        .map(|id| RaftNodeView {
            node_id: id,
            role: RaftRole::Follower,
            term: u32::MAX,
            voted_for: Some(1),
            leader_id: Some(1),
            alive: true,
            partition_group: 0,
            election_elapsed_ms: u32::MAX,
            election_timeout_ms: u32::MAX,
            commit_index: RAFT_MAX_LOG_ENTRIES as u32,
            last_log_index: RAFT_MAX_LOG_ENTRIES as u32,
            last_log_term: u32::MAX,
            log: escaped_log.clone(),
        })
        .collect();
    let escaped_events: Vec<RaftEventRecord> = (1..=RAFT_RECENT_EVENTS_CAP)
        .map(|_| RaftEventRecord {
            seq: MAX_SAFE_JS_INT,
            at_ms: u32::MAX,
            term: u32::MAX,
            node_id: Some(5),
            kind: RaftEventKind::LogRolledBack,
            summary: "\"".repeat(128),
        })
        .collect();
    let escaped_snap = ServerEnvelope {
        v: PROTOCOL_VERSION,
        seq: MAX_SAFE_JS_INT,
        ts_ms: MAX_SAFE_JS_INT,
        msg: ServerMessage::RaftSnapshot(RaftStateSnapshot {
            seed: MAX_SAFE_JS_INT,
            tick_ms: u32::MAX,
            state_digest_hex: "0123456789abcdef".to_owned(),
            partition_active: true,
            delay_ms: RAFT_MAX_DELAY_MS,
            drop_rate_pct: RAFT_MAX_DROP_RATE_PCT,
            alive_count: RAFT_NODE_COUNT,
            quorum_available: true,
            current_leader: Some(5),
            highest_term: u32::MAX,
            committed_count: RAFT_MAX_LOG_ENTRIES as u32,
            elections_started: u32::MAX,
            leader_changes: u32::MAX,
            rollbacks_count: u32::MAX,
            packets_sent: MAX_SAFE_JS_INT,
            packets_delivered: MAX_SAFE_JS_INT,
            packets_dropped_partition: MAX_SAFE_JS_INT,
            packets_dropped_fault: MAX_SAFE_JS_INT,
            packets_dropped_overflow: MAX_SAFE_JS_INT,
            inflight_count: 256,
            nodes: escaped_nodes,
            inflight_packets: (1..=RAFT_SNAPSHOT_PACKETS_CAP)
                .map(|i| RaftPacketView {
                    packet_id: MAX_SAFE_JS_INT - (i as u64),
                    from: 1,
                    to: 5,
                    kind: RaftRpcKind::AppendEntriesReply,
                    term: u32::MAX,
                    sent_at_ms: u32::MAX,
                    deliver_at_ms: u32::MAX,
                    entries_count: 64,
                    granted_or_ok: Some(false),
                })
                .collect(),
            recent_events: escaped_events,
            recorded_faults: (0..RAFT_MAX_REPLAY_ACTIONS)
                .map(|_| RaftScheduledFault {
                    at_ms: u32::MAX,
                    action: RaftChaosAction::Propose {
                        command: escaped_cmd.clone(),
                        target_node: Some(5),
                    },
                })
                .collect(),
        }),
    };
    encode_server_frame(&escaped_snap, &mut buf)
        .expect("worst-case JSON-escaped RaftSnapshot must still fit < 64 KiB");
    assert!(buf.len() < protocol_schema::MAX_SERVER_FRAME_BYTES);
}

#[test]
#[ignore = "run explicitly to sync generated TS bindings into web-ui/src/generated/protocol"]
fn sync_ts_bindings_to_web_ui() {
    let target_dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web-ui/src/generated/protocol");
    fs::create_dir_all(&target_dir).expect("create generated protocol dir");
    ClientEnvelope::export_all_to(&target_dir).expect("export ClientEnvelope");
    ServerEnvelope::export_all_to(&target_dir).expect("export ServerEnvelope");
}

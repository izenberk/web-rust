//! Spec 07 falsifiable acceptance oracles: explicit `/arlog` and `/docs` SPA routes,
//! prefix-scoped `/downloads/*` bundle serving, security headers, and fail-closed boundaries.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use lab_loadtest::LoadArena;
use server_control::{
    AllocSnapshotFn, CONTENT_SECURITY_POLICY, DualRuntime, RunningServer, SPA_ROUTE_PATHS,
    ServerConfig, cache_control_for_path, content_disposition_for_path, content_type_for_path,
    new_trace_channel,
};
use telemetry_alloc::AllocSnapshot;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

fn test_alloc_fn() -> AllocSnapshotFn {
    Arc::new(|| AllocSnapshot {
        heap_in_use_bytes: 1_048_576,
        total_alloc_ops: 100,
        total_dealloc_ops: 90,
        total_alloc_bytes: 2_097_152,
        total_dealloc_bytes: 1_048_576,
    })
}

fn spawn_test_server() -> (DualRuntime, RunningServer) {
    let config = ServerConfig {
        bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
        control_worker_threads: 1,
        ..ServerConfig::default()
    };
    let runtimes = DualRuntime::build(&config).expect("dual runtime builds");
    let arena = Arc::new(LoadArena::new().expect("load arena builds"));
    let workload_handle = runtimes.workload.handle().clone();
    let (trace_tx, _keepalive) = new_trace_channel();

    let server = runtimes
        .control
        .block_on(RunningServer::spawn(
            config,
            arena,
            test_alloc_fn(),
            workload_handle,
            trace_tx,
        ))
        .expect("server spawns");

    (runtimes, server)
}

async fn raw_http_request_bytes(addr: SocketAddr, request: &str) -> (u16, String, Vec<u8>) {
    let mut stream = TcpStream::connect(addr).await.expect("connect to server");
    stream
        .write_all(request.as_bytes())
        .await
        .expect("write HTTP request");

    let mut raw = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut raw))
        .await
        .expect("read HTTP response in time")
        .expect("read HTTP response");

    let split_pos = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or(raw.len());
    let head = String::from_utf8_lossy(&raw[..split_pos]).into_owned();
    let body = if split_pos + 4 <= raw.len() {
        raw[split_pos + 4..].to_vec()
    } else {
        Vec::new()
    };
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or(0);
    (status, head, body)
}

fn header_value<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    let needle = name.to_ascii_lowercase();
    for line in head.lines().skip(1) {
        if let Some((k, v)) = line.split_once(':')
            && k.trim().to_ascii_lowercase() == needle
        {
            return Some(v.trim());
        }
    }
    None
}

fn assert_all_security_headers(head: &str, label: &str) {
    assert_eq!(
        header_value(head, "x-content-type-options"),
        Some("nosniff"),
        "{label}: missing nosniff"
    );
    assert_eq!(
        header_value(head, "referrer-policy"),
        Some("no-referrer"),
        "{label}: missing no-referrer"
    );
    assert_eq!(
        header_value(head, "x-frame-options"),
        Some("DENY"),
        "{label}: missing X-Frame-Options DENY"
    );
    assert_eq!(
        header_value(head, "content-security-policy"),
        Some(CONTENT_SECURITY_POLICY),
        "{label}: CSP mismatch"
    );
}

#[test]
fn oracle_1_explicit_spa_routes_and_fail_closed_404_405() {
    let (runtimes, server) = spawn_test_server();
    let addr = server.local_addr;

    runtimes.control.block_on(async move {
        for path in SPA_ROUTE_PATHS {
            let req = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
            let (status, head, body) = raw_http_request_bytes(addr, &req).await;
            assert_eq!(status, 200, "SPA route {path} must return 200");
            assert_eq!(
                header_value(&head, "content-type"),
                Some("text/html; charset=utf-8"),
                "SPA route {path} content-type"
            );
            assert_eq!(
                header_value(&head, "cache-control"),
                Some("no-cache"),
                "SPA route {path} cache-control"
            );
            assert_all_security_headers(&head, path);
            let html = String::from_utf8_lossy(&body);
            assert!(
                html.contains("MISSION CONTROL"),
                "SPA route {path} must serve embedded Mission Control HTML"
            );
        }

        // Unknown subroutes and traversal attempts fail closed with 404 + full security headers.
        for bad_path in [
            "/docs/unknown",
            "/arlog/unknown",
            "/arlog/../Cargo.toml",
            "/downloads/../index.html",
            "/downloads/..%2findex.html",
            "/downloads/sub/evil.tar.gz",
            "/evil.tar.gz",
            "/SHA256SUMS",
            "/assets/install.sh",
            "/unknown-page",
        ] {
            let req =
                format!("GET {bad_path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
            let (status, head, _) = raw_http_request_bytes(addr, &req).await;
            assert_eq!(status, 404, "bad path {bad_path} must return 404");
            assert_all_security_headers(&head, bad_path);
        }

        // Disallowed HTTP methods on SPA & downloads routes return 405.
        for post_path in ["/arlog", "/docs", "/docs/arlog", "/downloads/manifest.json"] {
            let req = format!(
                "POST {post_path} HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let (status, _, _) = raw_http_request_bytes(addr, &req).await;
            assert_eq!(status, 405, "POST {post_path} must return 405");
        }

        server.shutdown().await;
    });
}

#[test]
fn oracle_2_prefix_scoped_download_helpers_and_live_bundle_serving() {
    // Prefix-scoped MIME & Content-Disposition unit assertions.
    assert_eq!(
        content_type_for_path("downloads/arlog-v2.2.0-linux-x86_64-bundle.tar.gz"),
        Some("application/gzip")
    );
    assert_eq!(
        content_type_for_path("/downloads/agent-skills-v2.2.0.tar.gz"),
        Some("application/gzip")
    );
    assert_eq!(
        content_type_for_path("downloads/install.sh"),
        Some("text/plain; charset=utf-8")
    );
    assert_eq!(
        content_type_for_path("downloads/SHA256SUMS"),
        Some("text/plain; charset=utf-8")
    );
    assert_eq!(
        content_type_for_path("downloads/manifest.json"),
        Some("application/json")
    );

    // Strictly rejected outside `downloads/` or in nested subdirs.
    for rejected in [
        "evil.tar.gz",
        "assets/evil.tar.gz",
        "downloads/nested/evil.tar.gz",
        "install.sh",
        "assets/run.sh",
        "SHA256SUMS",
        "assets/SHA256SUMS",
        "downloads/secret.rs",
        "downloads/notes.txt",
        "downloads/bad name.tar.gz",
    ] {
        assert_eq!(
            content_type_for_path(rejected),
            None,
            "content_type_for_path must reject {rejected:?}"
        );
    }

    assert_eq!(
        content_disposition_for_path("downloads/arlog-v2.2.0-linux-x86_64-bundle.tar.gz"),
        Some("attachment; filename=\"arlog-v2.2.0-linux-x86_64-bundle.tar.gz\"".to_owned())
    );
    assert_eq!(
        content_disposition_for_path("downloads/install.sh"),
        Some("attachment; filename=\"install.sh\"".to_owned())
    );
    assert_eq!(content_disposition_for_path("downloads/SHA256SUMS"), None);
    assert_eq!(
        content_disposition_for_path("downloads/manifest.json"),
        None
    );
    assert_eq!(content_disposition_for_path("assets/app.js"), None);
    assert_eq!(
        content_disposition_for_path("downloads/bad\"quote.tar.gz"),
        None
    );

    assert_eq!(
        cache_control_for_path("downloads/arlog-v2.2.0-linux-x86_64-bundle.tar.gz"),
        "public, max-age=86400"
    );
    assert_eq!(
        cache_control_for_path("downloads/manifest.json"),
        "no-cache"
    );
    assert_eq!(cache_control_for_path("downloads/SHA256SUMS"), "no-cache");
    assert_eq!(cache_control_for_path("downloads/install.sh"), "no-cache");

    // Live E2E embedded download serving against built `web-ui/dist/downloads/`.
    let (runtimes, server) = spawn_test_server();
    let addr = server.local_addr;

    runtimes.control.block_on(async move {
        let (st_m, head_m, body_m) = raw_http_request_bytes(
            addr,
            "GET /downloads/manifest.json HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_m, 200, "manifest.json must return 200");
        assert_eq!(
            header_value(&head_m, "content-type"),
            Some("application/json")
        );
        assert_eq!(header_value(&head_m, "cache-control"), Some("no-cache"));
        assert_eq!(header_value(&head_m, "content-disposition"), None);
        assert_all_security_headers(&head_m, "/downloads/manifest.json");

        let manifest: serde_json::Value =
            serde_json::from_slice(&body_m).expect("manifest.json must be valid JSON");
        assert_eq!(manifest["schema_version"], 1);
        assert_eq!(manifest["arlog_version"], "2.2.0");
        assert_eq!(
            manifest["skills"].as_array().map(Vec::len),
            Some(5),
            "manifest.json must list the 5 packaged workflow skills (arlog-ops ships inside arlog)"
        );

        let (st_s, head_s, body_s) = raw_http_request_bytes(
            addr,
            "GET /downloads/SHA256SUMS HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_s, 200);
        assert_eq!(
            header_value(&head_s, "content-type"),
            Some("text/plain; charset=utf-8")
        );
        assert_eq!(header_value(&head_s, "cache-control"), Some("no-cache"));
        assert_all_security_headers(&head_s, "/downloads/SHA256SUMS");
        let sums_text = String::from_utf8_lossy(&body_s);
        assert!(sums_text.contains("arlog-v2.2.0-linux-x86_64-bundle.tar.gz"));
        assert!(sums_text.contains("agent-skills-v2.2.0.tar.gz"));

        let (st_i, head_i, body_i) = raw_http_request_bytes(
            addr,
            "GET /downloads/install.sh HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_i, 200);
        assert_eq!(
            header_value(&head_i, "content-type"),
            Some("text/plain; charset=utf-8")
        );
        assert_eq!(
            header_value(&head_i, "content-disposition"),
            Some("attachment; filename=\"install.sh\"")
        );
        assert_eq!(header_value(&head_i, "cache-control"), Some("no-cache"));
        assert_all_security_headers(&head_i, "/downloads/install.sh");
        assert!(body_i.starts_with(b"#!/usr/bin/env bash"));

        for archive in [
            "arlog-v2.2.0-linux-x86_64-bundle.tar.gz",
            "agent-skills-v2.2.0.tar.gz",
        ] {
            let req = format!(
                "GET /downloads/{archive} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
            );
            let (st_a, head_a, body_a) = raw_http_request_bytes(addr, &req).await;
            assert_eq!(st_a, 200, "archive {archive} must return 200");
            assert_eq!(
                header_value(&head_a, "content-type"),
                Some("application/gzip")
            );
            assert_eq!(
                header_value(&head_a, "content-disposition"),
                Some(format!("attachment; filename=\"{archive}\"").as_str())
            );
            assert_eq!(
                header_value(&head_a, "cache-control"),
                Some("public, max-age=86400")
            );
            assert_all_security_headers(&head_a, archive);
            // Verify valid gzip magic header (0x1f 0x8b).
            assert!(
                body_a.len() > 100 && body_a[0] == 0x1f && body_a[1] == 0x8b,
                "archive {archive} must be non-empty valid gzip payload"
            );
        }

        server.shutdown().await;
    });
}

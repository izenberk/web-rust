//! Spec 05 falsifiable acceptance oracles: CF-Connecting-IP, APP_HOST/APP_PORT,
//! `/health` alias, static asset sanitization/headers, and embedded UI bundle E2E serving.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use lab_loadtest::LoadArena;
use server_control::{
    AllocSnapshotFn, CONTENT_SECURITY_POLICY, DualRuntime, ForwardingHeaders, IpCidr,
    MAX_ASSET_PATH_BYTES, MAX_HEADER_VALUE_BYTES, RunningServer, ServerConfig, ServerControlError,
    build_index_response, cache_control_for_path, content_type_for_path,
    extract_client_ip_from_headers, new_trace_channel, parse_bind_env, sanitize_asset_path,
};
use telemetry_alloc::AllocSnapshot;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;

fn test_alloc_fn() -> AllocSnapshotFn {
    Arc::new(|| AllocSnapshot {
        heap_in_use_bytes: 1_048_576,
        total_alloc_ops: 100,
        total_dealloc_ops: 90,
        total_alloc_bytes: 2_097_152,
        total_dealloc_bytes: 1_048_576,
    })
}

fn spawn_test_server(mut config: ServerConfig) -> (DualRuntime, RunningServer) {
    config.bind_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
    config.control_worker_threads = 1;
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

async fn raw_http_request(addr: SocketAddr, request: &str) -> (u16, String, String) {
    let mut stream = TcpStream::connect(addr).await.expect("connect to server");
    stream
        .write_all(request.as_bytes())
        .await
        .expect("write HTTP request");

    let mut raw = Vec::new();
    tokio::time::timeout(Duration::from_secs(3), stream.read_to_end(&mut raw))
        .await
        .expect("read HTTP response in time")
        .expect("read HTTP response");

    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or(0);
    (status, head.to_owned(), body.to_owned())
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

#[test]
fn oracle_1_cf_connecting_ip_precedence_and_fail_closed_no_fallthrough() {
    let trusted = vec![
        IpCidr::parse("127.0.0.1/32").expect("loopback v4"),
        IpCidr::parse("::1/128").expect("loopback v6"),
        IpCidr::parse("10.0.0.0/8").expect("internal proxy range"),
    ];

    // Untrusted peer spoofing CF-Connecting-IP must resolve to peer socket IP.
    let untrusted_peer = IpAddr::V4(Ipv4Addr::new(203, 0, 113, 5));
    assert_eq!(
        extract_client_ip_from_headers(
            untrusted_peer,
            ForwardingHeaders {
                cf_connecting_ip: Some("1.2.3.4"),
                x_forwarded_for: Some("5.6.7.8"),
                x_real_ip: Some("9.10.11.12"),
            },
            &trusted,
        ),
        untrusted_peer
    );

    // Trusted peer with both CF-Connecting-IP and X-Forwarded-For uses CF-Connecting-IP.
    let loopback = IpAddr::V4(Ipv4Addr::LOCALHOST);
    assert_eq!(
        extract_client_ip_from_headers(
            loopback,
            ForwardingHeaders {
                cf_connecting_ip: Some("198.51.100.9"),
                x_forwarded_for: Some("203.0.113.5"),
                x_real_ip: Some("203.0.113.6"),
            },
            &trusted,
        ),
        IpAddr::V4(Ipv4Addr::new(198, 51, 100, 9))
    );

    // Trusted peer with malformed CF-Connecting-IP fails closed to peer (NO fallthrough to XFF).
    assert_eq!(
        extract_client_ip_from_headers(
            loopback,
            ForwardingHeaders {
                cf_connecting_ip: Some("not-an-ip"),
                x_forwarded_for: Some("203.0.113.5"),
                x_real_ip: Some("203.0.113.6"),
            },
            &trusted,
        ),
        loopback
    );

    // Trusted peer with oversized (> 1024 B) CF-Connecting-IP fails closed to peer (NO fallthrough).
    let oversized_cf = "1".repeat(MAX_HEADER_VALUE_BYTES + 1);
    assert_eq!(
        extract_client_ip_from_headers(
            loopback,
            ForwardingHeaders {
                cf_connecting_ip: Some(&oversized_cf),
                x_forwarded_for: Some("203.0.113.5"),
                x_real_ip: None,
            },
            &trusted,
        ),
        loopback
    );

    // Trusted peer with CF-Connecting-IP pointing to a trusted CIDR fails closed to peer (NO fallthrough).
    assert_eq!(
        extract_client_ip_from_headers(
            loopback,
            ForwardingHeaders {
                cf_connecting_ip: Some("10.1.2.3"),
                x_forwarded_for: Some("203.0.113.5"),
                x_real_ip: None,
            },
            &trusted,
        ),
        loopback
    );

    // Live WS integration: per-IP cap honors CF-Connecting-IP over X-Forwarded-For behind trusted loopback.
    let cfg = ServerConfig {
        max_connections_per_ip: 1,
        ..ServerConfig::default()
    };
    let (runtimes, server) = spawn_test_server(cfg);
    let addr = server.local_addr;

    runtimes.control.block_on(async move {
        let mut req1 = format!("ws://{addr}/ws")
            .into_client_request()
            .expect("req1");
        req1.headers_mut().insert(
            "cf-connecting-ip",
            HeaderValue::from_static("198.51.100.42"),
        );
        req1.headers_mut()
            .insert("x-forwarded-for", HeaderValue::from_static("203.0.113.1"));

        let (_ws1, _) = tokio_tungstenite::connect_async(req1)
            .await
            .expect("first connection for CF IP succeeds");

        // Second connection with DIFFERENT XFF but SAME CF-Connecting-IP must be rejected (429).
        let mut req2 = format!("ws://{addr}/ws")
            .into_client_request()
            .expect("req2");
        req2.headers_mut().insert(
            "cf-connecting-ip",
            HeaderValue::from_static("198.51.100.42"),
        );
        req2.headers_mut()
            .insert("x-forwarded-for", HeaderValue::from_static("203.0.113.2"));

        let err = tokio_tungstenite::connect_async(req2)
            .await
            .expect_err("second connection for same CF IP must be rejected with 429");
        let err_str = err.to_string();
        assert!(
            err_str.contains("429"),
            "expected HTTP 429 for duplicate CF-Connecting-IP, got: {err_str}"
        );

        server.shutdown().await;
    });
}

#[test]
fn oracle_2_app_host_app_port_and_bind_addr_precedence() {
    // BIND_ADDR takes highest precedence over APP_HOST / APP_PORT.
    assert_eq!(
        parse_bind_env(Some("127.0.0.1:9090"), Some("127.0.0.1"), Some("3000"))
            .expect("BIND_ADDR wins"),
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 9090)
    );

    // Unset BIND_ADDR uses APP_HOST + APP_PORT.
    assert_eq!(
        parse_bind_env(None, Some("127.0.0.1"), Some("3000")).expect("APP_HOST+APP_PORT"),
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 3000)
    );

    // IPv6 APP_HOST works cleanly.
    assert_eq!(
        parse_bind_env(Some("   "), Some("::1"), Some("4000")).expect("IPv6 APP_HOST"),
        SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), 4000)
    );

    // All unset defaults to 127.0.0.1:8080.
    assert_eq!(
        parse_bind_env(None, None, None).expect("default bind"),
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 8080)
    );

    // Invalid port 0, out-of-range port 70000, non-numeric port, and hostname APP_HOST all fail closed.
    assert!(matches!(
        parse_bind_env(None, Some("127.0.0.1"), Some("0")),
        Err(ServerControlError::InvalidConfig {
            field: "app_port",
            ..
        })
    ));
    assert!(matches!(
        parse_bind_env(None, Some("127.0.0.1"), Some("70000")),
        Err(ServerControlError::InvalidConfig {
            field: "app_port",
            ..
        })
    ));
    assert!(matches!(
        parse_bind_env(None, Some("127.0.0.1"), Some("abc")),
        Err(ServerControlError::InvalidConfig {
            field: "app_port",
            ..
        })
    ));
    assert!(matches!(
        parse_bind_env(None, Some("not-an-ip"), Some("3000")),
        Err(ServerControlError::InvalidConfig {
            field: "app_host",
            ..
        })
    ));
}

#[test]
fn oracle_3_health_alias_parity_with_healthz() {
    let (runtimes, server) = spawn_test_server(ServerConfig::default());
    let addr = server.local_addr;

    runtimes.control.block_on(async move {
        let (st1, head1, body1) = raw_http_request(
            addr,
            "GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        let (st2, head2, body2) = raw_http_request(
            addr,
            "GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;

        assert_eq!(st1, 200);
        assert_eq!(st2, 200);
        assert_eq!(
            header_value(&head1, "content-type"),
            Some("application/json")
        );
        assert_eq!(
            header_value(&head2, "content-type"),
            Some("application/json")
        );

        let v1: serde_json::Value = serde_json::from_str(&body1).expect("/health valid JSON");
        let v2: serde_json::Value = serde_json::from_str(&body2).expect("/healthz valid JSON");
        assert_eq!(v1, v2);
        assert_eq!(v1["status"], "ok");
        assert_eq!(v1["protocol_version"], 1);

        server.shutdown().await;
    });
}

#[test]
fn oracle_4_static_asset_sanitization_security_headers_and_method_gate() {
    assert_eq!(
        sanitize_asset_path("assets/index-abc123.js"),
        Some("assets/index-abc123.js")
    );
    assert_eq!(
        sanitize_asset_path("/assets/index-abc123.css"),
        Some("assets/index-abc123.css")
    );

    let rejected_paths = [
        "",
        "/",
        "../etc/passwd",
        "assets/../../Cargo.toml",
        "assets/./index.js",
        "assets//index.js",
        "assets\\index.js",
        ".gitkeep",
        "assets/.env",
        "assets/bad\0name.js",
        "assets/ctrl\nname.js",
    ];
    for p in rejected_paths {
        assert_eq!(sanitize_asset_path(p), None, "must reject path: {p:?}");
    }

    let oversized = format!("assets/{}.js", "a".repeat(MAX_ASSET_PATH_BYTES));
    assert_eq!(sanitize_asset_path(&oversized), None);

    assert_eq!(
        content_type_for_path("index.html"),
        Some("text/html; charset=utf-8")
    );
    assert_eq!(
        content_type_for_path("assets/app.js"),
        Some("application/javascript; charset=utf-8")
    );
    assert_eq!(content_type_for_path("secret.rs"), None);
    assert_eq!(content_type_for_path("notes.txt"), None);
    assert_eq!(
        cache_control_for_path("assets/app.js"),
        "public, max-age=31536000, immutable"
    );
    assert_eq!(cache_control_for_path("index.html"), "no-cache");

    let (runtimes, server) = spawn_test_server(ServerConfig::default());
    let addr = server.local_addr;

    runtimes.control.block_on(async move {
        let (st_dot, _, _) = raw_http_request(
            addr,
            "GET /.gitkeep HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_dot, 404);

        let (st_trav, _, _) = raw_http_request(
            addr,
            "GET /../Cargo.toml HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_trav, 404);

        let (st_unknown, _, _) = raw_http_request(
            addr,
            "GET /unknown.txt HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_unknown, 404);

        let (st_post, _, _) = raw_http_request(
            addr,
            "POST / HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_post, 405);

        server.shutdown().await;
    });
}

#[test]
fn oracle_5_embedded_ui_bundle_e2e_serving() {
    let (runtimes, server) = spawn_test_server(ServerConfig::default());
    let addr = server.local_addr;

    runtimes.control.block_on(async move {
        let (status, head, body) = raw_http_request(
            addr,
            "GET /lab HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;

        assert_eq!(
            status, 200,
            "expected built web-ui/dist/index.html to be served (run `npm run build` in web-ui)"
        );
        assert_eq!(
            header_value(&head, "content-type"),
            Some("text/html; charset=utf-8")
        );
        assert_eq!(header_value(&head, "cache-control"), Some("no-cache"));
        assert_eq!(
            header_value(&head, "x-content-type-options"),
            Some("nosniff")
        );
        assert_eq!(header_value(&head, "x-frame-options"), Some("DENY"));
        assert_eq!(
            header_value(&head, "content-security-policy"),
            Some(CONTENT_SECURITY_POLICY)
        );
        assert!(body.contains("MISSION CONTROL"));

        // Extract every hashed `/assets/...` JS/CSS reference emitted by Vite and verify 200 + immutable cache.
        let mut referenced_assets = Vec::new();
        for needle in ["src=\"/assets/", "href=\"/assets/"] {
            let mut rest = body.as_str();
            while let Some(idx) = rest.find(needle) {
                let after = &rest[idx + needle.len()..];
                if let Some(end) = after.find('"') {
                    referenced_assets.push(format!("/assets/{}", &after[..end]));
                    rest = &after[end..];
                } else {
                    break;
                }
            }
        }
        assert!(
            referenced_assets.len() >= 2,
            "expected at least JS and CSS hashed assets in index.html, found: {referenced_assets:?}"
        );

        for asset_url in referenced_assets {
            let req =
                format!("GET {asset_url} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
            let (st, asset_head, asset_body) = raw_http_request(addr, &req).await;
            assert_eq!(st, 200, "asset {asset_url} must return 200");
            assert!(
                !asset_body.is_empty(),
                "asset {asset_url} must be non-empty"
            );
            assert_eq!(
                header_value(&asset_head, "cache-control"),
                Some("public, max-age=31536000, immutable")
            );
            assert_eq!(
                header_value(&asset_head, "x-content-type-options"),
                Some("nosniff")
            );
            if asset_url.ends_with(".js") {
                assert_eq!(
                    header_value(&asset_head, "content-type"),
                    Some("application/javascript; charset=utf-8")
                );
            } else if asset_url.ends_with(".css") {
                assert_eq!(
                    header_value(&asset_head, "content-type"),
                    Some("text/css; charset=utf-8")
                );
            }
        }

        server.shutdown().await;
    });
}

#[test]
fn redteam_edge_cases_cf_headers_503_percent_paths_and_sanitize_property() {
    let trusted = vec![
        IpCidr::parse("127.0.0.1/32").expect("loopback"),
        IpCidr::parse("10.0.0.0/8").expect("internal"),
    ];
    let loopback = IpAddr::V4(Ipv4Addr::LOCALHOST);

    // IPv4-mapped IPv6 in CF-Connecting-IP canonicalizes cleanly and enforces trusted-CIDR fail-closed.
    assert_eq!(
        extract_client_ip_from_headers(
            loopback,
            ForwardingHeaders {
                cf_connecting_ip: Some("::ffff:198.51.100.9"),
                x_forwarded_for: Some("203.0.113.5"),
                x_real_ip: None,
            },
            &trusted,
        ),
        IpAddr::V4(Ipv4Addr::new(198, 51, 100, 9))
    );
    assert_eq!(
        extract_client_ip_from_headers(
            loopback,
            ForwardingHeaders {
                cf_connecting_ip: Some("::ffff:10.1.2.3"),
                x_forwarded_for: Some("203.0.113.5"),
                x_real_ip: None,
            },
            &trusted,
        ),
        loopback
    );

    // Bracketed IPv6 APP_HOST and u64-overflow APP_PORT fail closed.
    assert!(matches!(
        parse_bind_env(None, Some("[::1]"), Some("3000")),
        Err(ServerControlError::InvalidConfig {
            field: "app_host",
            ..
        })
    ));
    assert!(matches!(
        parse_bind_env(None, Some("127.0.0.1"), Some("99999999999999999999999")),
        Err(ServerControlError::InvalidConfig {
            field: "app_port",
            ..
        })
    ));

    // Leading slash consistency in cache_control_for_path.
    assert_eq!(
        cache_control_for_path("/assets/index.js"),
        "public, max-age=31536000, immutable"
    );

    // 503 unbuilt bundle response preserves no-store + all 4 security headers.
    let unbuilt = build_index_response(None);
    assert_eq!(unbuilt.status().as_u16(), 503);
    assert_eq!(
        unbuilt
            .headers()
            .get("cache-control")
            .and_then(|v| v.to_str().ok()),
        Some("no-store")
    );
    assert_eq!(
        unbuilt
            .headers()
            .get("x-content-type-options")
            .and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );
    assert_eq!(
        unbuilt
            .headers()
            .get("x-frame-options")
            .and_then(|v| v.to_str().ok()),
        Some("DENY")
    );
    assert_eq!(
        unbuilt
            .headers()
            .get("referrer-policy")
            .and_then(|v| v.to_str().ok()),
        Some("no-referrer")
    );
    assert_eq!(
        unbuilt
            .headers()
            .get("content-security-policy")
            .and_then(|v| v.to_str().ok()),
        Some(CONTENT_SECURITY_POLICY)
    );

    // Property sweep on sanitize_asset_path: every accepted output upholds every safety invariant.
    let fuzz_samples = [
        "assets/app.js",
        "/assets/app.css",
        "index.html",
        "/%2e%2e/Cargo.toml",
        "/%ff.js",
        "/assets/%2findex.js",
        "../secret.js",
        "assets/..hidden.js",
        "assets/.gitkeep",
        "a/b/c.woff2",
        "///assets/x.js",
        "assets/x.js/",
        "\tassets/x.js",
    ];
    for sample in fuzz_samples {
        if let Some(rel) = sanitize_asset_path(sample) {
            assert!(!rel.is_empty() && rel.len() <= MAX_ASSET_PATH_BYTES);
            assert!(
                !rel.bytes()
                    .any(|b| b == b'\\' || b == b'%' || b < 0x20 || b == 0x7f)
            );
            for seg in rel.split('/') {
                assert!(!seg.is_empty() && seg != "." && seg != ".." && !seg.starts_with('.'));
            }
        }
    }

    // Live HTTP/WS edge checks: %ff.js & %2e%2e return 404 WITH security headers; HEAD / returns 200 empty;
    // duplicate CF-Connecting-IP fails closed to loopback peer IP (no fallthrough to X-Forwarded-For).
    let cfg = ServerConfig {
        max_connections_per_ip: 1,
        ..ServerConfig::default()
    };
    let (runtimes, server) = spawn_test_server(cfg);
    let addr = server.local_addr;

    runtimes.control.block_on(async move {
        for bad_url in ["/%ff.js", "/%2e%2e/Cargo.toml", "/assets/%2e%2e%2findex.html"] {
            let req = format!(
                "GET {bad_url} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
            );
            let (st, head, _) = raw_http_request(addr, &req).await;
            assert_eq!(st, 404, "bad URL {bad_url} must return 404");
            assert_eq!(header_value(&head, "x-content-type-options"), Some("nosniff"));
            assert_eq!(
                header_value(&head, "content-security-policy"),
                Some(CONTENT_SECURITY_POLICY)
            );
        }

        let (st_head, _, head_body) = raw_http_request(
            addr,
            "HEAD / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_head, 200);
        assert!(head_body.is_empty(), "HEAD / must return empty body");

        let (st_post_asset, _, _) = raw_http_request(
            addr,
            "POST /assets/index.js HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_post_asset, 405);

        // Duplicate CF-Connecting-IP headers on trusted loopback fail closed to 127.0.0.1 (ignoring XFF).
        let mut req1 = format!("ws://{addr}/ws")
            .into_client_request()
            .expect("req1");
        req1.headers_mut()
            .append("cf-connecting-ip", HeaderValue::from_static("198.51.100.1"));
        req1.headers_mut()
            .append("cf-connecting-ip", HeaderValue::from_static("198.51.100.2"));
        req1.headers_mut()
            .insert("x-forwarded-for", HeaderValue::from_static("203.0.113.10"));
        let (_ws1, _) = tokio_tungstenite::connect_async(req1)
            .await
            .expect("first loopback fail-closed conn succeeds");

        // Second connection with raw non-UTF-8 CF-Connecting-IP + DIFFERENT XFF ALSO fails closed
        // to 127.0.0.1 -> 429! (Sent via raw TcpStream since tungstenite refuses non-UTF-8 headers.)
        let mut raw_stream = TcpStream::connect(addr).await.expect("connect raw ws");
        let mut raw_req = Vec::new();
        raw_req.extend_from_slice(
            b"GET /ws HTTP/1.1\r\n\
              Host: localhost\r\n\
              Upgrade: websocket\r\n\
              Connection: Upgrade\r\n\
              Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
              Sec-WebSocket-Version: 13\r\n\
              CF-Connecting-IP: ",
        );
        raw_req.extend_from_slice(&[0xFF, 0xFE]);
        raw_req.extend_from_slice(b"\r\nX-Forwarded-For: 203.0.113.11\r\n\r\n");
        raw_stream
            .write_all(&raw_req)
            .await
            .expect("write raw ws upgrade");
        let mut resp_buf = [0u8; 512];
        let n = tokio::time::timeout(Duration::from_secs(2), raw_stream.read(&mut resp_buf))
            .await
            .expect("read raw ws upgrade response in time")
            .expect("read raw ws upgrade response");
        let resp_head = String::from_utf8_lossy(&resp_buf[..n]);
        assert!(
            resp_head.starts_with("HTTP/1.1 429"),
            "expected HTTP 429 for non-UTF-8 CF-Connecting-IP collapsing to loopback, got: {resp_head}"
        );

        server.shutdown().await;
    });
}

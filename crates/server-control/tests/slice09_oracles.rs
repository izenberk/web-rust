//! Spec 09 falsifiable acceptance oracles (Oracles 5–8):
//! - Editorial zero-HUD / zero-WS isolation & SEO metadata
//! - `/lab` isolated workspace with pre-populated `Slot A` baseline & Lab CSP
//! - DBeaver-style `/tools/arlog` instant download hero + `308` legacy redirects
//! - `/admin/*` fail-closed `404` when unconfigured, Cloudflare Access identity check,
//!   constant-time token + HMAC CSRF enforcement, atomic create/edit/publish/delete, & draft isolation.

use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use lab_loadtest::LoadArena;
use server_control::{
    ADMIN_CSP, AdminAuthConfig, AllocSnapshotFn, CONTENT_SECURITY_POLICY, DualRuntime,
    EDITORIAL_CSP, RunningServer, ServerConfig, new_trace_channel,
};
use telemetry_alloc::AllocSnapshot;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

static DIR_SEQ: AtomicU64 = AtomicU64::new(0);

fn unique_data_dir(label: &str) -> PathBuf {
    let n = DIR_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "web-rust-slice09-{label}-{}-{n}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn test_alloc_fn() -> AllocSnapshotFn {
    Arc::new(|| AllocSnapshot {
        heap_in_use_bytes: 2_097_152,
        total_alloc_ops: 200,
        total_dealloc_ops: 180,
        total_alloc_bytes: 4_194_304,
        total_dealloc_bytes: 2_097_152,
    })
}

fn spawn_with_config(mut config: ServerConfig) -> (DualRuntime, RunningServer) {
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

async fn raw_http(addr: SocketAddr, request: &str) -> (u16, String, String) {
    let mut stream = TcpStream::connect(addr).await.expect("connect");
    stream
        .write_all(request.as_bytes())
        .await
        .expect("write request");

    let mut raw = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut raw))
        .await
        .expect("read in time")
        .expect("read body");

    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|c| c.parse::<u16>().ok())
        .unwrap_or(0);
    (status, head.to_owned(), body.to_owned())
}

fn header_val<'a>(head: &'a str, name: &str) -> Option<&'a str> {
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
fn oracle_5_and_6_editorial_isolation_seo_and_lab_baseline() {
    let dir = unique_data_dir("editorial");
    let cfg = ServerConfig {
        content_data_dir: dir.clone(),
        ..ServerConfig::default()
    };
    let (runtimes, server) = spawn_with_config(cfg);
    let addr = server.local_addr;

    runtimes.control.block_on(async move {
        for path in [
            "/",
            "/articles",
            "/articles/arlog-v2-1-zero-knowledge-e2ee-ledger-sync",
            "/articles/dual-runtime-tail-latency",
            "/tools",
            "/tools/arlog",
            "/about",
        ] {
            let req =
                format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
            let (st, head, body) = raw_http(addr, &req).await;
            assert_eq!(st, 200, "{path} must return 200");
            assert_eq!(
                header_val(&head, "content-security-policy"),
                Some(EDITORIAL_CSP),
                "{path} must enforce editorial CSP"
            );
            assert!(body.contains("<title>"), "{path}: missing title");
            assert!(
                body.contains("rel=\"canonical\""),
                "{path}: missing canonical"
            );
            assert!(body.contains("og:title"), "{path}: missing og:title");
            assert!(body.contains("og:image"), "{path}: missing og:image");
            assert!(
                body.contains("rel=\"icon\" type=\"image/svg+xml\" href=\"/favicon.svg\""),
                "{path}: missing SVG favicon link"
            );
            assert!(
                body.contains("<svg class=\"brand-mark\""),
                "{path}: missing inline SVG brand mark"
            );
            assert!(
                !body.contains("brand-tag"),
                "{path}: navbar must use clean [mark] izenberk without .brand-tag"
            );
            assert!(
                !body.contains("hud-bar"),
                "{path}: must NOT render Runtime HUD"
            );
            assert!(
                !body.contains("trace-drawer"),
                "{path}: must NOT render Trace Drawer"
            );
            assert!(!body.contains("/ws"), "{path}: must NOT reference /ws");
        }

        // SEO feeds & editorial static assets
        for (path, expected_substr) in [
            ("/robots.txt", "Disallow: /admin/"),
            (
                "/sitemap.xml",
                "/articles/arlog-v2-1-zero-knowledge-e2ee-ledger-sync",
            ),
            (
                "/rss.xml",
                "/articles/arlog-v2-1-zero-knowledge-e2ee-ledger-sync",
            ),
            ("/assets/editorial-v8.css", "@view-transition"),
            ("/assets/editorial-v8.css", "#c5a880"),
            ("/assets/editorial-v8.css", "#121926"),
            ("/assets/editorial-v8.css", "max-width: 860px"),
            ("/assets/editorial-v8.css", ".skill-preview-card"),
            ("/assets/editorial-v8.css", ".lang-switch"),
            ("/assets/editorial-v4.js", "enhanceProseCodeBlocks"),
            ("/assets/editorial-v4.js", "data-copy-target"),
            ("/assets/studio-v2.js", "parseMarkdownToBlocks"),
            ("/assets/studio-v2.js", "focusFirstBodyLine"),
            ("/assets/studio-v2.js", "isImeEnter"),
        ] {
            let req =
                format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
            let (st, head, body) = raw_http(addr, &req).await;
            assert_eq!(st, 200, "{path} must return 200");
            assert!(
                body.contains(expected_substr),
                "{path} missing expected content"
            );
            if path == "/assets/studio-v2.js" {
                assert_eq!(
                    header_val(&head, "cache-control"),
                    Some("private, no-cache"),
                    "studio script must not be trapped behind immutable caching"
                );
            }
        }

        // Brand identity static assets embedded via web-ui/public -> dist
        for (path, expected_ct) in [
            ("/favicon.svg", "image/svg+xml"),
            ("/favicon.ico", "image/x-icon"),
            ("/apple-touch-icon.png", "image/png"),
            ("/icon-192.png", "image/png"),
            ("/icon-512.png", "image/png"),
            ("/og-image.png", "image/png"),
            ("/manifest.json", "application/json"),
        ] {
            let req =
                format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
            let (st, head, body) = raw_http(addr, &req).await;
            assert_eq!(st, 200, "{path} must return 200");
            assert_eq!(
                header_val(&head, "content-type"),
                Some(expected_ct),
                "{path} content-type mismatch"
            );
            assert!(!body.is_empty(), "{path} must have non-empty payload");
        }

        // Oracle 6: /lab returns isolated Mission Control HTML with Lab CSP & Slot A baseline
        let (st_lab, head_lab, body_lab) = raw_http(
            addr,
            "GET /lab HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_lab, 200, "/lab must return 200");
        assert_eq!(
            header_val(&head_lab, "content-security-policy"),
            Some(CONTENT_SECURITY_POLICY),
            "/lab must use Lab CSP allowing WebSocket"
        );
        assert!(body_lab.contains("MISSION CONTROL"));
        assert!(
            body_lab.contains("142,800 ops/s"),
            "/lab Slot A must include baseline metrics"
        );
        assert!(
            body_lab.contains("href=\"/articles\""),
            "/lab must share site top nav"
        );
        assert!(
            body_lab.contains("<svg class=\"brand-mark\"")
                && body_lab.contains("href=\"/favicon.svg\"")
                && !body_lab.contains("brand-tag"),
            "/lab must render [mark] izenberk brand mark and favicon"
        );
        assert!(
            !body_lab.contains("panel-arlog")
                && !body_lab.contains("panel-docs")
                && !body_lab.contains("panel-overview"),
            "/lab must not duplicate legacy /arlog, /docs, or overview panels"
        );

        server.shutdown().await;
    });

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn oracle_7_dbeaver_download_hero_and_308_legacy_redirects() {
    let dir = unique_data_dir("redirects");
    let cfg = ServerConfig {
        content_data_dir: dir.clone(),
        ..ServerConfig::default()
    };
    let (runtimes, server) = spawn_with_config(cfg);
    let addr = server.local_addr;

    runtimes.control.block_on(async move {
        let (st_t, _, body_t) = raw_http(
            addr,
            "GET /tools/arlog HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_t, 200);
        assert!(body_t.contains("id=\"dl-hero\""));
        assert!(body_t.contains("id=\"dl-primary-btn\""));
        assert!(body_t.contains("https://github.com/izenberk/arlog/releases/tag/v2.3.2"));
        assert!(body_t.contains("/downloads/agent-skills-v2.3.2.tar.gz"));
        assert!(body_t.contains("/downloads/install.sh"));
        assert!(body_t.contains("Bash (Linux / macOS / WSL)"));

        let (st_sk, _, body_sk) = raw_http(
            addr,
            "GET /tools/agent-skills HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_sk, 200);
        assert!(body_sk.contains("id=\"inspect-skills\""));
        assert!(body_sk.contains("id=\"skill-src-arlog-ops\""));
        assert!(body_sk.contains("arlog skill install --gemini --force"));

        for (legacy, target) in [
            ("/arlog", "/tools/arlog"),
            ("/arlog/", "/tools/arlog"),
            ("/docs", "/tools"),
            ("/docs/", "/tools"),
            ("/docs/arlog", "/tools/arlog"),
            ("/docs/skills", "/tools/agent-skills"),
            ("/docs/mission-control", "/tools/mission-control"),
        ] {
            let req =
                format!("GET {legacy} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
            let (st, head, _) = raw_http(addr, &req).await;
            assert_eq!(st, 308, "{legacy} must return 308 Permanent Redirect");
            assert_eq!(header_val(&head, "location"), Some(target));
        }

        server.shutdown().await;
    });

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn oracle_8_admin_fail_closed_auth_csrf_and_live_article_crud() {
    // Part A: When ADMIN_AUTH_TOKEN is unset, ALL /admin/* routes fail closed with 404.
    let dir_disabled = unique_data_dir("admin-disabled");
    let cfg_disabled = ServerConfig {
        content_data_dir: dir_disabled.clone(),
        admin_auth: None,
        ..ServerConfig::default()
    };
    let (rt_a, srv_a) = spawn_with_config(cfg_disabled);
    let addr_a = srv_a.local_addr;
    rt_a.control.block_on(async move {
        for path in [
            "/admin",
            "/admin/",
            "/admin/login",
            "/admin/articles",
            "/admin/articles/new",
            "/admin/about/edit",
        ] {
            let req =
                format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
            let (st, _, _) = raw_http(addr_a, &req).await;
            assert_eq!(st, 404, "disabled admin {path} must fail closed with 404");
        }
        srv_a.shutdown().await;
    });
    let _ = fs::remove_dir_all(&dir_disabled);

    // Part B: With ADMIN_AUTH_TOKEN + CF_ACCESS_TEAM_EMAIL enabled, verify defense-in-depth & CRUD.
    let dir = unique_data_dir("admin-enabled");
    let token = "test-super-secret-admin-token-0123456789";
    let auth =
        AdminAuthConfig::new(Some(token), Some("owner@izenberk.com")).expect("valid admin auth");
    let csrf = auth.csrf_token();

    let cfg = ServerConfig {
        content_data_dir: dir.clone(),
        admin_auth: Some(auth),
        ..ServerConfig::default()
    };
    let (rt_b, srv_b) = spawn_with_config(cfg);
    let addr = srv_b.local_addr;

    rt_b.control.block_on(async move {
        // 1. Missing Cloudflare Access headers -> 403 Forbidden on /admin
        let (st_no_cf, _, _) = raw_http(
            addr,
            "GET /admin HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(
            st_no_cf, 403,
            "missing Cloudflare Access identity must return 403"
        );

        // 1b. Authenticated GET /admin renders Owner Studio dashboard; GET /admin/articles redirects to /admin
        let req_dash = format!(
            "GET /admin HTTP/1.1\r\nHost: localhost\r\n\
             Authorization: Bearer {token}\r\n\
             Cf-Access-Authenticated-User-Email: owner@izenberk.com\r\n\
             Cf-Access-Jwt-Assertion: dummy.jwt.sig\r\n\
             Connection: close\r\n\r\n"
        );
        let (st_dash, _, body_dash) = raw_http(addr, &req_dash).await;
        assert_eq!(st_dash, 200);
        assert!(body_dash.contains("Owner Studio"));
        assert!(body_dash.contains("/admin/about/edit"));

        let req_legacy_dash = format!(
            "GET /admin/articles HTTP/1.1\r\nHost: localhost\r\n\
             Authorization: Bearer {token}\r\n\
             Cf-Access-Authenticated-User-Email: owner@izenberk.com\r\n\
             Cf-Access-Jwt-Assertion: dummy.jwt.sig\r\n\
             Connection: close\r\n\r\n"
        );
        let (st_legacy_dash, head_legacy_dash, _) = raw_http(addr, &req_legacy_dash).await;
        assert_eq!(st_legacy_dash, 303);
        assert_eq!(header_val(&head_legacy_dash, "location"), Some("/admin"));

        // 2. Valid CF headers without token -> POST returns 401
        let body_unauth = format!(
            "csrf_token={csrf}&slug=unauth-post&title=T&summary=S&tags=rust&raw_markdown=Hello"
        );
        let req_unauth = format!(
            "POST /admin/articles HTTP/1.1\r\nHost: localhost\r\n\
             Cf-Access-Authenticated-User-Email: owner@izenberk.com\r\n\
             Cf-Access-Jwt-Assertion: dummy.jwt.sig\r\n\
             Content-Type: application/x-www-form-urlencoded\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{}",
            body_unauth.len(),
            body_unauth
        );
        let (st_unauth, _, _) = raw_http(addr, &req_unauth).await;
        assert_eq!(st_unauth, 401, "unauthenticated POST must return 401");

        // 3. Valid Bearer token + CF headers but BAD CSRF -> 403
        let body_bad_csrf =
            "csrf_token=wrong&slug=bad-csrf&title=T&summary=S&tags=rust&raw_markdown=Hello";
        let req_bad_csrf = format!(
            "POST /admin/articles HTTP/1.1\r\nHost: localhost\r\n\
             Authorization: Bearer {token}\r\n\
             Cf-Access-Authenticated-User-Email: owner@izenberk.com\r\n\
             Cf-Access-Jwt-Assertion: dummy.jwt.sig\r\n\
             Content-Type: application/x-www-form-urlencoded\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{}",
            body_bad_csrf.len(),
            body_bad_csrf
        );
        let (st_csrf, _, _) = raw_http(addr, &req_bad_csrf).await;
        assert_eq!(st_csrf, 403, "invalid CSRF token must return 403");

        // 4. Create a PRIVATE DRAFT -> 303 redirect, NOT visible on public /articles/{slug}
        let body_draft = format!(
            "csrf_token={csrf}&slug=studio-draft&title=Studio+Draft&summary=Private+draft+test&tags=rust&raw_markdown=%23%23+Private"
        );
        let req_draft = format!(
            "POST /admin/articles HTTP/1.1\r\nHost: localhost\r\n\
             Authorization: Bearer {token}\r\n\
             Cf-Access-Authenticated-User-Email: owner@izenberk.com\r\n\
             Cf-Access-Jwt-Assertion: dummy.jwt.sig\r\n\
             Content-Type: application/x-www-form-urlencoded\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{}",
            body_draft.len(),
            body_draft
        );
        let (st_create_draft, head_draft, _) = raw_http(addr, &req_draft).await;
        assert_eq!(st_create_draft, 303);
        assert_eq!(
            header_val(&head_draft, "location"),
            Some("/admin?saved=studio-draft")
        );
        assert_eq!(header_val(&head_draft, "content-security-policy"), Some(ADMIN_CSP));

        let (st_pub_draft, _, _) = raw_http(
            addr,
            "GET /articles/studio-draft HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_pub_draft, 404, "unpublished draft must return 404 publicly");

        // 5. Publish the article -> immediately visible on GET /articles/studio-draft
        let body_pub = format!(
            "csrf_token={csrf}&slug=studio-draft&title=Studio+Live&summary=Published+live&tags=rust&published=true&raw_markdown=%23%23+Live+Now%0A%0A%3Cscript%3Ealert(1)%3C/script%3E"
        );
        let req_pub = format!(
            "POST /admin/articles/studio-draft HTTP/1.1\r\nHost: localhost\r\n\
             Authorization: Bearer {token}\r\n\
             Cf-Access-Authenticated-User-Email: owner@izenberk.com\r\n\
             Cf-Access-Jwt-Assertion: dummy.jwt.sig\r\n\
             Content-Type: application/x-www-form-urlencoded\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{}",
            body_pub.len(),
            body_pub
        );
        let (st_upd, _, _) = raw_http(addr, &req_pub).await;
        assert_eq!(st_upd, 303);

        let (st_live, _, body_live) = raw_http(
            addr,
            "GET /articles/studio-draft HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_live, 200);
        assert!(body_live.contains("Studio Live"));
        assert!(body_live.contains("Live Now"));
        assert!(!body_live.contains("<script>"), "XSS must be stripped on publish");

        // 6. Delete the article -> returns 404 immediately
        let body_del = format!("csrf_token={csrf}");
        let req_del = format!(
            "POST /admin/articles/studio-draft/delete HTTP/1.1\r\nHost: localhost\r\n\
             Authorization: Bearer {token}\r\n\
             Cf-Access-Authenticated-User-Email: owner@izenberk.com\r\n\
             Cf-Access-Jwt-Assertion: dummy.jwt.sig\r\n\
             Content-Type: application/x-www-form-urlencoded\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{}",
            body_del.len(),
            body_del
        );
        let (st_del, _, _) = raw_http(addr, &req_del).await;
        assert_eq!(st_del, 303);

        let (st_gone, _, _) = raw_http(
            addr,
            "GET /articles/studio-draft HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_gone, 404);

        // 7. Edit singleton About Me page via /admin/about -> reflects on GET /about & never leaks into /articles
        let body_about = format!(
            "csrf_token={csrf}&title=Updated+About+Korn&summary=New+bio+summary&raw_markdown=%23%23+Bio+Updated%0A%0A%3Cscript%3Ebad()%3C/script%3E"
        );
        let req_about = format!(
            "POST /admin/about HTTP/1.1\r\nHost: localhost\r\n\
             Authorization: Bearer {token}\r\n\
             Cf-Access-Authenticated-User-Email: owner@izenberk.com\r\n\
             Cf-Access-Jwt-Assertion: dummy.jwt.sig\r\n\
             Content-Type: application/x-www-form-urlencoded\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{}",
            body_about.len(),
            body_about
        );
        let (st_about_post, head_about_post, _) = raw_http(addr, &req_about).await;
        assert_eq!(st_about_post, 303);
        assert_eq!(
            header_val(&head_about_post, "location"),
            Some("/admin?saved=about")
        );

        let (st_about_get, _, body_about_get) = raw_http(
            addr,
            "GET /about HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_about_get, 200);
        assert!(body_about_get.contains("Updated About Korn"));
        assert!(body_about_get.contains("Bio Updated"));
        assert!(!body_about_get.contains("<script>"));

        let (st_articles_get, _, body_articles_get) = raw_http(
            addr,
            "GET /articles HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_articles_get, 200);
        assert!(!body_articles_get.contains("Updated About Korn"));

        srv_b.shutdown().await;
    });

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn spec23_bilingual_public_routing_and_admin_lifecycle_oracle() {
    let dir = unique_data_dir("spec23-bilingual");
    let token = "super-secret-bilingual-token-2026";
    let auth =
        AdminAuthConfig::new(Some(token), Some("owner@izenberk.com")).expect("valid admin auth");
    let csrf = auth.csrf_token();

    let cfg = ServerConfig {
        content_data_dir: dir.clone(),
        admin_auth: Some(auth),
        ..ServerConfig::default()
    };
    let (rt, srv) = spawn_with_config(cfg);
    let addr = srv.local_addr;

    rt.control.block_on(async move {
        // 1. Public bilingual Lab Guide routes & canonical redirect
        let (st_en, _, body_en) = raw_http(
            addr,
            "GET /articles/lab-04-raft-chaos HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_en, 200);
        assert!(body_en.contains("<html lang=\"en\">"));
        assert!(body_en.contains("href=\"/articles/lab-04-raft-chaos/th\""));

        let (st_th, _, body_th) = raw_http(
            addr,
            "GET /articles/lab-04-raft-chaos/th HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_th, 200);
        assert!(body_th.contains("<html lang=\"th\">"));
        assert!(body_th.contains("href=\"/articles/lab-04-raft-chaos\""));

        let (st_en_redir, head_en_redir, _) = raw_http(
            addr,
            "GET /articles/lab-04-raft-chaos/en HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_en_redir, 308);
        assert_eq!(
            header_val(&head_en_redir, "location"),
            Some("/articles/lab-04-raft-chaos")
        );

        let (st_missing_th, _, _) = raw_http(
            addr,
            "GET /articles/dual-runtime-tail-latency/th HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_missing_th, 404);

        let (st_bad_lang, _, _) = raw_http(
            addr,
            "GET /articles/lab-04-raft-chaos/fr HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_bad_lang, 404);

        // Uppercase / whitespace lang path segments rejected cleanly (404)
        let (st_upper_lang, _, _) = raw_http(
            addr,
            "GET /articles/lab-04-raft-chaos/TH HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_upper_lang, 404);

        // Untrimmed/CRLF slug on admin delete rejected with 400 without deleting article
        let body_crlf_del = format!("csrf_token={csrf}");
        let req_crlf_del = format!(
            "POST /admin/articles/lab-04-raft-chaos%0D%0A/delete?lang=th HTTP/1.1\r\nHost: localhost\r\n\
             Authorization: Bearer {token}\r\n\
             Cf-Access-Authenticated-User-Email: owner@izenberk.com\r\n\
             Cf-Access-Jwt-Assertion: dummy.jwt.sig\r\n\
             Content-Type: application/x-www-form-urlencoded\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{}",
            body_crlf_del.len(),
            body_crlf_del
        );
        let (st_crlf_del, _, _) = raw_http(addr, &req_crlf_del).await;
        assert_eq!(st_crlf_del, 400);
        let (st_still_there, _, _) = raw_http(
            addr,
            "GET /articles/lab-04-raft-chaos/th HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_still_there, 200, "CRLF delete must not delete article");

        // 2. Language filter & graceful unknown query fallback on /articles
        let (st_idx_th, _, body_idx_th) = raw_http(
            addr,
            "GET /articles?lang=th HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_idx_th, 200);
        assert!(body_idx_th.contains("/articles/lab-04-raft-chaos/th"));

        let (st_idx_bad, _, body_idx_bad) = raw_http(
            addr,
            "GET /articles?lang=evil HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_idx_bad, 200);
        assert!(body_idx_bad.contains("EN · ไทย"));

        // 3. Home & /lab UI sync
        let (st_home, _, body_home) = raw_http(
            addr,
            "GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_home, 200);
        assert!(body_home.contains("04 Raft Chaos"));

        let (st_lab, _, body_lab) = raw_http(
            addr,
            "GET /lab HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_lab, 200);
        assert!(body_lab.contains("/articles/lab-04-raft-chaos/th"));

        // 4. Owner Admin bilingual create -> edit TH -> reject bad lang -> delete TH leaving EN intact
        let body_en_create = format!(
            "csrf_token={csrf}&slug=bilingual-note&lang=en&title=English+Note&summary=EN+summary&tags=rust&published=true&raw_markdown=EN+body"
        );
        let req_en_create = format!(
            "POST /admin/articles HTTP/1.1\r\nHost: localhost\r\n\
             Authorization: Bearer {token}\r\n\
             Cf-Access-Authenticated-User-Email: owner@izenberk.com\r\n\
             Cf-Access-Jwt-Assertion: dummy.jwt.sig\r\n\
             Content-Type: application/x-www-form-urlencoded\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{}",
            body_en_create.len(),
            body_en_create
        );
        let (st_en_c, _, _) = raw_http(addr, &req_en_create).await;
        assert_eq!(st_en_c, 303);

        let body_th_create = format!(
            "csrf_token={csrf}&slug=bilingual-note&lang=th&title=Thai+Note+V1&summary=TH+summary&tags=rust&published=true&raw_markdown=TH+body"
        );
        let req_th_create = format!(
            "POST /admin/articles HTTP/1.1\r\nHost: localhost\r\n\
             Authorization: Bearer {token}\r\n\
             Cf-Access-Authenticated-User-Email: owner@izenberk.com\r\n\
             Cf-Access-Jwt-Assertion: dummy.jwt.sig\r\n\
             Content-Type: application/x-www-form-urlencoded\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{}",
            body_th_create.len(),
            body_th_create
        );
        let (st_th_c, _, _) = raw_http(addr, &req_th_create).await;
        assert_eq!(st_th_c, 303);

        // Reject invalid lang on POST with 400
        let body_bad_c = format!(
            "csrf_token={csrf}&slug=bad-lang-note&lang=zz&title=Bad&summary=Bad&raw_markdown=Bad"
        );
        let req_bad_c = format!(
            "POST /admin/articles HTTP/1.1\r\nHost: localhost\r\n\
             Authorization: Bearer {token}\r\n\
             Cf-Access-Authenticated-User-Email: owner@izenberk.com\r\n\
             Cf-Access-Jwt-Assertion: dummy.jwt.sig\r\n\
             Content-Type: application/x-www-form-urlencoded\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{}",
            body_bad_c.len(),
            body_bad_c
        );
        let (st_bad_c, _, _) = raw_http(addr, &req_bad_c).await;
        assert_eq!(st_bad_c, 400);

        // Update TH translation only
        let body_th_upd = format!(
            "csrf_token={csrf}&slug=bilingual-note&lang=th&title=Thai+Note+V2&summary=TH+summary+2&tags=rust&published=true&raw_markdown=TH+body+updated"
        );
        let req_th_upd = format!(
            "POST /admin/articles/bilingual-note?lang=th HTTP/1.1\r\nHost: localhost\r\n\
             Authorization: Bearer {token}\r\n\
             Cf-Access-Authenticated-User-Email: owner@izenberk.com\r\n\
             Cf-Access-Jwt-Assertion: dummy.jwt.sig\r\n\
             Content-Type: application/x-www-form-urlencoded\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{}",
            body_th_upd.len(),
            body_th_upd
        );
        let (st_th_u, _, _) = raw_http(addr, &req_th_upd).await;
        assert_eq!(st_th_u, 303);

        let (st_note_en, _, body_note_en) = raw_http(
            addr,
            "GET /articles/bilingual-note HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_note_en, 200);
        assert!(body_note_en.contains("English Note"));

        let (st_note_th, _, body_note_th) = raw_http(
            addr,
            "GET /articles/bilingual-note/th HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_note_th, 200);
        assert!(body_note_th.contains("Thai Note V2"));

        // Delete TH only -> EN remains 200, TH returns 404
        let body_del_th = format!("csrf_token={csrf}");
        let req_del_th = format!(
            "POST /admin/articles/bilingual-note/delete?lang=th HTTP/1.1\r\nHost: localhost\r\n\
             Authorization: Bearer {token}\r\n\
             Cf-Access-Authenticated-User-Email: owner@izenberk.com\r\n\
             Cf-Access-Jwt-Assertion: dummy.jwt.sig\r\n\
             Content-Type: application/x-www-form-urlencoded\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{}",
            body_del_th.len(),
            body_del_th
        );
        let (st_del_th, _, _) = raw_http(addr, &req_del_th).await;
        assert_eq!(st_del_th, 303);

        let (st_after_en, _, _) = raw_http(
            addr,
            "GET /articles/bilingual-note HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_after_en, 200);

        let (st_after_th, _, _) = raw_http(
            addr,
            "GET /articles/bilingual-note/th HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert_eq!(st_after_th, 404);

        srv.shutdown().await;
    });

    let _ = fs::remove_dir_all(&dir);
}

//! Integration & concurrency test suite for `sh2-reports` (`SH2-313`).

use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use http_body_util::BodyExt;
use serde_json::Value;
use tempfile::TempDir;
use tower::ServiceExt;
use zeroize::Zeroizing;

use crate::config::ServerConfig;
use crate::crypto::{
    decrypt_age, encrypt_age, generate_ingest_token, generate_keypair, hash_token_hmac,
    load_identity,
};
use crate::db::{ReportIndex, SqliteIndex};
use crate::rate_limit::SlidingWindowLimiter;
use crate::routes::{build_router, now_iso8601, AppState};
use crate::storage::{LocalFsStore, PlaintextBundle};

fn test_harness(
    rate_limit: u32,
    max_storage_bytes: u64,
) -> (TempDir, Arc<AppState>, String, String, String) {
    let dir = TempDir::new().expect("tempdir");
    let kp = generate_keypair();
    let pepper = Zeroizing::new("unit-test-pepper-32-bytes-minimum!".to_string());

    let cfg = ServerConfig {
        bind_addr: "127.0.0.1:0".parse().unwrap(),
        db_path: dir.path().join("reports.db"),
        blobs_dir: dir.path().join("bundles"),
        private_key_file: None,
        private_key_inline: Some(kp.private_key.clone()),
        token_pepper: pepper.clone(),
        max_body_bytes: 6 * 1024 * 1024,
        max_storage_bytes,
        rate_limit_per_min: rate_limit,
        retention_days: None,
        key_id: "test-key-1".to_string(),
        public_base_url: "https://sh2-reports.brankin.org".to_string(),
        discord_webhook_url: None,
        discord_attach_screenshot: true,
        jira_base_url: Some("https://jauffre.atlassian.net".to_string()),
        jira_email: None,
        jira_api_token: None,
        jira_project_key: "SH2".to_string(),
        jira_epic_key: "SH2-218".to_string(),
        jira_issue_type: "Task".to_string(),
    };

    let db = Arc::new(SqliteIndex::open(&cfg.db_path).expect("db"));
    let (token, prefix) = generate_ingest_token();
    let digest = hash_token_hmac(&pepper, &token);
    db.insert_token("tester-1", &prefix, &digest, &now_iso8601())
        .expect("insert token");

    let store =
        Arc::new(LocalFsStore::new(cfg.blobs_dir.clone(), max_storage_bytes).expect("store"));
    let identity = load_identity(Some(&kp.private_key), None).expect("id");

    let state = Arc::new(AppState {
        config: cfg,
        store,
        db,
        identity,
        rate_limiter: SlidingWindowLimiter::new(rate_limit, Duration::from_secs(60)),
    });
    (dir, state, kp.public_key, token, prefix)
}

fn make_encrypted_multipart(public_key: &str, note: &str, with_jpeg: bool) -> (String, Vec<u8>) {
    let jpeg_bytes = vec![
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0xFF, 0xD9,
    ];
    let bundle = PlaintextBundle {
        schema_version: 1,
        report_type: "playtest_note".to_string(),
        category: "rendering".to_string(),
        tester_name: Some("alice".to_string()),
        build_sha: Some("deadbeef".to_string()),
        app_version: Some("0.1.0".to_string()),
        telemetry_json: r#"{"room_id":"er01","stage_name":"Restroom","os":"linux","arch":"x86_64","gpu_adapter":"NVIDIA GeForce RTX 4080"}"#.to_string(),
        logs_txt: "INFO engine started\n".to_string(),
        note_txt: note.to_string(),
        screenshot_b64: with_jpeg.then(|| STANDARD.encode(&jpeg_bytes)),
    };
    let plaintext = serde_json::to_vec(&bundle).unwrap();
    let ciphertext = encrypt_age(public_key, &plaintext).unwrap();
    build_multipart_body(&ciphertext)
}

fn build_multipart_body(bundle_enc: &[u8]) -> (String, Vec<u8>) {
    let boundary = "----SH2TestBoundary9999";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        b"Content-Disposition: form-data; name=\"report_type\"\r\n\r\nplaytest_note\r\n",
    );
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        b"Content-Disposition: form-data; name=\"bundle_enc\"; filename=\"bundle.enc\"\r\n",
    );
    body.extend_from_slice(b"Content-Type: application/octet-stream\r\n\r\n");
    body.extend_from_slice(bundle_enc);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

#[test]
fn age_encrypt_decrypt_roundtrip_and_tamper_rejection() {
    let kp = generate_keypair();
    let id = load_identity(Some(&kp.private_key), None).unwrap().unwrap();
    let plaintext = b"Silent Hill 2 E2E test payload";
    let mut ct = encrypt_age(&kp.public_key, plaintext).unwrap();
    let dec = decrypt_age(&id, &ct).unwrap();
    assert_eq!(dec, plaintext);

    // Flip a bit in ciphertext -> AEAD must reject.
    let last = ct.len() - 2;
    ct[last] ^= 0x01;
    assert!(decrypt_age(&id, &ct).is_err());
}

#[tokio::test]
async fn ingest_triage_and_token_revocation_flow() {
    let (_dir, state, pubkey, token, prefix) = test_harness(50, 10 * 1024 * 1024);
    let app = build_router(state.clone());

    // 1. Missing token -> 401
    let (ct, body) = make_encrypted_multipart(&pubkey, "fog looks thin", true);
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/ingest")
        .header("content-type", &ct)
        .body(Body::from(body.clone()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // 2. Valid token -> 201 Created
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/ingest")
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", &ct)
        .body(Body::from(body))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let resp_bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let v: Value = serde_json::from_slice(&resp_bytes).unwrap();
    let report_id = v["report_id"].as_str().unwrap().to_string();

    // 3. Triage GET decrypts telemetry & serves screenshot with strict CSP
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/reports/{report_id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let detail: Value =
        serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(detail["metadata"]["room_id"], "er01");
    assert_eq!(detail["note_txt"], "fog looks thin");

    let img_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/reports/{report_id}/screenshot"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(img_resp.status(), StatusCode::OK);
    assert_eq!(
        img_resp.headers().get("content-security-policy").unwrap(),
        "default-src 'none'; img-src 'self'"
    );

    // 4. Revoke token -> subsequent upload fails with 401
    assert!(state
        .db
        .revoke_token_by_prefix(&prefix, &now_iso8601())
        .unwrap());
    let (ct2, body2) = make_encrypted_multipart(&pubkey, "after revoke", false);
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/ingest")
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", &ct2)
        .body(Body::from(body2))
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn concurrent_20_client_uploads_have_zero_collisions() {
    let (_dir, state, pubkey, token, _prefix) = test_harness(100, 50 * 1024 * 1024);
    let mut handles = Vec::new();

    for i in 0..20 {
        let app = build_router(state.clone());
        let pk = pubkey.clone();
        let tok = token.clone();
        handles.push(tokio::spawn(async move {
            let (ct, body) = make_encrypted_multipart(&pk, &format!("concurrent note #{i}"), true);
            let req = Request::builder()
                .method("POST")
                .uri("/api/v1/ingest")
                .header("authorization", format!("Bearer {tok}"))
                .header("content-type", &ct)
                .body(Body::from(body))
                .unwrap();
            let resp = app.oneshot(req).await.unwrap();
            assert_eq!(resp.status(), StatusCode::CREATED);
        }));
    }

    for h in handles {
        h.await.unwrap();
    }

    let all = state.db.list_reports(&Default::default()).unwrap();
    assert_eq!(all.len(), 20);
}

#[tokio::test]
async fn rate_limiting_and_storage_quota_enforced() {
    // Rate limit = 2/min
    let (_dir, state, pubkey, token, _prefix) = test_harness(2, 10 * 1024 * 1024);
    let app = build_router(state);
    for expected in [
        StatusCode::CREATED,
        StatusCode::CREATED,
        StatusCode::TOO_MANY_REQUESTS,
    ] {
        let (ct, body) = make_encrypted_multipart(&pubkey, "rl test", false);
        let req = Request::builder()
            .method("POST")
            .uri("/api/v1/ingest")
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", &ct)
            .body(Body::from(body))
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), expected);
    }

    // Storage quota = 100 bytes -> 507 Insufficient Storage
    let (_dir2, state2, pubkey2, token2, _prefix2) = test_harness(10, 100);
    let app2 = build_router(state2);
    let (ct, body) = make_encrypted_multipart(&pubkey2, "quota test", false);
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/ingest")
        .header("authorization", format!("Bearer {token2}"))
        .header("content-type", &ct)
        .body(Body::from(body))
        .unwrap();
    let resp = app2.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::INSUFFICIENT_STORAGE);
}

#[tokio::test]
async fn body_limit_allows_over_2mib_and_rejects_over_6mib_with_413() {
    let (_dir, state, pubkey, token, _prefix) = test_harness(10, 50 * 1024 * 1024);
    let app = build_router(state);

    // 2.2 MiB JPEG payload -> exceeds Axum's default 2 MiB limit, must succeed with 201 Created
    let mut big_jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0];
    big_jpeg.resize(2_200_000, 0x42);
    let bundle = PlaintextBundle {
        schema_version: 1,
        report_type: "playtest_note".to_string(),
        category: "rendering".to_string(),
        tester_name: None,
        build_sha: None,
        app_version: None,
        telemetry_json: r#"{"room_id":"ob01"}"#.to_string(),
        logs_txt: "ok\n".to_string(),
        note_txt: "large screenshot".to_string(),
        screenshot_b64: Some(STANDARD.encode(&big_jpeg)),
    };
    let ct_bytes = encrypt_age(&pubkey, &serde_json::to_vec(&bundle).unwrap()).unwrap();
    assert!(ct_bytes.len() > 2 * 1024 * 1024);
    let (ct, body) = build_multipart_body(&ct_bytes);
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/ingest")
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", &ct)
        .body(Body::from(body))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    // > 6 MiB body -> must return 413 Payload Too Large (not swallowed into 400)
    let huge = vec![0xABu8; 6 * 1024 * 1024 + 4096];
    let (ct2, body2) = build_multipart_body(&huge);
    let req2 = Request::builder()
        .method("POST")
        .uri("/api/v1/ingest")
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", &ct2)
        .body(Body::from(body2))
        .unwrap();
    let resp2 = app.oneshot(req2).await.unwrap();
    assert_eq!(resp2.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn discord_embed_and_jira_promotion_idempotency() {
    let (_dir, state, pubkey, token, _prefix) = test_harness(10, 10 * 1024 * 1024);
    let app = build_router(state.clone());

    let (ct, body) = make_encrypted_multipart(&pubkey, "fog artifact in er01", true);
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/ingest")
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", &ct)
        .body(Body::from(body))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let v: Value =
        serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let report_id = v["report_id"].as_str().unwrap().to_string();

    // Unconfigured Jira credentials -> 503 Service Unavailable
    let promo1 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/reports/{report_id}/promote/jira"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(promo1.status(), StatusCode::SERVICE_UNAVAILABLE);

    // Once marked promoted in DB, subsequent promote call is idempotent (200 already_promoted: true)
    assert!(state
        .db
        .mark_report_promoted(&report_id, "SH2-999")
        .unwrap());
    let promo2 = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/reports/{report_id}/promote/jira"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(promo2.status(), StatusCode::OK);
    let p2_json: Value =
        serde_json::from_slice(&promo2.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(p2_json["jira_key"], "SH2-999");
    assert_eq!(p2_json["already_promoted"], true);

    // Discord embed & Jira payload formatting
    let rec = state.db.get_report(&report_id).unwrap().unwrap();
    let discord = crate::integrations::build_discord_payload(
        &rec,
        "https://sh2-reports.brankin.org",
        Some("screenshot.jpg"),
    );
    assert!(discord["embeds"][0]["url"]
        .as_str()
        .unwrap()
        .contains(&report_id));
    assert_eq!(
        discord["embeds"][0]["image"]["url"],
        "attachment://screenshot.jpg"
    );
}

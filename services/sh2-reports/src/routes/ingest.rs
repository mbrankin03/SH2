//! `POST /api/v1/ingest` handler (`SH2-313`).
//!
//! Accepts `multipart/form-data` containing an `age`-encrypted `bundle.enc` (or raw `application/octet-stream`
//! encrypted blob), verifies revocable `HMAC-SHA-256` Bearer token, enforces per-token + per-IP
//! rate limits and storage quotas, persists the encrypted blob atomically under a UUIDv7 ID,
//! and indexes minimal non-PII metadata into SQLite WAL.

use std::sync::Arc;

use axum::extract::{Multipart, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::config::{DEFAULT_MAX_SCREENSHOT_BYTES, DEFAULT_MAX_TEXT_BYTES};
use crate::crypto::decrypt_age;
use crate::db::ReportRecord;
use crate::routes::{now_iso8601, AppState};
use crate::storage::{PlaintextBundle, StorageError};

/// Handles `POST /api/v1/ingest` from playtest clients.
pub async fn handle_ingest(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> (StatusCode, Json<Value>) {
    // 1. Authenticate revocable Bearer token (constant-time HMAC-SHA-256).
    let Some(token) = extract_bearer(&headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "missing Bearer ingest token" })),
        );
    };

    let token_prefix = match state
        .db
        .authenticate_token(&state.config.token_pepper, token)
    {
        Ok(Some(prefix)) => prefix,
        Ok(None) => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "invalid or revoked ingest token" })),
            );
        }
        Err(e) => {
            tracing::error!("token auth db error: {e}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "auth unavailable" })),
            );
        }
    };

    // 2. Enforce in-memory sliding-window rate limits (per-token AND per-IP; IP is never persisted).
    let ip_key = headers
        .get("cf-connecting-ip")
        .or_else(|| headers.get("x-forwarded-for"))
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(',').next().unwrap_or("unknown").trim().to_string())
        .unwrap_or_else(|| "direct".to_string());

    if !state.rate_limiter.allow(&format!("tok:{token_prefix}"))
        || !state.rate_limiter.allow(&format!("ip:{ip_key}"))
    {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({ "error": "rate limit exceeded" })),
        );
    }

    // 3. Parse multipart fields (explicit error propagation so >MAX_BODY_BYTES returns 413).
    let mut encrypted_blob: Option<Vec<u8>> = None;
    let mut header_report_type = String::from("playtest_note");
    let mut header_category = String::from("other");
    let mut header_key_id = state.config.key_id.clone();

    loop {
        let field = match multipart.next_field().await {
            Ok(Some(f)) => f,
            Ok(None) => break,
            Err(e) => {
                return (
                    e.status(),
                    Json(json!({ "error": format!("multipart error: {}", e.body_text()) })),
                );
            }
        };
        let name = field.name().unwrap_or_default().to_string();
        match name.as_str() {
            "bundle_enc" => match field.bytes().await {
                Ok(b) => encrypted_blob = Some(b.to_vec()),
                Err(e) => {
                    return (
                        e.status(),
                        Json(
                            json!({ "error": format!("failed reading bundle_enc: {}", e.body_text()) }),
                        ),
                    );
                }
            },
            "report_type" => {
                if let Ok(t) = field.text().await {
                    if t == "playtest_note" || t == "crash" {
                        header_report_type = t;
                    }
                }
            }
            "category" => {
                if let Ok(c) = field.text().await {
                    let clean: String = c
                        .chars()
                        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
                        .take(32)
                        .collect();
                    if !clean.is_empty() {
                        header_category = clean;
                    }
                }
            }
            "key_id" => {
                if let Ok(k) = field.text().await {
                    let clean: String = k
                        .chars()
                        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '-' || *ch == '_')
                        .take(32)
                        .collect();
                    if !clean.is_empty() {
                        header_key_id = clean;
                    }
                }
            }
            _ => {}
        }
    }

    let Some(blob_bytes) = encrypted_blob else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "missing required multipart field 'bundle_enc'" })),
        );
    };
    if blob_bytes.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "empty bundle_enc payload" })),
        );
    }

    // 4. If server has the X25519 private key loaded, verify AEAD & extract safe index metadata
    //    (we still persist the original encrypted `bundle.enc` on disk—zero plaintext at rest).
    let mut rec = ReportRecord {
        report_id: Uuid::now_v7().to_string(),
        received_at: now_iso8601(),
        report_type: header_report_type,
        category: header_category,
        tester_name: None,
        device: None,
        room_id: None,
        stage_name: None,
        build_sha: None,
        app_version: None,
        note_preview: String::new(),
        has_screenshot: false,
        blob_bytes: blob_bytes.len() as u64,
        key_id: header_key_id,
        status: "new".to_string(),
        token_prefix,
        jira_key: None,
    };

    let mut discord_screenshot: Option<(Vec<u8>, &'static str)> = None;

    if let Some(ref identity) = state.identity {
        let plaintext = match decrypt_age(identity, &blob_bytes) {
            Ok(p) => p,
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(
                        json!({ "error": format!("encrypted bundle failed authentication: {e}") }),
                    ),
                );
            }
        };
        let bundle: PlaintextBundle = match serde_json::from_slice(&plaintext) {
            Ok(b) => b,
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": format!("invalid decrypted bundle JSON: {e}") })),
                );
            }
        };
        if bundle.telemetry_json.len() > DEFAULT_MAX_TEXT_BYTES
            || bundle.logs_txt.len() > DEFAULT_MAX_TEXT_BYTES
            || bundle.note_txt.len() > 2048
        {
            return (
                StatusCode::PAYLOAD_TOO_LARGE,
                Json(json!({ "error": "telemetry/logs exceed 256 KiB or note exceeds 2 KiB cap" })),
            );
        }
        if bundle.report_type != "playtest_note" && bundle.report_type != "crash" {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "invalid report_type in decrypted bundle" })),
            );
        }
        let clean_category: String = bundle
            .category
            .chars()
            .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
            .take(32)
            .collect();
        if clean_category.is_empty() {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "invalid category in decrypted bundle" })),
            );
        }
        match bundle.decode_screenshot() {
            Ok(Some((img, mime))) => {
                if img.len() > DEFAULT_MAX_SCREENSHOT_BYTES {
                    return (
                        StatusCode::PAYLOAD_TOO_LARGE,
                        Json(json!({ "error": "screenshot exceeds 5 MiB cap" })),
                    );
                }
                rec.has_screenshot = true;
                if state.config.discord_attach_screenshot {
                    discord_screenshot = Some((img, mime));
                }
            }
            Ok(None) => rec.has_screenshot = false,
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": e.to_string() })),
                );
            }
        }

        rec.report_type = bundle.report_type;
        rec.category = clean_category;
        rec.tester_name = bundle.tester_name.filter(|s| !s.trim().is_empty());
        rec.build_sha = bundle.build_sha.filter(|s| !s.trim().is_empty());
        rec.app_version = bundle.app_version.filter(|s| !s.trim().is_empty());
        rec.note_preview = bundle.note_txt.chars().take(240).collect();

        if let Ok(telem_val) = serde_json::from_str::<Value>(&bundle.telemetry_json) {
            rec.room_id = telem_val
                .get("room_id")
                .and_then(Value::as_str)
                .map(String::from);
            rec.stage_name = telem_val
                .get("stage_name")
                .and_then(Value::as_str)
                .map(String::from);
            rec.device = format_device_summary(&telem_val);
        }
    }

    // 5. Atomically persist encrypted blob to BlobStore (checks disk quota).
    if let Err(e) = state
        .store
        .put_encrypted_bundle(&rec.report_id, &blob_bytes)
    {
        let code = match e {
            StorageError::QuotaExceeded { .. } => StatusCode::INSUFFICIENT_STORAGE,
            StorageError::InvalidPayload(_) => StatusCode::BAD_REQUEST,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        tracing::error!("blob store write failed: {e}");
        return (code, Json(json!({ "error": e.to_string() })));
    }

    // 6. Index metadata in SQLite WAL (rollback blob if DB insert fails).
    if let Err(e) = state.db.insert_report(&rec) {
        let _ = state.store.delete_bundle(&rec.report_id);
        tracing::error!("db insert failed: {e}");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "failed to index report" })),
        );
    }

    tracing::info!(
        report_id = %rec.report_id,
        kind = %rec.report_type,
        category = %rec.category,
        bytes = rec.blob_bytes,
        "ingested encrypted report"
    );

    if let Some(ref webhook) = state.config.discord_webhook_url {
        let webhook_url = webhook.clone();
        let rec_clone = rec.clone();
        let public_base = state.config.public_base_url.clone();
        tokio::spawn(async move {
            crate::integrations::send_discord_alert(
                webhook_url,
                rec_clone,
                public_base,
                discord_screenshot,
            )
            .await;
        });
    }

    (
        StatusCode::CREATED,
        Json(json!({
            "report_id": rec.report_id,
            "received_at": rec.received_at,
        })),
    )
}

fn format_device_summary(telem: &Value) -> Option<String> {
    let os = telem.get("os").and_then(Value::as_str).unwrap_or("").trim();
    let arch = telem
        .get("arch")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let gpu = telem
        .get("gpu_adapter")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let platform = match (os.is_empty(), arch.is_empty()) {
        (false, false) => format!("{os}/{arch}"),
        (false, true) => os.to_string(),
        (true, false) => arch.to_string(),
        (true, true) => String::new(),
    };
    let summary = match (platform.is_empty(), gpu.is_empty()) {
        (false, false) => format!("{platform} • {gpu}"),
        (false, true) => platform,
        (true, false) => gpu.to_string(),
        (true, true) => return None,
    };
    Some(summary.chars().take(96).collect())
}

fn extract_bearer(headers: &HeaderMap) -> Option<&str> {
    let val = headers.get("authorization")?.to_str().ok()?;
    let token = val.strip_prefix("Bearer ")?.trim();
    if token.is_empty() {
        None
    } else {
        Some(token)
    }
}

//! Axum router & shared application state for `sh2-reports` (`SH2-313`).

pub mod ingest;
pub mod triage;

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use age::x25519::Identity;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use tower_http::trace::TraceLayer;

use crate::config::ServerConfig;
use crate::db::ReportIndex;
use crate::rate_limit::SlidingWindowLimiter;
use crate::storage::BlobStore;

/// Shared, thread-safe application state cloned across Axum handlers.
pub struct AppState {
    pub config: ServerConfig,
    pub store: Arc<dyn BlobStore>,
    pub db: Arc<dyn ReportIndex>,
    pub identity: Option<Identity>,
    pub rate_limiter: SlidingWindowLimiter,
}

/// Builds the complete Axum [`Router`] with strict body limits and path separation:
/// - `POST /api/v1/ingest` (Cloudflare Access Bypass + revocable Bearer token)
/// - `GET /api/v1/health`, `GET /api/v1/ready` (Uptime Kuma + k8s probes)
/// - `GET /`, `GET /api/v1/reports*`, `DELETE /api/v1/reports/:id` (Authentik SSO protected)
pub fn build_router(state: Arc<AppState>) -> Router {
    let max_body = state.config.max_body_bytes;
    Router::new()
        .route("/api/v1/health", get(health))
        .route("/api/v1/ready", get(ready))
        .route("/api/v1/ingest", post(ingest::handle_ingest))
        .route("/api/v1/reports", get(triage::list_reports))
        .route("/api/v1/reports/:id", get(triage::get_report))
        .route(
            "/api/v1/reports/:id/screenshot",
            get(triage::get_screenshot),
        )
        .route(
            "/api/v1/reports/:id/promote/jira",
            post(triage::promote_jira),
        )
        .route("/api/v1/reports/:id", delete(triage::delete_report))
        .route("/", get(triage::triage_ui))
        .layer(DefaultBodyLimit::max(max_body))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn health(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(json!({
        "status": "ok",
        "service": "sh2-reports",
        "key_id": state.config.key_id,
        "e2e_decrypt_ready": state.identity.is_some(),
    }))
}

async fn ready(State(state): State<Arc<AppState>>) -> (StatusCode, Json<Value>) {
    if let Err(e) = state.db.check_ready() {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "status": "not_ready", "error": format!("db: {e}") })),
        );
    }
    if let Err(e) = state.store.check_ready() {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "status": "not_ready", "error": format!("storage: {e}") })),
        );
    }
    (StatusCode::OK, Json(json!({ "status": "ready" })))
}

/// Formats the current UTC wall-clock timestamp as ISO-8601 (`YYYY-MM-DDTHH:MM:SSZ`).
#[must_use]
pub fn now_iso8601() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}Z")
}

/// Howard Hinnant's civil-from-days algorithm (UTC, zero external chrono crate needed).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

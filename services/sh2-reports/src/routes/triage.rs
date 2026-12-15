//! Admin triage endpoints and lightweight web UI (`SH2-313`).
//!
//! Intended to sit behind Authentik SSO / Cloudflare Access on `/`, `/api/v1/reports*`.
//! Decrypts `bundle.enc` on-the-fly in memory and serves screenshots with strict CSP headers.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::crypto::decrypt_age;
use crate::db::ReportQuery;
use crate::integrations::{promote_report_to_jira, IntegrationError};
use crate::routes::AppState;
use crate::storage::{PlaintextBundle, StorageError};

/// `GET /api/v1/reports` — lists indexed reports with optional filters.
pub async fn list_reports(
    State(state): State<Arc<AppState>>,
    Query(query): Query<ReportQuery>,
) -> (StatusCode, Json<Value>) {
    match state.db.list_reports(&query) {
        Ok(reports) => (
            StatusCode::OK,
            Json(json!({ "count": reports.len(), "reports": reports })),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        ),
    }
}

/// `GET /api/v1/reports/:id` — returns metadata + decrypted `telemetry`, `logs`, and `note`.
pub async fn get_report(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> (StatusCode, Json<Value>) {
    let record = match state.db.get_report(&id) {
        Ok(Some(r)) => r,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "report not found" })),
            )
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            );
        }
    };

    let decrypted = decrypt_stored_bundle(&state, &id);
    match decrypted {
        Ok(Some(bundle)) => (
            StatusCode::OK,
            Json(json!({
                "metadata": record,
                "telemetry_json": bundle.telemetry_json,
                "logs_txt": bundle.logs_txt,
                "note_txt": bundle.note_txt,
                "has_screenshot": record.has_screenshot,
            })),
        ),
        Ok(None) => (
            StatusCode::OK,
            Json(json!({
                "metadata": record,
                "encrypted_at_rest": true,
                "note": "server private key not loaded; decrypt bundle.enc offline with age",
            })),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e })),
        ),
    }
}

/// `GET /api/v1/reports/:id/screenshot` — decrypts and serves the screenshot with strict CSP.
pub async fn get_screenshot(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Response {
    let bundle = match decrypt_stored_bundle(&state, &id) {
        Ok(Some(b)) => b,
        Ok(None) => {
            return (StatusCode::SERVICE_UNAVAILABLE, "private key not loaded").into_response()
        }
        Err(e) => return (StatusCode::NOT_FOUND, e).into_response(),
    };
    match bundle.decode_screenshot() {
        Ok(Some((bytes, mime))) => {
            let mut headers = HeaderMap::new();
            headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
            headers.insert(
                header::X_CONTENT_TYPE_OPTIONS,
                HeaderValue::from_static("nosniff"),
            );
            headers.insert(
                header::CONTENT_SECURITY_POLICY,
                HeaderValue::from_static("default-src 'none'; img-src 'self'"),
            );
            (StatusCode::OK, headers, bytes).into_response()
        }
        Ok(None) => (StatusCode::NOT_FOUND, "report has no screenshot").into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

/// `DELETE /api/v1/reports/:id` — deletes both encrypted blob and index row.
pub async fn delete_report(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> (StatusCode, Json<Value>) {
    let _ = state.store.delete_bundle(&id);
    match state.db.delete_report(&id) {
        Ok(true) => (StatusCode::OK, Json(json!({ "deleted": id }))),
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "report not found" })),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        ),
    }
}

/// `POST /api/v1/reports/:id/promote/jira` — one-click promotion to Jira under Epic `SH2-218`.
pub async fn promote_jira(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> (StatusCode, Json<Value>) {
    let record = match state.db.get_report(&id) {
        Ok(Some(r)) => r,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "report not found" })),
            )
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            );
        }
    };

    if let Some(existing_key) = record.jira_key {
        let browse = state
            .config
            .jira_base_url
            .as_deref()
            .map(|b| format!("{b}/browse/{existing_key}"));
        return (
            StatusCode::OK,
            Json(json!({
                "jira_key": existing_key,
                "url": browse,
                "already_promoted": true,
            })),
        );
    }

    let bundle = match decrypt_stored_bundle(&state, &id) {
        Ok(Some(b)) => b,
        Ok(None) => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "error": "server private key not loaded" })),
            );
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e })),
            );
        }
    };

    match promote_report_to_jira(&state.config, &record, &bundle).await {
        Ok((jira_key, browse_url)) => {
            let _ = state.db.mark_report_promoted(&id, &jira_key);
            (
                StatusCode::CREATED,
                Json(json!({
                    "jira_key": jira_key,
                    "url": browse_url,
                    "already_promoted": false,
                })),
            )
        }
        Err(IntegrationError::JiraNotConfigured) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": IntegrationError::JiraNotConfigured.to_string() })),
        ),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "error": e.to_string() })),
        ),
    }
}

/// `GET /` — lightweight, zero-dependency dark-mode Admin Triage UI.
pub async fn triage_ui() -> Html<&'static str> {
    Html(TRIAGE_HTML)
}

fn decrypt_stored_bundle(state: &AppState, id: &str) -> Result<Option<PlaintextBundle>, String> {
    let Some(ref identity) = state.identity else {
        return Ok(None);
    };
    let ciphertext = state.store.get_encrypted_bundle(id).map_err(|e| match e {
        StorageError::NotFound(_) => "blob not found".to_string(),
        other => other.to_string(),
    })?;
    let plaintext = decrypt_age(identity, &ciphertext).map_err(|e| e.to_string())?;
    let bundle: PlaintextBundle =
        serde_json::from_slice(&plaintext).map_err(|e| format!("corrupt bundle json: {e}"))?;
    Ok(Some(bundle))
}

const TRIAGE_HTML: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>SH2 Playtest Reports — Triage</title>
<style>
  body { background:#0b0e14; color:#e6edf3; font-family:system-ui,-apple-system,sans-serif; margin:0; padding:24px; }
  h1 { margin:0 0 16px; color:#ffd666; font-size:20px; }
  .bar { display:flex; gap:8px; flex-wrap:wrap; margin-bottom:16px; }
  input, select, button { background:#161b22; color:#e6edf3; border:1px solid #30363d; padding:6px 10px; border-radius:6px; }
  button { cursor:pointer; background:#234466; border-color:#3b6ea5; }
  table { width:100%; border-collapse:collapse; font-size:13px; }
  th, td { text-align:left; padding:8px; border-bottom:1px solid #21262d; }
  tr:hover { background:#161b22; cursor:pointer; }
  .pill { padding:2px 6px; border-radius:4px; background:#21262d; font-size:11px; }
  #detail { margin-top:20px; padding:16px; background:#111620; border:1px solid #30363d; border-radius:8px; display:none; }
  pre { background:#070a0f; padding:12px; overflow:auto; max-height:320px; border-radius:6px; font-size:12px; }
  img { max-width:100%; border-radius:6px; border:1px solid #30363d; margin-bottom:12px; }
</style>
</head>
<body>
<h1>SILENT HILL 2 // PLAYTEST REPORT TRIAGE</h1>
<div class="bar">
  <select id="kind"><option value="">All types</option><option value="playtest_note">Playtest Note</option><option value="crash">Crash</option></select>
  <select id="cat"><option value="">All categories</option><option>rendering</option><option>camera</option><option>audio</option><option>cutscene</option><option>combat</option><option>ui</option><option>collision</option><option>crash</option><option>other</option></select>
  <input id="room" placeholder="Room (e.g. er01)" />
  <input id="device" placeholder="Device (e.g. linux, android, 4080)" />
  <button onclick="load()">Refresh</button>
</div>
<table><thead><tr><th>Time (UK / GMT)</th><th>Type</th><th>Category</th><th>Room</th><th>Device</th><th>Jira</th><th>Note</th></tr></thead><tbody id="rows"></tbody></table>
<div id="detail"></div>
<script>
async function load() {
  const p = new URLSearchParams();
  for (const [k,id] of [['report_type','kind'],['category','cat'],['room_id','room'],['device','device']]) {
    const v = document.getElementById(id).value.trim(); if (v) p.set(k, v);
  }
  const r = await fetch('/api/v1/reports?' + p.toString());
  const d = await r.json();
  const tb = document.getElementById('rows');
  tb.innerHTML = '';
  for (const x of (d.reports || [])) {
    const tr = document.createElement('tr');
    tr.onclick = () => show(x.report_id);
    const jiraCell = x.jira_key ? `<span class="pill">${esc(x.jira_key)}</span>` : '-';
    tr.innerHTML = `<td>${esc(fmtUk(x.received_at))}</td><td><span class="pill">${esc(x.report_type)}</span></td><td>${esc(x.category)}</td><td>${esc(x.room_id||'')}</td><td>${esc(x.device||'-')}</td><td>${jiraCell}</td><td>${esc(x.note_preview||'')}</td>`;
    tb.appendChild(tr);
  }
}
async function show(id) {
  const r = await fetch('/api/v1/reports/' + encodeURIComponent(id));
  const el = document.getElementById('detail');
  if (!r.ok) {
    el.style.display = 'block';
    el.textContent = 'Report not found.';
    return;
  }
  const d = await r.json();
  const reportId = d.metadata && d.metadata.report_id ? String(d.metadata.report_id) : '';
  if (!reportId) return;
  location.hash = encodeURIComponent(reportId);
  el.style.display = 'block';
  const jk = d.metadata && d.metadata.jira_key;
  el.innerHTML = `<div style="display:flex;justify-content:space-between;align-items:center;"><h3>Report ${esc(reportId)}</h3><div id="jira-slot"></div></div>`
    + (d.has_screenshot ? `<img src="/api/v1/reports/${encodeURIComponent(reportId)}/screenshot" />` : '')
    + `<h4>Note</h4><pre>${esc(d.note_txt||'')}</pre>`
    + `<h4>Telemetry</h4><pre>${esc(d.telemetry_json||'')}</pre>`
    + `<h4>Logs</h4><pre>${esc(d.logs_txt||'')}</pre>`;
  const slot = document.getElementById('jira-slot');
  if (jk) {
    const span = document.createElement('span');
    span.className = 'pill';
    span.textContent = 'Jira: ' + jk;
    slot.appendChild(span);
  } else {
    const btn = document.createElement('button');
    btn.textContent = 'Promote to Jira (SH2-218)';
    btn.addEventListener('click', () => promoteJira(reportId));
    slot.appendChild(btn);
  }
}
async function promoteJira(id) {
  const slot = document.getElementById('jira-slot');
  slot.textContent = 'Creating Jira ticket...';
  const r = await fetch('/api/v1/reports/' + encodeURIComponent(id) + '/promote/jira', { method: 'POST' });
  const d = await r.json();
  if (r.ok && d.jira_key) {
    slot.textContent = '';
    if (d.url) {
      const a = document.createElement('a');
      a.href = d.url;
      a.target = '_blank';
      a.rel = 'noopener noreferrer';
      a.style.color = '#78e0f0';
      a.textContent = d.jira_key;
      slot.appendChild(a);
    } else {
      const span = document.createElement('span');
      span.className = 'pill';
      span.textContent = d.jira_key;
      slot.appendChild(span);
    }
    load();
  } else {
    slot.textContent = 'Error: ' + (d.error || r.status);
  }
}
function fmtUk(iso){const d=new Date(iso);return isNaN(d)?String(iso||''):d.toLocaleString('en-GB',{timeZone:'Europe/London',hour12:false});}
function esc(s){return String(s).replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));}
load().then(() => { if (location.hash.length > 1) show(decodeURIComponent(location.hash.slice(1))); });
</script>
</body>
</html>
"#;

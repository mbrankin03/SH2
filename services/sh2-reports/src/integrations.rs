//! Async Discord webhook alerts and one-click Jira (`SH2-218`) ticket promotion (`SH2-313`).
//!
//! All outbound calls use `reqwest` with `rustls-tls` (zero OpenSSL) and bounded timeouts.
//! Credentials live strictly in server-side env vars (`.env` `chmod 600`), never in the game client.

use std::time::Duration;

use reqwest::multipart::{Form, Part};
use serde_json::{json, Value};
use thiserror::Error;
use zeroize::Zeroizing;

use crate::config::ServerConfig;
use crate::db::ReportRecord;
use crate::storage::PlaintextBundle;

/// Errors returned by Jira promotion or Discord webhook delivery.
#[derive(Debug, Error)]
pub enum IntegrationError {
    /// Required Jira credentials (`JIRA_BASE_URL`, `JIRA_EMAIL`, `JIRA_API_TOKEN`) are not set.
    #[error("Jira integration is not configured (set JIRA_BASE_URL, JIRA_EMAIL, JIRA_API_TOKEN)")]
    JiraNotConfigured,
    /// Outbound HTTP request failed.
    #[error("HTTP error: {0}")]
    Http(String),
    /// Upstream API returned a non-success status code.
    #[error("upstream API error ({status}): {body}")]
    Upstream { status: u16, body: String },
}

/// Builds the Discord embed JSON payload for a newly ingested report.
#[must_use]
pub fn build_discord_payload(
    rec: &ReportRecord,
    public_base_url: &str,
    attach_filename: Option<&str>,
) -> Value {
    let is_crash = rec.report_type == "crash";
    let color: u32 = if is_crash { 0xE74C3C } else { 0xF1C40F };
    let title = format!(
        "[{}] {} — {}",
        rec.category.to_uppercase(),
        if is_crash {
            "Crash Report"
        } else {
            "Playtest Note"
        },
        rec.room_id.as_deref().unwrap_or("unknown room")
    );
    let url = format!(
        "{}/#{}",
        public_base_url.trim_end_matches('/'),
        rec.report_id
    );
    let desc = if rec.note_preview.trim().is_empty() {
        "(no note text)".to_string()
    } else {
        rec.note_preview.clone()
    };

    let mut embed = json!({
        "title": title,
        "url": url,
        "description": desc,
        "color": color,
        "fields": [
            { "name": "Tester", "value": rec.tester_name.as_deref().unwrap_or("anon"), "inline": true },
            { "name": "Stage", "value": rec.stage_name.as_deref().unwrap_or("-"), "inline": true },
            { "name": "Build", "value": rec.build_sha.as_deref().unwrap_or("-"), "inline": true }
        ],
        "footer": { "text": format!("Report ID: {}", rec.report_id) },
        "timestamp": rec.received_at
    });

    if let Some(filename) = attach_filename {
        embed["image"] = json!({ "url": format!("attachment://{filename}") });
    }

    json!({ "embeds": [embed] })
}

/// Asynchronously posts a Discord webhook notification for a newly ingested report.
/// Errors are logged and never block or fail `POST /api/v1/ingest`.
pub async fn send_discord_alert(
    webhook_url: Zeroizing<String>,
    rec: ReportRecord,
    public_base_url: String,
    screenshot: Option<(Vec<u8>, &'static str)>,
) {
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!("discord client build failed: {e}");
            return;
        }
    };

    let result = if let Some((img_bytes, mime)) = screenshot {
        let filename = if mime == "image/png" {
            "screenshot.png"
        } else {
            "screenshot.jpg"
        };
        let payload = build_discord_payload(&rec, &public_base_url, Some(filename));
        let payload_str = payload.to_string();
        let part = match Part::bytes(img_bytes)
            .file_name(filename.to_string())
            .mime_str(mime)
        {
            Ok(p) => p,
            Err(e) => {
                tracing::warn!("discord multipart build failed: {e}");
                return;
            }
        };
        let form = Form::new()
            .text("payload_json", payload_str)
            .part("files[0]", part);
        client
            .post(webhook_url.as_str())
            .multipart(form)
            .send()
            .await
    } else {
        let payload = build_discord_payload(&rec, &public_base_url, None);
        client
            .post(webhook_url.as_str())
            .json(&payload)
            .send()
            .await
    };

    match result {
        Ok(resp) if resp.status().is_success() => {
            tracing::info!(report_id = %rec.report_id, "sent Discord webhook alert");
        }
        Ok(resp) => {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            tracing::warn!(report_id = %rec.report_id, %status, body = %body, "Discord webhook returned non-2xx");
        }
        Err(e) => {
            tracing::warn!(report_id = %rec.report_id, error = %e.without_url(), "Discord webhook failed");
        }
    }
}

/// Builds the Jira Cloud REST v3 create-issue body linked under Playtesting Epic (`SH2-218`).
#[must_use]
pub fn build_jira_issue_body(
    cfg: &ServerConfig,
    rec: &ReportRecord,
    bundle: &PlaintextBundle,
) -> Value {
    let session_date = rec.received_at.get(..10).unwrap_or("unknown");
    let short_note: String = rec
        .note_preview
        .lines()
        .next()
        .unwrap_or("")
        .chars()
        .take(80)
        .collect();
    let summary = if short_note.is_empty() {
        format!(
            "[Playtest][{}] {} in {}",
            rec.category,
            rec.report_type,
            rec.room_id.as_deref().unwrap_or("unknown")
        )
    } else {
        format!(
            "[Playtest][{}] {}: {}",
            rec.category,
            rec.room_id.as_deref().unwrap_or("unknown"),
            short_note
        )
    };

    let triage_url = format!(
        "{}/#{}",
        cfg.public_base_url.trim_end_matches('/'),
        rec.report_id
    );
    let logs_tail: String = bundle
        .logs_txt
        .lines()
        .rev()
        .take(40)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join("\n");

    let desc_text = format!(
        "Promoted from SH2-313 Playtest Report {}\nTriage UI: {}\nType: {} | Category: {} | Room: {} ({})\nTester: {} | Build: {} | Received: {}\n\n--- Tester Note ---\n{}\n\n--- Recent Logs (tail) ---\n{}",
        rec.report_id,
        triage_url,
        rec.report_type,
        rec.category,
        rec.room_id.as_deref().unwrap_or("-"),
        rec.stage_name.as_deref().unwrap_or("-"),
        rec.tester_name.as_deref().unwrap_or("anon"),
        rec.build_sha.as_deref().unwrap_or("-"),
        rec.received_at,
        bundle.note_txt,
        logs_tail,
    );

    json!({
        "fields": {
            "project": { "key": cfg.jira_project_key },
            "parent": { "key": cfg.jira_epic_key },
            "issuetype": { "name": cfg.jira_issue_type },
            "summary": summary,
            "labels": [
                "playtest",
                format!("playtest-{session_date}"),
                rec.category.clone()
            ],
            "description": {
                "type": "doc",
                "version": 1,
                "content": [
                    {
                        "type": "paragraph",
                        "content": [
                            { "type": "text", "text": desc_text }
                        ]
                    }
                ]
            }
        }
    })
}

/// Creates a Jira issue under `cfg.jira_epic_key` (`SH2-218`) and attaches `screenshot.jpg` if present.
/// Returns `(jira_key, browse_url)`.
pub async fn promote_report_to_jira(
    cfg: &ServerConfig,
    rec: &ReportRecord,
    bundle: &PlaintextBundle,
) -> Result<(String, String), IntegrationError> {
    let (Some(base_url), Some(email), Some(token)) = (
        cfg.jira_base_url.as_deref(),
        cfg.jira_email.as_deref(),
        cfg.jira_api_token.as_deref(),
    ) else {
        return Err(IntegrationError::JiraNotConfigured);
    };

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| IntegrationError::Http(e.to_string()))?;

    let create_url = format!("{base_url}/rest/api/3/issue");
    let body = build_jira_issue_body(cfg, rec, bundle);
    let resp = client
        .post(&create_url)
        .basic_auth(email, Some(token.as_str()))
        .json(&body)
        .send()
        .await
        .map_err(|e| IntegrationError::Http(e.to_string()))?;

    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(IntegrationError::Upstream {
            status: status.as_u16(),
            body: text,
        });
    }

    let parsed: Value =
        serde_json::from_str(&text).map_err(|e| IntegrationError::Http(e.to_string()))?;
    let jira_key = parsed
        .get("key")
        .and_then(Value::as_str)
        .ok_or_else(|| IntegrationError::Http("missing key in Jira response".to_string()))?
        .to_string();

    // Best-effort attach screenshot to the newly created Jira ticket.
    if let Ok(Some((img_bytes, mime))) = bundle.decode_screenshot() {
        let filename = if mime == "image/png" {
            "screenshot.png"
        } else {
            "screenshot.jpg"
        };
        if let Ok(part) = Part::bytes(img_bytes)
            .file_name(filename.to_string())
            .mime_str(mime)
        {
            let attach_url = format!("{base_url}/rest/api/3/issue/{jira_key}/attachments");
            let form = Form::new().part("file", part);
            if let Err(e) = client
                .post(&attach_url)
                .basic_auth(email, Some(token.as_str()))
                .header("X-Atlassian-Token", "no-check")
                .multipart(form)
                .send()
                .await
            {
                tracing::warn!(jira_key = %jira_key, "failed attaching screenshot to Jira: {e}");
            }
        }
    }

    let browse_url = format!("{base_url}/browse/{jira_key}");
    Ok((jira_key, browse_url))
}

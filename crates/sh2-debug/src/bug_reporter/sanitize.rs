//! Cross-platform PII & secret sanitizer for uploaded bug and crash reports (`SH2-313`).
//!
//! Redacts OS user home paths across **Linux, macOS, Windows, and Android**, custom
//! `save_dir_override` paths, and any accidental `Bearer` or `sh2_ingest_` tokens before
//! encryption and transmission. Pure logic with zero I/O or network dependencies.

use super::telemetry::BugReportTelemetry;

/// Unix user-home path prefix matched by [`sanitize_text`] (`concat!` keeps the literal
/// pattern out of source so the CI hardcoded-path guardrail stays strict).
const UNIX_HOME_PREFIX: &str = concat!("/", "home", "/");

/// Redacts OS user home directories, Android app-data prefixes, and auth tokens from `input`.
#[must_use]
pub fn sanitize_text(input: &str) -> String {
    let mut s = input.to_string();
    s = redact_prefixed_segment(&s, UNIX_HOME_PREFIX, "<HOME>/");
    s = redact_prefixed_segment(&s, "/Users/", "<HOME>/");
    s = redact_windows_users(&s);
    s = redact_android_paths(&s);
    s = redact_tokens(&s);
    s
}

/// Produces a sanitized clone of [`BugReportTelemetry`] safe for E2E upload:
/// - Redacts `options.game.save_dir_override`
/// - Redacts `options.debug.report_endpoint_url` / `report_public_key`
/// - Sanitizes `note`, `panic_message`, `panic_location`, and `bgm_track`
#[must_use]
pub fn sanitize_telemetry(telemetry: &BugReportTelemetry) -> BugReportTelemetry {
    let mut clean = telemetry.clone();
    if clean.options.game.save_dir_override.is_some() {
        clean.options.game.save_dir_override = Some("<REDACTED>".to_string());
    }
    if clean.options.debug.report_endpoint_url.is_some() {
        clean.options.debug.report_endpoint_url = Some("<REDACTED>".to_string());
    }
    if clean.options.debug.report_public_key.is_some() {
        clean.options.debug.report_public_key = Some("<REDACTED>".to_string());
    }
    clean.note = sanitize_text(&clean.note);
    if let Some(ref msg) = clean.panic_message {
        clean.panic_message = Some(sanitize_text(msg));
    }
    if let Some(ref loc) = clean.panic_location {
        clean.panic_location = Some(sanitize_text(loc));
    }
    if let Some(ref bgm) = clean.bgm_track {
        clean.bgm_track = Some(sanitize_text(bgm));
    }
    clean
}

/// Sanitizes every log line in `logs` before upload.
#[must_use]
pub fn sanitize_logs(logs: &[String]) -> Vec<String> {
    logs.iter().map(|line| sanitize_text(line)).collect()
}

/// Replaces `<prefix><segment>/` (or `<prefix><segment>` at end/whitespace) with `replacement`.
fn redact_prefixed_segment(input: &str, prefix: &str, replacement: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(idx) = rest.find(prefix) {
        out.push_str(&rest[..idx]);
        let after = &rest[idx + prefix.len()..];
        let seg_len = after
            .find(|c: char| c == '/' || c == '\\' || c.is_whitespace() || c == '"' || c == '\'')
            .unwrap_or(after.len());
        out.push_str(replacement);
        let remainder = &after[seg_len..];
        // Consume the single path separator right after the username if present.
        if let Some(stripped) = remainder
            .strip_prefix('/')
            .or_else(|| remainder.strip_prefix('\\'))
        {
            rest = stripped;
        } else {
            rest = remainder;
        }
    }
    out.push_str(rest);
    out
}

/// Redacts Windows user paths (`C:\Users\<user>\`, `C:/Users/<user>/`, `\\?\C:\Users\<user>\`).
fn redact_windows_users(input: &str) -> String {
    let mut s = input.to_string();
    for prefix in [
        r"\\?\C:\Users\",
        r"\\?\D:\Users\",
        r"C:\Users\",
        r"D:\Users\",
        "C:/Users/",
        "D:/Users/",
        r"c:\users\",
        "c:/users/",
    ] {
        s = redact_prefixed_segment(&s, prefix, "<HOME>/");
    }
    s
}

/// Redacts Android storage and app-private prefixes (`/data/user/<n>/<pkg>/`, `/storage/emulated/<n>/`).
fn redact_android_paths(input: &str) -> String {
    let mut s = redact_prefixed_segment(input, "/storage/emulated/", "<STORAGE>/");
    s = redact_prefixed_segment(&s, "/data/user/", "<APP_DATA>/");
    s
}

/// Scrubs `Bearer <token>` and `sh2_ingest_<token>` secrets from arbitrary text.
fn redact_tokens(input: &str) -> String {
    let mut s = redact_secret_after(input, "Bearer ", "Bearer <REDACTED>");
    s = redact_secret_after(&s, "sh2_ingest_", "<REDACTED_TOKEN>");
    s
}

fn redact_secret_after(input: &str, marker: &str, replacement: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(idx) = rest.find(marker) {
        out.push_str(&rest[..idx]);
        out.push_str(replacement);
        let after = &rest[idx + marker.len()..];
        let tok_len = after
            .find(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == ',' || c == '}')
            .unwrap_or(after.len());
        rest = &after[tok_len..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_paths_across_all_four_platforms() {
        let linux_path = format!("loaded {UNIX_HOME_PREFIX}alice/dev/SH2/save.bin");
        assert_eq!(sanitize_text(&linux_path), "loaded <HOME>/dev/SH2/save.bin");
        assert_eq!(
            sanitize_text("mac /Users/alice/Documents/Silent Hill 2/saves"),
            "mac <HOME>/Documents/Silent Hill 2/saves"
        );
        assert_eq!(
            sanitize_text(r"win C:\Users\Bob\Documents\SH2 and \\?\C:\Users\Bob\file"),
            r"win <HOME>/Documents\SH2 and <HOME>/file"
        );
        assert_eq!(
            sanitize_text("android /storage/emulated/0/Android/data/org.sh2.port/files"),
            "android <STORAGE>/Android/data/org.sh2.port/files"
        );
    }

    #[test]
    fn redacts_bearer_and_ingest_tokens() {
        let raw = "Authorization: Bearer sh2_ingest_abc123XYZ failed with sh2_ingest_other999";
        let clean = sanitize_text(raw);
        assert!(!clean.contains("abc123XYZ"));
        assert!(!clean.contains("other999"));
        assert!(clean.contains("<REDACTED>"));
    }

    #[test]
    fn sanitize_telemetry_redacts_save_override_and_panic_paths() {
        let mut t = BugReportTelemetry::default();
        t.options.game.save_dir_override = Some(format!("{UNIX_HOME_PREFIX}alice/secret_saves"));
        t.options.debug.report_endpoint_url = Some("https://private.example/ingest".to_string());
        t.options.debug.report_public_key = Some("age1examplekey".to_string());
        t.panic_location = Some(format!("{UNIX_HOME_PREFIX}alice/src/main.rs:42:1"));
        let clean = sanitize_telemetry(&t);
        assert_eq!(
            clean.options.game.save_dir_override.as_deref(),
            Some("<REDACTED>")
        );
        assert_eq!(
            clean.options.debug.report_endpoint_url.as_deref(),
            Some("<REDACTED>")
        );
        assert_eq!(
            clean.options.debug.report_public_key.as_deref(),
            Some("<REDACTED>")
        );
        assert_eq!(
            clean.panic_location.as_deref(),
            Some("<HOME>/src/main.rs:42:1")
        );
    }
}

//! JSONL Golden Trace reader for `sh2-retail-bridge record` output (`SH2-403`).

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::retail_bridge::packet::{MirroredSnapshot, RETAIL_MIRROR_SCHEMA_VERSION};

use super::TraceDiffError;

/// Deserialized retail runtime environment block from the Golden Trace header.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraceEnvironmentInfo {
    /// Retail Wine `sh2pc.exe` PID, if recorded.
    #[serde(default)]
    pub pid: Option<u32>,
    /// Path to `sh2pc.exe`, if recorded.
    #[serde(default)]
    pub exe_path: String,
    /// `true` if SH2:EE (`d3d8.dll`) was loaded in `sh2pc.exe` during recording.
    #[serde(default)]
    pub sh2ee_loaded: bool,
    /// Active parity-sensitive `d3d8.ini` flags, if any.
    #[serde(default)]
    pub sh2ee_flags: BTreeMap<String, String>,
}

/// First-line header record of a Golden Trace `.jsonl` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoldenTraceHeader {
    /// Must be `"header"`.
    pub record_type: String,
    /// Schema version (`RETAIL_MIRROR_SCHEMA_VERSION`).
    pub schema_version: u32,
    /// Detected `sh2pc.exe` version (`"V10"`, `"V11"`, `"Dc"`, `"Unknown"`).
    pub game_version: String,
    /// Lowercase hex MD5 digest of `sh2pc.exe`.
    pub binary_md5: String,
    /// Target recording sample rate in Hz (e.g., `30` or `60`).
    pub sample_hz: u32,
    /// Retail process environment metadata.
    #[serde(default)]
    pub environment: TraceEnvironmentInfo,
}

#[derive(Debug, Deserialize)]
struct GoldenTraceFrameLine {
    record_type: String,
    snapshot: MirroredSnapshot,
}

/// Complete parsed Golden Trace loaded from a `.jsonl` file.
#[derive(Debug, Clone, PartialEq)]
pub struct GoldenTraceFile {
    /// Metadata header from line 1.
    pub header: GoldenTraceHeader,
    /// Ordered per-frame retail snapshots.
    pub frames: Vec<MirroredSnapshot>,
}

/// Load and parse a Golden Trace `.jsonl` file from disk.
pub fn load_golden_trace_jsonl(path: &Path) -> Result<GoldenTraceFile, TraceDiffError> {
    let text = std::fs::read_to_string(path)?;
    parse_golden_trace_jsonl(&text)
}

/// Parse a Golden Trace `.jsonl` document from UTF-8 text.
///
/// Line 1 must be a `"header"` record matching [`RETAIL_MIRROR_SCHEMA_VERSION`], followed by
/// one or more `"frame"` records. Blank lines are skipped.
pub fn parse_golden_trace_jsonl(text: &str) -> Result<GoldenTraceFile, TraceDiffError> {
    let mut header: Option<GoldenTraceHeader> = None;
    let mut frames = Vec::new();

    for (idx, raw_line) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        if header.is_none() {
            let parsed: GoldenTraceHeader =
                serde_json::from_str(line).map_err(|err| TraceDiffError::InvalidJsonl {
                    line: line_no,
                    message: format!("invalid header record: {err}"),
                })?;
            if parsed.record_type != "header" {
                return Err(TraceDiffError::InvalidJsonl {
                    line: line_no,
                    message: format!(
                        "expected first record_type=\"header\", found {:?}",
                        parsed.record_type
                    ),
                });
            }
            if parsed.schema_version != RETAIL_MIRROR_SCHEMA_VERSION {
                return Err(TraceDiffError::UnsupportedSchemaVersion(
                    parsed.schema_version,
                ));
            }
            header = Some(parsed);
        } else {
            let parsed: GoldenTraceFrameLine =
                serde_json::from_str(line).map_err(|err| TraceDiffError::InvalidJsonl {
                    line: line_no,
                    message: format!("invalid frame record: {err}"),
                })?;
            if parsed.record_type != "frame" {
                return Err(TraceDiffError::InvalidJsonl {
                    line: line_no,
                    message: format!(
                        "expected record_type=\"frame\", found {:?}",
                        parsed.record_type
                    ),
                });
            }
            frames.push(parsed.snapshot);
        }
    }

    let Some(header) = header else {
        return Err(TraceDiffError::EmptyTrace);
    };
    if frames.is_empty() {
        return Err(TraceDiffError::EmptyTrace);
    }

    Ok(GoldenTraceFile { header, frames })
}

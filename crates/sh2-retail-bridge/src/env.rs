//! Wine process discovery, SH2:EE (`d3d8.dll`) load detection, and `d3d8.ini` parity parsing.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{BridgeError, Result};

/// Subset of `d3d8.ini` flags that materially affect visual/audio parity against Vanilla PS2/PC.
pub const PARITY_SENSITIVE_EE_KEYS: &[&str] = &[
    "FogFix",
    "Fog2DFix",
    "RoomLightingFix",
    "EnhancedFlashlight",
    "HotelWater",
    "WaterEnhancedRender",
    "DrawDistance",
    "CatacombsMeatRoomFix",
    "FixFinalBossRoom",
    "Room312ShadowFix",
    "PistonRoomFix",
    "WoodsideRoom205Fix",
    "d3d8to9",
];

/// Detected retail runtime environment (Vanilla `sh2pc.exe` vs. SH2:EE).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetailEnvironmentInfo {
    /// Linux PID of `sh2pc.exe` running under Wine (if attached).
    pub pid: Option<u32>,
    /// On-disk path to `sh2pc.exe`.
    pub exe_path: PathBuf,
    /// Whether `d3d8.dll` (SH2:EE) is loaded in the live process maps (or present next to exe).
    pub sh2ee_loaded: bool,
    /// Parsed parity-sensitive settings from `d3d8.ini` (empty when Vanilla / no `d3d8.ini`).
    pub sh2ee_flags: BTreeMap<String, String>,
}

/// Parse `d3d8.ini` text and extract parity-sensitive SH2:EE flags.
pub fn parse_d3d8_ini(ini_text: &str) -> BTreeMap<String, String> {
    let mut flags = BTreeMap::new();
    for raw_line in ini_text.lines() {
        let line = raw_line.trim();
        if line.is_empty()
            || line.starts_with(';')
            || line.starts_with('#')
            || line.starts_with('[')
        {
            continue;
        }
        let Some((key_raw, val_raw)) = line.split_once('=') else {
            continue;
        };
        let key = key_raw.trim();
        if !PARITY_SENSITIVE_EE_KEYS
            .iter()
            .any(|k| k.eq_ignore_ascii_case(key))
        {
            continue;
        }
        let val = val_raw
            .split([';', '#'])
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        flags.insert(key.to_string(), val);
    }
    flags
}

/// Load `d3d8.ini` next to `exe_path`, if present.
pub fn load_d3d8_ini_next_to(exe_path: &Path) -> BTreeMap<String, String> {
    let Some(dir) = exe_path.parent() else {
        return BTreeMap::new();
    };
    let ini_path = dir.join("d3d8.ini");
    match std::fs::read_to_string(ini_path) {
        Ok(text) => parse_d3d8_ini(&text),
        Err(_) => BTreeMap::new(),
    }
}

/// Returns `true` when raw `/proc/<pid>/cmdline` bytes belong to the actual Wine `sh2pc.exe`
/// process (`argv[0]` ends with `sh2pc.exe`, e.g. `Z:\...\sh2pc.exe`), ignoring transient `wine`
/// wrapper processes whose `argv[0]` is `wine` and `argv[1]` is the path.
pub fn is_sh2pc_cmdline(raw_cmdline: &[u8]) -> bool {
    let Some(argv0_bytes) = raw_cmdline.split(|&b| b == 0).next() else {
        return false;
    };
    let argv0 = String::from_utf8_lossy(argv0_bytes).to_ascii_lowercase();
    argv0.ends_with("sh2pc.exe") && !argv0.contains("sh2-retail-bridge")
}

/// Discover a running `sh2pc.exe` PID under Wine by scanning `/proc/<pid>/cmdline`.
#[cfg(target_os = "linux")]
pub fn find_running_sh2pc_pid() -> Result<u32> {
    let proc_dir = std::fs::read_dir("/proc")?;
    for entry in proc_dir.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let Ok(pid) = name.parse::<u32>() else {
            continue;
        };
        let cmdline_path = entry.path().join("cmdline");
        let Ok(raw) = std::fs::read(cmdline_path) else {
            continue;
        };
        if is_sh2pc_cmdline(&raw) {
            return Ok(pid);
        }
    }
    Err(BridgeError::ProcessNotFound)
}

/// Extract the full mapped pathname column from a `/proc/<pid>/maps` line, preserving spaces
/// (e.g., `.../Silent Hill 2/sh2pc.exe`) and stripping any trailing `" (deleted)"` suffix.
pub fn parse_proc_maps_pathname(line: &str) -> Option<&str> {
    let mut rest = line.trim_start();
    for _ in 0..5 {
        let ws = rest.find(char::is_whitespace)?;
        rest = rest[ws..].trim_start();
    }
    if rest.is_empty() {
        return None;
    }
    let path = rest.strip_suffix(" (deleted)").unwrap_or(rest).trim_end();
    (!path.is_empty()).then_some(path)
}

/// Scan `/proc/<pid>/maps` contents for the mapped `sh2pc.exe` path and non-Wine `d3d8.dll`.
pub fn parse_proc_maps_sh2(maps: &str) -> (Option<PathBuf>, bool) {
    let mut exe_path: Option<PathBuf> = None;
    let mut sh2ee_loaded = false;

    for line in maps.lines() {
        if let Some(path_str) = parse_proc_maps_pathname(line) {
            let lower = path_str.to_ascii_lowercase();
            if lower.ends_with("sh2pc.exe") && exe_path.is_none() {
                exe_path = Some(PathBuf::from(path_str));
            }
            if lower.ends_with("/d3d8.dll") && !lower.contains("/wine/") {
                sh2ee_loaded = true;
            }
        }
    }
    (exe_path, sh2ee_loaded)
}

/// Inspect `/proc/<pid>/maps` to find the on-disk `sh2pc.exe` path and whether `d3d8.dll` is loaded.
#[cfg(target_os = "linux")]
pub fn inspect_linux_process_env(
    pid: u32,
    fallback_exe: Option<&Path>,
) -> Result<RetailEnvironmentInfo> {
    let maps = std::fs::read_to_string(format!("/proc/{pid}/maps"))?;
    let (exe_path, sh2ee_loaded) = parse_proc_maps_sh2(&maps);

    let resolved_exe = exe_path
        .or_else(|| fallback_exe.map(Path::to_path_buf))
        .ok_or_else(|| {
            BridgeError::InvalidPe(format!(
                "could not locate sh2pc.exe mapping in /proc/{pid}/maps"
            ))
        })?;

    let sh2ee_flags = if sh2ee_loaded {
        load_d3d8_ini_next_to(&resolved_exe)
    } else {
        BTreeMap::new()
    };

    Ok(RetailEnvironmentInfo {
        pid: Some(pid),
        exe_path: resolved_exe,
        sh2ee_loaded,
        sh2ee_flags,
    })
}

#[cfg(not(target_os = "linux"))]
pub fn find_running_sh2pc_pid() -> Result<u32> {
    Err(BridgeError::UnsupportedPlatform)
}

#[cfg(not(target_os = "linux"))]
pub fn inspect_linux_process_env(
    _pid: u32,
    _fallback_exe: Option<&Path>,
) -> Result<RetailEnvironmentInfo> {
    Err(BridgeError::UnsupportedPlatform)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_parity_sensitive_d3d8_ini_keys() {
        let sample = "\
[MAIN]
; Comment
FogFix = 1 ; inline comment
RoomLightingFix = 1
UnrelatedSetting = 42
EnhancedFlashlight = 0
";
        let flags = parse_d3d8_ini(sample);
        assert_eq!(flags.get("FogFix").map(String::as_str), Some("1"));
        assert_eq!(flags.get("RoomLightingFix").map(String::as_str), Some("1"));
        assert_eq!(
            flags.get("EnhancedFlashlight").map(String::as_str),
            Some("0")
        );
        assert!(!flags.contains_key("UnrelatedSetting"));
    }

    #[test]
    fn parses_proc_maps_paths_with_spaces_and_deleted_suffix() {
        let maps = "\
00400000-00629000 r-xp 00001000 00:2e 12345                              /mnt/games/Silent Hill 2/sh2pc.exe
10000000-10b7b000 r-xp 00001000 00:2e 12346                              /mnt/games/Silent Hill 2/d3d8.dll (deleted)
7f000000-7f001000 rw-p 00000000 00:00 0
";
        let (exe, sh2ee) = parse_proc_maps_sh2(maps);
        assert_eq!(
            exe,
            Some(PathBuf::from("/mnt/games/Silent Hill 2/sh2pc.exe"))
        );
        assert!(sh2ee);
    }

    #[test]
    fn cmdline_matcher_ignores_wine_wrapper_and_matches_real_sh2pc_argv0() {
        assert!(!is_sh2pc_cmdline(
            b"wine\0/mnt/games/Silent Hill 2/sh2pc.exe\0"
        ));
        assert!(!is_sh2pc_cmdline(
            b"sh2-retail-bridge\0mirror\0--launch\0sh2pc.exe\0"
        ));
        assert!(is_sh2pc_cmdline(b"Z:\\games\\Silent Hill 2\\sh2pc.exe\0"));
    }
}

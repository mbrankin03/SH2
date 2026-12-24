//! Linux XWayland / Wayland / X11 screenshot capture backends for `warp-capture`.
//!
//! Prioritizes capturing the exact `sh2pc.exe` XWayland/X11 window via `xprop` + ImageMagick
//! `import -window <wid>` (avoiding desktop chrome and GNOME Wayland root-window restrictions),
//! then falls back through `grim`, `spectacle`, `gnome-screenshot`, `scrot`, and `import -window root`.

#[cfg(target_os = "linux")]
use std::path::Path;
#[cfg(target_os = "linux")]
use std::process::Command;

#[cfg(target_os = "linux")]
use crate::{BridgeError, Result};

/// Parses window IDs (`0x...`) from `xprop -root _NET_CLIENT_LIST` output.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn parse_xprop_client_list(stdout: &str) -> Vec<String> {
    let Some((_, rhs)) = stdout.split_once('#') else {
        return Vec::new();
    };
    rhs.split(',')
        .map(str::trim)
        .filter(|tok| tok.starts_with("0x") && tok.len() > 2)
        .map(ToOwned::to_owned)
        .collect()
}

/// Returns `true` when `xprop -id <wid> WM_NAME _NET_WM_NAME WM_CLASS` matches `sh2pc.exe`.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn is_sh2_window_props(props: &str) -> bool {
    let lower = props.to_ascii_lowercase();
    lower.contains("silent hill 2") || lower.contains("sh2pc.exe")
}

/// Finds the X11/XWayland window ID of the running `sh2pc.exe` Wine window, if mapped.
#[cfg(target_os = "linux")]
fn find_sh2_x11_window_id() -> Option<String> {
    let list_out = Command::new("xprop")
        .args(["-root", "_NET_CLIENT_LIST"])
        .output()
        .ok()?;
    if !list_out.status.success() {
        return None;
    }
    let list_str = String::from_utf8_lossy(&list_out.stdout);
    for wid in parse_xprop_client_list(&list_str) {
        let Ok(prop_out) = Command::new("xprop")
            .args(["-id", &wid, "WM_NAME", "_NET_WM_NAME", "WM_CLASS"])
            .output()
        else {
            continue;
        };
        if prop_out.status.success()
            && is_sh2_window_props(&String::from_utf8_lossy(&prop_out.stdout))
        {
            return Some(wid);
        }
    }
    None
}

/// Captures a PNG screenshot on Linux using XWayland window capture or compositor-native tools.
#[cfg(target_os = "linux")]
pub(crate) fn capture_default_linux_png(out_path: &Path) -> Result<()> {
    let out_str = out_path.to_string_lossy().into_owned();

    // 1. Prefer exact `sh2pc.exe` XWayland/X11 window capture (clean crop, works on GNOME Wayland).
    if let Some(wid) = find_sh2_x11_window_id() {
        if let Ok(status) = Command::new("import")
            .args(["-window", &wid, &out_str])
            .status()
        {
            if status.success() && out_path.metadata().is_ok_and(|m| m.len() > 0) {
                return Ok(());
            }
        }
    }

    // 2. Compositor-native Wayland & X11 fallbacks.
    let candidates: &[(&str, Vec<String>)] = &[
        ("grim", vec![out_str.clone()]),
        (
            "spectacle",
            vec![
                "-b".to_string(),
                "-n".to_string(),
                "-a".to_string(),
                "-o".to_string(),
                out_str.clone(),
            ],
        ),
        (
            "gnome-screenshot",
            vec!["-w".to_string(), "-f".to_string(), out_str.clone()],
        ),
        ("gnome-screenshot", vec!["-f".to_string(), out_str.clone()]),
        ("scrot", vec!["-o".to_string(), out_str.clone()]),
        (
            "import",
            vec!["-window".to_string(), "root".to_string(), out_str],
        ),
    ];

    for (bin, args) in candidates {
        if let Ok(status) = Command::new(bin).args(args).status() {
            if status.success() && out_path.metadata().is_ok_and(|m| m.len() > 0) {
                return Ok(());
            }
        }
    }

    Err(BridgeError::InvalidArgs(
        "no screenshot tool (xprop+import, grim, spectacle, gnome-screenshot, scrot, import) \
         succeeded — pass --capture-cmd \"<cmd> {out}\""
            .into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_xprop_client_list_and_matches_sh2_window() {
        let sample = "_NET_CLIENT_LIST(WINDOW): window id # 0x200003, 0x1a00007, 0x3c00012\n";
        assert_eq!(
            parse_xprop_client_list(sample),
            vec!["0x200003", "0x1a00007", "0x3c00012"]
        );
        assert!(parse_xprop_client_list("_NET_CLIENT_LIST(WINDOW): window id # \n").is_empty());
        assert!(is_sh2_window_props(
            "WM_NAME(STRING) = \"Silent Hill 2\"\nWM_CLASS(STRING) = \"sh2pc.exe\", \"sh2pc.exe\""
        ));
        assert!(!is_sh2_window_props(
            "WM_NAME(STRING) = \"Terminal\"\nWM_CLASS(STRING) = \"alacritty\""
        ));
    }
}

//! Typed Developer Console command parser and GUI command/hotkey help tables.

use crate::qa_launcher::QaSweepKind;
use crate::rosetta_tuner::{parse_rosetta_command, RosettaCommand};

/// Command reference rows displayed directly inside the Dev Console GUI.
pub const COMMAND_HELP: &[(&str, &str)] = &[
    (
        "cp <name|1..24>",
        "Warp to curated story checkpoint with gear",
    ),
    (
        "warp <1..58> [x y z]",
        "Warp to any retail stage (optional coords)",
    ),
    (
        "room <code (e.g. ap34)>",
        "Reload current stage into a specific room",
    ),
    (
        "noclip [on|off]",
        "Toggle free-fly noclip camera (Hotkey: F4)",
    ),
    ("god [on|off]", "Toggle God Mode invincibility (Hotkey: F6)"),
    (
        "ohk [on|off]",
        "Toggle 1-Hit Kill (bosses die in 1 hit; standing foes down in 1 hit)",
    ),
    (
        "skeleton [on|off]",
        "Toggle Skeleton Key locked-door bypass",
    ),
    (
        "speed <1|2|3|4>",
        "Set sim speed multiplier (F7 cycle, hold \\ for 4x)",
    ),
    ("keys", "Grant all retail Event_List keys for stage (F8)"),
    (
        "give <item_id> [qty]",
        "Grant any ITEM_CATALOG item ID into inventory",
    ),
    ("flag <id> [0|1]", "Inspect or set an EventFlags bit"),
    ("skip", "Skip active FMV or DramaDemo cutscene (F9)"),
    (
        "cutscene_end",
        "Jump active DramaDemo to final ~2s (Hotkey: End)",
    ),
    (
        "cutscene_seek <0..100>",
        "Scrub active DramaDemo to target percent",
    ),
    ("heal", "Restore James/Maria HP to 100%"),
    ("savepack", "Write all 24 checkpoints into save slots"),
    (
        "report [note]",
        "Save playtest bug bundle or open modal (F10)",
    ),
    (
        "rosetta <fog|ambifog|spot|gamma|noise|reset>",
        "E3 SLPM_123.45 live fog/light/gamma/noise tuners",
    ),
    (
        "tour <playlist|next|prev|stop>",
        "Launch or control a guided QA tour in-game",
    ),
    (
        "repro <path|next|prev|stop>",
        "Load or control an F10 repro queue in-game",
    ),
    (
        "sweep <campaign|ui|enemy>",
        "Run a headless QA sweep in the background",
    ),
    (
        "clear / help",
        "Clear console output or reprint command list",
    ),
];

/// Global playtest hotkey reference rows displayed inside the Dev Console GUI.
pub const HOTKEY_HELP: &[(&str, &str)] = &[
    ("` (Backquote)", "Open / close Developer Console GUI"),
    ("F3", "Toggle Playtest Telemetry Overlay"),
    ("F4", "Toggle Noclip / Free-Cam (WASD + Q/E + Shift)"),
    ("F6", "Toggle God Mode (Full HP / Invincible)"),
    ("F7", "Cycle Sim Speed (1x -> 2x -> 3x -> 4x)"),
    ("\\ (Backslash)", "Hold for 4x Fast-Forward"),
    ("F8", "Give All Stage Keys (retail Event_List items)"),
    ("F9", "Skip Active Cutscene / FMV"),
    ("End", "Jump Active Cutscene to Final ~2s"),
    ("F10", "Playtest Bug Reporter (screenshot + note)"),
];

/// Parsed developer console command executed by `sh2-app`.
#[derive(Debug, Clone, PartialEq)]
pub enum DevCommand {
    Help,
    Clear,
    Checkpoint(String),
    WarpStage {
        stage_id: u16,
        pos_override: Option<[f32; 3]>,
    },
    LoadRoom(String),
    Noclip(Option<bool>),
    GodMode(Option<bool>),
    OneHitKill(Option<bool>),
    SkeletonKey(Option<bool>),
    Speed(Option<f32>),
    GiveStageKeys,
    GiveItem {
        item_id: u8,
        quantity: u16,
    },
    Flag {
        flag_id: usize,
        value: Option<bool>,
    },
    SkipCutscene,
    CutsceneEnd,
    CutsceneSeek(f32),
    Heal,
    GenerateSavePack,
    Report(Option<String>),
    Rosetta(RosettaCommand),
    QaTour(String),
    Repro(String),
    Sweep(QaSweepKind),
}

fn parse_opt_bool(arg: Option<&str>) -> Result<Option<bool>, String> {
    match arg.map(|s| s.to_ascii_lowercase()).as_deref() {
        None => Ok(None),
        Some("1" | "on" | "true" | "enable") => Ok(Some(true)),
        Some("0" | "off" | "false" | "disable") => Ok(Some(false)),
        Some(other) => Err(format!("Expected on/off/1/0, got '{other}'")),
    }
}

/// Parses a console command string into a typed [`DevCommand`].
pub fn parse_dev_command(line: &str) -> Result<DevCommand, String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Err("Empty command".to_string());
    }
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    let cmd = parts[0].to_ascii_lowercase();
    match cmd.as_str() {
        "help" | "?" => Ok(DevCommand::Help),
        "clear" | "cls" => Ok(DevCommand::Clear),
        "cp" | "checkpoint" => {
            if parts.len() < 2 {
                return Err("Usage: cp <name|1..24> (e.g. cp hospital-1f)".to_string());
            }
            Ok(DevCommand::Checkpoint(parts[1..].join(" ")))
        }
        "warp" | "stage" | "goto" => {
            if parts.len() < 2 {
                return Err("Usage: warp <1..58> [x y z]".to_string());
            }
            let stage_id: u16 = parts[1]
                .parse()
                .map_err(|_| format!("Invalid stage ID '{}': expected 1..=58", parts[1]))?;
            if !(1..=58).contains(&stage_id) {
                return Err(format!("Stage ID {stage_id} out of range (1..=58)"));
            }
            let pos_override = if parts.len() >= 5 {
                let x: f32 = parts[2].parse().map_err(|_| "Invalid X coordinate")?;
                let y: f32 = parts[3].parse().map_err(|_| "Invalid Y coordinate")?;
                let z: f32 = parts[4].parse().map_err(|_| "Invalid Z coordinate")?;
                Some([x, y, z])
            } else {
                None
            };
            Ok(DevCommand::WarpStage {
                stage_id,
                pos_override,
            })
        }
        "room" => {
            if parts.len() < 2 {
                return Err("Usage: room <room_code> (e.g. room ap34)".to_string());
            }
            Ok(DevCommand::LoadRoom(parts[1].to_ascii_lowercase()))
        }
        "noclip" | "nc" | "freecam" => {
            Ok(DevCommand::Noclip(parse_opt_bool(parts.get(1).copied())?))
        }
        "god" | "godmode" => Ok(DevCommand::GodMode(parse_opt_bool(parts.get(1).copied())?)),
        "ohk" | "onehit" | "one-hit" => Ok(DevCommand::OneHitKill(parse_opt_bool(
            parts.get(1).copied(),
        )?)),
        "skeleton" | "skeletonkey" | "skel" => Ok(DevCommand::SkeletonKey(parse_opt_bool(
            parts.get(1).copied(),
        )?)),
        "speed" => {
            if parts.len() < 2 {
                Ok(DevCommand::Speed(None))
            } else {
                let mult: f32 = parts[1]
                    .trim_end_matches('x')
                    .parse()
                    .map_err(|_| format!("Invalid speed multiplier '{}'", parts[1]))?;
                if !mult.is_finite() || !(1.0..=4.0).contains(&mult) {
                    return Err(format!(
                        "Speed multiplier '{}' out of range (expected 1, 2, 3, or 4)",
                        parts[1]
                    ));
                }
                Ok(DevCommand::Speed(Some(mult)))
            }
        }
        "keys" | "give-keys" | "stagekeys" => Ok(DevCommand::GiveStageKeys),
        "give" | "item" => {
            if parts.len() < 2 {
                return Err("Usage: give <item_id> [qty] (e.g. give 4 1 for Handgun)".to_string());
            }
            let item_id: u8 = parts[1]
                .parse()
                .map_err(|_| format!("Invalid item ID '{}': expected 1..=255", parts[1]))?;
            let quantity: u16 = if let Some(q) = parts.get(2) {
                q.parse().map_err(|_| format!("Invalid quantity '{q}'"))?
            } else {
                1
            };
            Ok(DevCommand::GiveItem { item_id, quantity })
        }
        "flag" => {
            if parts.len() < 2 {
                return Err("Usage: flag <id> [0|1]".to_string());
            }
            let flag_id: usize = parts[1]
                .parse()
                .map_err(|_| format!("Invalid flag ID '{}'", parts[1]))?;
            let value = parse_opt_bool(parts.get(2).copied())?;
            Ok(DevCommand::Flag { flag_id, value })
        }
        "skip" | "skip-cutscene" => Ok(DevCommand::SkipCutscene),
        "cutscene_end" | "cutscene-end" | "cs_end" => Ok(DevCommand::CutsceneEnd),
        "cutscene_seek" | "cutscene-seek" | "cs_seek" => {
            if parts.len() < 2 {
                return Err("Usage: cutscene_seek <0..100> (percent)".to_string());
            }
            let pct: f32 = parts[1]
                .trim_end_matches('%')
                .parse()
                .map_err(|_| format!("Invalid cutscene percent '{}'", parts[1]))?;
            if !pct.is_finite() {
                return Err(format!("Invalid cutscene percent '{}'", parts[1]));
            }
            Ok(DevCommand::CutsceneSeek(pct.clamp(0.0, 100.0)))
        }
        "heal" | "fullhp" => Ok(DevCommand::Heal),
        "savepack" | "save-pack" => Ok(DevCommand::GenerateSavePack),
        "report" | "bug" | "note" => {
            if parts.len() >= 2 {
                Ok(DevCommand::Report(Some(parts[1..].join(" "))))
            } else {
                Ok(DevCommand::Report(None))
            }
        }
        "rosetta" => Ok(DevCommand::Rosetta(parse_rosetta_command(&parts[1..])?)),
        "tour" | "qa-tour" | "qatour" => {
            if parts.len() < 2 {
                return Err("Usage: tour <playlist|next|prev|stop> (e.g. tour bosses)".to_string());
            }
            Ok(DevCommand::QaTour(parts[1..].join(" ")))
        }
        "repro" => {
            if parts.len() < 2 {
                return Err("Usage: repro <reports/YYYY-MM-DD|next|prev|stop>".to_string());
            }
            Ok(DevCommand::Repro(parts[1..].join(" ")))
        }
        "sweep" => {
            let Some(arg) = parts.get(1) else {
                return Err("Usage: sweep <campaign|ui|enemy>".to_string());
            };
            let Some(kind) = QaSweepKind::parse_keyword(arg) else {
                return Err(format!(
                    "Unknown sweep '{arg}': expected campaign, ui, or enemy"
                ));
            };
            Ok(DevCommand::Sweep(kind))
        }
        _ => Err(format!(
            "Unknown command '{cmd}'. Type 'help' for command list."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_core_commands_and_flags() {
        assert_eq!(
            parse_dev_command("warp 18").unwrap(),
            DevCommand::WarpStage {
                stage_id: 18,
                pos_override: None
            }
        );
        assert_eq!(
            parse_dev_command("warp 6 100.0 0.0 -250.5").unwrap(),
            DevCommand::WarpStage {
                stage_id: 6,
                pos_override: Some([100.0, 0.0, -250.5])
            }
        );
        assert_eq!(
            parse_dev_command("cp hotel-312").unwrap(),
            DevCommand::Checkpoint("hotel-312".to_string())
        );
        assert_eq!(
            parse_dev_command("noclip on").unwrap(),
            DevCommand::Noclip(Some(true))
        );
        assert_eq!(parse_dev_command("god").unwrap(), DevCommand::GodMode(None));
        assert_eq!(
            parse_dev_command("speed 4x").unwrap(),
            DevCommand::Speed(Some(4.0))
        );
        assert_eq!(
            parse_dev_command("keys").unwrap(),
            DevCommand::GiveStageKeys
        );
        assert_eq!(
            parse_dev_command("report").unwrap(),
            DevCommand::Report(None)
        );
        assert_eq!(
            parse_dev_command("report fog cutoff near van").unwrap(),
            DevCommand::Report(Some("fog cutoff near van".to_string()))
        );
        assert_eq!(
            parse_dev_command("give 5 30").unwrap(),
            DevCommand::GiveItem {
                item_id: 5,
                quantity: 30
            }
        );
        assert_eq!(
            parse_dev_command("flag 32 1").unwrap(),
            DevCommand::Flag {
                flag_id: 32,
                value: Some(true)
            }
        );
        assert_eq!(
            parse_dev_command("savepack").unwrap(),
            DevCommand::GenerateSavePack
        );
        assert_eq!(
            parse_dev_command("skeleton").unwrap(),
            DevCommand::SkeletonKey(None)
        );
        assert_eq!(
            parse_dev_command("skeleton on").unwrap(),
            DevCommand::SkeletonKey(Some(true))
        );
        assert_eq!(
            parse_dev_command("ohk").unwrap(),
            DevCommand::OneHitKill(None)
        );
        assert_eq!(
            parse_dev_command("onehit off").unwrap(),
            DevCommand::OneHitKill(Some(false))
        );
        assert_eq!(
            parse_dev_command("speed 3").unwrap(),
            DevCommand::Speed(Some(3.0))
        );
        assert_eq!(
            parse_dev_command("cutscene_end").unwrap(),
            DevCommand::CutsceneEnd
        );
        assert_eq!(
            parse_dev_command("cutscene_seek 75%").unwrap(),
            DevCommand::CutsceneSeek(75.0)
        );
        assert_eq!(
            parse_dev_command("cutscene_seek 150").unwrap(),
            DevCommand::CutsceneSeek(100.0)
        );
        assert_eq!(
            parse_dev_command("tour bosses").unwrap(),
            DevCommand::QaTour("bosses".to_string())
        );
        assert_eq!(
            parse_dev_command("repro reports/2026-12-18").unwrap(),
            DevCommand::Repro("reports/2026-12-18".to_string())
        );
        assert_eq!(
            parse_dev_command("sweep campaign").unwrap(),
            DevCommand::Sweep(QaSweepKind::Campaign)
        );
        assert_eq!(
            parse_dev_command("sweep ui").unwrap(),
            DevCommand::Sweep(QaSweepKind::Ui)
        );
        assert_eq!(
            parse_dev_command("sweep enemy").unwrap(),
            DevCommand::Sweep(QaSweepKind::Enemy)
        );
    }

    #[test]
    fn rejects_invalid_stage_ids() {
        assert!(parse_dev_command("warp 0").is_err());
        assert!(parse_dev_command("warp 59").is_err());
        assert!(parse_dev_command("speed 9").is_err());
        assert!(parse_dev_command("cutscene_seek").is_err());
        assert!(parse_dev_command("unknown_cmd").is_err());
    }
}

//! CLI flag parsing for the 5 headless system sweeps (`--cutscene-sweep`, `--puzzle-sweep`,
//! `--combat-sweep`, `--audio-sweep`, `--save-ending-sweep`) and `--headless-gameplay`.

/// Parsed CLI options for the headless system verification sweeps.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SystemSweepCliFlags {
    /// Output directory for `--cutscene-sweep` (full 60 Hz DramaDemo `.dds` playback audit).
    pub cutscene_sweep_out_dir: Option<String>,
    /// Enables optional headless GPU non-void frame checks during `--cutscene-sweep`.
    pub cutscene_sweep_gpu: bool,
    /// Output directory for `--puzzle-sweep` (Act 1 + Act 2 puzzles across all 4 Riddle difficulties).
    pub puzzle_sweep_out_dir: Option<String>,
    /// Output directory for `--combat-sweep` (live combat, grapples & all 6 boss fights).
    pub combat_sweep_out_dir: Option<String>,
    /// Enables live in-room 3D `wgpu` Flesh Lips boss-fight frame capture (`--combat-sweep-gpu`).
    pub combat_sweep_gpu: bool,
    /// Output directory for `--audio-sweep` (offline PCM BGM/SFX/occlusion/HRTF sweep).
    pub audio_sweep_out_dir: Option<String>,
    /// Output directory for `--save-ending-sweep` (save/load round-trips + all 6 endings + NG+).
    pub save_ending_sweep_out_dir: Option<String>,
    /// Built-in route ID for `--headless-gameplay <route_id> [out_dir]` (30 fps 3D gameplay capture).
    pub headless_gameplay_route: Option<String>,
    /// Output directory for `--headless-gameplay` frames and `trace.json`.
    pub headless_gameplay_out_dir: Option<String>,
}

impl SystemSweepCliFlags {
    /// Attempts to consume `args[*idx]` (and optional following directory argument).
    /// Returns `true` if a system sweep flag was matched.
    pub fn try_parse<S: AsRef<str>>(&mut self, args: &[S], idx: &mut usize) -> bool {
        let arg = args[*idx].as_ref();
        if arg == "--cutscene-sweep-gpu" {
            self.cutscene_sweep_gpu = true;
            return true;
        }
        if arg == "--combat-sweep-gpu" {
            self.combat_sweep_gpu = true;
            return true;
        }
        if let Some(dir) =
            match_dir_flag(arg, args, idx, "--cutscene-sweep", "reports/cutscene_sweep")
        {
            self.cutscene_sweep_out_dir = Some(dir);
            return true;
        }
        if let Some(dir) = match_dir_flag(arg, args, idx, "--puzzle-sweep", "reports/puzzle_sweep")
        {
            self.puzzle_sweep_out_dir = Some(dir);
            return true;
        }
        if let Some(dir) = match_dir_flag(arg, args, idx, "--combat-sweep", "reports/combat_sweep")
        {
            self.combat_sweep_out_dir = Some(dir);
            return true;
        }
        if let Some(dir) = match_dir_flag(arg, args, idx, "--audio-sweep", "reports/audio_sweep") {
            self.audio_sweep_out_dir = Some(dir);
            return true;
        }
        if let Some(dir) = match_dir_flag(
            arg,
            args,
            idx,
            "--save-ending-sweep",
            "reports/save_ending_sweep",
        ) {
            self.save_ending_sweep_out_dir = Some(dir);
            return true;
        }
        if arg == "--headless-gameplay"
            && *idx + 1 < args.len()
            && !args[*idx + 1].as_ref().starts_with("--")
        {
            *idx += 1;
            let route = args[*idx].as_ref().to_string();
            let dir = if *idx + 1 < args.len() && !args[*idx + 1].as_ref().starts_with("--") {
                *idx += 1;
                args[*idx].as_ref().to_string()
            } else {
                format!("reports/gameplay_{route}")
            };
            self.headless_gameplay_route = Some(route);
            self.headless_gameplay_out_dir = Some(dir);
            return true;
        }
        if let Some(route) = arg.strip_prefix("--headless-gameplay=") {
            if !route.is_empty() {
                let dir = if *idx + 1 < args.len() && !args[*idx + 1].as_ref().starts_with("--") {
                    *idx += 1;
                    args[*idx].as_ref().to_string()
                } else {
                    format!("reports/gameplay_{route}")
                };
                self.headless_gameplay_route = Some(route.to_string());
                self.headless_gameplay_out_dir = Some(dir);
                return true;
            }
        }
        false
    }
}

fn match_dir_flag<S: AsRef<str>>(
    arg: &str,
    args: &[S],
    idx: &mut usize,
    flag: &str,
    default_dir: &str,
) -> Option<String> {
    if arg == flag {
        let dir = if *idx + 1 < args.len() && !args[*idx + 1].as_ref().starts_with("--") {
            *idx += 1;
            args[*idx].as_ref().to_string()
        } else {
            default_dir.to_string()
        };
        return Some(dir);
    }
    let prefix = format!("{flag}=");
    if let Some(dir) = arg.strip_prefix(&prefix) {
        return Some(if dir.is_empty() {
            default_dir.to_string()
        } else {
            dir.to_string()
        });
    }
    None
}

/// Maps short CLI room aliases (`--room=...`) to [`sh2_ui::menu::TestRoomKind`].
pub fn parse_room_alias(room_str: &str, warn_unknown: bool) -> sh2_ui::menu::TestRoomKind {
    use sh2_ui::menu::TestRoomKind;
    match room_str {
        "ob01" | "observation" | "outdoor" => TestRoomKind::ObservationDeck,
        "er01" | "restroom" | "toilet" => TestRoomKind::RestroomStart,
        "rr21" | "boiler" => TestRoomKind::HotelBoilerRoom,
        "runway" | "fog" => TestRoomKind::SyntheticFogRunway,
        "fallback" | "sandbox" => TestRoomKind::FallbackSandbox,
        "viewer" | "model-viewer" | "models" | "bestiary" => TestRoomKind::ModelAndTextureViewer,
        "fmv" | "fmv-viewer" | "cutscenes" | "movies" => TestRoomKind::FmvCutsceneViewer,
        "combat" | "arena" | "battle" => TestRoomKind::CombatArena,
        "grapple" | "grapples" | "grapple-room" | "grapple-viewer" => {
            TestRoomKind::GrappleAnimationRoom
        }
        "audio" | "audio-debug" | "bgm" | "sound" => TestRoomKind::AudioDebugRoom,
        "sfx" | "surface-sfx" | "footsteps" | "materials" => TestRoomKind::SurfaceSfxTestRoom,
        "inventory" | "items" | "item-viewer" => TestRoomKind::InventoryAndItemsRoom,
        "puzzles" | "puzzle" | "cutaway" | "overlays" => TestRoomKind::PuzzleAndCutawayRoom,
        "horror" | "horror-triggers" | "events" | "jumpscare" | "whispers" => {
            TestRoomKind::HorrorTriggersRoom
        }
        "story" | "story-demo" | "stages" | "endings" | "sh2-65" => {
            TestRoomKind::StoryStagesAndEndingsRoom
        }
        _ => {
            if warn_unknown {
                tracing::warn!(
                    "Unknown test room: '{}', defaulting to Observation Deck",
                    room_str
                );
            }
            TestRoomKind::ObservationDeck
        }
    }
}

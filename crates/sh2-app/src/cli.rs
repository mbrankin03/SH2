//! Command-line argument parser for launching test rooms, model viewers, and FMV players (`CliArgs`).

use sh2_ui::menu::TestRoomKind;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CliArgs {
    pub initial_test_room: Option<TestRoomKind>,
    pub initial_fog_debug: bool,
    pub initial_viewer_model: Option<String>,
    pub initial_fmv_movie: Option<String>,
    pub verify_fmv_pack: bool,
    /// Enables the interactive Developer Console GUI (`` ` ``) and playtest hotkeys (`F4`/`F6`/`F7`/`F8`/`F9`).
    pub enable_dev_console: bool,
    /// Boots directly into a retail campaign stage (`1..=58`) via `CampaignOrchestrator::from_saved_stage`.
    pub initial_stage_id: Option<u16>,
    /// Boots directly into a named playtest checkpoint preset (e.g. `woodside-1f`, `hospital-1f`, `hotel-1f`).
    pub initial_checkpoint: Option<String>,
    /// Writes the curated multi-chapter playtest save-slot pack into the save directory and exits.
    pub generate_save_pack: bool,
    /// Runs the automated 58-stage headless smoke & SVG floorplan sweep, writing `report.json` + `index.html` into the target directory.
    pub smoke_sweep_out_dir: Option<String>,
    /// Runs the automated campaign sweep (door/warp transitions, DramaDemo cutscene exits, and progression flags, `SH2-381`).
    pub campaign_sweep_out_dir: Option<String>,
    /// Enables optional headless GPU non-void frame checks during `--campaign-sweep`.
    pub campaign_sweep_gpu: bool,
    /// Runs the autonomous 214-room headless `wgpu` visual, luminance & `16x16`-tile oscillation sweep (`SH2-290`).
    pub visual_sweep_out_dir: Option<String>,
    /// Optional comma-separated room/target ID filter for `--visual-sweep-all-rooms`.
    pub visual_sweep_rooms: Vec<String>,
    /// Optional cap on total rooms audited by `--visual-sweep-all-rooms`.
    pub visual_sweep_max_rooms: Option<usize>,
    /// Optional mode selector (`"both"`, `"vanilla"`, `"enhanced"`) for `--visual-sweep-all-rooms`.
    pub visual_sweep_mode: Option<String>,
    /// Runs the headless UI, Cutaway & Menu SFX visual contact-sheet sweep (`--ui-sweep`, `SH2-382`).
    pub ui_sweep_out_dir: Option<String>,
    /// Runs the headless 6-frame enemy motion-strip & gliding-invariant sweep (`--enemy-sweep`, `SH2-382`).
    pub enemy_sweep_out_dir: Option<String>,
    /// Launches an interactive guided QA tour playlist (`campaign`, `town`, `woodside`, `bluecreek`,
    /// `hospital`, `prison`, `labyrinth`, `hotel`, `cutscenes`, `bosses`; `SH2-379`).
    pub qa_tour_playlist: Option<String>,
    /// Prints available `--qa-tour` playlists with stop counts and exits (`SH2-379`).
    pub qa_tour_list: bool,
    /// Boots into a batch playtest/crash reproduction queue loaded from a bundle or session directory (`SH2-378`).
    pub repro_path: Option<String>,
    /// Enables Live Retail Shadow Mirror receiver on localhost UDP port (`--mirror-retail [port]`; `SH2-401`).
    pub mirror_retail_port: Option<u16>,
}

impl CliArgs {
    pub fn parse_from_env() -> Self {
        let args: Vec<String> = std::env::args().collect();
        Self::parse_from_slice(&args)
    }

    /// Parses command-line arguments from a slice (including `argv[0]`).
    pub fn parse_from_slice<S: AsRef<str>>(args: &[S]) -> Self {
        let mut initial_test_room = None;
        let mut initial_fog_debug = false;
        let mut initial_viewer_model = None;
        let mut initial_fmv_movie = None;
        let mut verify_fmv_pack = false;
        let mut enable_dev_console = false;
        let mut initial_stage_id = None;
        let mut initial_checkpoint = None;
        let mut generate_save_pack = false;
        let mut smoke_sweep_out_dir = None;
        let mut campaign_sweep_out_dir = None;
        let mut campaign_sweep_gpu = false;
        let mut visual_sweep_out_dir = None;
        let mut visual_sweep_rooms = Vec::new();
        let mut visual_sweep_max_rooms = None;
        let mut visual_sweep_mode = None;
        let mut ui_sweep_out_dir = None;
        let mut enemy_sweep_out_dir = None;
        let mut qa_tour_playlist = None;
        let mut qa_tour_list = false;
        let mut repro_path = None;
        let mut mirror_retail_port = None;

        let mut i = 1;
        while i < args.len() {
            let arg = args[i].as_ref();
            if arg == "--verify-fmv-pack" {
                verify_fmv_pack = true;
            } else if arg == "--dev" || arg == "--dev-console" {
                enable_dev_console = true;
            } else if arg == "--generate-save-pack" {
                generate_save_pack = true;
            } else if arg == "--qa-tour-list" {
                qa_tour_list = true;
            } else if arg == "--qa-tour"
                && i + 1 < args.len()
                && !args[i + 1].as_ref().starts_with("--")
            {
                qa_tour_playlist = Some(args[i + 1].as_ref().to_string());
                enable_dev_console = true;
                i += 1;
            } else if let Some(tour_str) = arg.strip_prefix("--qa-tour=") {
                if !tour_str.is_empty() {
                    qa_tour_playlist = Some(tour_str.to_string());
                    enable_dev_console = true;
                }
            } else if arg == "--smoke-sweep-all-stages" {
                let dir = if i + 1 < args.len() && !args[i + 1].as_ref().starts_with("--") {
                    i += 1;
                    args[i].as_ref().to_string()
                } else {
                    "target/stage_sweep".to_string()
                };
                smoke_sweep_out_dir = Some(dir);
            } else if let Some(dir) = arg.strip_prefix("--smoke-sweep-all-stages=") {
                smoke_sweep_out_dir = Some(if dir.is_empty() {
                    "target/stage_sweep".to_string()
                } else {
                    dir.to_string()
                });
            } else if arg == "--campaign-sweep" {
                let dir = if i + 1 < args.len() && !args[i + 1].as_ref().starts_with("--") {
                    i += 1;
                    args[i].as_ref().to_string()
                } else {
                    "target/campaign_sweep".to_string()
                };
                campaign_sweep_out_dir = Some(dir);
            } else if let Some(dir) = arg.strip_prefix("--campaign-sweep=") {
                campaign_sweep_out_dir = Some(if dir.is_empty() {
                    "target/campaign_sweep".to_string()
                } else {
                    dir.to_string()
                });
            } else if arg == "--campaign-sweep-gpu" {
                campaign_sweep_gpu = true;
            } else if arg == "--visual-sweep-all-rooms" {
                let dir = if i + 1 < args.len() && !args[i + 1].as_ref().starts_with("--") {
                    i += 1;
                    args[i].as_ref().to_string()
                } else {
                    "reports/sweep".to_string()
                };
                visual_sweep_out_dir = Some(dir);
            } else if let Some(dir) = arg.strip_prefix("--visual-sweep-all-rooms=") {
                visual_sweep_out_dir = Some(if dir.is_empty() {
                    "reports/sweep".to_string()
                } else {
                    dir.to_string()
                });
            } else if arg == "--ui-sweep" {
                let dir = if i + 1 < args.len() && !args[i + 1].as_ref().starts_with("--") {
                    i += 1;
                    args[i].as_ref().to_string()
                } else {
                    "reports/ui_sweep".to_string()
                };
                ui_sweep_out_dir = Some(dir);
            } else if let Some(dir) = arg.strip_prefix("--ui-sweep=") {
                ui_sweep_out_dir = Some(if dir.is_empty() {
                    "reports/ui_sweep".to_string()
                } else {
                    dir.to_string()
                });
            } else if arg == "--enemy-sweep" {
                let dir = if i + 1 < args.len() && !args[i + 1].as_ref().starts_with("--") {
                    i += 1;
                    args[i].as_ref().to_string()
                } else {
                    "reports/enemy_sweep".to_string()
                };
                enemy_sweep_out_dir = Some(dir);
            } else if let Some(dir) = arg.strip_prefix("--enemy-sweep=") {
                enemy_sweep_out_dir = Some(if dir.is_empty() {
                    "reports/enemy_sweep".to_string()
                } else {
                    dir.to_string()
                });
            } else if (arg == "--sweep-rooms" || arg == "--rooms")
                && i + 1 < args.len()
                && !args[i + 1].as_ref().starts_with("--")
            {
                visual_sweep_rooms.extend(
                    args[i + 1]
                        .as_ref()
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToString::to_string),
                );
                i += 1;
            } else if let Some(rooms_str) = arg
                .strip_prefix("--sweep-rooms=")
                .or_else(|| arg.strip_prefix("--rooms="))
            {
                visual_sweep_rooms.extend(
                    rooms_str
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToString::to_string),
                );
            } else if (arg == "--sweep-max-rooms" || arg == "--max-rooms")
                && i + 1 < args.len()
                && !args[i + 1].as_ref().starts_with("--")
            {
                let raw = args[i + 1].as_ref();
                match raw.parse::<usize>() {
                    Ok(n) => visual_sweep_max_rooms = Some(n),
                    Err(_) => tracing::warn!(
                        "Ignoring invalid --sweep-max-rooms value '{}': expected non-negative integer",
                        raw
                    ),
                }
                i += 1;
            } else if let Some(n_str) = arg
                .strip_prefix("--sweep-max-rooms=")
                .or_else(|| arg.strip_prefix("--max-rooms="))
            {
                match n_str.parse::<usize>() {
                    Ok(n) => visual_sweep_max_rooms = Some(n),
                    Err(_) => tracing::warn!(
                        "Ignoring invalid --sweep-max-rooms value '{}': expected non-negative integer",
                        n_str
                    ),
                }
            } else if arg == "--sweep-mode"
                && i + 1 < args.len()
                && !args[i + 1].as_ref().starts_with("--")
            {
                let raw = args[i + 1].as_ref();
                if matches!(
                    raw.to_ascii_lowercase().as_str(),
                    "both" | "vanilla" | "enhanced"
                ) {
                    visual_sweep_mode = Some(raw.to_string());
                } else {
                    tracing::warn!(
                        "Ignoring invalid --sweep-mode value '{}': expected 'both', 'vanilla', or 'enhanced'",
                        raw
                    );
                }
                i += 1;
            } else if let Some(mode_str) = arg.strip_prefix("--sweep-mode=") {
                if matches!(
                    mode_str.to_ascii_lowercase().as_str(),
                    "both" | "vanilla" | "enhanced"
                ) {
                    visual_sweep_mode = Some(mode_str.to_string());
                } else if !mode_str.is_empty() {
                    tracing::warn!(
                        "Ignoring invalid --sweep-mode value '{}': expected 'both', 'vanilla', or 'enhanced'",
                        mode_str
                    );
                }
            } else if arg == "--stage"
                && i + 1 < args.len()
                && !args[i + 1].as_ref().starts_with("--")
            {
                if let Ok(id) = args[i + 1].as_ref().parse::<u16>() {
                    if (1..=58).contains(&id) {
                        initial_stage_id = Some(id);
                        enable_dev_console = true;
                    }
                }
                i += 1;
            } else if let Some(stage_str) = arg.strip_prefix("--stage=") {
                if let Ok(id) = stage_str.parse::<u16>() {
                    if (1..=58).contains(&id) {
                        initial_stage_id = Some(id);
                        enable_dev_console = true;
                    }
                }
            } else if (arg == "--checkpoint" || arg == "--cp")
                && i + 1 < args.len()
                && !args[i + 1].as_ref().starts_with("--")
            {
                initial_checkpoint = Some(args[i + 1].as_ref().to_string());
                enable_dev_console = true;
                i += 1;
            } else if let Some(cp_str) = arg
                .strip_prefix("--checkpoint=")
                .or_else(|| arg.strip_prefix("--cp="))
            {
                if !cp_str.is_empty() {
                    initial_checkpoint = Some(cp_str.to_string());
                    enable_dev_console = true;
                }
            } else if arg == "--repro"
                && i + 1 < args.len()
                && !args[i + 1].as_ref().starts_with("--")
            {
                repro_path = Some(args[i + 1].as_ref().to_string());
                i += 1;
            } else if let Some(repro_str) = arg.strip_prefix("--repro=") {
                if !repro_str.is_empty() {
                    repro_path = Some(repro_str.to_string());
                }
            } else if arg == "--mirror-retail" {
                let mut port = 47_202u16;
                if i + 1 < args.len() && !args[i + 1].as_ref().starts_with("--") {
                    if let Ok(p) = args[i + 1].as_ref().parse::<u16>() {
                        port = p;
                        i += 1;
                    }
                }
                mirror_retail_port = Some(port);
                enable_dev_console = true;
            } else if let Some(port_str) = arg.strip_prefix("--mirror-retail=") {
                if let Ok(p) = port_str.parse::<u16>() {
                    mirror_retail_port = Some(p);
                    enable_dev_console = true;
                }
            } else if arg == "--test-fog" {
                initial_fog_debug = true;
                if initial_test_room.is_none() {
                    initial_test_room = Some(TestRoomKind::SyntheticFogRunway);
                }
            } else if arg == "--model-viewer" {
                initial_test_room = Some(TestRoomKind::ModelAndTextureViewer);
                if i + 1 < args.len() && !args[i + 1].as_ref().starts_with("--") {
                    initial_viewer_model = Some(args[i + 1].as_ref().to_string());
                    i += 1;
                }
            } else if let Some(model_str) = arg.strip_prefix("--model-viewer=") {
                initial_test_room = Some(TestRoomKind::ModelAndTextureViewer);
                if !model_str.is_empty() {
                    initial_viewer_model = Some(model_str.to_string());
                }
            } else if arg == "--fmv-viewer" || arg == "--fmv" {
                initial_test_room = Some(TestRoomKind::FmvCutsceneViewer);
                if i + 1 < args.len() && !args[i + 1].as_ref().starts_with("--") {
                    initial_fmv_movie = Some(args[i + 1].as_ref().to_string());
                    i += 1;
                }
            } else if let Some(movie_str) = arg.strip_prefix("--fmv-viewer=") {
                initial_test_room = Some(TestRoomKind::FmvCutsceneViewer);
                if !movie_str.is_empty() {
                    initial_fmv_movie = Some(movie_str.to_string());
                }
            } else if arg == "--grapple" || arg == "--grapples" || arg == "--grapple-viewer" {
                initial_test_room = Some(TestRoomKind::GrappleAnimationRoom);
            } else if arg == "--audio" || arg == "--audio-debug" || arg == "--bgm" {
                initial_test_room = Some(TestRoomKind::AudioDebugRoom);
            } else if arg == "--sfx" || arg == "--surface-sfx" || arg == "--footsteps" {
                initial_test_room = Some(TestRoomKind::SurfaceSfxTestRoom);
            } else if arg == "--inventory" || arg == "--items" {
                initial_test_room = Some(TestRoomKind::InventoryAndItemsRoom);
            } else if arg == "--puzzles" || arg == "--cutaway" {
                initial_test_room = Some(TestRoomKind::PuzzleAndCutawayRoom);
            } else if arg == "--horror"
                || arg == "--horror-triggers"
                || arg == "--events"
                || arg == "--jumpscare"
                || arg == "--whispers"
            {
                initial_test_room = Some(TestRoomKind::HorrorTriggersRoom);
            } else if arg == "--story"
                || arg == "--story-demo"
                || arg == "--stages"
                || arg == "--endings"
                || arg == "--sh2-65"
            {
                initial_test_room = Some(TestRoomKind::StoryStagesAndEndingsRoom);
            } else if let Some(room_str) = arg
                .strip_prefix("--test-room=")
                .or_else(|| arg.strip_prefix("--room="))
            {
                initial_test_room = Some(Self::parse_room_alias(room_str, true));
            } else if arg == "--room"
                && i + 1 < args.len()
                && !args[i + 1].as_ref().starts_with("--")
            {
                initial_test_room = Some(Self::parse_room_alias(args[i + 1].as_ref(), false));
                i += 1;
            }
            i += 1;
        }

        if let Some(r) = initial_test_room {
            tracing::info!("CLI parameter selected test room: {:?}", r);
        }
        if let Some(ref m) = initial_viewer_model {
            tracing::info!("CLI parameter selected initial model viewer entry: '{}'", m);
        }
        if let Some(ref f) = initial_fmv_movie {
            tracing::info!("CLI parameter selected initial FMV cutscene: '{}'", f);
        }

        Self {
            initial_test_room,
            initial_fog_debug,
            initial_viewer_model,
            initial_fmv_movie,
            verify_fmv_pack,
            enable_dev_console,
            initial_stage_id,
            initial_checkpoint,
            generate_save_pack,
            smoke_sweep_out_dir,
            campaign_sweep_out_dir,
            campaign_sweep_gpu,
            visual_sweep_out_dir,
            visual_sweep_rooms,
            visual_sweep_max_rooms,
            visual_sweep_mode,
            ui_sweep_out_dir,
            enemy_sweep_out_dir,
            qa_tour_playlist,
            qa_tour_list,
            repro_path,
            mirror_retail_port,
        }
    }

    pub fn parse_room_alias(room_str: &str, warn_unknown: bool) -> TestRoomKind {
        match room_str {
            "ob01" | "observation" | "outdoor" => TestRoomKind::ObservationDeck,
            "er01" | "restroom" | "toilet" => TestRoomKind::RestroomStart,
            "rr21" | "boiler" => TestRoomKind::HotelBoilerRoom,
            "runway" | "fog" => TestRoomKind::SyntheticFogRunway,
            "fallback" | "sandbox" => TestRoomKind::FallbackSandbox,
            "viewer" | "model-viewer" | "models" | "bestiary" => {
                TestRoomKind::ModelAndTextureViewer
            }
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
}

#[cfg(test)]
mod tests {
    use super::CliArgs;

    #[test]
    fn parses_visual_sweep_flags_and_ignores_invalid_values() {
        let parsed = CliArgs::parse_from_slice(&[
            "sh2-app",
            "--visual-sweep-all-rooms",
            "reports/custom_sweep",
            "--sweep-rooms",
            "er01,ob01,ap22",
            "--sweep-max-rooms",
            "12",
            "--sweep-mode",
            "enhanced",
        ]);
        assert_eq!(
            parsed.visual_sweep_out_dir.as_deref(),
            Some("reports/custom_sweep")
        );
        assert_eq!(parsed.visual_sweep_rooms, vec!["er01", "ob01", "ap22"]);
        assert_eq!(parsed.visual_sweep_max_rooms, Some(12));
        assert_eq!(parsed.visual_sweep_mode.as_deref(), Some("enhanced"));

        let default_dir = CliArgs::parse_from_slice(&[
            "sh2-app",
            "--visual-sweep-all-rooms",
            "--sweep-max-rooms=not_a_num",
            "--sweep-mode=bogus",
        ]);
        assert_eq!(
            default_dir.visual_sweep_out_dir.as_deref(),
            Some("reports/sweep")
        );
        assert_eq!(default_dir.visual_sweep_max_rooms, None);
        assert_eq!(default_dir.visual_sweep_mode, None);
    }

    #[test]
    fn parses_repro_flag_space_and_equals_forms() {
        let space_form = CliArgs::parse_from_slice(&["sh2-app", "--repro", "reports/2026-12-18"]);
        assert_eq!(space_form.repro_path.as_deref(), Some("reports/2026-12-18"));

        let equals_form = CliArgs::parse_from_slice(&[
            "sh2-app",
            "--repro=reports/2026-12-18/note_20261218_001203_memo",
        ]);
        assert_eq!(
            equals_form.repro_path.as_deref(),
            Some("reports/2026-12-18/note_20261218_001203_memo")
        );

        let missing_value = CliArgs::parse_from_slice(&["sh2-app", "--repro", "--dev"]);
        assert_eq!(missing_value.repro_path, None);
        assert!(missing_value.enable_dev_console);

        let empty_equals = CliArgs::parse_from_slice(&["sh2-app", "--repro="]);
        assert_eq!(empty_equals.repro_path, None);
    }

    #[test]
    fn parses_campaign_sweep_flags() {
        let explicit = CliArgs::parse_from_slice(&[
            "sh2-app",
            "--campaign-sweep",
            "reports/campaign",
            "--campaign-sweep-gpu",
        ]);
        assert_eq!(
            explicit.campaign_sweep_out_dir.as_deref(),
            Some("reports/campaign")
        );
        assert!(explicit.campaign_sweep_gpu);

        let eq_form = CliArgs::parse_from_slice(&["sh2-app", "--campaign-sweep=target/out_dir"]);
        assert_eq!(
            eq_form.campaign_sweep_out_dir.as_deref(),
            Some("target/out_dir")
        );
        assert!(!eq_form.campaign_sweep_gpu);

        let default_form = CliArgs::parse_from_slice(&["sh2-app", "--campaign-sweep"]);
        assert_eq!(
            default_form.campaign_sweep_out_dir.as_deref(),
            Some("target/campaign_sweep")
        );
        assert!(!default_form.campaign_sweep_gpu);
    }

    #[test]
    fn parses_qa_tour_flags_and_list_option() {
        let spaced = CliArgs::parse_from_slice(&["sh2-app", "--qa-tour", "bosses"]);
        assert_eq!(spaced.qa_tour_playlist.as_deref(), Some("bosses"));
        assert!(spaced.enable_dev_console);
        assert!(!spaced.qa_tour_list);

        let eq_form = CliArgs::parse_from_slice(&["sh2-app", "--qa-tour=cutscenes"]);
        assert_eq!(eq_form.qa_tour_playlist.as_deref(), Some("cutscenes"));
        assert!(eq_form.enable_dev_console);

        let list_only = CliArgs::parse_from_slice(&["sh2-app", "--qa-tour-list"]);
        assert!(list_only.qa_tour_list);
        assert_eq!(list_only.qa_tour_playlist, None);
    }

    #[test]
    fn parses_ui_sweep_and_enemy_sweep_flags() {
        let defaults = CliArgs::parse_from_slice(&["sh2-app", "--ui-sweep", "--enemy-sweep"]);
        assert_eq!(
            defaults.ui_sweep_out_dir.as_deref(),
            Some("reports/ui_sweep")
        );
        assert_eq!(
            defaults.enemy_sweep_out_dir.as_deref(),
            Some("reports/enemy_sweep")
        );

        let explicit = CliArgs::parse_from_slice(&[
            "sh2-app",
            "--ui-sweep",
            "target/ui_out",
            "--enemy-sweep=target/enemy_out",
        ]);
        assert_eq!(explicit.ui_sweep_out_dir.as_deref(), Some("target/ui_out"));
        assert_eq!(
            explicit.enemy_sweep_out_dir.as_deref(),
            Some("target/enemy_out")
        );
    }

    #[test]
    fn parses_mirror_retail_port_variants() {
        let def = CliArgs::parse_from_slice(&["sh2-app", "--mirror-retail"]);
        assert_eq!(def.mirror_retail_port, Some(47_202));
        assert!(def.enable_dev_console);
        let spaced = CliArgs::parse_from_slice(&["sh2-app", "--mirror-retail", "48000"]);
        assert_eq!(spaced.mirror_retail_port, Some(48_000));
        let eq = CliArgs::parse_from_slice(&["sh2-app", "--mirror-retail=49000"]);
        assert_eq!(eq.mirror_retail_port, Some(49_000));
    }
}

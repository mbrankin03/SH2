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
    /// When `true`, saves frame 0 for every room (`<target_id>_<mode>.png`) during `--visual-sweep-all-rooms`
    /// so `sh2-retail-bridge compare-sweep` can quantitatively diff all rooms.
    pub visual_sweep_save_all_frames: bool,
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
    /// Runs the headless Golden Trace Differ against a recorded retail `.jsonl` trace (`--diff-trace <path>`; `SH2-403`).
    pub diff_trace_path: Option<String>,
    /// Optional JSON report output path for `--diff-trace` (`--diff-json <path>`; `SH2-403`).
    pub diff_trace_json_out: Option<String>,
    /// Optional `AppConfig` JSON file to validate under `VanillaParity` during `--diff-trace` (`--diff-config <path>`; `SH2-403`).
    pub diff_trace_config_path: Option<String>,
    /// Optional player position tolerance override in mm (`--diff-pos-tol <mm>`; `SH2-403`).
    pub diff_trace_pos_tol_mm: Option<String>,
    /// Optional player yaw tolerance override in degrees (`--diff-yaw-tol <deg>`; `SH2-403`).
    pub diff_trace_yaw_tol_deg: Option<String>,
    /// Optional camera eye/target tolerance override in mm (`--diff-cam-tol <mm>`; `SH2-403`).
    pub diff_trace_cam_tol_mm: Option<String>,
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
        let mut visual_sweep_save_all_frames = false;
        let mut ui_sweep_out_dir = None;
        let mut enemy_sweep_out_dir = None;
        let mut qa_tour_playlist = None;
        let mut qa_tour_list = false;
        let mut repro_path = None;
        let mut mirror_retail_port = None;
        let mut diff_trace_path = None;
        let mut diff_trace_json_out = None;
        let mut diff_trace_config_path = None;
        let mut diff_trace_pos_tol_mm = None;
        let mut diff_trace_yaw_tol_deg = None;
        let mut diff_trace_cam_tol_mm = None;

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
            } else if arg == "--save-all-frames" {
                visual_sweep_save_all_frames = true;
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
            } else if arg == "--diff-trace" {
                if i + 1 < args.len() && !args[i + 1].as_ref().starts_with("--") {
                    diff_trace_path = Some(args[i + 1].as_ref().to_string());
                    i += 1;
                }
            } else if let Some(p) = arg.strip_prefix("--diff-trace=") {
                if !p.is_empty() {
                    diff_trace_path = Some(p.to_string());
                }
            } else if arg == "--diff-json" {
                if i + 1 < args.len() && !args[i + 1].as_ref().starts_with("--") {
                    diff_trace_json_out = Some(args[i + 1].as_ref().to_string());
                    i += 1;
                }
            } else if let Some(p) = arg.strip_prefix("--diff-json=") {
                if !p.is_empty() {
                    diff_trace_json_out = Some(p.to_string());
                }
            } else if arg == "--diff-config" {
                if i + 1 < args.len() && !args[i + 1].as_ref().starts_with("--") {
                    diff_trace_config_path = Some(args[i + 1].as_ref().to_string());
                    i += 1;
                }
            } else if let Some(p) = arg.strip_prefix("--diff-config=") {
                if !p.is_empty() {
                    diff_trace_config_path = Some(p.to_string());
                }
            } else if arg == "--diff-pos-tol" {
                if i + 1 < args.len() && !args[i + 1].as_ref().starts_with("--") {
                    diff_trace_pos_tol_mm = Some(args[i + 1].as_ref().to_string());
                    i += 1;
                }
            } else if let Some(v) = arg.strip_prefix("--diff-pos-tol=") {
                if !v.is_empty() {
                    diff_trace_pos_tol_mm = Some(v.to_string());
                }
            } else if arg == "--diff-yaw-tol" {
                if i + 1 < args.len() && !args[i + 1].as_ref().starts_with("--") {
                    diff_trace_yaw_tol_deg = Some(args[i + 1].as_ref().to_string());
                    i += 1;
                }
            } else if let Some(v) = arg.strip_prefix("--diff-yaw-tol=") {
                if !v.is_empty() {
                    diff_trace_yaw_tol_deg = Some(v.to_string());
                }
            } else if arg == "--diff-cam-tol" {
                if i + 1 < args.len() && !args[i + 1].as_ref().starts_with("--") {
                    diff_trace_cam_tol_mm = Some(args[i + 1].as_ref().to_string());
                    i += 1;
                }
            } else if let Some(v) = arg.strip_prefix("--diff-cam-tol=") {
                if !v.is_empty() {
                    diff_trace_cam_tol_mm = Some(v.to_string());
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
            visual_sweep_save_all_frames,
            ui_sweep_out_dir,
            enemy_sweep_out_dir,
            qa_tour_playlist,
            qa_tour_list,
            repro_path,
            mirror_retail_port,
            diff_trace_path,
            diff_trace_json_out,
            diff_trace_config_path,
            diff_trace_pos_tol_mm,
            diff_trace_yaw_tol_deg,
            diff_trace_cam_tol_mm,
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
mod tests;

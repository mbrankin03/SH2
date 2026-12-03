//! Audio & Multi-Channel AIX Spatial Mixing Debug Room controller (`SH2-60` / `SH2-61` / `SH2-62`).
//!
//! Modularized into:
//! - `audio_room.rs`: State management, `_SOUND_DATA` wireframe builders, and `RoomController` wiring.
//! - [`input`]: Keyboard shortcut handling for stage presets, BGM page overrides, and SFX/cut-audio testing.
//! - [`simulation`]: 60 Hz audio simulation, 3D scene rendering, and stage sound-box teleportation.
//! - [`hud`]: 2D HUD telemetry, 7-channel AIX VU meter table, and `SH2-62` Cut/Rare & Prototype soundbank panels.

mod hud;
mod input;
mod simulation;

use std::time::Duration;
use winit::keyboard::KeyCode;

use crate::rooms::combat_arena::CombatArenaRoomController;
use crate::rooms::RoomController;
use crate::state::AppState;
use sh2_audio::{CutAudioRestorer, EnvironmentalPreset, SoundDataRecord, STAGE_SOUND_DATA};
use sh2_core::SurfaceMaterial;
use sh2_debug::DebugLineVertex;

/// Stage presets curated for interactive multi-channel AIX and single-stream ADX testing.
pub(crate) const AUDIO_DEBUG_STAGE_PRESETS: &[(u32, &str)] = &[
    (
        3,
        "Stage 3: Observation Deck (bgm_114_b.aix, 6 layers, 5 boxes)",
    ),
    (2, "Stage 2: Opening Restroom (bgm_114_b.aix, 6 layers)"),
    (5, "Stage 5: Town East (bgm_115.aix, 5 layers, 32 boxes)"),
    (
        7,
        "Stage 7: Wood Side Apt 2F (bgm_118.aix, 5 layers, 49 boxes)",
    ),
    (
        10,
        "Stage 10: Blue Creek Apt 1F (bgm_102.aix, 5 layers, 29 boxes)",
    ),
    (12, "Stage 12: Apt Stairwell Boss (bgm_125.aix, 3 layers)"),
    (
        14,
        "Stage 14: Town West / Rosewater (bgm_117.aix, 4 layers)",
    ),
    (
        17,
        "Stage 17: Heaven's Night (bgm_004.adx, Promise Reprise)",
    ),
    (
        18,
        "Stage 18: Brookhaven 1F (bgm_119.aix, 5 layers, 46 boxes)",
    ),
    (
        22,
        "Stage 22: Brookhaven 1F Nightmare (bgm_105.aix, 5 layers)",
    ),
    (
        24,
        "Stage 24: Brookhaven 3F Nightmare (bgm_105.aix, 5 layers)",
    ),
    (
        32,
        "Stage 32: Toluca Prison North (bgm_110.aix, 6 layers, 55 boxes)",
    ),
    (
        35,
        "Stage 35: Labyrinth East (bgm_116.aix, 6 layers, 51 boxes)",
    ),
    (
        40,
        "Stage 40: Lakeview Hotel 1F (bgm_112.aix, 7-Layer Music Box)",
    ),
    (
        41,
        "Stage 41: Lakeview Hotel 2F (bgm_112.aix 7th Layer / bgm_121.aix)",
    ),
    (
        43,
        "Stage 43: Hotel Basement Boiler (bgm_108.aix, 5 layers)",
    ),
    (45, "Stage 45: Hotel 2F Otherworld (bgm_122.aix, 5 layers)"),
    (47, "Stage 47: Final Boss (bgm_113.aix, 4 layers)"),
    (48, "Stage 48: Leave Ending (end/bgm_002.adx, ADX stream)"),
    (
        55,
        "Stage 55: Born From A Wish Mansion (bgm_104.aix, 5 layers)",
    ),
];

/// Interactive state for the Audio & AIX Spatial Mixing Debug Room.
#[derive(Debug, Clone)]
pub(crate) struct AudioDebugState {
    /// Index into [`AUDIO_DEBUG_STAGE_PRESETS`].
    pub preset_index: usize,
    /// Optional explicit BGM page jukebox override (`0..=47`). `None` = driven automatically by `SeBgmChange`.
    pub manual_page_override: Option<u32>,
    /// Simulated situation mode (`0` = Auto/Calm, `1` = LowHP `<20%`, `2` = EnemyNear `<6000u`, `3` = Event `4`, `4` = MusicBox `9`, `5` = Mute `14`).
    pub situation_sim_mode: u8,
    /// Soloed AIX layer (`Some(0..=6)`), or `None` for normal `_SOUND_DATA` spatial mixing.
    pub solo_track: Option<usize>,
    /// Whether to draw 3D wireframe bounding boxes for the active stage's `_SOUND_DATA` areas.
    pub show_sound_boxes_3d: bool,
    /// Active environmental DSP reverb preset index (`0..=5`).
    pub reverb_preset_idx: usize,
    /// Last triggered SFX cue label for HUD display.
    pub last_sfx_triggered: &'static str,
    /// Active surface material override for testing 8-material footsteps (`SH2-61`).
    pub test_surface_material: SurfaceMaterial,
    /// Simulated 3D SFX emitter distance (`1500.0..=11500.0`) for testing `SeCallPosDistanceF` (`0x5155E0`).
    pub test_emitter_distance: f32,
    /// Selected index into [`sh2_audio::CUT_AND_RARE_AUDIO_CATALOG`] (`SH2-62`).
    pub cut_catalog_index: usize,
    /// Selected slice index (`0..=10`) into [`sh2_audio::LAURA_LETTER_VOICEOVER_SLICES`] (`voice.afs[119]` / `SCENE_45`) (`SH2-62`).
    pub laura_slice_index: usize,
    /// Selected index into [`sh2_audio::E3_PROTOTYPE_SDB_CATALOG`] (`SH2-62`).
    pub proto_sdb_index: usize,
    /// Whether to overlay E3 2001 `tgs_trial.sdb` (`E3_TGS_TRIAL_SDB_SAMPLE_RECORDS`) 3D bounding boxes (`SH2-62`).
    pub show_proto_tgs_sdb_boxes: bool,
    /// Cutscene audio restorer state machine (`PlayUnusedAudio.cpp` & `ClosetCutsceneBonusAudio`) (`SH2-62`).
    pub cut_audio_restorer: CutAudioRestorer,
}

impl Default for AudioDebugState {
    fn default() -> Self {
        Self {
            preset_index: 0,
            manual_page_override: None,
            situation_sim_mode: 0,
            solo_track: None,
            show_sound_boxes_3d: true,
            reverb_preset_idx: 0,
            last_sfx_triggered: "None",
            test_surface_material: SurfaceMaterial::Concrete,
            test_emitter_distance: 3500.0,
            cut_catalog_index: 0,
            laura_slice_index: 0,
            proto_sdb_index: 0,
            show_proto_tgs_sdb_boxes: false,
            cut_audio_restorer: CutAudioRestorer::new(),
        }
    }
}

impl AudioDebugState {
    pub fn current_stage_preset(&self) -> (u32, &'static str) {
        AUDIO_DEBUG_STAGE_PRESETS
            .get(self.preset_index % AUDIO_DEBUG_STAGE_PRESETS.len())
            .copied()
            .unwrap_or((3, "Stage 3: Observation Deck"))
    }

    pub fn situation_mode_label(&self) -> &'static str {
        match self.situation_sim_mode {
            0 => "AUTO (0: Calm / Normal)",
            1 => "SIMULATE LOW HP (<20% -> Sit 2)",
            2 => "SIMULATE ENEMY NEAR (1500u -> Sit 3)",
            3 => "FORCE EVENT OVERRIDE (Sit 4)",
            4 => "HOTEL MUSIC BOX PRESET (Sit 9)",
            5 => "FORCE MUTE OVERRIDE (Sit 14)",
            _ => "AUTO",
        }
    }

    pub fn reverb_preset(&self) -> EnvironmentalPreset {
        match self.reverb_preset_idx % 5 {
            0 => EnvironmentalPreset::Off,
            1 => EnvironmentalPreset::FoggyStreets,
            2 => EnvironmentalPreset::InteriorRoom,
            3 => EnvironmentalPreset::Corridor,
            _ => EnvironmentalPreset::CavernousEcho,
        }
    }
}

/// Builds 3D wireframe bounding boxes (`DebugLineVertex` pairs) for all `_SOUND_DATA` records in `stage_id`.
pub(crate) fn build_sound_data_debug_lines(
    stage_id: u32,
    matched_indices: &[usize],
    player_y: f32,
) -> Vec<DebugLineVertex> {
    let records = STAGE_SOUND_DATA
        .get(stage_id as usize)
        .copied()
        .unwrap_or(&[]);
    build_sound_records_wireframe(
        records,
        matched_indices,
        player_y,
        [0.15, 1.0, 0.35, 1.0],
        [0.20, 0.70, 0.95, 0.85],
    )
}

/// Builds 3D wireframe bounding boxes (`DebugLineVertex` pairs) for an arbitrary slice of [`SoundDataRecord`]s
/// (used for both retail `STAGE_SOUND_DATA` and prototype `.sdb` overlays like E3 `tgs_trial.sdb`) (`SH2-62`).
pub(crate) fn build_sound_records_wireframe(
    records: &[SoundDataRecord],
    matched_indices: &[usize],
    player_y: f32,
    active_color: [f32; 4],
    inactive_color: [f32; 4],
) -> Vec<DebugLineVertex> {
    if records.len() <= 1 {
        return Vec::new();
    }

    let mut lines = Vec::with_capacity((records.len() - 1) * 24);
    for (idx, rec) in records.iter().enumerate().skip(1) {
        let is_matched = matched_indices.contains(&idx);
        let color = if is_matched {
            active_color
        } else {
            inactive_color
        };

        let min_x = rec.x0.min(rec.x2);
        let max_x = rec.x0.max(rec.x2);
        let min_z = rec.z2.min(rec.z0);
        let max_z = rec.z2.max(rec.z0);

        let y_bot = rec.max_y.clamp(player_y - 2500.0, player_y + 400.0);
        let y_top = rec.min_y.clamp(player_y - 2800.0, y_bot - 250.0);

        let corners_bot = [
            [min_x, y_bot, min_z],
            [max_x, y_bot, min_z],
            [max_x, y_bot, max_z],
            [min_x, y_bot, max_z],
        ];
        let corners_top = [
            [min_x, y_top, min_z],
            [max_x, y_top, min_z],
            [max_x, y_top, max_z],
            [min_x, y_top, max_z],
        ];

        for i in 0..4 {
            let next = (i + 1) % 4;
            lines.push(DebugLineVertex::new(corners_bot[i], color));
            lines.push(DebugLineVertex::new(corners_bot[next], color));
            lines.push(DebugLineVertex::new(corners_top[i], color));
            lines.push(DebugLineVertex::new(corners_top[next], color));
            lines.push(DebugLineVertex::new(corners_bot[i], color));
            lines.push(DebugLineVertex::new(corners_top[i], color));
        }
    }

    lines
}

pub(crate) struct AudioDebugRoomController;

impl RoomController for AudioDebugRoomController {
    fn handle_key_input(state: &mut AppState, key_code: KeyCode, pressed: bool, repeat: bool) {
        if pressed && !repeat && Self::handle_audio_room_shortcut(state, key_code) {
            return;
        }
        CombatArenaRoomController::handle_key_input(state, key_code, pressed, repeat);
    }

    fn tick_and_render_3d(
        state: &mut AppState,
        dt: Duration,
        _dt_sec: f32,
        aspect: f32,
        _grain_pct: u32,
        is_paused: bool,
        is_in_game: bool,
    ) {
        if !is_paused {
            Self::step_audio_simulation(state, dt, is_in_game);
        }
        Self::render_audio_scene_3d(state, aspect, is_in_game);
    }

    fn render_hud(
        state: &mut AppState,
        encoder: &mut wgpu::CommandEncoder,
        surface_view: &wgpu::TextureView,
    ) {
        hud::render_audio_debug_hud(state, encoder, surface_view);
    }
}

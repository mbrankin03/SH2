//! Toggleable Playtest Debug Overlay state, live telemetry snapshot, and compact line formatter (`SH2-201`).
//!
//! Pure data and formatting module with zero `wgpu`, `winit`, or rendering dependencies (`AGENTS.md` §1).
//! Designed so bug screenshots immediately pinpoint exact stage/room/tile, PS2 world coordinates (mm),
//! yaw (deg), floor `.cld` [`SurfaceMaterial`], camera eye/mode/`.cam` slot, `.fcl` `FogEnv` zone &
//! fog near/far (mm), active BGM page/track & playing ambient SE IDs, and FPS / frame time (ms).

use sh2_core::collision::SurfaceMaterial;

/// Maximum number of loaded outdoor tile IDs listed verbatim before appending `+N` overflow count.
pub const PLAYTEST_MAX_DISPLAYED_TILES: usize = 6;

/// Maximum number of playing ambient SE IDs listed verbatim before appending `+N` overflow count.
pub const PLAYTEST_MAX_DISPLAYED_SE_IDS: usize = 5;

/// Active camera presentation mode displayed in the Playtest Debug Overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaytestCameraMode {
    /// Classic 1:1 PS2 `.cam` rail camera (`GameplayCameraMode::ClassicPs2Rail`).
    Ps2Rail,
    /// Modern Over-The-Shoulder camera with active shoulder label (`"Right"` / `"Left"`).
    OverTheShoulder {
        /// Active shoulder label (`"Right"` or `"Left"`).
        shoulder: &'static str,
    },
    /// Modern First-Person camera (`GameplayCameraMode::FirstPerson`).
    FirstPerson,
    /// Real-time in-engine cutscene camera (`DramaDemoPlayer` locking gameplay input).
    Cutscene,
}

impl PlaytestCameraMode {
    /// Returns the compact human-readable label for the overlay HUD.
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::Ps2Rail => "PS2 Rail".to_string(),
            Self::OverTheShoulder { shoulder } => format!("OTS ({shoulder})"),
            Self::FirstPerson => "FPS".to_string(),
            Self::Cutscene => "Cutscene".to_string(),
        }
    }
}

/// Semantic color tone for each formatted line of the Playtest Debug Overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaytestLineTone {
    /// Header line (title + FPS / frame time).
    Header,
    /// Stage ID/name, active room/tile ID, and loaded outdoor tiles.
    Stage,
    /// Player world position (PS2 mm), yaw (deg), and `.cld` floor surface material.
    Player,
    /// Camera eye position (PS2 mm), camera mode, and active `.cam` slot index.
    Camera,
    /// Active `.fcl` `FogEnv` zone index and effective fog near/far (PS2 mm).
    Fog,
    /// Active BGM page/track and playing ambient SE IDs.
    Audio,
}

/// A single pre-formatted ASCII line ready for rasterization by `sh2-ui`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaytestOverlayLine {
    /// Semantic color tone used by the UI renderer.
    pub tone: PlaytestLineTone,
    /// Pure printable ASCII (`0x20..=0x7E`) line text.
    pub text: String,
}

/// Toggleable visibility state for the Playtest Debug Overlay (defaults to `false` so vanilla
/// presentation is untouched until the user presses `F3` or enables it in Options).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlaytestOverlayState {
    /// Whether the Playtest Debug Overlay is currently visible (`false` by default).
    pub enabled: bool,
}

impl PlaytestOverlayState {
    /// Creates a new [`PlaytestOverlayState`] with the given initial visibility.
    #[must_use]
    pub const fn new(enabled: bool) -> Self {
        Self { enabled }
    }

    /// Returns `true` when the Playtest Debug Overlay is visible.
    #[must_use]
    pub const fn is_enabled(self) -> bool {
        self.enabled
    }

    /// Flips visibility (e.g. on `F3` key press) and returns the new enabled state.
    pub fn toggle(&mut self) -> bool {
        self.enabled = !self.enabled;
        self.enabled
    }

    /// Explicitly sets visibility (e.g. when syncing from `DebugOptions::show_playtest_overlay`).
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }
}

/// Smoothed (EMA) per-phase CPU and presentation frame-time breakdown in milliseconds (`SH2-225`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PlaytestFramePhasesMs {
    /// Simulation, input, async-loader polling, and room/menu sync time (ms).
    pub sim_ms: f32,
    /// 3D scene / FMV command encoding and post-process uniform preparation time (ms).
    pub encode_3d_ms: f32,
    /// 2D HUD, subtitle, menu, and Playtest overlay rasterization + upload time (ms).
    pub hud_ui_ms: f32,
    /// Swapchain acquire (`get_current_texture`), `queue.submit`, and `present` time (ms).
    pub submit_present_ms: f32,
}

/// Compact player life-state label displayed in the `[F3]` Playtest Debug Overlay (`SH2-226`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaytestPlayerLifeState {
    /// Player is alive and controllable.
    #[default]
    Alive,
    /// Player reached `0 HP` and is playing the death collapse animation (`DAT_003c8410 == 1`).
    Dying,
    /// Player death animation finished (`DAT_003c8410 == 2`).
    Dead,
}

impl PlaytestPlayerLifeState {
    /// Returns a compact pure-ASCII label for the `[F3]` HUD.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Alive => "Alive",
            Self::Dying => "Dying",
            Self::Dead => "Dead",
        }
    }
}

/// Immutable per-frame telemetry snapshot consumed by the Playtest Debug Overlay renderer.
///
/// All world coordinates and fog distances are in canonical **PS2 millimeters (mm)**, yaw is in
/// **degrees**, and frame time is in **milliseconds (ms)**.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaytestOverlaySnapshot {
    /// 1-based retail stage ID (`1..=58`), or `None` in non-stage synthetic test rooms.
    pub stage_id: Option<u16>,
    /// Canonical stage display name (e.g. `"Forest Trail & Graveyard"` or `"Opening Restroom"`).
    pub stage_name: String,
    /// Current canonical lowercase room or outdoor tile ID (e.g. `"ca12"`, `"er01"`, `"ob01"`).
    pub room_id: String,
    /// Sorted list of currently GPU-resident outdoor tile IDs (e.g. `["ca10", "ca11", "ca12"]`).
    /// Empty for indoor single-room stages.
    pub loaded_outdoor_tiles: Vec<String>,
    /// Player world position `[X, Y, Z]` in PS2 millimeters (mm).
    pub player_pos_mm: [f32; 3],
    /// Player facing yaw in degrees (`0.0..360.0` or `-180.0..=180.0`).
    pub player_yaw_deg: f32,
    /// Active `.cld` floor [`SurfaceMaterial`] directly beneath the player.
    pub floor_material: SurfaceMaterial,
    /// Current live player HP (`SLUS_202.28` `shBattleGetJamesHP` `0x001239e0`).
    pub player_hp: f32,
    /// Maximum player HP (`100.0` Normal/Hard James, `200.0` Easy James, `80.0`/`160.0` Maria).
    pub player_max_hp: f32,
    /// Live player life state (`Alive`, `Dying`, `Dead`).
    pub player_life_state: PlaytestPlayerLifeState,
    /// Active camera eye world position `[X, Y, Z]` in PS2 millimeters (mm).
    pub camera_eye_mm: [f32; 3],
    /// Active camera mode (PS2 Rail / OTS / FPS / Cutscene).
    pub camera_mode: PlaytestCameraMode,
    /// Active `.cam` road record slot index (`SimulationCore::camera.active_road_index`), if any.
    pub cam_slot_index: Option<usize>,
    /// Active `.fcl` `FogEnv` zone index (`FclFile::evaluate_area_env`), if a stage `.fcl` matched.
    pub fcl_env_zone: Option<usize>,
    /// Effective depth-fog near plane distance in PS2 millimeters (mm).
    pub fog_near_mm: f32,
    /// Effective depth-fog far plane distance in PS2 millimeters (mm).
    pub fog_far_mm: f32,
    /// Active BGM page index (`0..=47`, `BgmManager::current_page`).
    pub bgm_page: u32,
    /// Active BGM track filename or relative path (e.g. `"bgm_101.aix"`), or `None` when silent.
    pub bgm_track: Option<String>,
    /// Sorted, deduplicated active ambient/3D SE IDs currently playing in `SePoolManager`.
    pub playing_ambient_se_ids: Vec<u32>,
    /// Smoothed frame time in milliseconds (ms) from `FramePacer::ema_frame_time_ms`.
    pub frame_time_ms: f32,
    /// Smoothed per-phase frame-time breakdown (sim, 3D encode, HUD/UI upload, submit + present ms).
    pub frame_phases_ms: PlaytestFramePhasesMs,
    /// Active swapchain `wgpu::PresentMode` label (e.g. `"AutoNoVsync"`, `"AutoVsync"`, `"Fifo"`).
    pub present_mode: String,
}

impl PlaytestOverlaySnapshot {
    /// Computes frames per second from [`Self::frame_time_ms`], returning `0.0` for non-positive
    /// or non-finite frame times.
    #[must_use]
    pub fn fps(&self) -> f32 {
        if !self.frame_time_ms.is_finite() || self.frame_time_ms <= 0.001 {
            0.0
        } else {
            1000.0 / self.frame_time_ms
        }
    }

    /// Returns the health status tier label matching `SLUS_202.28` `look_hp` (`0x001d9660`,
    /// `Item/otn_itemmain.c:3233-3415`: `0.50` red-shift boundary) and `sh2-ui`'s
    /// `ECG_CRITICAL_DANGER_RATIO` (`0.25`): `Fine` >= 50%, `Caution` > 25%, `Danger` > 0%,
    /// `Dead` <= 0% or non-finite.
    #[must_use]
    pub fn player_health_tier_label(&self) -> &'static str {
        if !self.player_hp.is_finite()
            || self.player_hp <= 0.0
            || self.player_life_state != PlaytestPlayerLifeState::Alive
        {
            return "Dead";
        }
        let max_hp = if self.player_max_hp.is_finite() && self.player_max_hp > 0.0 {
            self.player_max_hp
        } else {
            100.0
        };
        let ratio = (self.player_hp / max_hp).clamp(0.0, 1.0);
        if ratio >= 0.50 {
            "Fine"
        } else if ratio > 0.25 {
            "Caution"
        } else {
            "Danger"
        }
    }

    /// Formats this snapshot into compact, pure-ASCII lines for corner HUD rendering.
    ///
    /// Guarantees every character is printable ASCII (`0x20..=0x7E`) so `sh2-ui`'s 8x8 bitmap
    /// rasterizer never drops glyphs.
    #[must_use]
    pub fn format_lines(&self) -> Vec<PlaytestOverlayLine> {
        let mut lines = Vec::with_capacity(9);

        let frame_ms = if self.frame_time_ms.is_finite() && self.frame_time_ms >= 0.0 {
            self.frame_time_ms
        } else {
            0.0
        };
        let fps = self.fps();
        lines.push(PlaytestOverlayLine {
            tone: PlaytestLineTone::Header,
            text: format!("PLAYTEST DEBUG [F3]   FPS: {fps:5.1} ({frame_ms:4.1}ms)"),
        });

        let stage_label = match self.stage_id {
            Some(id) => format!("Stage {id} ({})", sanitize_ascii(&self.stage_name)),
            None => sanitize_ascii(&self.stage_name),
        };
        let room_label = if self.room_id.is_empty() {
            "none".to_string()
        } else {
            sanitize_ascii(&self.room_id)
        };
        lines.push(PlaytestOverlayLine {
            tone: PlaytestLineTone::Stage,
            text: format!("STG: {stage_label} | ROOM: {room_label}"),
        });

        let tiles_text = if self.loaded_outdoor_tiles.is_empty() {
            "TILES: none (indoor)".to_string()
        } else {
            let total = self.loaded_outdoor_tiles.len();
            let shown: Vec<String> = self
                .loaded_outdoor_tiles
                .iter()
                .take(PLAYTEST_MAX_DISPLAYED_TILES)
                .map(|t| sanitize_ascii(t))
                .collect();
            if total > PLAYTEST_MAX_DISPLAYED_TILES {
                let extra = total - PLAYTEST_MAX_DISPLAYED_TILES;
                format!("TILES ({total}): {}, +{extra}", shown.join(", "))
            } else {
                format!("TILES ({total}): {}", shown.join(", "))
            }
        };
        lines.push(PlaytestOverlayLine {
            tone: PlaytestLineTone::Stage,
            text: tiles_text,
        });

        let [px, py, pz] = self.player_pos_mm;
        lines.push(PlaytestOverlayLine {
            tone: PlaytestLineTone::Player,
            text: format!(
                "PLR: ({px:.1}, {py:.1}, {pz:.1}) mm | YAW: {:.1} deg | MAT: {}",
                self.player_yaw_deg,
                self.floor_material.label()
            ),
        });

        let hp = if self.player_hp.is_finite() {
            self.player_hp.max(0.0)
        } else {
            0.0
        };
        let max_hp = if self.player_max_hp.is_finite() && self.player_max_hp > 0.0 {
            self.player_max_hp
        } else {
            100.0
        };
        lines.push(PlaytestOverlayLine {
            tone: PlaytestLineTone::Player,
            text: format!(
                "HP: {hp:.1}/{max_hp:.1} ({} | {})",
                self.player_health_tier_label(),
                self.player_life_state.label()
            ),
        });

        let [cx, cy, cz] = self.camera_eye_mm;
        let cam_slot = self
            .cam_slot_index
            .map_or_else(|| "None".to_string(), |idx| format!("#{idx}"));
        lines.push(PlaytestOverlayLine {
            tone: PlaytestLineTone::Camera,
            text: format!(
                "CAM: ({cx:.1}, {cy:.1}, {cz:.1}) | {} | .cam {cam_slot}",
                self.camera_mode.label()
            ),
        });

        let zone_label = self
            .fcl_env_zone
            .map_or_else(|| "None".to_string(), |z| format!("#{z}"));
        lines.push(PlaytestOverlayLine {
            tone: PlaytestLineTone::Fog,
            text: format!(
                "FOG: .fcl {zone_label} | Near: {:.0}  Far: {:.0} mm",
                self.fog_near_mm, self.fog_far_mm
            ),
        });

        let track_label = self
            .bgm_track
            .as_deref()
            .map(compact_track_name)
            .unwrap_or_else(|| "None".to_string());
        let se_label = if self.playing_ambient_se_ids.is_empty() {
            "None".to_string()
        } else {
            let total = self.playing_ambient_se_ids.len();
            let shown: Vec<String> = self
                .playing_ambient_se_ids
                .iter()
                .take(PLAYTEST_MAX_DISPLAYED_SE_IDS)
                .map(|id| format!("0x{id:04X}"))
                .collect();
            if total > PLAYTEST_MAX_DISPLAYED_SE_IDS {
                let extra = total - PLAYTEST_MAX_DISPLAYED_SE_IDS;
                format!("{}, +{extra}", shown.join(", "))
            } else {
                shown.join(", ")
            }
        };
        lines.push(PlaytestOverlayLine {
            tone: PlaytestLineTone::Audio,
            text: format!(
                "AUD: BGM p{:02} {track_label} | SE: {se_label}",
                self.bgm_page
            ),
        });

        let sanitize_ms = |v: f32| if v.is_finite() && v >= 0.0 { v } else { 0.0 };
        let sim_ms = sanitize_ms(self.frame_phases_ms.sim_ms);
        let enc_ms = sanitize_ms(self.frame_phases_ms.encode_3d_ms);
        let hud_ms = sanitize_ms(self.frame_phases_ms.hud_ui_ms);
        let pres_ms = sanitize_ms(self.frame_phases_ms.submit_present_ms);
        let pm_clean = sanitize_ascii(&self.present_mode);
        let pm_label = if pm_clean.is_empty() {
            "Unknown"
        } else {
            &pm_clean
        };
        lines.push(PlaytestOverlayLine {
            tone: PlaytestLineTone::Header,
            text: format!(
                "PERF: sim {sim_ms:.2} | 3D {enc_ms:.2} | HUD {hud_ms:.2} | pres {pres_ms:.2} ms | {pm_label}"
            ),
        });

        lines
    }
}

/// Extracts the basename from a relative BGM path (e.g. `"sound/adx/bgm_101.aix"` -> `"bgm_101.aix"`)
/// and strips non-ASCII characters.
fn compact_track_name(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
    let clean = sanitize_ascii(base);
    if clean.is_empty() {
        "None".to_string()
    } else {
        clean
    }
}

/// Replaces any non-printable-ASCII characters with `'?'` so `TextRasterizer`'s `0x20..=0x7E`
/// bitmap table renders every character cleanly.
fn sanitize_ascii(input: &str) -> String {
    input
        .chars()
        .map(|c| {
            if (32..=126).contains(&(c as u32)) {
                c
            } else {
                '?'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_forest_snapshot() -> PlaytestOverlaySnapshot {
        PlaytestOverlaySnapshot {
            stage_id: Some(4),
            stage_name: "Forest Trail & Graveyard".to_string(),
            room_id: "ca12".to_string(),
            loaded_outdoor_tiles: vec![
                "ca10".to_string(),
                "ca11".to_string(),
                "ca12".to_string(),
                "ca13".to_string(),
            ],
            player_pos_mm: [-1234.5, 0.0, 5678.9],
            player_yaw_deg: 90.0,
            floor_material: SurfaceMaterial::Gravel,
            player_hp: 100.0,
            player_max_hp: 100.0,
            player_life_state: PlaytestPlayerLifeState::Alive,
            camera_eye_mm: [-1500.2, -1800.0, 6200.4],
            camera_mode: PlaytestCameraMode::Ps2Rail,
            cam_slot_index: Some(12),
            fcl_env_zone: Some(2),
            fog_near_mm: 19000.0,
            fog_far_mm: 33000.0,
            bgm_page: 4,
            bgm_track: Some("sound/adx/bgm_101.aix".to_string()),
            playing_ambient_se_ids: vec![0x3E80, 0x4268],
            frame_time_ms: 16.666_668,
            frame_phases_ms: PlaytestFramePhasesMs {
                sim_ms: 0.42,
                encode_3d_ms: 1.15,
                hud_ui_ms: 0.08,
                submit_present_ms: 0.25,
            },
            present_mode: "AutoNoVsync".to_string(),
        }
    }

    #[test]
    fn default_overlay_state_is_off_and_toggles_cleanly() {
        let mut state = PlaytestOverlayState::default();
        assert!(!state.is_enabled(), "Playtest overlay must default to OFF");

        assert!(state.toggle());
        assert!(state.is_enabled());

        assert!(!state.toggle());
        assert!(!state.is_enabled());

        state.set_enabled(true);
        assert!(state.is_enabled());
        state.set_enabled(false);
        assert!(!state.is_enabled());
    }

    #[test]
    fn formats_full_forest_snapshot_with_all_required_fields() {
        let snap = sample_forest_snapshot();
        assert!((snap.fps() - 60.0).abs() < 0.1);

        let lines = snap.format_lines();
        assert_eq!(lines.len(), 9);
        assert!(lines[0].text.contains("PLAYTEST DEBUG [F3]"));
        assert!(lines[0].text.contains("FPS:  60.0 (16.7ms)"));
        assert_eq!(
            lines[1].text,
            "STG: Stage 4 (Forest Trail & Graveyard) | ROOM: ca12"
        );
        assert_eq!(lines[2].text, "TILES (4): ca10, ca11, ca12, ca13");
        assert_eq!(
            lines[3].text,
            format!(
                "PLR: (-1234.5, 0.0, 5678.9) mm | YAW: 90.0 deg | MAT: {}",
                SurfaceMaterial::Gravel.label()
            )
        );
        assert_eq!(lines[4].text, "HP: 100.0/100.0 (Fine | Alive)");
        assert_eq!(
            lines[5].text,
            "CAM: (-1500.2, -1800.0, 6200.4) | PS2 Rail | .cam #12"
        );
        assert_eq!(lines[6].text, "FOG: .fcl #2 | Near: 19000  Far: 33000 mm");
        assert_eq!(
            lines[7].text,
            "AUD: BGM p04 bgm_101.aix | SE: 0x3E80, 0x4268"
        );
        assert_eq!(
            lines[8].text,
            "PERF: sim 0.42 | 3D 1.15 | HUD 0.08 | pres 0.25 ms | AutoNoVsync"
        );

        // Verify all characters are printable ASCII (0x20..=0x7E)
        for line in &lines {
            assert!(
                line.text.chars().all(|c| (32..=126).contains(&(c as u32))),
                "Non-ASCII char in line: {}",
                line.text
            );
        }
    }

    #[test]
    fn handles_indoor_empty_tiles_empty_se_negative_coords_and_missing_slots() {
        let snap = PlaytestOverlaySnapshot {
            stage_id: Some(2),
            stage_name: "Opening Restroom".to_string(),
            room_id: "er01".to_string(),
            loaded_outdoor_tiles: Vec::new(),
            player_pos_mm: [-200.0, -50.5, -1800.0],
            player_yaw_deg: -135.5,
            floor_material: SurfaceMaterial::Concrete,
            player_hp: 15.0,
            player_max_hp: 100.0,
            player_life_state: PlaytestPlayerLifeState::Alive,
            camera_eye_mm: [-420.0, -1450.0, -2950.0],
            camera_mode: PlaytestCameraMode::Cutscene,
            cam_slot_index: None,
            fcl_env_zone: None,
            fog_near_mm: 5000.0,
            fog_far_mm: 15000.0,
            bgm_page: 0,
            bgm_track: None,
            playing_ambient_se_ids: Vec::new(),
            frame_time_ms: 0.0,
            frame_phases_ms: PlaytestFramePhasesMs::default(),
            present_mode: String::new(),
        };

        assert_eq!(snap.fps(), 0.0);
        let lines = snap.format_lines();
        assert_eq!(lines[2].text, "TILES: none (indoor)");
        assert!(lines[3].text.contains("(-200.0, -50.5, -1800.0) mm"));
        assert!(lines[3].text.contains("YAW: -135.5 deg"));
        assert!(lines[3].text.contains("MAT: Concrete"));
        assert_eq!(lines[4].text, "HP: 15.0/100.0 (Danger | Alive)");
        assert!(lines[5].text.contains("Cutscene | .cam None"));
        assert!(lines[6].text.contains("FOG: .fcl None"));
        assert_eq!(lines[7].text, "AUD: BGM p00 None | SE: None");
    }

    #[test]
    fn truncates_excess_outdoor_tiles_and_se_ids_cleanly() {
        let mut snap = sample_forest_snapshot();
        snap.loaded_outdoor_tiles = (1..=9).map(|i| format!("ca{i:02}")).collect();
        snap.playing_ambient_se_ids = vec![0x3E80, 0x4268, 0x4269, 0x44C6, 0x465A, 0x4DB8, 0x9C86];
        snap.camera_mode = PlaytestCameraMode::OverTheShoulder { shoulder: "Right" };

        let lines = snap.format_lines();
        assert_eq!(
            lines[2].text,
            "TILES (9): ca01, ca02, ca03, ca04, ca05, ca06, +3"
        );
        assert!(lines[5].text.contains("OTS (Right)"));
        assert_eq!(
            lines[7].text,
            "AUD: BGM p04 bgm_101.aix | SE: 0x3E80, 0x4268, 0x4269, 0x44C6, 0x465A, +2"
        );
    }

    #[test]
    fn handles_non_finite_frame_time_and_non_stage_test_room() {
        let mut snap = sample_forest_snapshot();
        snap.stage_id = None;
        snap.stage_name = "Synthetic Fog Runway".to_string();
        snap.room_id = String::new();
        snap.camera_mode = PlaytestCameraMode::FirstPerson;
        snap.frame_time_ms = f32::NAN;

        assert_eq!(snap.fps(), 0.0);
        let lines = snap.format_lines();
        assert!(lines[0].text.contains("FPS:   0.0 ( 0.0ms)"));
        assert_eq!(lines[1].text, "STG: Synthetic Fog Runway | ROOM: none");
        assert!(lines[5].text.contains("| FPS |"));
    }

    #[test]
    fn formats_player_hp_tiers_and_death_states() {
        let mut snap = sample_forest_snapshot();
        snap.player_hp = 50.0;
        assert_eq!(snap.format_lines()[4].text, "HP: 50.0/100.0 (Fine | Alive)");

        snap.player_hp = 45.0;
        assert_eq!(
            snap.format_lines()[4].text,
            "HP: 45.0/100.0 (Caution | Alive)"
        );

        snap.player_hp = 25.0;
        assert_eq!(
            snap.format_lines()[4].text,
            "HP: 25.0/100.0 (Danger | Alive)"
        );

        snap.player_hp = f32::NAN;
        assert_eq!(snap.format_lines()[4].text, "HP: 0.0/100.0 (Dead | Alive)");

        snap.player_hp = 0.0;
        snap.player_life_state = PlaytestPlayerLifeState::Dying;
        assert_eq!(snap.format_lines()[4].text, "HP: 0.0/100.0 (Dead | Dying)");

        snap.player_life_state = PlaytestPlayerLifeState::Dead;
        assert_eq!(snap.format_lines()[4].text, "HP: 0.0/100.0 (Dead | Dead)");
    }
}

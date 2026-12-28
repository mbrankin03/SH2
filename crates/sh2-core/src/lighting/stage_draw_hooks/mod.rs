//! Retail `sh2pc.exe` `Exec_PreDraw_OVfunc` / `Exec_PostDraw_OVfunc` per-stage dynamic lighting,
//! fog, and 2D post-filter hooks (`SH2-393`).
//!
//! Pure domain logic in `sh2-core` (`AGENTS.md` §1) — zero `wgpu`/`winit`/`kira` dependencies.
//! Every constant, flag bit, coordinate bound, and formula is verified 1:1 against retail
//! `sh2pc.exe` (`docs/decomp/sh2pc/` + PE `.text`/`.data`/`.rdata`) (`AGENTS.md` §3).

pub mod dynamic_lights;
pub mod stage_fog;
pub mod town_sunset;

#[cfg(test)]
mod tests;

use crate::lighting::DrawEnvData;
use crate::scenario::ScenarioKind;

pub use dynamic_lights::{
    CameraTrackDirLightState, Ru21FireLightState, HOTEL2F_DYNAMIC_LIGHT_COLOR,
    HOTEL2F_DYNAMIC_LIGHT_DIR, LABYRINTH_TRACK_LIGHT_COLOR, RU21_FIRE_LIGHT_1_COLOR,
    RU21_FIRE_LIGHT_2_COLOR, RU73_ROOFTOP_AMBIENT_RGB, RU73_ROOFTOP_BASE_AMBIENT_RGB,
    RU73_ROOFTOP_BASE_COLOR_RGB, RU73_ROOFTOP_LIGHT_Y_THRESHOLD_MM,
    RU73_ROOFTOP_VERTEX_AMBIENT_RGB, RU73_STAIRWELL_AMBIENT_RGB, RU73_STAIRWELL_BASE_AMBIENT_RGB,
    RU73_STAIRWELL_BASE_COLOR_RGB, RU73_STAIRWELL_DIR_LIGHT_01_COLOR,
    RU73_STAIRWELL_DIR_LIGHT_01_DIR, RU73_STAIRWELL_DIR_LIGHT_2_COLOR,
    RU73_STAIRWELL_DIR_LIGHT_2_DIR, RU73_STAIRWELL_VERTEX_AMBIENT_RGB,
    STAIRWELL_PH_SIREN_LIGHT_COLOR, STAIRWELL_PH_SIREN_LIGHT_DIR, STAIRWELL_TRACK_LIGHT_COLOR,
    TOWN_EAST_DAY_LIGHT_COLOR, TOWN_EAST_DAY_LIGHT_DIR,
};
pub use stage_fog::{
    evaluate_ca_forest_fog, evaluate_cb_town_east_fog, evaluate_cd_toluca_lake_fog,
    evaluate_night_town_cam_depth_fog_near, evaluate_ob01_cutscene_fog, StageFogOverride,
    NIGHT_TOWN_FOG_NEAR_MAX_MM, NIGHT_TOWN_FOG_NEAR_MIN_MM, NIGHT_TOWN_FOG_Z_MAX_MM,
    NIGHT_TOWN_FOG_Z_MIN_MM,
};
pub use town_sunset::{
    evaluate_town_west_cc_cutscene_fog, evaluate_town_west_sunset, evaluate_town_west_sunset_t,
    TownWestSunsetOutput, FLAG_TOWN_WEST_ROSEWATER_DONE, FLAG_TOWN_WEST_SUNSET_COMPLETE,
    FLAG_TOWN_WEST_SUNSET_START, TOWN_WEST_SUNSET_DURATION_SECS,
};

/// Event flag index `69` (`sh2pc.exe` `BYTE PTR ds:0x1f7a9e8 & 0x20`, `(0x1f7a9e8 - 0x1f7a9e0)*8 + 5`):
/// Wood Side Apartments 2F Room 208 (`ap42`) TV light active toggle (`0x0059bec0`).
pub const FLAG_AP42_TV_LIGHT_ON: u32 = 69;

/// Event flag index `147` (`sh2pc.exe` `DWORD PTR ds:0x1f7a9f0 & 0x80000`, `0x005963d5`):
/// Blue Creek Stairwell (`ap88`) Pyramid Head fight siren started (enables slot `+2` light `0x0059643f`).
pub const FLAG_AP88_PH_SIREN_START: u32 = 147;

/// Event flag index `148` (`sh2pc.exe` `DWORD PTR ds:0x1f7a9f0 & 0x100000`, `0x0059634a`):
/// Blue Creek Stairwell (`ap88`) Pyramid Head siren sequence finished (clears slot `+2` light).
pub const FLAG_AP88_PH_SIREN_DONE: u32 = 148;

/// Packed `NowMapId` for Wood Side 2F Hallway `ap50` (`0x0009_0032`, `sh2pc.exe` `0x0059bed2`).
pub const MAP_ID_AP50: u32 = 0x0009_0032;

/// Packed `NowMapId` for Wood Side Room 208 TV Room `ap42` (`0x0009_002a`, `sh2pc.exe` `0x0059beff`).
pub const MAP_ID_AP42: u32 = 0x0009_002a;

/// Packed `NowMapId` for Born From a Wish Baldwin Mansion 2F Lounge `ma29` (`0x0010_001d`,
/// `sh2pc.exe` `0x00572cff`).
pub const MAP_ID_MA29: u32 = 0x0010_001d;

/// Player Y threshold in PS2 mm for `ma29` dynamic point light (`sh2pc.exe` `0x00572d10`,
/// `0x006a1454 = -20.0` mm). When `player_pos_mm[1] > -20.0`, point light 0 RGB becomes `1.2`.
pub const MA29_DYNAMIC_LIGHT_Y_THRESHOLD_MM: f32 = -20.0;

/// Linear RGB value written to `DrawEnvData.point_lights[0].color` in `ma29` when
/// `player_pos_mm[1] > -20.0` (`sh2pc.exe` `0x00572d1d`, `0x3f99999a = 1.2`).
pub const MA29_DYNAMIC_LIGHT_COLOR_RGB: [f32; 3] = [1.2, 1.2, 1.2];

/// Packed `NowMapId` for Hotel Room 312 `rr91` (`0x000c_005b`, `sh2pc.exe` `0x00578fc1`).
pub const MAP_ID_RR91: u32 = 0x000c_005b;

/// Packed `NowMapId` for Angela's burning staircase `ru21` (`0x000d_0015`, `sh2pc.exe` `0x00575670`).
pub const MAP_ID_RU21: u32 = 0x000d_0015;

/// Event flag index `510` (`sh2pc.exe` `0x01f7aa1c & 0x40000000`, `(0x1f7aa1c - 0x1f7a9e0)*8 + 30`):
/// Final Boss rooftop (`ru73`) lighting hook skip guard (`0x0044071b`).
pub const FLAG_RU73_LIGHTING_SUPPRESSED: u32 = 510;

/// Packed `NowMapId` for Lakeview Hotel Final Boss rooftop `ru73` (`0x000d_0049`, `sh2pc.exe`
/// `stg_end_recovery` `0x00440660`, `SH2-387`).
pub const MAP_ID_RU73: u32 = 0x000d_0049;

/// Cutscene `demo_id` (`0x53 = 83`) enabling the `ru21` 2D glow/blur post-filter (`sh2pc.exe`
/// `0x005755ce`, `0x004782e0(64, 64)`).
pub const DEMO_ID_RU21_ANGELA_FIRE: u32 = 0x53;

/// `ru21` `PostDraw` (`0x005755c0` -> `0x004782e0(64, 64)` -> `FUN_00478cd0`) blend alpha byte
/// (`0x008c6f80 = 64.0` -> `64 / 128.0 = 0.5`).
pub const RU21_POSTDRAW_GLOW_ALPHA_U8: u8 = 64;

/// `ru21` `PostDraw` (`0x005755c0` -> `0x004782e0(64, 64)` -> `FUN_00478cd0` `uVar1 = min(64*2, 255)`)
/// alpha-test reference byte (`128 = 0x80` -> `128 / 255.0`).
pub const RU21_POSTDRAW_GLOW_AREF_U8: u8 = 128;

/// BFWA (`DAT_01dbc00c == 1`) apartment (`stage_id == 9`) ambient target red luminance
/// (`sh2pc.exe` `FUN_0047b990:9096`).
pub const BFWA_APART_AMBIENT_TARGET: f32 = 0.4;

/// BFWA apartment `base_ambient` target for `ap64` (`0x90040`) and `ap108` (`0x9006c`)
/// (`sh2pc.exe` `FUN_0047b990:9080-9083`).
pub const BFWA_APART_BASE_AMBIENT_DARK: f32 = 0.3;

/// BFWA apartment `base_ambient` target for default `ap*` rooms (`sh2pc.exe` `FUN_0047b990:9084-9086`).
pub const BFWA_APART_BASE_AMBIENT_DEFAULT: f32 = 0.4;

/// BFWA apartment `base_ambient` target for `ap92` (`0x9005c`) and `ap96` (`0x90060`)
/// (`sh2pc.exe` `FUN_0047b990:9087-9090`).
pub const BFWA_APART_BASE_AMBIENT_BRIGHT: f32 = 0.5;

/// One dynamic directional light slot override produced by a stage `PreDraw` hook
/// (`SLUS_202.28` `sh2gfw_Set_PallarelLight` `0x0017d3c0` / `sh2pc.exe` `FUN_0047b210` `0x0047b210`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DynamicDirectionalLightOverride {
    /// Target `DrawEnvData.directional_lights` index (`0..=2`).
    pub slot: usize,
    /// Normalized world-space light direction (PS2 Y-down).
    pub direction: [f32; 3],
    /// Linear RGB light color.
    pub color: [f32; 3],
    /// When `true` (negative `param_3 < 0`, e.g. Labyrinth `FUN_0047b210(..., -2)`), writes
    /// `DemoLightWork[slot] = -1`: characters read it via `sh2gfw_Get_ParallelDemoLight` (`0x0017d580`),
    /// while BG `.map` `Get_DemoOrPresetLight` (`0x0017e1e0`) / `FUN_0047af10` (`< 1` guard) ignores it.
    pub character_only: bool,
}

impl DynamicDirectionalLightOverride {
    /// Returns the signed PS2/PC `sh2gfw_Set_PallarelLight` / `FUN_0047b210` slot argument
    /// (negative for character-only slots like Labyrinth `-2`, non-negative for BG+character slots).
    #[inline]
    #[must_use]
    pub const fn signed_slot(&self) -> i8 {
        if self.character_only {
            -(self.slot as i8)
        } else {
            self.slot as i8
        }
    }
}

/// Active 2D post-filter requested by a stage `PostDraw` hook (`Exec_PostDraw_OVfunc`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum StagePostDrawFilter {
    /// No stage `PostDraw` 2D filter active.
    #[default]
    None,
    /// Hotel Room 312 (`rr91`, `sh2pc.exe` `0x00578f80`): `sh2gfw_Swap_GlowSoft`
    /// (`grid_n = 3`, `blend_alpha = 0x19`, `aref = 0xd8`, `step_param = 0x0c`).
    Rr91GlowSoft,
    /// Angela's burning staircase cutscene (`ru21`, `demo_id == 0x53`, `sh2pc.exe` `0x005755c0`
    /// -> `0x004782e0(64, 64)` -> `FUN_00478cd0`): thresholded additive glow (`aref = 128`,
    /// `blend_alpha = 64`).
    Ru21FireGlow {
        /// Threshold alpha reference (`128` -> `128 / 255.0`).
        aref: u8,
        /// Blend alpha (`64` -> `64 / 128.0 = 0.5`).
        blend_alpha: u8,
    },
}

/// Inputs evaluated every frame by [`evaluate_stage_predraw_hooks`].
#[derive(Debug, Clone, Copy)]
pub struct StagePreDrawInput {
    /// Packed `NowMapId` (`(area_id << 16) | room_no`, e.g. `0x000d_0015` for `ru21`).
    pub packed_map_id: u32,
    /// Current `ScenarioKind` (`MainScenario` vs `BornFromAWish`).
    pub scenario: ScenarioKind,
    /// Whether Night mode (`Flag 251`, `0x1f7a9fc & 0x8000000`) is active.
    pub is_night: bool,
    /// Active cutscene `demo_id` (`0` during live gameplay).
    pub demo_id: u32,
    /// Active cutscene `scene_frame` (`DAT_01f7a7b8`, `0.0` during live gameplay).
    pub demo_frame: f32,
    /// Current `evGetProgress()` value (`sh2pc.exe` `FUN_0048c520` `0x0048c520`).
    pub event_progress: i32,
    /// Player world position in PS2 mm (Y-down).
    pub player_pos_mm: [f32; 3],
    /// Camera eye world position in PS2 mm (Y-down).
    pub cam_pos_mm: [f32; 3],
    /// Normalized camera forward direction in PS2 world space (`FUN_0047d8e0`).
    pub cam_forward: [f32; 3],
    /// Camera-space depth `z` of the player in PS2 mm (`FUN_0047c7a0` view-space transform).
    pub player_view_z_mm: f32,
    /// Cumulative play time in seconds (`DAT_01dbbf94`).
    pub play_time_secs: f32,
    /// Flag `69` (`0x1f7a9e8 & 0x20`, `ap42` TV light on).
    pub flag_ap42_tv_on: bool,
    /// Flag `150` (`0x1f7a9f0 & 0x400000`, Rosewater Park sequence done).
    pub flag_town_west_rosewater_done: bool,
    /// Flag `152` (`0x1f7a9f3 & 0x01`, Town West sunset timer running).
    pub flag_town_west_sunset_started: bool,
    /// Flag `162` (`0x1f7a9f4 & 0x04`, Town West sunset forced complete).
    pub flag_town_west_sunset_complete: bool,
    /// Flag `510` (`0x1f7aa1c & 0x40000000`, `ru73` lighting override suppressed at `0x0044071b`).
    pub flag_ru73_lighting_suppressed: bool,
    /// Blue Creek Stairwell (`ap88`) PH fight siren active (`flag 147 && !flag 148`, `0x0059643f`).
    pub flag_ap88_ph_siren_active: bool,
    /// Number of 30 Hz PS2 draw ticks to advance stateful oscillators (`ru21`, Labyrinth, Stairwell).
    pub ticks_30hz: u32,
}

impl Default for StagePreDrawInput {
    fn default() -> Self {
        Self {
            packed_map_id: 0,
            scenario: ScenarioKind::LetterFromSilentHeaven,
            is_night: false,
            demo_id: 0,
            demo_frame: 0.0,
            event_progress: 0,
            player_pos_mm: [0.0; 3],
            cam_pos_mm: [0.0; 3],
            cam_forward: [0.0, 0.0, 1.0],
            player_view_z_mm: 2000.0,
            play_time_secs: 0.0,
            flag_ap42_tv_on: false,
            flag_town_west_rosewater_done: false,
            flag_town_west_sunset_started: false,
            flag_town_west_sunset_complete: false,
            flag_ru73_lighting_suppressed: false,
            flag_ap88_ph_siren_active: false,
            ticks_30hz: 0,
        }
    }
}

/// Persistent runtime state for stateful `PreDraw` oscillators and timers (`SH2-393`).
#[derive(Debug, Clone)]
pub struct StageDrawHookState {
    /// Timestamp (`DAT_01f7addc`) when Town West sunset began (`0.0` until `flag 152` is set).
    pub town_west_sunset_start_secs: f32,
    /// Cached Town West (`cc*`) fog override mirroring persistent `sh2pc.exe` globals written by
    /// `FUN_0047c760`..`FUN_0047c790` so early returns in `0x00595364` preserve active state (`SH2-412`).
    pub town_west_last_fog: Option<StageFogOverride>,
    /// Cached Town West ambient RGB (`DAT_00942a50..58`, `SH2-412`).
    pub town_west_last_ambient: Option<[f32; 3]>,
    /// Cached Town West `FOGCOL` / `clearcolor` RGB (`DAT_00942c50..52`, `SH2-412`).
    pub town_west_last_clear_rgb: Option<[u8; 3]>,
    /// `ru21` Angela burning staircase dual Verlet fire-light oscillator (`0x00575670`).
    pub ru21_fire: Ru21FireLightState,
    /// Labyrinth `ps89` (`0x005835f0`) camera-tracking directional light state.
    pub lab_ps89: CameraTrackDirLightState,
    /// Labyrinth `ps93`/`ps173`/`ps177`/`ps181` (`0x005817c0`) camera-tracking directional light state.
    pub lab_main: CameraTrackDirLightState,
    /// Labyrinth `ps137` (`0x00580760`) camera-tracking directional light state.
    pub lab_ps137: CameraTrackDirLightState,
    /// Blue Creek Stairwell `ap88` (`0x005966c0`) camera-tracking directional light state.
    pub stairwell_ap88: CameraTrackDirLightState,
    /// Smoothed camera-fill forward direction (`SLUS_202.28` `Programed_Light_Set` `0x0028eaf0`
    /// `0x0037b5a0` / `sh2pc.exe` `FUN_0050ab80` `DAT_008a0018`).
    pub cam_fill_dir: CameraTrackDirLightState,
    /// Whether `cam_fill_dir` has been seeded from the initial camera forward vector.
    pub cam_fill_initialized: bool,
    /// Last 30 Hz PS2 draw tick (`sim_core.tick_counter / 2`) stepped by `sh2-app`.
    pub last_tick_30hz: u64,
}

impl Default for StageDrawHookState {
    fn default() -> Self {
        Self {
            town_west_sunset_start_secs: 0.0,
            town_west_last_fog: None,
            town_west_last_ambient: None,
            town_west_last_clear_rgb: None,
            ru21_fire: Ru21FireLightState::new(),
            lab_ps89: CameraTrackDirLightState::new(true),
            lab_main: CameraTrackDirLightState::new(true),
            lab_ps137: CameraTrackDirLightState::new(true),
            stairwell_ap88: CameraTrackDirLightState::new(false),
            cam_fill_dir: CameraTrackDirLightState::new(false),
            cam_fill_initialized: false,
            last_tick_30hz: 0,
        }
    }
}

/// Aggregated per-frame lighting, fog, and clear-color mutations emitted by
/// [`evaluate_stage_predraw_hooks`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StagePreDrawOutput {
    /// Up to 3 dynamic directional light overrides (`slot 0..=2`).
    pub dir_lights: [Option<DynamicDirectionalLightOverride>; 3],
    /// Optional ambient RGB override (`DAT_00942a50..58`, `c19`, e.g. Town West sunset, `ru73`).
    pub ambient_override: Option<[f32; 3]>,
    /// Optional base color RGB override (`DAT_00942a80..88`, `c20`, e.g. `ru73` `0x00440759`/`0x00440818`).
    pub base_color_override: Option<[f32; 3]>,
    /// Optional base ambient RGB override (`DAT_00942a70..78`, `c21`, e.g. `ru73` `0x0044077c`/`0x0044083a`).
    pub base_ambient_override: Option<[f32; 3]>,
    /// Optional vertex ambient RGB override (`DAT_00942a60..68`, `c22`, e.g. `ru73` `0x004407a9`/`0x00440867`).
    pub vertex_ambient_override: Option<[f32; 3]>,
    /// Optional point-light count override (`DrawEnvData + 0x07`, e.g. `ap42`, `ap50`).
    pub point_light_count_override: Option<u8>,
    /// Optional point-light 0 RGB override (`DrawEnvData + 0xb0..b8`, e.g. `ma29`).
    pub point_light_0_color_override: Option<[f32; 3]>,
    /// Optional clear-color RGB override (`DAT_00942c50..52`, e.g. Town West sunset, `ob01` demo `0x5d`).
    pub clear_color_rgb_override: Option<[u8; 3]>,
    /// Optional dynamic stage fog & clip override (`ob01`, `ca*`, `cb*`, `cc*`, `cd*`, `0x0047c7a0`).
    pub fog_override: Option<StageFogOverride>,
    /// Active 2D `PostDraw` filter (`rr91`, `ru21` `demo_id == 0x53`).
    pub post_filter: StagePostDrawFilter,
    /// Smoothed camera-fill directional light vector (`SLUS_202.28` `0x0037b5a0` / `sh2pc.exe`
    /// `DAT_008a0018`) for dark-room positive slot-1 camera fill (`Programed_Light_Set` `0x0028eaf0`).
    pub smoothed_cam_fill_dir: [f32; 3],
}

impl StagePreDrawOutput {
    /// Applies all BG-visible lighting mutations (`dir_lights` where `!character_only`,
    /// `ambient`/`base_color`/`base_ambient`/`vertex_ambient`, `point_light_count`,
    /// `point_light_0_color`) directly to a mutable copy of `DrawEnvData`.
    ///
    /// Negative-slot character-only lights (`ov.character_only == true`, e.g. Labyrinth `-2`
    /// `0x005835f0`/`0x005817c0`/`0x00580760`) are intentionally skipped here so BG `.map`
    /// geometry retains its preset `DrawEnvData` light per `Get_DemoOrPresetLight` (`0x0017e1e0`).
    pub fn apply_to_draw_env(&self, env: &mut DrawEnvData) {
        for ov in self.dir_lights.iter().flatten() {
            if !ov.character_only && ov.slot < env.directional_lights.len() {
                env.directional_lights[ov.slot].direction = ov.direction;
                env.directional_lights[ov.slot].color = ov.color;
            }
        }
        if let Some(amb) = self.ambient_override {
            env.ambient = amb;
        }
        if let Some(base_col) = self.base_color_override {
            env.base_color = base_col;
        }
        if let Some(base_amb) = self.base_ambient_override {
            env.base_ambient = base_amb;
        }
        if let Some(vtx_amb) = self.vertex_ambient_override {
            env.vertex_ambient = vtx_amb;
        }
        if let Some(cnt) = self.point_light_count_override {
            env.point_light_count = cnt;
        }
        if let Some(col0) = self.point_light_0_color_override {
            env.point_lights[0].color = col0;
        }
    }
}

/// Applies retail `sh2pc.exe` Born From a Wish apartment (`stage_id == 9`, `ap*`) ambient &
/// base-ambient luminance rescale (`FUN_0047b990:9071-9101`, `sh2pc_00470000.c`).
///
/// No-op outside `ScenarioKind::BornFromAWish` or non-apartment stages (`stage_id != 9`).
pub fn apply_bfwa_apartment_ambient_rescale(env: &mut DrawEnvData, scenario: ScenarioKind) {
    if scenario != ScenarioKind::BornFromAWish || env.stage_id != 9 {
        return;
    }
    let map_id = env.packed_map_id();
    let target_base = match map_id {
        0x0009_0040 | 0x0009_006c => BFWA_APART_BASE_AMBIENT_DARK,
        0x0009_005c | 0x0009_0060 => BFWA_APART_BASE_AMBIENT_BRIGHT,
        _ => BFWA_APART_BASE_AMBIENT_DEFAULT,
    };
    if env.base_ambient[0].abs() > 1e-6 {
        let scale = target_base / env.base_ambient[0];
        env.base_ambient[0] *= scale;
        env.base_ambient[1] *= scale;
        env.base_ambient[2] *= scale;
    }
    if env.ambient[0].abs() > 1e-6 {
        let scale = BFWA_APART_AMBIENT_TARGET / env.ambient[0];
        env.ambient[0] *= scale;
        env.ambient[1] *= scale;
        env.ambient[2] *= scale;
    }
}

/// Evaluates the active `Exec_PostDraw_OVfunc` 2D post-filter for `packed_map_id` and `demo_id`:
/// - `rr91` (`0x000c_005b`, `sh2pc.exe` `0x00578f80`): [`StagePostDrawFilter::Rr91GlowSoft`].
/// - `ru21` (`0x000d_0015`) during `demo_id == 0x53` (`sh2pc.exe` `0x005755c0`):
///   [`StagePostDrawFilter::Ru21FireGlow`].
#[inline]
#[must_use]
pub const fn evaluate_stage_postdraw_filter(
    packed_map_id: u32,
    demo_id: u32,
) -> StagePostDrawFilter {
    if packed_map_id == MAP_ID_RR91 {
        StagePostDrawFilter::Rr91GlowSoft
    } else if packed_map_id == MAP_ID_RU21 && demo_id == DEMO_ID_RU21_ANGELA_FIRE {
        StagePostDrawFilter::Ru21FireGlow {
            aref: RU21_POSTDRAW_GLOW_AREF_U8,
            blend_alpha: RU21_POSTDRAW_GLOW_ALPHA_U8,
        }
    } else {
        StagePostDrawFilter::None
    }
}

/// Evaluates all retail `sh2pc.exe` `Exec_PreDraw_OVfunc` / `Exec_PostDraw_OVfunc` stage lighting,
/// fog, and 2D filter hooks for the current frame (`SH2-393`).
pub fn evaluate_stage_predraw_hooks(
    state: &mut StageDrawHookState,
    input: &StagePreDrawInput,
) -> StagePreDrawOutput {
    let mut out = StagePreDrawOutput {
        post_filter: evaluate_stage_postdraw_filter(input.packed_map_id, input.demo_id),
        ..Default::default()
    };
    // Update smoothed camera-fill direction (`SLUS_202.28` `Programed_Light_Set` `0x0028eaf0`
    // `0x0037b5a0` / `sh2pc.exe` `FUN_0050ab80` `DAT_008a0018`).
    if !state.cam_fill_initialized {
        state.cam_fill_dir.seed(input.cam_forward);
        state.cam_fill_initialized = true;
    } else {
        for _ in 0..input.ticks_30hz {
            state.cam_fill_dir.step(input.cam_forward);
        }
    }
    out.smoothed_cam_fill_dir = state.cam_fill_dir.direction();
    let area_id = input.packed_map_id >> 16;

    // Track Town West sunset start timestamp (`DAT_01f7addc`) once `flag 152` rises.
    if input.flag_town_west_sunset_started && state.town_west_sunset_start_secs <= 0.0001 {
        state.town_west_sunset_start_secs = input.play_time_secs.max(0.001);
    }
    // Clear cached Town West state when leaving Area 3 (`Set_DrawEnvData` resets globals on stage change).
    if area_id != 0x03 {
        state.town_west_last_fog = None;
        state.town_west_last_ambient = None;
        state.town_west_last_clear_rgb = None;
    }

    match area_id {
        // Area 1: Forest Trail & Cemetery (`ca*`, `0x005a03d0` -> `0x005a02b0` & `demo_id == 0x5a`)
        0x01 => {
            if let Some(ca) =
                evaluate_ca_forest_fog(input.demo_id, input.event_progress, input.cam_pos_mm)
            {
                out.fog_override = Some(ca.fog);
                if let Some(d) = ca.dir_light {
                    out.dir_lights[d.slot] = Some(d);
                }
                if let Some(amb) = ca.ambient_rgb {
                    out.ambient_override = Some(amb);
                }
                if let Some(clear_rgb) = ca.clear_color_rgb {
                    out.clear_color_rgb_override = Some(clear_rgb);
                }
            }
        }
        // Area 2: Town East (`cb*`, `0x0059eab0`)
        0x02 => {
            if !input.is_night {
                out.dir_lights[1] = Some(DynamicDirectionalLightOverride {
                    slot: 1,
                    direction: TOWN_EAST_DAY_LIGHT_DIR,
                    color: TOWN_EAST_DAY_LIGHT_COLOR,
                    character_only: false,
                });
            }
            out.fog_override = evaluate_cb_town_east_fog(
                input.is_night,
                input.demo_id,
                input.demo_frame,
                input.event_progress,
                input.cam_pos_mm,
            );
        }
        // Area 3: Town West (`cc*`, `0x005952e0`, `0x00594fa0`, `0x00594400`, `0x00594580`)
        0x03 => {
            town_sunset::apply_town_west_predraw(state, input, &mut out);
        }
        // Area 4: Toluca Lake (`cd*`, `0x0057e760`)
        0x04 => {
            out.fog_override = evaluate_cd_toluca_lake_fog(input.demo_id, input.demo_frame);
        }
        // Area 5: Observation Deck (`ob01`, `0x005a13c0`)
        0x05 => {
            if let Some((fog_ov, clear_rgb, dir_ov)) = evaluate_ob01_cutscene_fog(input.demo_id) {
                out.fog_override = Some(fog_ov);
                out.clear_color_rgb_override = Some(clear_rgb);
                out.dir_lights[dir_ov.slot] = Some(dir_ov);
            }
        }
        // Area 9: Wood Side & Blue Creek Apartments (`ap42`/`ap50` `0x0059bec0`, `ap88` `0x005966c0`)
        0x09 => {
            if input.packed_map_id == MAP_ID_AP50 {
                out.point_light_count_override =
                    Some(if input.event_progress == 4 { 5 } else { 4 });
            } else if input.packed_map_id == MAP_ID_AP42 {
                out.point_light_count_override = Some(u8::from(input.flag_ap42_tv_on));
            } else if input.packed_map_id == 0x0009_0058 {
                if input.demo_id != 0x13 {
                    // Blue Creek flooded stairwell `ap88` (`0x005966c0`, positive slot `+1`)
                    for _ in 0..input.ticks_30hz {
                        state.stairwell_ap88.step(input.cam_forward);
                    }
                    out.dir_lights[1] = Some(DynamicDirectionalLightOverride {
                        slot: 1,
                        direction: state.stairwell_ap88.direction(),
                        color: STAIRWELL_TRACK_LIGHT_COLOR,
                        character_only: false,
                    });
                }
                if input.flag_ap88_ph_siren_active {
                    // Blue Creek Stairwell `ap88` PH fight / siren dynamic light (`sh2pc.exe`
                    // `0x0059643f`, `0x008df350`/`0x008df360`, positive slot `+2`).
                    out.dir_lights[2] = Some(DynamicDirectionalLightOverride {
                        slot: 2,
                        direction: STAIRWELL_PH_SIREN_LIGHT_DIR,
                        color: STAIRWELL_PH_SIREN_LIGHT_COLOR,
                        character_only: false,
                    });
                }
            }
        }
        // Area 0x0B: Labyrinth (`ps89` `0x005835f0`, `ps93/173/177/181` `0x005817c0`, `ps137` `0x00580760`)
        0x0b => {
            dynamic_lights::apply_labyrinth_predraw(state, input, &mut out);
        }
        // Area 0x0D: Otherworld Hotel (`ru21` `0x00575670`, `ru41/45/49/57` `0x00575db0`)
        0x0d => {
            dynamic_lights::apply_otherworld_hotel_predraw(state, input, &mut out);
        }
        // Area 0x10: Born From a Wish Baldwin Mansion (`ma29` `0x00572cf0`)
        0x10 if input.packed_map_id == MAP_ID_MA29
            && input.player_pos_mm[1] > MA29_DYNAMIC_LIGHT_Y_THRESHOLD_MM =>
        {
            out.point_light_0_color_override = Some(MA29_DYNAMIC_LIGHT_COLOR_RGB);
        }
        _ => {}
    }

    // Nighttime Town (`cb*`/`cc*`) camera-depth `fog_near` lerp (`sh2pc.exe` `FUN_0047c7a0`).
    if let Some(night_near) = evaluate_night_town_cam_depth_fog_near(
        area_id,
        input.is_night,
        input.demo_id,
        input.player_view_z_mm,
    ) {
        let fog_ov = out
            .fog_override
            .get_or_insert_with(StageFogOverride::default);
        fog_ov.fog_near_mm = Some(night_near);
    }

    out
}

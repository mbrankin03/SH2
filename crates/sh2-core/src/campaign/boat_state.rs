//! Stage 38 Toluca Lake (`cd01`) rowboat lifecycle, parked/rowing pose resolution, and
//! `EvAllTime` (`sh2pc.exe` `0x0057e690`) hotel pier camera hysteresis.
//!
//! Pure deterministic `sh2-core` logic with zero `wgpu`/`winit`/`kira` dependencies (`AGENTS.md` §1).
//!
//! # Ground Truth (`sh2pc.exe` `stg_lake.c` & `SLUS_202.28` `boat_anim` `0x0039a610`):
//! - `EvStageInit` (`0x0057e5d0`): checks `flag(379)` (`0x1f7aa0c & 0x08000000`). If unset, spawns
//!   parked boat (`0x10b`, anim `0x36` = `54`, `boat_anim[4]` frames `450..=473`) at
//!   `(-5768.15, 174.62, -99725.3)` (`0x008ccb44`), yaw `+PI/2` (`0x3fc90fdb`).
//! - `ev_prog[1]` (`0x0057db50`, `EV[2]`, `demo_no = 76`, `flag_set = 379`): sets `flag(654)`
//!   (`0x1f7aa30 |= 0x4000`, `FLAG_LAKE_BOARDING_STARTED`) on entry; on demo completion snaps both James
//!   and the boat to `(-14970.1, 3592.5, -98254.0)` (`0x008cc9b8` / `0x008cc9c8`), yaw `-PI/2`
//!   (`0xbfc90fdb`), and sets James seated-boat flag `0x20000`.
//! - `ev_prog[2]` (`0x0057dc70`, `EV[3]`, `demo_no = 77`, `flag_set = 381`): on demo completion
//!   clears seated-boat flag `0x20000`, snaps James to `(-9560.6, 3185.0, -18665.95)` (`0x008cca1c`),
//!   yaw `0.0`, and parks the boat (`0x10b`, anim `0x36`) at `(-8915.9, 3499.1, -19412.7)`
//!   (`0x008cca0c`), yaw `PI` (`0x40490fdb`).
//! - `EvAllTime` (`0x0057e690`): if `!flag(382)` (`0x1f7aa0c & 0x40000000`), applies a fixed hotel
//!   pier camera at `(-16572.0, 185.0, -2531.0)` (`0x008ccb54`) looking at
//!   `(-16101.767, 353.136, -2555.726)` (`0x008ccb64`) with enter/exit squared-distance hysteresis
//!   `302500.0` (`550.0^2`, `0x00718c84`) / `360000.0` (`600.0^2`, `0x00718c88`) around
//!   `(-15500.0, -2500.0)` (`0x0063b85c`, `0x006c86e4`).

use std::f32::consts::{FRAC_PI_2, PI};

use crate::boat::BoatRowMode;
use crate::events::horror_triggers::CameraOverrideCommand;
use crate::events::EventFlags;
use crate::types::EventCamSetData;

/// Stage ID for Toluca Lake (`STAGE_LAKE`, `cd01`, `sh2pc.exe` `0x008cc948`).
pub const STAGE_LAKE_ID: u16 = 38;

/// Event flag `379` (`0x017b`, word 11 bit 27 `0x08000000`): James has boarded the rowboat (`EV[2]`).
pub const FLAG_LAKE_BOARDED_BOAT: usize = 379;

/// Event flag `654` (`0x028e`, word 20 bit 14 `0x01f7aa30 |= 0x4000`): set on `ev_prog[1]`
/// (`0x0057db50`) entry when James boards the rowboat.
pub const FLAG_LAKE_BOARDING_STARTED: usize = 654;

/// Event flag `381` (`0x017d`, word 11 bit 29 `0x20000000`): James arrived at the Hotel dock (`EV[3]`).
pub const FLAG_LAKE_ARRIVED_HOTEL: usize = 381;

/// Event flag `382` (`0x017e`, word 11 bit 30 `0x40000000`): suppresses `EvAllTime` (`0x0057e690`) hotel pier camera.
pub const FLAG_LAKE_CAMERA_DONE: usize = 382;

/// Parked boat position at the Historical Society / Observation pier before boarding (`sh2pc.exe` `0x008ccb44`, PS2 mm).
pub const LAKE_BOAT_PIER_PARKED_POS_MM: [f32; 3] = [-5_768.15, 174.62, -99_725.3];

/// Parked boat yaw at the starting pier (`sh2pc.exe` `0x0057e64b`: `0x3fc90fdb` = `+PI/2`).
pub const LAKE_BOAT_PIER_PARKED_YAW_RAD: f32 = FRAC_PI_2;

/// James & boat start position on Toluca Lake immediately after `demo 76` (`sh2pc.exe` `0x008cc9b8` / `0x008cc9c8`, PS2 mm).
pub const LAKE_BOAT_ROW_START_POS_MM: [f32; 3] = [-14_970.1, 3_592.5, -98_254.0];

/// James & boat start yaw after `demo 76` (`sh2pc.exe` `0x0057dbb3`: `0xbfc90fdb` = `-PI/2`).
pub const LAKE_BOAT_ROW_START_YAW_RAD: f32 = -FRAC_PI_2;

/// Parked boat position at the Lakeview Hotel dock after `demo 77` (`sh2pc.exe` `0x008cca0c`, PS2 mm).
pub const LAKE_BOAT_HOTEL_PARKED_POS_MM: [f32; 3] = [-8_915.9, 3_499.1, -19_412.7];

/// Parked boat yaw at the Lakeview Hotel dock (`sh2pc.exe` `0x0057dd0f`: `0x40490fdb` = `PI`).
pub const LAKE_BOAT_HOTEL_PARKED_YAW_RAD: f32 = PI;

/// James disembark position on the Lakeview Hotel dock after `demo 77` (`sh2pc.exe` `0x008cca1c`, PS2 mm).
pub const LAKE_JAMES_HOTEL_DISEMBARK_POS_MM: [f32; 3] = [-9_560.6, 3_185.0, -18_665.95];

/// James disembark yaw on the Lakeview Hotel dock (`sh2pc.exe` `0x0057dcc5`: `0.0`).
pub const LAKE_JAMES_HOTEL_DISEMBARK_YAW_RAD: f32 = 0.0;

/// `EvAllTime` (`sh2pc.exe` `0x0057e690`) hotel pier camera reference XZ (`0x0063b85c`, `0x006c86e4`, PS2 mm).
pub const LAKE_EV_ALL_TIME_REF_XZ: [f32; 2] = [-15_500.0, -2_500.0];

/// `EvAllTime` (`sh2pc.exe` `0x0057e6ff`) squared enter radius (`0x00718c84` = `302500.0` = `550.0^2`).
pub const LAKE_EV_ALL_TIME_ENTER_R2: f32 = 302_500.0;

/// `EvAllTime` (`sh2pc.exe` `0x0057e6dc`) squared exit radius (`0x00718c88` = `360000.0` = `600.0^2`).
pub const LAKE_EV_ALL_TIME_EXIT_R2: f32 = 360_000.0;

/// `EvAllTime` (`sh2pc.exe` `0x0057e71d`) fixed camera eye position (`0x008ccb54`, PS2 mm).
pub const LAKE_EV_ALL_TIME_CAM_POS_MM: [f32; 3] = [-16_572.0, 185.0, -2_531.0];

/// `EvAllTime` (`sh2pc.exe` `0x0057e716`) fixed camera look-at target (`0x008ccb64`, PS2 mm).
pub const LAKE_EV_ALL_TIME_CAM_TGT_MM: [f32; 3] = [-16_101.767, 353.136, -2_555.726];

/// Retail relative `.mdl` path for the Toluca Lake rowboat (`data/chr/boat/boat.mdl`).
pub const BOAT_MDL_REL_PATH: &str = "data/chr/boat/boat.mdl";

/// Retail relative `.anm` path for the Toluca Lake rowboat (`data/chr/boat/boat.anm`, 474 frames).
pub const BOAT_ANM_REL_PATH: &str = "data/chr/boat/boat.anm";

/// Retail relative `.anm` path for Stage 38 Toluca Lake seated rowing James
/// (`sh2pc.exe` `0x00665f30` `"data/chr/jms/jms_stg_lake.anm"`, 470 frames =
/// 20 base stage frames `0x4e21` at `1024..=1043` + 3 × 150 rowing frames
/// `0x4e24`/`0x4e25`/`0x4e26` at `1044..=1493`, `0x008cc708..0x008cc738`).
pub const JAMES_BOAT_ANM_REL_PATH: &str = "data/chr/jms/jms_stg_lake.anm";

/// Starting frame offset of the three 150-frame rowing clips (`0x4e24`/`0x4e25`/`0x4e26`)
/// inside `data/chr/jms/jms_stg_lake.anm` (`1044 - 1024 = 20` at `sh2pc.exe` `0x008cc708`/`0x008cc714`).
pub const JAMES_STG_LAKE_ROWING_FRAME_OFFSET: u32 = 20;

/// Seated rowing right-hand oar-grip fist submesh pose index (`SLUS_202.28` `PlayerCheckModelParts`
/// `0x001098d0` L1920 `_DAT_003c83bc = 5`; `sh2pc.exe` `FUN_0052fa50` `0x0052fa50` `DAT_01fb80bc = 5`).
pub const JAMES_BOAT_RIGHT_HAND_POSE: u8 = 5;

/// Seated rowing left-hand oar-grip fist submesh pose index (`SLUS_202.28` `PlayerCheckModelParts`
/// `0x001098d0` L1921 `_DAT_003c83c0 = 0x10`; `sh2pc.exe` `FUN_0052fa50` `0x0052fa50` `DAT_01fb80c0 = 0x10`).
pub const JAMES_BOAT_LEFT_HAND_POSE: u8 = 0x10;

/// Resolves James's `(right_hand_pose, left_hand_pose)` submesh indices matching
/// `SLUS_202.28` `PlayerCheckModelParts` (`0x001098d0`) / `sh2pc.exe` `FUN_0052fa50` (`0x0052fa50`):
/// when live Toluca Lake rowing is active (`0x10b` boat present and `_sh2jms + 4 & 0x20000`),
/// forces closed oar-grip fists (`5`, `0x10`); otherwise preserves weapon/cutscene hand poses.
#[must_use]
pub const fn resolve_james_boat_hand_poses(
    is_rowing: bool,
    default_right: u8,
    default_left: u8,
) -> (u8, u8) {
    if is_rowing {
        (JAMES_BOAT_RIGHT_HAND_POSE, JAMES_BOAT_LEFT_HAND_POSE)
    } else {
        (default_right, default_left)
    }
}

/// Applies `BoatSetHeight` (`SLUS_202.28` `0x0026ccc0`: `(0.0 + 7.18) * 500.0 = 3590.0` mm;
/// retail PC `sh2pc.exe` `FUN_0053efa0`: `(0.0 + 7.38) * 500.0 = 3690.0` mm) to a raw parked
/// boat spawn position from `stg_lake.c` (`0x008ccb44` pier / `0x008cca0c` hotel dock).
///
/// `HumanBOTFunction` state `0` (`SLUS_202.28` `0x0026e970` / `sh2pc.exe` `FUN_005401f0`)
/// immediately overrides the raw table `Y` (`174.62` pier / `3499.1` hotel) on spawn.
#[must_use]
pub const fn apply_boat_water_height(pos_mm: [f32; 3], water_base_offset: f32) -> [f32; 3] {
    [
        pos_mm[0],
        water_base_offset * crate::boat::BOAT_WORLD_SCALE_MM,
        pos_mm[2],
    ]
}

/// Retail PC `boat_anim[4]` parked idle bobbing animation speed (`sh2pc.exe` `0x006e20d4`:
/// `speed = 1024`, i.e., `1024 / 2048 * 30 = 15.0` fps).
///
/// Prototype drift: `SLUS_202.28` `boat_anim[4]` (`0x0039a640`) used `speed = 32` (`0.46875` fps).
pub const BOAT_ANIM_IDLE_SPEED_PC: f32 = 1024.0;

/// PS2 prototype `boat_anim[4]` parked idle bobbing animation speed (`SLUS_202.28` `0x0039a640`).
pub const BOAT_ANIM_IDLE_SPEED_PS2: f32 = 32.0;

/// `SLUS_202.28` `boat_anim` (`0x0039a610`) frame ranges in `boat.anm` (474 frames):
/// - `[1]` `0x0039a61c` (`id = 51`): Both oars (`0..=149`)
/// - `[2]` `0x0039a628` (`id = 52`): Right oar (`150..=299`)
/// - `[3]` `0x0039a634` (`id = 53`): Left oar (`300..=449`)
/// - `[4]` `0x0039a640` (`id = 54`, `0x36`): Parked idle bob (`450..=473`, `speed = 32` SLUS / `1024` PC, loop)
pub const fn boat_anim_frame_range(mode: Option<BoatRowMode>) -> (u32, u32) {
    match mode {
        Some(BoatRowMode::Both) => (0, 149),
        Some(BoatRowMode::Right) => (150, 299),
        Some(BoatRowMode::Left) => (300, 449),
        None => (450, 473),
    }
}

/// `sh2pc.exe` `0x008cc714..0x008cc738` (`SLUS_202.28` `BoatPlayerCheckAnime` `0x0010ec40`,
/// `PlayerGetStageAnime(0x4e24/0x4e25/0x4e26)`) frame ranges inside `data/chr/jms/jms_stg_lake.anm`
/// (470 frames = 20 base stage frames `0x4e21` + 3 × 150 rowing frames):
/// - `BoatRowMode::Both` (`0x4e24`, `1044..=1193`): relative `20..=169`
/// - `BoatRowMode::Right` (`0x4e25`, `1194..=1343`): relative `170..=319`
/// - `BoatRowMode::Left` (`0x4e26`, `1344..=1493`): relative `320..=469`
#[must_use]
pub const fn james_boat_anim_frame_range(mode: BoatRowMode) -> (u32, u32) {
    let (start, end) = boat_anim_frame_range(Some(mode));
    (
        start + JAMES_STG_LAKE_ROWING_FRAME_OFFSET,
        end + JAMES_STG_LAKE_ROWING_FRAME_OFFSET,
    )
}

/// Samples `(f0, f1, frac)` for a looping animation clip `[start..=end]` at `local_frame`,
/// wrapping `f1` back to `start` at the clip boundary so adjacent clips never bleed across seams.
#[must_use]
pub fn sample_clip_loop_frames(
    start: u32,
    end: u32,
    local_frame: f32,
    total_frames: usize,
) -> (usize, usize, f32) {
    if total_frames == 0 {
        return (0, 0, 0.0);
    }
    let span = (end.saturating_sub(start) + 1) as usize;
    let wrapped = local_frame.rem_euclid(span as f32);
    let i0 = (wrapped.floor() as usize) % span;
    let i1 = (i0 + 1) % span;
    let f0 = (start as usize + i0).min(total_frames - 1);
    let f1 = (start as usize + i1).min(total_frames - 1);
    (f0, f1, wrapped.fract())
}

/// Active Toluca Lake Stage 38 rowboat lifecycle phase (`sh2pc.exe` `0x0057e5d0`, `0x0057db50`, `0x0057dc70`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CampaignBoatPhase {
    /// Not in Stage 38 (`cd01`).
    #[default]
    Inactive,
    /// Stage 38 before boarding (`!flag(379) && !flag(654)`): parked at starting pier.
    ParkedAtPier,
    /// Stage 38 actively rowing (`(flag(379) || flag(654)) && !flag(381)`): `RowboatController` drives James + boat.
    Rowing,
    /// Stage 38 after arriving at Hotel dock (`flag(381)`): parked at Hotel dock, James walking.
    ParkedAtHotelDock,
}

/// Snapshot of Stage 38 rowboat state emitted in [`super::CampaignEffects`] for `sh2-app` rendering.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CampaignBoatRenderState {
    /// Active Stage 38 lifecycle phase.
    pub phase: CampaignBoatPhase,
    /// World position `[x, y, z]` in PS2 mm for `boat.mdl`.
    pub position_mm: [f32; 3],
    /// World yaw in radians for `boat.mdl`.
    pub yaw_rad: f32,
    /// World pitch in radians (non-zero while rowing).
    pub pitch_rad: f32,
    /// World roll in radians (non-zero while rowing).
    pub roll_rad: f32,
}

/// Stateful helper tracking Stage 38 `EvAllTime` (`0x0057e690`) camera hysteresis and rowing activation.
#[derive(Debug, Clone, Default)]
pub struct CampaignBoatTracker {
    /// `DAT_01d8353c` in `sh2pc.exe` `0x0057e690`: whether the fixed hotel pier camera is active.
    pub hotel_pier_cam_active: bool,
    /// Whether `RowboatController` was already snapped to `LAKE_BOAT_ROW_START_POS_MM` for the current rowing phase.
    pub rowing_initialized: bool,
}

impl CampaignBoatTracker {
    /// Evaluates the current [`CampaignBoatPhase`] from `(stage_id, flags)`.
    #[must_use]
    pub fn evaluate_phase(stage_id: u16, flags: &EventFlags) -> CampaignBoatPhase {
        if stage_id != STAGE_LAKE_ID {
            return CampaignBoatPhase::Inactive;
        }
        if flags.get(FLAG_LAKE_ARRIVED_HOTEL) {
            CampaignBoatPhase::ParkedAtHotelDock
        } else if flags.get(FLAG_LAKE_BOARDED_BOAT) || flags.get(FLAG_LAKE_BOARDING_STARTED) {
            CampaignBoatPhase::Rowing
        } else {
            CampaignBoatPhase::ParkedAtPier
        }
    }

    /// Returns `true` when Stage 38 Toluca Lake boat rowing is actively controlling James.
    #[must_use]
    pub fn is_rowing_active(stage_id: u16, flags: &EventFlags) -> bool {
        Self::evaluate_phase(stage_id, flags) == CampaignBoatPhase::Rowing
    }

    /// Resets per-stage boat tracking state (e.g. when leaving Stage 38).
    pub fn reset(&mut self) {
        self.hotel_pier_cam_active = false;
        self.rowing_initialized = false;
    }

    /// Evaluates `sh2pc.exe` `EvAllTime` (`0x0057e690`) hotel pier fixed camera hysteresis.
    pub fn tick_hotel_pier_camera(
        &mut self,
        stage_id: u16,
        player_pos: [f32; 3],
        flags: &EventFlags,
    ) -> Option<CameraOverrideCommand> {
        if stage_id != STAGE_LAKE_ID {
            if self.hotel_pier_cam_active {
                self.hotel_pier_cam_active = false;
                return Some(CameraOverrideCommand::Release);
            }
            return None;
        }
        if flags.get(FLAG_LAKE_CAMERA_DONE) {
            if self.hotel_pier_cam_active {
                self.hotel_pier_cam_active = false;
                return Some(CameraOverrideCommand::Release);
            }
            return None;
        }
        let dx = player_pos[0] - LAKE_EV_ALL_TIME_REF_XZ[0];
        let dz = player_pos[2] - LAKE_EV_ALL_TIME_REF_XZ[1];
        let dist_sq = dx * dx + dz * dz;
        if self.hotel_pier_cam_active {
            if dist_sq > LAKE_EV_ALL_TIME_EXIT_R2 {
                self.hotel_pier_cam_active = false;
                return Some(CameraOverrideCommand::Release);
            }
        } else if dist_sq <= LAKE_EV_ALL_TIME_ENTER_R2 {
            self.hotel_pier_cam_active = true;
            return Some(CameraOverrideCommand::Lock(EventCamSetData {
                flag: 0,
                pad: [0; 3],
                cam_pos: [
                    LAKE_EV_ALL_TIME_CAM_POS_MM[0],
                    LAKE_EV_ALL_TIME_CAM_POS_MM[1],
                    LAKE_EV_ALL_TIME_CAM_POS_MM[2],
                    1.0,
                ],
                cam_watch: [
                    LAKE_EV_ALL_TIME_CAM_TGT_MM[0],
                    LAKE_EV_ALL_TIME_CAM_TGT_MM[1],
                    LAKE_EV_ALL_TIME_CAM_TGT_MM[2],
                    1.0,
                ],
                // `sh2pc.exe` `0x0057e737`: `mov DWORD PTR ds:0x1f80fc0, 0x44830000` (`1048.0`)
                fov: 1048.0,
                roll: 0.0,
                reserve: [0.0; 2],
            }));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boat_phase_transitions_match_stage38_flags() {
        let mut flags = EventFlags::new();
        assert_eq!(
            CampaignBoatTracker::evaluate_phase(37, &flags),
            CampaignBoatPhase::Inactive
        );
        assert_eq!(
            CampaignBoatTracker::evaluate_phase(STAGE_LAKE_ID, &flags),
            CampaignBoatPhase::ParkedAtPier
        );

        flags.set(FLAG_LAKE_BOARDING_STARTED, true);
        assert_eq!(
            CampaignBoatTracker::evaluate_phase(STAGE_LAKE_ID, &flags),
            CampaignBoatPhase::Rowing
        );
        assert!(CampaignBoatTracker::is_rowing_active(STAGE_LAKE_ID, &flags));

        flags.set(FLAG_LAKE_BOARDED_BOAT, true);
        assert_eq!(
            CampaignBoatTracker::evaluate_phase(STAGE_LAKE_ID, &flags),
            CampaignBoatPhase::Rowing
        );

        flags.set(FLAG_LAKE_ARRIVED_HOTEL, true);
        assert_eq!(
            CampaignBoatTracker::evaluate_phase(STAGE_LAKE_ID, &flags),
            CampaignBoatPhase::ParkedAtHotelDock
        );
        assert!(!CampaignBoatTracker::is_rowing_active(
            STAGE_LAKE_ID,
            &flags
        ));
    }

    #[test]
    fn ev_all_time_hotel_pier_camera_hysteresis_matches_sh2pc_0057e690() {
        let mut tracker = CampaignBoatTracker::default();
        let mut flags = EventFlags::new();

        // Outside 550mm enter radius: no camera override
        assert_eq!(
            tracker.tick_hotel_pier_camera(STAGE_LAKE_ID, [-14_800.0, 0.0, -2_500.0], &flags),
            None
        );
        assert!(!tracker.hotel_pier_cam_active);

        // Inside 550mm enter radius (500mm away -> dist_sq = 250_000 <= 302_500): activates fixed camera
        let enter =
            tracker.tick_hotel_pier_camera(STAGE_LAKE_ID, [-15_000.0, 0.0, -2_500.0], &flags);
        assert!(matches!(enter, Some(CameraOverrideCommand::Lock(_))));
        assert!(tracker.hotel_pier_cam_active);

        // At 580mm (between 550mm enter and 600mm exit): stays active
        assert_eq!(
            tracker.tick_hotel_pier_camera(STAGE_LAKE_ID, [-14_920.0, 0.0, -2_500.0], &flags),
            None
        );
        assert!(tracker.hotel_pier_cam_active);

        // Beyond 600mm (650mm -> dist_sq = 422_500 > 360_000): releases camera
        let exit =
            tracker.tick_hotel_pier_camera(STAGE_LAKE_ID, [-14_850.0, 0.0, -2_500.0], &flags);
        assert_eq!(exit, Some(CameraOverrideCommand::Release));
        assert!(!tracker.hotel_pier_cam_active);

        // Flag 382 suppresses camera
        flags.set(FLAG_LAKE_CAMERA_DONE, true);
        assert_eq!(
            tracker.tick_hotel_pier_camera(STAGE_LAKE_ID, [-15_500.0, 0.0, -2_500.0], &flags),
            None
        );
    }

    #[test]
    fn boat_anim_frame_ranges_match_slus_0039a610() {
        assert_eq!(boat_anim_frame_range(Some(BoatRowMode::Both)), (0, 149));
        assert_eq!(boat_anim_frame_range(Some(BoatRowMode::Right)), (150, 299));
        assert_eq!(boat_anim_frame_range(Some(BoatRowMode::Left)), (300, 449));
        assert_eq!(boat_anim_frame_range(None), (450, 473));

        // `sh2pc.exe` `0x008cc708..0x008cc738` (`jms_stg_lake.anm` 470 frames = 20 + 3×150)
        assert_eq!(james_boat_anim_frame_range(BoatRowMode::Both), (20, 169));
        assert_eq!(james_boat_anim_frame_range(BoatRowMode::Right), (170, 319));
        assert_eq!(james_boat_anim_frame_range(BoatRowMode::Left), (320, 469));

        // Looping clip seam wraps cleanly back to `start` instead of bleeding into next clip
        assert_eq!(sample_clip_loop_frames(0, 149, 149.75, 474), (149, 0, 0.75));
        assert_eq!(
            sample_clip_loop_frames(20, 169, 149.25, 470),
            (169, 20, 0.25)
        );
        assert_eq!(
            sample_clip_loop_frames(450, 473, 23.5, 474),
            (473, 450, 0.5)
        );
    }

    #[test]
    fn boat_set_height_overrides_raw_spawn_y_for_pc_and_ps2() {
        let pier_pc = apply_boat_water_height(
            LAKE_BOAT_PIER_PARKED_POS_MM,
            crate::boat::BOAT_WATER_BASE_OFFSET_PC,
        );
        assert_eq!(pier_pc, [-5_768.15, 3_690.0, -99_725.3]);

        let pier_ps2 = apply_boat_water_height(
            LAKE_BOAT_PIER_PARKED_POS_MM,
            crate::boat::BOAT_WATER_BASE_OFFSET_PS2,
        );
        assert_eq!(pier_ps2, [-5_768.15, 3_590.0, -99_725.3]);

        let hotel_pc = apply_boat_water_height(
            LAKE_BOAT_HOTEL_PARKED_POS_MM,
            crate::boat::BOAT_WATER_BASE_OFFSET_PC,
        );
        assert_eq!(hotel_pc, [-8_915.9, 3_690.0, -19_412.7]);
    }
}

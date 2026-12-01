//! Procedural head & neck bone tracking toward nearby pickup items, doors, Maria,
//! or enemies (`SLUS_202.28` `PlayerCheckNeckAngle` `0x00108e10`, `sh2pc.exe` `FUN_005424a0`
//! / `FUN_005426b0` `0x005424a0..0x00542910`, and `Patches/TeddyBearLookFix.cpp`).
//!
//! # Ground Truth & Binary References
//! - **`PlayerCheckNeckAngle` (`SLUS_202.28` `Chacter/m3_play.c` `0x00108e10`):**
//!   - Pitch (`param_1 + 0x230`): clamped to `[-0.4, +0.5]` rad (`0xbecccccd..0x3f000000`).
//!   - Yaw (`param_1 + 0x234`): clamped to `[-0.8, +0.8]` rad (`0xbf4ccccd..0x3f4ccccd`).
//!   - Angular slew speed: `20.0` rad/s (`0x41a00000`) via `close_to_angle_target`.
//!   - Upper-spine / neck distribution (`0x250 = 0x230 * 0.2`, `0x254 = 0x234 * 0.2`):
//!     20% on the neck/chest parent bone and 80% on the cranial head bone.
//! - **`FUN_005424a0` / `FUN_005426b0` (`sh2pc.exe` `0x005424a0..0x00542910`):**
//!   - Scans object list for `kind >> 8` in `{1 (NPC/Maria), 2 (Enemy), 7 (Item/Door prop)}`,
//!     filtering items (`0x700`) to `dy in [-600.0, +1000.0]` mm and sorting by Euclidean distance.
//! - **`TeddyBearLookFix` (`Patches/TeddyBearLookFix.cpp`, `0x00542769`):**
//!   - Ignores `kind == 0x0727` (`i_bear`) once game flag `0xAA` (`170`, `Bent needle` acquired) is set.

use glam::{Quat, Vec3};
use sh2_assets::formats::anm::{mat4_inverse, mat4_mul, quat_to_matrix};

use crate::ai::creatures::EnemySpecies;
use crate::config::ActionDifficulty;
use crate::events::{
    act1_should_james_look_at_prop, Act1VanillaFixesConfig, EventFlags, ACT1_PROP_KIND_TEDDY_BEAR,
};

/// Minimum neck/head pitch in radians (`0xbecccccd` = `-0.4` rad, `PlayerCheckNeckAngle` `0x00108e10`).
pub const NECK_PITCH_MIN_RAD: f32 = -0.4;
/// Maximum neck/head pitch in radians (`0x3f000000` = `+0.5` rad, `PlayerCheckNeckAngle` `0x00108e10`).
pub const NECK_PITCH_MAX_RAD: f32 = 0.5;
/// Minimum neck/head yaw in radians (`0xbf4ccccd` = `-0.8` rad, `PlayerCheckNeckAngle` `0x00108e10`).
pub const NECK_YAW_MIN_RAD: f32 = -0.8;
/// Maximum neck/head yaw in radians (`0x3f4ccccd` = `+0.8` rad, `PlayerCheckNeckAngle` `0x00108e10`).
pub const NECK_YAW_MAX_RAD: f32 = 0.8;
/// Neck/head angular slew speed (`0x41a00000` = `20.0`, `PlayerCheckNeckAngle` `0x00108e10`).
pub const NECK_TURN_SPEED: f32 = 20.0;
/// Fraction of neck rotation applied to the upper-spine/neck bone (`0.2`, `m3_play.c:1578-1579`).
pub const NECK_UPPER_SPINE_SHARE: f32 = 0.2;
/// Remaining fraction of neck rotation applied to the cranial head bone (`0.8 = 1.0 - 0.2`).
pub const NECK_CRANIAL_SHARE: f32 = 1.0 - NECK_UPPER_SPINE_SHARE;

/// Minimum vertical delta (`-600.0` mm) relative to `player_eye_pos.y` (`*(player + 0xa4)`) for
/// `0x700` item/prop look targets (`SLUS_202.28` `shBattleCheckTargetMyArea` `0x00123b20` /
/// `sh2pc.exe` `FUN_005424a0` `0x005424a0`).
pub const LOOK_ITEM_MIN_DY_MM: f32 = -600.0;
/// Maximum vertical delta (`+1000.0` mm) relative to `player_eye_pos.y` (`*(player + 0xa4)`) for
/// `0x700` item/prop look targets (`SLUS_202.28` `shBattleCheckTargetMyArea` `0x00123b20` /
/// `sh2pc.exe` `FUN_005424a0` `0x005424a0`).
pub const LOOK_ITEM_MAX_DY_MM: f32 = 1000.0;
/// Default search-area look radius (`2000.0` mm) when `PlayerSetSearchArea` (`0x00108390`) is active.
pub const DEFAULT_LOOK_SEARCH_RADIUS_MM: f32 = 2000.0;
/// Scale factor (`500.0` mm per search-area unit) applied in `shBattleSetLookArea` (`0x00124de0`)
/// and `shBattleSetFeelArea` (`0x00124e10`, `Chacter/sh_character_status.c:566-583`).
pub const SEARCH_AREA_UNIT_MM: f32 = 500.0;
/// Maximum number of look/battle targets collected per frame (`_rest_tgt = 0x14` = `20`,
/// `SLUS_202.28` `shBattleCheckTargetChara` `0x00123f70` / `sh2pc.exe` `FUN_005426b0` `0x005426b0`).
pub const MAX_LOOK_TARGET_CANDIDATES: usize = 0x14;

/// Forward look-sphere offset table (`_1378` at `SLUS_202.28` `0x002a8c70`, `PlayerSetSearchArea`
/// `0x00108390`, `Chacter/m3_play.c:1232-1305`), indexed by `[lighting_regime][action_difficulty]`
/// and scaled by [`SEARCH_AREA_UNIT_MM`] (`500.0` mm).
///
/// Regimes: `0` = Daytime (`sh2gfw_Get_NightOrDay() == 0`), `1` = Night + Flashlight ON,
/// `2` = Night + Flashlight OFF. Columns: `0..=4` (`DAT_0122b384`: Beginner, Easy, Normal, Hard, Extra).
pub const PLAYER_LOOK_OFFSET_TABLE: [[f32; 5]; 3] = [
    [7.0, 7.0, 6.0, 4.5, 4.0],
    [5.0, 5.0, 3.8, 3.0, 2.8],
    [3.0, 3.0, 1.8, 1.5, 1.3],
];
/// Forward look-sphere radius table (`_1379` at `SLUS_202.28` `0x002a8cb0`, `PlayerSetSearchArea`
/// `0x00108390`), scaled by [`SEARCH_AREA_UNIT_MM`] (`500.0` mm).
pub const PLAYER_LOOK_RADIUS_TABLE: [[f32; 5]; 3] = [
    [7.0, 7.0, 6.0, 4.5, 4.0],
    [5.0, 5.0, 3.8, 3.0, 2.8],
    [3.0, 3.0, 1.8, 1.5, 1.3],
];
/// Near feel-sphere forward offset table (`_1380` at `SLUS_202.28` `0x002a8cf0`, `PlayerSetSearchArea`
/// `0x00108390`), scaled by [`SEARCH_AREA_UNIT_MM`] (`500.0` mm).
pub const PLAYER_FEEL_OFFSET_TABLE: [[f32; 5]; 3] = [
    [0.5, 0.5, 0.5, 0.5, 0.5],
    [0.3, 0.3, 0.3, 0.3, 0.3],
    [0.1, 0.1, 0.1, 0.1, 0.1],
];
/// Near feel-sphere radius table (`_1381` at `SLUS_202.28` `0x002a8d30`, `PlayerSetSearchArea`
/// `0x00108390`), scaled by [`SEARCH_AREA_UNIT_MM`] (`500.0` mm).
pub const PLAYER_FEEL_RADIUS_TABLE: [[f32; 5]; 3] = [
    [6.5, 6.5, 5.0, 3.0, 2.5],
    [4.5, 4.5, 3.8, 3.3, 2.8],
    [3.0, 3.0, 2.3, 2.0, 1.5],
];

/// Evaluated player look & feel search spheres (`SLUS_202.28` `PlayerSetSearchArea` `0x00108390`,
/// `shBattleSetLookArea` `0x00124de0`, `shBattleSetFeelArea` `0x00124e10`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerSearchArea {
    /// Forward look-sphere center offset along player facing in mm (`*(player + 0x174)`).
    pub look_offset_mm: f32,
    /// Forward look-sphere radius in mm (`*(player + 0x178)`).
    pub look_radius_mm: f32,
    /// Near feel-sphere center offset along player facing in mm (`*(player + 0x17c)`).
    pub feel_offset_mm: f32,
    /// Near feel-sphere radius in mm (`*(player + 0x180)`).
    pub feel_radius_mm: f32,
    /// Whether the player's vision is lit (`SCLightOnNowSwitch`, `(*(player + 4) & 0x200) != 0`:
    /// daytime or flashlight ON). When `false`, `0x700` item look targets are suppressed
    /// (`shBattleCheckTargetMyArea` `0x00123b20`, `Chacter/sh_character_status.c:115-118`).
    pub light_on: bool,
}

impl Default for PlayerSearchArea {
    fn default() -> Self {
        Self::for_state(false, true, ActionDifficulty::Normal)
    }
}

impl PlayerSearchArea {
    /// Computes exact PS2 look & feel sphere parameters for `(is_night, flashlight_on, difficulty)`
    /// (`SLUS_202.28` `PlayerSetSearchArea` `0x00108390`, `Chacter/m3_play.c:1288-1308`).
    #[must_use]
    pub const fn for_state(
        is_night: bool,
        flashlight_on: bool,
        difficulty: ActionDifficulty,
    ) -> Self {
        let regime = if !is_night {
            0
        } else if flashlight_on {
            1
        } else {
            2
        };
        let col = difficulty.to_retail_code() as usize;
        let col = if col < 5 { col } else { 4 };
        Self {
            look_offset_mm: PLAYER_LOOK_OFFSET_TABLE[regime][col] * SEARCH_AREA_UNIT_MM,
            look_radius_mm: PLAYER_LOOK_RADIUS_TABLE[regime][col] * SEARCH_AREA_UNIT_MM,
            feel_offset_mm: PLAYER_FEEL_OFFSET_TABLE[regime][col] * SEARCH_AREA_UNIT_MM,
            feel_radius_mm: PLAYER_FEEL_RADIUS_TABLE[regime][col] * SEARCH_AREA_UNIT_MM,
            light_on: !is_night || flashlight_on,
        }
    }
}

/// Returns the exact PS2 vertical eye/look-target offset (`*(chara + 0xa4) - *(chara + 0x24)`)
/// in SH2 mm (`+Y` down) for an enemy species (`SLUS_202.28` `enSetHitColumn` `0x001440c0`,
/// `Enemy/en_common.c:2260-2261,2291-2292` and per-enemy `enSetSize` `0x001426e0` calls).
#[must_use]
pub const fn enemy_look_target_y_offset_mm(species: EnemySpecies, is_downed: bool) -> f32 {
    match species {
        // `en_scu.c:99` (`0x443b8000` = `750.0` standing) / `en_scu.c:824` (`0x43480000` = `200.0` crawling)
        EnemySpecies::LyingFigure => {
            if is_downed {
                -200.0
            } else {
                -750.0
            }
        }
        // `en_mkn.c:92` (`0x443b8000` = `750.0` standing) / `en_mkn.c:112` (`0x43480000` = `200.0` downed)
        EnemySpecies::Mannequin => {
            if is_downed {
                -200.0
            } else {
                -750.0
            }
        }
        // `en_nse.c:66` (`0x443b8000` = `750.0` standing) / `en_nse.c:94` (`0x43480000` = `200.0` downed)
        EnemySpecies::Nurse => {
            if is_downed {
                -200.0
            } else {
                -750.0
            }
        }
        // `en_tyu.c:100` (`0x42c80000` = `100.0`)
        EnemySpecies::Creeper => -100.0,
        // `en_red.c:66` / `en_oni.c:75` (`0x44548000` = `850.0`)
        EnemySpecies::PyramidHead | EnemySpecies::TwinPyramidHead => -850.0,
        // `en_pap.c:106` (`0x44228000` = `650.0` standing) / `en_pap.c:88` (`0x42fa0000` = `125.0` downed)
        EnemySpecies::AbstractDaddy => {
            if is_downed {
                -125.0
            } else {
                -650.0
            }
        }
        // `en_ike.c:64,67` (`0x44160000` = `600.0`, flag `0x40` ceiling-hanging => `+600.0`)
        EnemySpecies::FleshLips => 600.0,
        // `en_arm.c:53,57` (`0x44160000` = `600.0`, flag `0x40` grate-hanging => `+600.0`)
        EnemySpecies::Mandarin => 600.0,
        // `en_edb.c:101` (`0x443b8000` = `750.0`)
        EnemySpecies::Eddie => -750.0,
        // `en_bos.c:49` (`0xc3160000` = `-150.0` -> `y - (-150.0) = y + 150.0` flying) /
        // `en_bos.c:60` (`0x437a0000` = `250.0` -> `y - 250.0` downed/floor)
        EnemySpecies::MaryBoss => {
            if is_downed {
                -250.0
            } else {
                150.0
            }
        }
        // `en_insect.c:49` (`0.0`)
        EnemySpecies::RoomInsect => 0.0,
    }
}

/// James's neck/upper-spine bone index (`lll_jms.mdl` / `hll_jms.mdl` / `hhh_jms.mdl`, `body_region.rs`).
pub const JAMES_NECK_BONE_INDEX: usize = 8;
/// James's cranial head bone index (`lll_jms.mdl` / `hll_jms.mdl` / `hhh_jms.mdl`, `CharacterHeadRigSpec::JAMES`).
pub const JAMES_HEAD_BONE_INDEX: usize = 15;
/// Maria's neck/upper-spine bone index (`lll_mar.mdl` / `hhh_mar.mdl`, `parents[9] == 6`, parent of cranial bone `9`).
pub const MARIA_NECK_BONE_INDEX: usize = 6;
/// Maria's cranial head bone index (`lll_mar.mdl` / `hhh_mar.mdl`, `CharacterHeadRigSpec::MARIA`).
pub const MARIA_HEAD_BONE_INDEX: usize = 9;

/// Classification of a candidate look target (`kind >> 8` in `sh2pc.exe` `FUN_005426b0` `0x005426b0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookTargetKind {
    /// Friendly NPC (e.g., Maria, `kind >> 8 == 1`).
    Npc,
    /// Hostile creature (`kind >> 8 == 2`, requires active/visible flag `0x400`).
    Enemy,
    /// Pickup item or interactive prop (`kind >> 8 == 7`, e.g. `0x0727` `i_bear`).
    ItemOrProp,
    /// Interactive door / passage trigger.
    Door,
}

/// Candidate world-space look target evaluated by [`select_head_look_target`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LookTargetCandidate {
    /// Target classification (`Npc`, `Enemy`, `ItemOrProp`, `Door`).
    pub kind: LookTargetKind,
    /// Raw 16-bit `kind` ID (`0x0727` for `i_bear` teddy bear in Brookhaven 2F locker room).
    pub prop_kind: i16,
    /// World-space target position in SH2 mm (`+Y` down).
    pub position: Vec3,
    /// Whether this candidate is currently the locked combat/aim target (`_DAT_003c83c4`).
    pub is_combat_target: bool,
    /// Whether this candidate is active/visible (`(flags & 0x400) != 0` for enemies).
    pub is_active: bool,
}

/// Stateful procedural head/neck look-at tracker (`PlayerCheckNeckAngle` `0x00108e10`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeadLookTracker {
    /// Current smoothed pitch (`+0x230`, radians, clamped to `[-0.4, +0.5]`).
    pub pitch_rad: f32,
    /// Current smoothed yaw (`+0x234`, radians, clamped to `[-0.8, +0.8]`).
    pub yaw_rad: f32,
    /// Previous-tick pitch for sub-frame interpolation.
    pub prev_pitch_rad: f32,
    /// Previous-tick yaw for sub-frame interpolation.
    pub prev_yaw_rad: f32,
}

impl Default for HeadLookTracker {
    fn default() -> Self {
        Self {
            pitch_rad: 0.0,
            yaw_rad: 0.0,
            prev_pitch_rad: 0.0,
            prev_yaw_rad: 0.0,
        }
    }
}

impl HeadLookTracker {
    /// Steps pitch and yaw toward `target_world_pos` (or back to `0.0` when `None` or suppressed)
    /// using `PlayerCheckNeckAngle` (`0x00108e10`) clamps and slew speed.
    pub fn step(
        &mut self,
        player_eye_pos: Vec3,
        player_yaw: f32,
        target_world_pos: Option<Vec3>,
        suppressed: bool,
        dt: f32,
    ) {
        self.prev_pitch_rad = self.pitch_rad;
        self.prev_yaw_rad = self.yaw_rad;

        let (desired_pitch, desired_yaw) = if suppressed {
            (0.0, 0.0)
        } else if let Some(target) = target_world_pos {
            compute_desired_neck_angles(player_eye_pos, player_yaw, target)
        } else {
            (0.0, 0.0)
        };

        self.pitch_rad = close_to_angle_target(
            desired_pitch,
            NECK_PITCH_MIN_RAD,
            NECK_PITCH_MAX_RAD,
            NECK_TURN_SPEED,
            self.pitch_rad,
            dt,
        );
        self.yaw_rad = close_to_angle_target(
            desired_yaw,
            NECK_YAW_MIN_RAD,
            NECK_YAW_MAX_RAD,
            NECK_TURN_SPEED,
            self.yaw_rad,
            dt,
        );
    }

    /// Applies the 20% neck / 80% head rotational split (`m3_play.c:1578-1579`) to row-major local
    /// bone matrices `locals` in-place without transposing or rotating local translation
    /// (`M_new[0..3][0..3] = R_delta * M[0..3][0..3]`, matching `shCharacterAnimePartsControl`
    /// `0x00100a40`, `Chacter/anime.c:415-429`: `sceVu0MulMatrix(param_2 + 0x10, auStack_90, param_2 + 0x10)`).
    pub fn apply_to_locals(
        &self,
        locals: &mut [[[f32; 4]; 4]],
        neck_bone: usize,
        head_bone: usize,
        alpha: f32,
    ) {
        let t = alpha.clamp(0.0, 1.0);
        let pitch = self.prev_pitch_rad + (self.pitch_rad - self.prev_pitch_rad) * t;
        let yaw = self.prev_yaw_rad + (self.yaw_rad - self.prev_yaw_rad) * t;

        if pitch.abs() < 1e-5 && yaw.abs() < 1e-5 {
            return;
        }

        apply_bone_yaw_pitch(
            locals,
            neck_bone,
            yaw * NECK_UPPER_SPINE_SHARE,
            pitch * NECK_UPPER_SPINE_SHARE,
        );
        apply_bone_yaw_pitch(
            locals,
            head_bone,
            yaw * NECK_CRANIAL_SHARE,
            pitch * NECK_CRANIAL_SHARE,
        );
    }

    /// Applies the 20% neck / 80% head rotational split (`PlayerCheckNeckAngle` `0x00108e10`,
    /// `shCharacterAnimePartsControl` `0x00100a40`) **after** `evaluate_pose_into` on evaluated
    /// model-space row-major matrices `pose_world`, propagating each bone's pivot rotation to all
    /// descendant bones in `parents` without overwriting keyframed rotations or corrupting translations.
    pub fn apply_to_pose(
        &self,
        pose_world: &mut [[[f32; 4]; 4]],
        parents: &[u8],
        neck_bone: usize,
        head_bone: usize,
        alpha: f32,
    ) {
        let t = alpha.clamp(0.0, 1.0);
        let pitch = self.prev_pitch_rad + (self.pitch_rad - self.prev_pitch_rad) * t;
        let yaw = self.prev_yaw_rad + (self.yaw_rad - self.prev_yaw_rad) * t;

        if pitch.abs() < 1e-5 && yaw.abs() < 1e-5 {
            return;
        }

        apply_pose_bone_yaw_pitch(
            pose_world,
            parents,
            neck_bone,
            yaw * NECK_UPPER_SPINE_SHARE,
            pitch * NECK_UPPER_SPINE_SHARE,
        );
        apply_pose_bone_yaw_pitch(
            pose_world,
            parents,
            head_bone,
            yaw * NECK_CRANIAL_SHARE,
            pitch * NECK_CRANIAL_SHARE,
        );
    }
}

/// Computes `(desired_pitch_rad, desired_yaw_rad)` matching `PlayerCheckNeckAngle`
/// (`0x00108e10` lines 1539-1559).
#[must_use]
pub fn compute_desired_neck_angles(
    player_eye_pos: Vec3,
    player_yaw: f32,
    target_pos: Vec3,
) -> (f32, f32) {
    let dx = target_pos.x - player_eye_pos.x;
    let dy = target_pos.y - player_eye_pos.y;
    let dz = target_pos.z - player_eye_pos.z;
    let horiz = (dx * dx + dz * dz).sqrt();

    // `shAtan2(dx, dz)` (`rot_y = 0` faces `+Z`).
    let world_yaw = dx.atan2(dz);
    let yaw = wrap_angle_pi(world_yaw - player_yaw);
    // `+Y` is down in SH2 world space: target above eye (`dy < 0`) gives positive upward pitch.
    let pitch = wrap_angle_pi(-dy.atan2(horiz));
    (pitch, yaw)
}

/// Player spatial pose and active search-area spheres for [`select_head_look_target_with_los`]
/// (`SLUS_202.28` `shBattleCheckTargetChara` `0x00123f70`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerLookContext {
    /// Player world feet position in SH2 mm (`*(player + 0x20..0x28)`).
    pub position: Vec3,
    /// Player world eye position in SH2 mm (`*(player + 0xa4)`).
    pub eye_position: Vec3,
    /// Player facing yaw in radians (`*(player + 0x34)`, `0` = `+Z`).
    pub yaw_rad: f32,
    /// Active look & feel sphere parameters (`PlayerSetSearchArea` `0x00108390`).
    pub search_area: PlayerSearchArea,
}

/// Selects the highest-priority visible look target from `candidates` using exact PS2/PC
/// forward-offset look & feel spheres (`SLUS_202.28` `PlayerSetSearchArea` `0x00108390`,
/// `shBattleCheckTargetMyArea` `0x00123b20`, `shBattleCheckTargetChara` `0x00123f70`,
/// `shBattleGetTargetChara` `0x00124660`; `sh2pc.exe` `FUN_005424a0` / `FUN_005426b0` /
/// `FUN_00542c10` + `Patches/TeddyBearLookFix.cpp` `0x00542769`).
///
/// - Look sphere center: `ctx.position.xz + forward * look_offset_mm`, `y = ctx.eye_position.y`
///   (`*(player + 0xa4)`).
/// - Feel sphere center: `ctx.position.xz + forward * feel_offset_mm`, `y = ctx.eye_position.y`.
/// - `ItemOrProp` / `Door` targets require `ctx.search_area.light_on` (`(*(player + 4) & 0x200) != 0`)
///   and `cand.position.y - ctx.eye_position.y` within `[-600.0, +1000.0]` mm.
/// - `Npc` targets (`kind >> 8 == 1`) only accept the forward look sphere (`feel` cleared).
/// - Up to [`MAX_LOOK_TARGET_CANDIDATES`] (`0x14`) accepted candidates are sorted by Euclidean
///   distance from `ctx.position` (with `is_combat_target` prioritized first per `_DAT_003c83c4`),
///   then filtered by `has_line_of_sight(ctx.eye_position, cand.position)` (`clCheckHitEyes`
///   `0x00138ea0`, `EyeRayMode::Thru`) so occluded targets behind walls/fences are skipped.
#[must_use]
pub fn select_head_look_target_with_los<F>(
    ctx: PlayerLookContext,
    candidates: &[LookTargetCandidate],
    flags: &EventFlags,
    enable_sh2ee_world_fixes: bool,
    mut has_line_of_sight: F,
) -> Option<LookTargetCandidate>
where
    F: FnMut(Vec3, Vec3) -> bool,
{
    let fixes = if enable_sh2ee_world_fixes {
        Act1VanillaFixesConfig::enhanced()
    } else {
        Act1VanillaFixesConfig::vanilla_ps2()
    };

    let (sin_y, cos_y) = ctx.yaw_rad.sin_cos();
    let look_center = Vec3::new(
        ctx.position.x + ctx.search_area.look_offset_mm * sin_y,
        ctx.eye_position.y,
        ctx.position.z + ctx.search_area.look_offset_mm * cos_y,
    );
    let feel_center = Vec3::new(
        ctx.position.x + ctx.search_area.feel_offset_mm * sin_y,
        ctx.eye_position.y,
        ctx.position.z + ctx.search_area.feel_offset_mm * cos_y,
    );
    let look_r_sq = ctx.search_area.look_radius_mm * ctx.search_area.look_radius_mm;
    let feel_r_sq = ctx.search_area.feel_radius_mm * ctx.search_area.feel_radius_mm;

    let mut accepted: [(f32, LookTargetCandidate); MAX_LOOK_TARGET_CANDIDATES] = [(
        f32::INFINITY,
        LookTargetCandidate {
            kind: LookTargetKind::ItemOrProp,
            prop_kind: 0,
            position: Vec3::ZERO,
            is_combat_target: false,
            is_active: false,
        },
    );
        MAX_LOOK_TARGET_CANDIDATES];
    let mut count = 0usize;

    for &cand in candidates {
        if count >= MAX_LOOK_TARGET_CANDIDATES {
            break;
        }
        if !cand.is_active {
            continue;
        }
        if cand.prop_kind == ACT1_PROP_KIND_TEDDY_BEAR
            && !act1_should_james_look_at_prop(cand.prop_kind, flags, fixes)
        {
            continue;
        }

        let in_look = look_center.distance_squared(cand.position) <= look_r_sq;
        let in_feel = feel_center.distance_squared(cand.position) <= feel_r_sq;

        let in_area = match cand.kind {
            LookTargetKind::Npc => in_look,
            LookTargetKind::Enemy => in_look || in_feel,
            LookTargetKind::ItemOrProp | LookTargetKind::Door => {
                if !ctx.search_area.light_on {
                    false
                } else {
                    let dy = cand.position.y - ctx.eye_position.y;
                    (LOOK_ITEM_MIN_DY_MM..=LOOK_ITEM_MAX_DY_MM).contains(&dy)
                        && (in_look || in_feel)
                }
            }
        };
        if !in_area {
            continue;
        }

        let dist_sq = cand.position.distance_squared(ctx.position);
        accepted[count] = (dist_sq, cand);
        count += 1;
    }

    let slice = &mut accepted[..count];
    slice.sort_by(|(da, ca), (db, cb)| {
        cb.is_combat_target
            .cmp(&ca.is_combat_target)
            .then_with(|| da.total_cmp(db))
    });

    slice
        .iter()
        .map(|&(_, cand)| cand)
        .find(|&cand| has_line_of_sight(ctx.eye_position, cand.position))
}

/// Convenience wrapper over [`select_head_look_target_with_los`] with a symmetric `max_radius_mm`
/// search sphere and unconstrained line of sight (for unit tests and callers without a collision
/// world).
#[must_use]
pub fn select_head_look_target(
    player_pos: Vec3,
    candidates: &[LookTargetCandidate],
    max_radius_mm: f32,
    flags: &EventFlags,
    enable_sh2ee_world_fixes: bool,
) -> Option<LookTargetCandidate> {
    let ctx = PlayerLookContext {
        position: player_pos,
        eye_position: player_pos,
        yaw_rad: 0.0,
        search_area: PlayerSearchArea {
            look_offset_mm: 0.0,
            look_radius_mm: max_radius_mm,
            feel_offset_mm: 0.0,
            feel_radius_mm: max_radius_mm,
            light_on: true,
        },
    };
    select_head_look_target_with_los(ctx, candidates, flags, enable_sh2ee_world_fixes, |_, _| {
        true
    })
}

fn close_to_angle_target(
    target: f32,
    min_rad: f32,
    max_rad: f32,
    speed: f32,
    current: f32,
    dt: f32,
) -> f32 {
    let clamped_target = target.clamp(min_rad, max_rad);
    let step = speed * dt.max(0.0);
    let diff = wrap_angle_pi(clamped_target - current);
    if diff.abs() <= step {
        clamped_target
    } else {
        (current + diff.signum() * step).clamp(min_rad, max_rad)
    }
}

fn wrap_angle_pi(mut a: f32) -> f32 {
    while a > std::f32::consts::PI {
        a -= std::f32::consts::TAU;
    }
    while a < -std::f32::consts::PI {
        a += std::f32::consts::TAU;
    }
    a
}

/// Pre-multiplies a row-major 3x3 rotation `rot_3x3` into the upper-left 3x3 block of `mat`
/// (`M_new[0..3][0..3] = rot_3x3 * M[0..3][0..3]`), preserving translation `M[0..3][3]` verbatim
/// (`SLUS_202.28` `shCharacterAnimePartsControl` `0x00100a40`, `Chacter/anime.c:415-429`:
/// `sceVu0MulMatrix(param_2 + 0x10, auStack_90, param_2 + 0x10)`).
///
/// Pre-multiplication applies the rotation in model space rather than bone-local space (in retail
/// `lll_jms.mdl` / `hhh_jms.mdl` bones 8 & 15 and `lll_mar.mdl` bones 6 & 9, bone-local axes are
/// rotated 90 degrees around Z relative to model space).
#[inline]
fn compose_row_major_rot3(mat: &mut [[f32; 4]; 4], rot_3x3: [[f32; 3]; 3]) {
    let orig = *mat;
    for r in 0..3 {
        for c in 0..3 {
            mat[r][c] = rot_3x3[r][0] * orig[0][c]
                + rot_3x3[r][1] * orig[1][c]
                + rot_3x3[r][2] * orig[2][c];
        }
    }
}

#[inline]
fn is_descendant_of(mut idx: usize, ancestor: usize, parents: &[u8]) -> bool {
    let mut depth = 0usize;
    while idx < parents.len() && depth < parents.len() {
        let p = parents[idx];
        if p == 255 {
            return false;
        }
        let p_usize = p as usize;
        if p_usize == ancestor {
            return true;
        }
        idx = p_usize;
        depth += 1;
    }
    false
}

fn apply_bone_yaw_pitch(locals: &mut [[[f32; 4]; 4]], bone: usize, yaw: f32, pitch: f32) {
    let Some(slot) = locals.get_mut(bone) else {
        return;
    };
    let rot_delta = Quat::from_euler(glam::EulerRot::YXZ, yaw, pitch, 0.0);
    let rot_3x3 = quat_to_matrix(rot_delta.to_array());
    compose_row_major_rot3(slot, rot_3x3);
}

fn apply_pose_bone_yaw_pitch(
    pose_world: &mut [[[f32; 4]; 4]],
    parents: &[u8],
    bone: usize,
    yaw: f32,
    pitch: f32,
) {
    if bone >= pose_world.len() {
        return;
    }
    let w_old = pose_world[bone];
    let mut w_new = w_old;
    let rot_delta = Quat::from_euler(glam::EulerRot::YXZ, yaw, pitch, 0.0);
    let rot_3x3 = quat_to_matrix(rot_delta.to_array());
    compose_row_major_rot3(&mut w_new, rot_3x3);

    let pivot_xform = mat4_mul(w_new, mat4_inverse(w_old));
    pose_world[bone] = w_new;

    for (idx, slot) in pose_world.iter_mut().enumerate() {
        if idx != bone && is_descendant_of(idx, bone, parents) {
            *slot = mat4_mul(pivot_xform, *slot);
        }
    }
}

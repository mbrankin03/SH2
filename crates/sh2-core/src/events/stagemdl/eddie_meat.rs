//! Stage 37 (`stg_eddie_boss`, `ps193`) animated hanging meat carcasses (`0x0421`, `b_nik.mdl` +
//! `data/chr/item/b_nik.anm`).
//!
//! Verified 1:1 against:
//! - `SLUS_202.28`: `ObjectNIKFunction` (`0x00221c50`, `Chacter/m3_nik.c:1-113`),
//!   `nik_anim` (`0x00397020`, clips `8301`/`8302`/`8303`), `_921` clip-index table (`0x0034c490`),
//!   `_920` initial frame-offset table (`0x0034c470`), `enNIKInitData` (`0x0014dd40`),
//!   `enNIKCtrlMain` (`0x0014ddd0`, `Enemy/en_edb.c:2360-2444`), and `nik_pos_data` (`0x002a9d50`).
//! - Retail PC `sh2pc.exe`: `ObjectNIKFunction` (`0x00555560`), `nik_anim` (`0x006f5598`),
//!   `ACT2_EDDIE_BOSS_MODEL_LIST` (`0x008ccda0`, 11 entries of kind `0x0421` at `y = -2000 mm`),
//!   and `FUN_005435c0` (`0x005435c0`, hit SFX `0x4720`).

use crate::ai::creatures::eddie::tables::{HangingMeatPendulum, NIK_MEAT_POSITIONS_MM};
use crate::campaign::room_name::room_name_for_stage_pos;
use crate::campaign::{npc_anim_clip_for_id, CampaignNpcKind, NpcAnimClip};

use super::types::*;
use super::StageModelManager;

/// Model kind ID for Stage 37 (`ps193`) hanging meat carcasses (`sh2pc.exe` `0x0088a910`,
/// `data/chr/item/b_nik.mdl`, `ACT2_EDDIE_BOSS_MODEL_LIST` `0x008ccda0`).
pub const MODEL_KIND_EDDIE_HANGING_MEAT: u16 = 0x0421;
/// Number of hanging meat carcasses in `ps193` (`ACT2_EDDIE_BOSS_MODEL_LIST`, indices `0..11`).
pub const EDDIE_MEAT_COUNT: usize = 11;
/// Relative `.anm` path under `data/` for Stage 37 hanging meat sway (`data/chr/item/b_nik.anm`,
/// 52,576 bytes on disk, `SLUS_202.28` `nik_anim` `0x00397020` / `sh2pc.exe` `0x006f5598`).
pub const EDDIE_MEAT_ANM_REL_PATH: &str = "chr/item/b_nik.anm";
/// Camera XZ proximity distance below which an individual hanging meat carcass is hidden so it
/// does not block the camera lens (`300.0` mm, `enNIKCtrlMain` `SLUS_202.28` `0x0014ddd0`,
/// `Enemy/en_edb.c:2430`).
pub const EDDIE_MEAT_CAMERA_HIDE_DIST_MM: f32 = 300.0;

/// Per-carcass `nik_anim` animation ID (`8301` = `0x206d`, `8302` = `0x206e`, `8303` = `0x206f`)
/// mapped 1:1 from `_921` (`SLUS_202.28` `0x0034c490` / `sh2pc.exe` `0x0055557d`:
/// `[2, 1, 2, 0, 0, 0, 2, 0, 0, 2, 1]`).
pub const EDDIE_MEAT_CLIP_IDS: [u16; EDDIE_MEAT_COUNT] = [
    8303, 8302, 8303, 8301, 8301, 8301, 8303, 8301, 8301, 8303, 8302,
];

/// Per-carcass initial `.anm` frame offset applied on spawn so all 11 carcasses sway out of phase
/// (`SLUS_202.28` `_920` `0x0034c470` / `sh2pc.exe` `0x00555594`).
pub const EDDIE_MEAT_START_FRAME_OFFSETS: [u16; EDDIE_MEAT_COUNT] =
    [52, 19, 0, 99, 23, 7, 71, 10, 55, 0, 27];

/// Exact `(position_mm, base_rotation_rad)` placements for the 11 `0x0421` carcasses in `ps193`
/// (`ACT2_EDDIE_BOSS_MODEL_LIST`, `sh2pc.exe` `0x008ccda0`).
#[allow(clippy::approx_constant)]
pub const EDDIE_MEAT_PLACEMENTS: [([f32; 3], [f32; 3]); EDDIE_MEAT_COUNT] = [
    (
        [138_900.0, -2_000.0, -97_760.61],
        [3.141_593, -0.378_405, -3.141_593],
    ),
    ([140_200.0, -2_000.0, -97_561.61], [0.0, -0.442, 0.0]),
    (
        [141_500.0, -2_000.0, -96_916.05],
        [3.141_592, 0.534_405, -3.141_592],
    ),
    (
        [138_900.0, -2_000.0, -98_986.56],
        [3.141_592, 0.389_594, -3.141_592],
    ),
    ([141_500.0, -2_000.0, -98_202.31], [0.0, 1.073_996, 0.0]),
    ([138_900.0, -2_000.0, -100_236.04], [0.0, -1.549_19, 0.0]),
    ([140_200.0, -2_000.0, -99_800.35], [0.0, 0.850_809, 0.0]),
    ([141_500.0, -2_000.0, -101_270.47], [0.0, -0.809_19, 0.0]),
    (
        [138_900.0, -2_000.0, -102_965.664],
        [3.141_592, 0.357_592, -3.141_592],
    ),
    ([140_200.0, -2_000.0, -102_423.51], [0.0, 0.404, 0.0]),
    (
        [141_500.0, -2_000.0, -102_587.93],
        [3.141_593, -1.325_595, -3.141_593],
    ),
];

/// Constructs the default array of 11 [`HangingMeatPendulum`] instances initialized at
/// [`NIK_MEAT_POSITIONS_MM`] (`SLUS_202.28` `nik_pos_data` `0x002a9d80`).
#[must_use]
pub fn default_eddie_meats() -> [HangingMeatPendulum; EDDIE_MEAT_COUNT] {
    std::array::from_fn(|i| HangingMeatPendulum::new(NIK_MEAT_POSITIONS_MM[i]))
}

/// Resolves the 1:1 `shAnimeInfo` clip for Stage 37 hanging meat carcasses (`b_nik.anm`,
/// `SLUS_202.28` `nik_anim` `0x00397020` / `sh2pc.exe` `0x006f5598`, stride 12 bytes):
/// - `8301` (`0x206d`): frames `0..=145` (`len=146`), `speed_q12 = 2048` (`15.0` fps), looping
/// - `8302` (`0x206e`): frames `146..=345` (`len=200`), `speed_q12 = 2048` (`15.0` fps), looping
/// - `8303` (`0x206f`): frames `346..=495` (`len=150`), `speed_q12 = 2048` (`15.0` fps), looping
#[must_use]
pub const fn eddie_meat_anim_clip(anim_id: u16) -> Option<NpcAnimClip> {
    match anim_id {
        8301 => Some(NpcAnimClip {
            start_frame: 0,
            end_frame: 145,
            fps: 15.0,
            looping: true,
        }),
        8302 => Some(NpcAnimClip {
            start_frame: 146,
            end_frame: 345,
            fps: 15.0,
            looping: true,
        }),
        8303 => Some(NpcAnimClip {
            start_frame: 346,
            end_frame: 495,
            fps: 15.0,
            looping: true,
        }),
        _ => None,
    }
}

/// Unified `shAnimeInfo` clip lookup for any skeletally animated [`StageModelInstance`]
/// (Stage 37 `0x0421` `b_nik.anm` via [`eddie_meat_anim_clip`], or NPC stage models such as
/// Stage 20 Maria Resting `0x0106` via [`npc_anim_clip_for_id`]).
#[must_use]
pub fn stage_model_anim_clip(model_kind_id: u16, anim_id: u16) -> Option<NpcAnimClip> {
    if model_kind_id == MODEL_KIND_EDDIE_HANGING_MEAT {
        return eddie_meat_anim_clip(anim_id);
    }
    let npc_kind = CampaignNpcKind::from_chara_kind(model_kind_id)?;
    Some(npc_anim_clip_for_id(npc_kind, anim_id))
}

/// Advances Stage 37 (`stg_eddie_boss`) hanging meat carcasses (`0x0421`, `b_nik.mdl` + `b_nik.anm`,
/// `enNIKCtrlMain` `0x0014ddd0` & `ObjectNIKFunction` `0x00221c50` / `sh2pc.exe` `0x00555560`).
///
/// Only emits the 11 carcasses when `input.room_id` is `None`, `Some(0)`, or matches the `ps193`
/// room (`ConnectCharaWorkAdminIn` `0x001cb8c0:422`), preventing `ps193` carcasses from spawning
/// while the player is in Room 1 (`ps189`).
pub(super) fn tick_stage37_eddie_boss(
    mgr: &mut StageModelManager,
    input: &StageModelTickInput<'_>,
    dt: f32,
    out: &mut StageModelTickOutput,
) {
    let room_filter = input.room_id.filter(|&r| r != 0);
    for (i, &(base_pos, base_rot)) in EDDIE_MEAT_PLACEMENTS.iter().enumerate() {
        if let Some(target_room) = room_filter {
            if room_name_for_stage_pos(37, base_pos) != target_room {
                continue;
            }
        }

        // Advance `enNIKCtrlMain` (`0x0014ddd0:2398-2422`) hitback spring-damper pendulum and
        // compose local pitch/roll onto the carcass's base placement rotation.
        mgr.eddie_meats[i].update(dt);
        let (pend_pitch_x, pend_roll_z) = mgr.eddie_meats[i].local_pitch_roll(base_rot[1]);
        let rotation_rad = [
            base_rot[0] + pend_pitch_x,
            base_rot[1],
            base_rot[2] + pend_roll_z,
        ];

        // `enNIKCtrlMain` (`0x0014ddd0`, `Enemy/en_edb.c:2427-2437`): hide carcass if camera XZ
        // distance is strictly `< 300.0 mm`.
        let visible = input.camera_pos_mm.is_none_or(|cam| {
            let dx = cam[0] - base_pos[0];
            let dz = cam[2] - base_pos[2];
            dx.hypot(dz) >= EDDIE_MEAT_CAMERA_HIDE_DIST_MM
        });

        out.instances.push(StageModelInstance {
            kind: StageModelKind::EddieHangingMeat,
            instance_id: i as u8,
            model_kind_id: MODEL_KIND_EDDIE_HANGING_MEAT,
            asset_rel_path: StageModelKind::EddieHangingMeat.asset_rel_path(),
            anm_rel_path: StageModelKind::EddieHangingMeat.anm_rel_path(),
            visible,
            position_mm: base_pos,
            rotation_rad,
            anim_id: Some(EDDIE_MEAT_CLIP_IDS[i]),
            anim_start_frame_offset: EDDIE_MEAT_START_FRAME_OFFSETS[i],
            bone_overrides: Vec::new(),
        });
    }
}

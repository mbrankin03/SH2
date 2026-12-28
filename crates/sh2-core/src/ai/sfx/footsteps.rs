//! Per-species animation-frame footstep, fall-land, hand-step, spear-spin, reload, and death
//! SFX dispatch matching `SLUS_202.28` `Enemy/en_*.c` and retail PC `sh2pc.exe`.

use glam::Vec3;

use super::water::{en_check_water, SE_ENEMY_WATER_STEP};
use super::{EnemySfxEvent, EnemySoundState};
use crate::ai::active_enemy::ActiveEnemy;
use crate::ai::creatures::anim::{
    AbstractDaddyAnimClips, EddieBossAnimClips, LyingFigureAnimClips, MandarinAnimClips,
    MannequinAnimClips, NurseAnimClips, PyramidHeadAnimClips, TwinPyramidHeadAnimClips,
};
use crate::ai::creatures::eddie::EdbState;
use crate::ai::creatures::mannequin::MknState;
use crate::ai::creatures::twin_pyramid_head::OniState;
use crate::ai::sway::sh_rand_f32;

/// `enMKNAnimeExec` (`SLUS_202.28` `0x00157010` / `sh2pc.exe` `0x004c14b0`): dry step SE.
pub const SE_MKN_STEP: u32 = 0x30d4;
/// `enMKNCtrlWaitFall` / `WaitJump` (`SLUS_202.28` `0x00154010:559-562,661-664`): stage 2/3 landings.
pub const SE_MKN_FALL_LAND_STAGE2: u32 = 0x9d23;
pub const SE_MKN_FALL_LAND_STAGE3: u32 = 0x9d2e;
/// `enSCUAnimeExec` (`SLUS_202.28` `0x001642f0` / `sh2pc.exe` `0x004c40b0`): dry step SE.
pub const SE_SCU_STEP: u32 = 0x2ef3;
/// `enNSEAnimeExec` (`SLUS_202.28` `0x00159850` / `sh2pc.exe` `0x004ba110`): dry step SE.
pub const SE_NSE_STEP: u32 = 0x2f44;
/// `enPAPAnimeExec` (`SLUS_202.28` `0x0015cf20` / `sh2pc.exe` `0x004b66a0`): dry step SE.
pub const SE_PAP_STEP: u32 = 0x477c;
/// `enARMAnimeExec` (`SLUS_202.28` `0x0023a820` / `sh2pc.exe` `0x004acf40`): grate vs solid hand step (`0.8`).
pub const SE_ARM_STEP_GRATE: u32 = 0x2fda;
pub const SE_ARM_STEP_SOLID: u32 = 0x2fdb;
pub const SE_ARM_STEP_VOLUME: f32 = 0.8;
/// `enREDAnimeExec` (`SLUS_202.28` `0x0015fcf0` / `sh2pc.exe` `0x004bee60`): stairwell, dry step base, clang.
pub const SE_RED_STAIRWELL_STEP: u32 = 0x3e94;
pub const SE_RED_STEP_BASE: u32 = 0x3ee4;
pub const SE_RED_KNIFE_CLANG: u32 = 0x3eeb;
/// `enONIAnimeExec` (`SLUS_202.28` `0x0022bac0` / `sh2pc.exe` `0x004bbf50`): dry step (2D `0.8` retail PC) & spear spin.
pub const SE_ONI_STEP: u32 = 0x3ef1;
pub const SE_ONI_STEP_2D_VOL_PC: f32 = 0.8;
pub const SE_ONI_SPEAR_SPIN: u32 = 0x3eed;
/// `enEDBAnimeExec` (`SLUS_202.28` `0x0014d1d0` / `sh2pc.exe` `0x004b1dc0`): step, reload (`0.5`), death stops/call.
pub const SE_EDB_STEP: u32 = 0x4718;
pub const SE_EDB_RELOAD: u32 = 0x471a;
pub const SE_EDB_RELOAD_VOLUME: f32 = 0.5;
pub const SE_EDB_DEATH_STOP_IDS: [u32; 4] = [0x471b, 0x471c, 0x471d, 0x471e];
pub const SE_EDB_DEATH: u32 = 0x471f;

/// Frame/transform snapshot passed into [`step_enemy_footsteps_and_actions`].
pub(super) struct FootstepCtx<'a> {
    pub stage_id: u16,
    pub pos: Vec3,
    pub dist_to_player: f32,
    pub is_3d_prio: bool,
    pub clip_start: u32,
    pub prev_clip_frame: Option<u32>,
    pub curr_clip_frame: u32,
    pub prev_clip_finished: bool,
    pub curr_clip_finished: bool,
    pub playback_rate: f32,
    pub world_bone_matrices: &'a [glam::Mat4],
    pub collision: Option<&'a crate::collision::CollisionWorld>,
}

/// Forward frame-crossing test matching `en*AnimeExec`: `prev < target && curr >= target`,
/// accounting for looping wrap-around (`curr < prev`).
#[inline]
pub(super) fn crossed_frame_fwd(prev: u32, curr: u32, target: u32) -> bool {
    if curr >= prev {
        prev < target && curr >= target
    } else {
        prev < target || curr >= target
    }
}

/// Reverse frame-crossing test matching `en*AnimeExec` (`speed < 0`): `prev > target && curr <= target`,
/// accounting for looping wrap-around (`curr > prev`).
#[inline]
pub(super) fn crossed_frame_rev(prev: u32, curr: u32, target: u32) -> bool {
    if curr <= prev {
        prev > target && curr <= target
    } else {
        prev > target || curr <= target
    }
}

#[inline]
fn crossed_any_pair(
    prev: Option<u32>,
    curr: u32,
    playback_rate: f32,
    fwd: &[u32],
    rev: &[u32],
) -> bool {
    let Some(prev) = prev else {
        return false;
    };
    if playback_rate > 0.0 {
        fwd.iter().any(|&t| crossed_frame_fwd(prev, curr, t))
    } else if playback_rate < 0.0 {
        rev.iter().any(|&t| crossed_frame_rev(prev, curr, t))
    } else {
        false
    }
}

/// Evaluates dry vs `enCheckWater` (`0x00141ed0` / `0x004a5dc0`) footstep emission.
#[inline]
fn emit_water_or_dry_step(
    stage_id: u16,
    pos: Vec3,
    dry_se: u32,
    dry_vol_2d: f32,
    is_3d_prio: bool,
    out: &mut Vec<EnemySfxEvent>,
) {
    if en_check_water(stage_id, pos) {
        out.push(EnemySfxEvent::call(
            SE_ENEMY_WATER_STEP,
            pos.to_array(),
            1.0,
            false,
        ));
    } else {
        let vol = if is_3d_prio { 1.0 } else { dry_vol_2d };
        out.push(EnemySfxEvent::call(dry_se, pos.to_array(), vol, is_3d_prio));
    }
}

/// Emits Eddie's one-shot death sound sequence (`enEDBCtrlDamage` `SLUS 0x0014b9e0` /
/// `sh2pc 0x004b1970`): stops hit-vocal bank `0x471b..=0x471e` and calls `0x471f` @ `1.0`.
pub(super) fn emit_eddie_death_once(
    sound: &mut EnemySoundState,
    pos_arr: [f32; 3],
    out: &mut Vec<EnemySfxEvent>,
) {
    if sound.edb_death_sfx_fired {
        return;
    }
    sound.edb_death_sfx_fired = true;
    for se_id in SE_EDB_DEATH_STOP_IDS {
        out.push(EnemySfxEvent::stop(se_id));
    }
    out.push(EnemySfxEvent::call(SE_EDB_DEATH, pos_arr, 1.0, false));
}

pub(super) fn step_enemy_footsteps_and_actions(
    controller: &ActiveEnemy,
    sound: &mut EnemySoundState,
    ctx: &FootstepCtx,
    rng_state: &mut u32,
    out: &mut Vec<EnemySfxEvent>,
) {
    let pos_arr = ctx.pos.to_array();
    match controller {
        ActiveEnemy::Mannequin(mkn) => {
            // `enMKNCtrlWaitFall` / `WaitJump` (`0x00154010:559-562,661-664`): `sub_state 1 -> 2`.
            if matches!(mkn.state, MknState::Fall | MknState::Fall2)
                && sound.mkn_prev_sub_state == 1
                && mkn.sub_state == 2
                && !sound.mkn_fall_land_sfx_fired
            {
                sound.mkn_fall_land_sfx_fired = true;
                if ctx.stage_id == 3 {
                    out.push(EnemySfxEvent::call(
                        SE_MKN_FALL_LAND_STAGE3,
                        pos_arr,
                        1.0,
                        true,
                    ));
                } else if ctx.stage_id == 2 {
                    out.push(EnemySfxEvent::call(
                        SE_MKN_FALL_LAND_STAGE2,
                        pos_arr,
                        1.0,
                        true,
                    ));
                }
            }
            sound.mkn_prev_sub_state = mkn.sub_state;

            // `enMKNAnimeExec` (`0x00157010` / `0x004c14b0`): fwd `[2, 17]`, rev `[12, 28]`.
            if ctx.clip_start == MannequinAnimClips::WALK.start_frame
                && crossed_any_pair(
                    ctx.prev_clip_frame,
                    ctx.curr_clip_frame,
                    ctx.playback_rate,
                    &[2, 17],
                    &[12, 28],
                )
            {
                emit_water_or_dry_step(
                    ctx.stage_id,
                    ctx.pos,
                    SE_MKN_STEP,
                    1.0,
                    ctx.is_3d_prio,
                    out,
                );
            }
        }
        ActiveEnemy::LyingFigure(_) => {
            // `enSCUAnimeExec` (`0x001642f0` / `0x004c40b0`): fwd `[2, 18]`, rev `[1, 16]`.
            if ctx.clip_start == LyingFigureAnimClips::WALK.start_frame
                && crossed_any_pair(
                    ctx.prev_clip_frame,
                    ctx.curr_clip_frame,
                    ctx.playback_rate,
                    &[2, 18],
                    &[1, 16],
                )
            {
                emit_water_or_dry_step(
                    ctx.stage_id,
                    ctx.pos,
                    SE_SCU_STEP,
                    1.0,
                    ctx.is_3d_prio,
                    out,
                );
            }
        }
        ActiveEnemy::Nurse(_) => {
            // `enNSEAnimeExec` (`0x00159850` / `0x004ba110`): fwd `[1, 18]`, rev `[15, 32]`.
            if ctx.clip_start == NurseAnimClips::TWITCH_WALK.start_frame
                && crossed_any_pair(
                    ctx.prev_clip_frame,
                    ctx.curr_clip_frame,
                    ctx.playback_rate,
                    &[1, 18],
                    &[15, 32],
                )
            {
                emit_water_or_dry_step(
                    ctx.stage_id,
                    ctx.pos,
                    SE_NSE_STEP,
                    1.0,
                    ctx.is_3d_prio,
                    out,
                );
            }
        }
        ActiveEnemy::AbstractDaddy(_) => {
            // `enPAPAnimeExec` (`0x0015cf20` / `0x004b66a0`): fwd `[2, 16]`, rev `[9, 23]`.
            if ctx.clip_start == AbstractDaddyAnimClips::WALK.start_frame
                && crossed_any_pair(
                    ctx.prev_clip_frame,
                    ctx.curr_clip_frame,
                    ctx.playback_rate,
                    &[2, 16],
                    &[9, 23],
                )
            {
                emit_water_or_dry_step(
                    ctx.stage_id,
                    ctx.pos,
                    SE_PAP_STEP,
                    1.0,
                    ctx.is_3d_prio,
                    out,
                );
            }
        }
        ActiveEnemy::Mandarin(arm) => {
            // `enARMAnimeExec` (`0x0023a820` / `0x004acf40`): slots `2..=5` end-of-step hand thud.
            // Hand position matches `enARMGetHandPos` (`0x0023aa10`: bone `0xb + (active_hand ^ 1)`
            // transformed by `[550.0, 0.0, 0.0, 1.0]`, fallback lateral `±550 mm`); grating check
            // matches `enCheckFloor` (`0x00145b00`: `raw_material & 0x0f` in `{9, 11}` -> `2`).
            let is_hand_step_clip = ctx.clip_start == MandarinAnimClips::CRAWL.start_frame
                || ctx.clip_start == MandarinAnimClips::CRAWL_RIGHT.start_frame
                || ctx.clip_start == MandarinAnimClips::TENTACLE_STRIKE.start_frame
                || ctx.clip_start == MandarinAnimClips::TENTACLE_STRIKE_RIGHT.start_frame;
            if is_hand_step_clip && ctx.curr_clip_finished && !ctx.prev_clip_finished {
                let emit_now = if ctx.dist_to_player < 5000.0 {
                    true
                } else {
                    sound.mandarin_step_skip = sound.mandarin_step_skip.saturating_add(1);
                    sound.mandarin_step_skip > 3
                };
                if emit_now {
                    sound.mandarin_step_skip = 0;
                    let hand_idx = usize::from(arm.active_hand.unwrap_or(0) ^ 1);
                    let bone_idx = 0x0b + hand_idx;
                    let hand_world = if let Some(m) = ctx.world_bone_matrices.get(bone_idx) {
                        let p = m.transform_point3(Vec3::new(550.0, 0.0, 0.0));
                        Vec3::new(p.x, ctx.pos.y, p.z)
                    } else {
                        let sign = if hand_idx == 0 { 1.0 } else { -1.0 };
                        let (sy, cy) = arm.yaw.sin_cos();
                        Vec3::new(
                            ctx.pos.x + cy * 550.0 * sign,
                            ctx.pos.y,
                            ctx.pos.z - sy * 550.0 * sign,
                        )
                    };
                    let is_grate = ctx.collision.is_some_and(|w| {
                        w.sample_floor_surface(
                            hand_world.x,
                            hand_world.z,
                            hand_world.y,
                            1000.0,
                            2000.0,
                        )
                        .is_some_and(|h| matches!(h.raw_material & 0x0f, 9 | 11))
                    });
                    let se_id = if is_grate {
                        SE_ARM_STEP_GRATE
                    } else {
                        SE_ARM_STEP_SOLID
                    };
                    out.push(EnemySfxEvent::call(
                        se_id,
                        hand_world.to_array(),
                        SE_ARM_STEP_VOLUME,
                        false,
                    ));
                }
            }
        }
        ActiveEnemy::PyramidHead(red) => {
            // `enREDAnimeExec` (`0x0015fcf0` / `0x004bee60`): walk frame `2` (`0x12c0 / 0x960`).
            if ctx.clip_start == PyramidHeadAnimClips::WALK.start_frame
                && crossed_any_pair(
                    ctx.prev_clip_frame,
                    ctx.curr_clip_frame,
                    ctx.playback_rate,
                    &[2],
                    &[2],
                )
            {
                // `enREDAnimeExec` (`SLUS_202.28` `0x0015fcf0:1300-1301`: `*(char*)(work+5) == 2`
                // and `*(float*)(chara+0x28) > -1600.0`; `sh2pc.exe` `0x004beed8..0x004bef01`:
                // `BYTE PTR [esi+0x4] == 2`, `fld [ecx+0x24]`, `fcomp ds:0x6ba624 = -1600.0`).
                // `work+5 == 2` is set by `enREDInitData` (`en_red.c:85-88`) for `sub_type == 6`
                // (`is_boss_encounter`). Both binaries literally test `pos.z` (`chara+0x28` PS2 /
                // `+0x24` PC, vs `pos.y` at PC `+0x20` in `enCheckWater` `0x004a5e48`) — preserved
                // verbatim as Team Silent's exact check, skipping `enCheckWater` when matched.
                if red.is_boss_encounter && ctx.pos.z > -1600.0 {
                    out.push(EnemySfxEvent::call(
                        SE_RED_STAIRWELL_STEP,
                        pos_arr,
                        1.0,
                        false,
                    ));
                } else if en_check_water(ctx.stage_id, ctx.pos) {
                    out.push(EnemySfxEvent::call(
                        SE_ENEMY_WATER_STEP,
                        pos_arr,
                        1.0,
                        false,
                    ));
                }
                if ctx.dist_to_player > 5000.0 {
                    let v = (sh_rand_f32(rng_state) * 3.0) as u32;
                    out.push(EnemySfxEvent::call(
                        SE_RED_STEP_BASE + v * 2,
                        pos_arr,
                        1.0,
                        true,
                    ));
                } else {
                    let v = (sh_rand_f32(rng_state) * 6.0) as u32;
                    out.push(EnemySfxEvent::call(
                        SE_RED_STEP_BASE + v,
                        pos_arr,
                        1.0,
                        false,
                    ));
                }
            }
            if ctx.clip_start != PyramidHeadAnimClips::KNIFE_SWING.start_frame
                && ctx.clip_start != PyramidHeadAnimClips::OVERHEAD_EXECUTION.start_frame
            {
                sound.red_clang_fired = false;
            }
        }
        ActiveEnemy::TwinPyramidHead(oni) => {
            // `enONIAnimeExec` (`0x0022bac0` / `0x004bbf50`): walk fwd `[22, 44]`, rev `[18, 40]`.
            if ctx.clip_start == TwinPyramidHeadAnimClips::WALK.start_frame
                && crossed_any_pair(
                    ctx.prev_clip_frame,
                    ctx.curr_clip_frame,
                    ctx.playback_rate,
                    &[22, 44],
                    &[18, 40],
                )
            {
                emit_water_or_dry_step(
                    ctx.stage_id,
                    ctx.pos,
                    SE_ONI_STEP,
                    SE_ONI_STEP_2D_VOL_PC,
                    ctx.is_3d_prio,
                    out,
                );
            }
            // Retail PC `sh2pc.exe` `0x004bc03d` (`LAB_004bc03d`): spear spin slot `4` frames `5`, `20`.
            if matches!(oni.state, OniState::Attack | OniState::BothAttack)
                && ctx.clip_start == TwinPyramidHeadAnimClips::SPIN_LOOP.start_frame
                && crossed_any_pair(
                    ctx.prev_clip_frame,
                    ctx.curr_clip_frame,
                    ctx.playback_rate,
                    &[5, 20],
                    &[],
                )
            {
                out.push(EnemySfxEvent::call(SE_ONI_SPEAR_SPIN, pos_arr, 1.0, false));
            }
        }
        ActiveEnemy::Eddie(edb) => {
            if edb.state == EdbState::Dead {
                emit_eddie_death_once(sound, pos_arr, out);
                return;
            }
            // `enEDBAnimeExec` (`0x0014d1d0` / `0x004b1dc0`): walk/run steps & reload shells.
            if ctx.clip_start == EddieBossAnimClips::WALK.start_frame {
                if crossed_any_pair(
                    ctx.prev_clip_frame,
                    ctx.curr_clip_frame,
                    ctx.playback_rate,
                    &[7, 19],
                    &[5, 17],
                ) {
                    out.push(EnemySfxEvent::call(
                        SE_EDB_STEP,
                        pos_arr,
                        1.0,
                        ctx.is_3d_prio,
                    ));
                }
            } else if ctx.clip_start == EddieBossAnimClips::RUN.start_frame {
                if crossed_any_pair(
                    ctx.prev_clip_frame,
                    ctx.curr_clip_frame,
                    ctx.playback_rate,
                    &[8, 20],
                    &[3, 15],
                ) {
                    out.push(EnemySfxEvent::call(
                        SE_EDB_STEP,
                        pos_arr,
                        1.0,
                        ctx.is_3d_prio,
                    ));
                }
            } else if ctx.clip_start == EddieBossAnimClips::RELOAD_TURN.start_frame {
                if sound.eddie_reload_count < 6
                    && crossed_any_pair(
                        ctx.prev_clip_frame,
                        ctx.curr_clip_frame,
                        ctx.playback_rate,
                        &[21, 27, 33, 39, 45, 51],
                        &[],
                    )
                {
                    sound.eddie_reload_count += 1;
                    out.push(EnemySfxEvent::call(
                        SE_EDB_RELOAD,
                        pos_arr,
                        SE_EDB_RELOAD_VOLUME,
                        false,
                    ));
                }
            } else {
                sound.eddie_reload_count = 0;
            }
        }
        _ => {}
    }
}

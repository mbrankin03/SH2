//! Ambient, idle/life, signs, scuttle, crawl, vocal, and Room Insects loop SFX across all 12
//! retail species (`SLUS_202.28` `Enemy/en_*.c` & retail PC `sh2pc.exe`).

use glam::Vec3;

use super::water::{en_check_water, SE_ENEMY_WATER_STEP};
use super::{EnemySfxEvent, EnemySoundState};
use crate::ai::active_enemy::ActiveEnemy;
use crate::ai::creatures::flesh_lips::IkeState;
use crate::ai::creatures::insects::InsectState;
use crate::ai::creatures::lying_figure::ScuState;
use crate::ai::creatures::mannequin::MknState;
use crate::ai::creatures::nurse::NseState;
use crate::ai::creatures::pyramid_head::RedState;
use crate::ai::creatures::twin_pyramid_head::OniState;
use crate::ai::sway::{sh_rand_f32, sh_rand_step, sh_sway1f};

/// `enMKNSoundLife` (`0x001576d0` / `sh2pc 0x004c18a0`): idle/life groan base (`0x30d9..=0x30dc`).
pub const SE_MKN_LIFE_BASE: u32 = 0x30d9;
/// `enTYUSoundMove` (`0x00167d70` / `sh2pc 0x004adfd0`): scuttle base (`0x2fa8..=0x2faf`), retail PC vols.
pub const SE_TYU_SCUTTLE_BASE: u32 = 0x2fa8;
pub const SE_TYU_SCUTTLE_2D_VOL_PC: f32 = 0.1;
pub const SE_TYU_SCUTTLE_3D_VOL_PC: f32 = 0.2;
/// `enSCUSoundLife` (`0x00164de0`) & `enSCUSoundCrawl` (`0x00164ed0` / `sh2pc 0x004c4870`).
pub const SE_SCU_LIFE_BASE: u32 = 0x2ee1;
pub const SE_SCU_CRAWL_BASE: u32 = 0x2ee9;
pub const SE_SCU_CRAWL_WATER_VOL_PC: f32 = 0.3;
/// `enNSESoundSigns` / `Voice` / `AttackVoice` (`0x00159f20..0x0015a000` / `sh2pc 0x004ba110`).
pub const SE_NSE_SIGNS_BASE: u32 = 0x2f47;
pub const SE_NSE_SIGNS_VOL: f32 = 0.6;
pub const SE_NSE_VOICE_BASE: u32 = 0x2f4d;
pub const SE_NSE_VOICE_VOL: f32 = 0.7;
pub const SE_NSE_ATTACK_VOICE_BASE: u32 = 0x2f4b;
/// `enPAPSoundSigns` (`0x0015d360` / `sh2pc 0x004b66a0`).
pub const SE_PAP_SIGNS_BASE: u32 = 0x4781;
pub const SE_PAP_SIGNS_VOL: f32 = 0.4;
/// `enARMSoundSigns` (`0x0023ac10` / `sh2pc 0x004acf40`).
pub const SE_ARM_SIGNS_BASE: u32 = 0x2fe2;
/// `enREDSoundLife` (`0x001602d0`) & `enONISoundLife` (`0x0022bf50`).
pub const SE_RED_ONI_LIFE_BASE: u32 = 0x3ef6;
/// `enIKESoundSigns` (`0x00153360`), `Swing` (`0x00153310`), and choke (`en_ike.c:667` / `0x004b9a85`).
pub const SE_IKE_CHOKE_BASE: u32 = 0x4848;
pub const SE_IKE_SWING_BASE: u32 = 0x484c;
pub const SE_IKE_SIGNS_BASE: u32 = 0x4850;
/// `enBOSSoundSigns` (`0x001412d0` / `sh2pc 0x004b4a70`) & Phase 2 (`sh2pc 0x004b4b00`).
pub const SE_BOS_SIGNS_BASE: u32 = 0x49ae;
pub const SE_BOS_SIGNS_VOL: f32 = 0.4;
pub const SE_BOS_PHASE2: u32 = 0x4277;
pub const SE_BOS_PHASE2_VOL: f32 = 0.9;
/// `en_insect.c` (`0x0027d640..0x0027d8a0` / `sh2pc 0x004abf3e..0x004ac2b0`): swarm buzz (`1.0` retail PC).
pub const SE_INSECT_BUZZ: u32 = 0x49b2;

/// Picks a non-repeating random integer in `0..count` matching `do { ... } while (v == last)`.
#[inline]
fn next_non_repeating(
    rng_state: &mut u32,
    last: &mut i8,
    count: u32,
    shift: u32,
    mask: u32,
) -> u32 {
    if count <= 1 {
        *last = 0;
        return 0;
    }
    let mut v = if mask != 0 {
        (sh_rand_step(rng_state) >> shift) & mask
    } else {
        (sh_rand_step(rng_state) >> shift) % count
    };
    if v as i8 == *last {
        v = (v + 1) % count;
    }
    *last = v as i8;
    v
}

#[inline]
fn next_non_repeating_f32(rng_state: &mut u32, last: &mut i8, count: u32) -> u32 {
    if count <= 1 {
        *last = 0;
        return 0;
    }
    let mut v = (sh_rand_f32(rng_state) * (count as f32)) as u32;
    if v >= count {
        v = count - 1;
    }
    if v as i8 == *last {
        v = (v + 1) % count;
    }
    *last = v as i8;
    v
}

/// Shared `en*SoundLife` (`300`-tick gate + `dt * 0.2` chance when not standing idle).
#[allow(clippy::too_many_arguments)]
#[inline]
fn step_sound_life(
    sound: &mut EnemySoundState,
    is_stand_state: bool,
    base_se: u32,
    count: u32,
    pos_arr: [f32; 3],
    rng_state: &mut u32,
    dt: f32,
    out: &mut Vec<EnemySfxEvent>,
) {
    if sound.life_ticks < 300 {
        sound.life_ticks += 1;
        return;
    }
    if !is_stand_state && sh_rand_f32(rng_state) >= dt * 0.2 {
        return;
    }
    let mut v = (sh_rand_f32(rng_state) * (count as f32)) as u32;
    if v >= count {
        v = count - 1;
    }
    out.push(EnemySfxEvent::call(base_se + v, pos_arr, 1.0, false));
    sound.life_ticks = 0;
}

#[allow(clippy::too_many_arguments)]
pub(super) fn step_enemy_ambient_and_vocals(
    controller: &ActiveEnemy,
    sound: &mut EnemySoundState,
    stage_id: u16,
    pos: Vec3,
    is_3d_prio: bool,
    is_dead: bool,
    is_grappling: bool,
    special_room_mute: bool,
    is_insect_sound_owner: bool,
    rng_state: &mut u32,
    dt: f32,
    out: &mut Vec<EnemySfxEvent>,
) {
    let pos_arr = pos.to_array();
    let df = dt * 60.0;

    match controller {
        ActiveEnemy::Mannequin(mkn) if !is_dead => {
            if !matches!(mkn.state, MknState::Stay | MknState::Event | MknState::Down) {
                let is_stand_slot2 = mkn.anim.current_clip().start_frame
                    == crate::ai::creatures::anim::MannequinAnimClips::STAY.start_frame;
                step_sound_life(
                    sound,
                    is_stand_slot2,
                    SE_MKN_LIFE_BASE,
                    4,
                    pos_arr,
                    rng_state,
                    dt,
                    out,
                );
            }
        }
        ActiveEnemy::Creeper(tyu) if !is_dead => {
            // `enTYUSoundMove` (`SLUS 0x00167d70` / `sh2pc 0x004adfd0`):
            // 20-tick timer (`enCalcTimer(0x14)`). Retail PC uses `0.1` 2D and `0.2` 3D with
            // `fadd st(0), st` (`rand * 2.0` -> `0x2fa8..=0x2fa9`) for the `0x1000` branch and
            // `(DAT_01f7cdec & 2) == 0` gate on the non-`0x1000` branch (`0x2fa8..=0x2faf`).
            sound.signs_timer_ticks -= df;
            if sound.signs_timer_ticks <= 0.0 && tyu.stats.health > 0.0 {
                sound.signs_timer_ticks = 20.0;
                if is_3d_prio {
                    let v = next_non_repeating_f32(rng_state, &mut sound.last_variant, 2);
                    let se = SE_TYU_SCUTTLE_BASE + v;
                    out.push(EnemySfxEvent::call(
                        se,
                        pos_arr,
                        SE_TYU_SCUTTLE_2D_VOL_PC,
                        false,
                    ));
                    out.push(EnemySfxEvent::call(
                        se,
                        pos_arr,
                        SE_TYU_SCUTTLE_3D_VOL_PC,
                        true,
                    ));
                } else {
                    let v = next_non_repeating_f32(rng_state, &mut sound.last_variant, 8);
                    if !special_room_mute {
                        out.push(EnemySfxEvent::call(
                            SE_TYU_SCUTTLE_BASE + v,
                            pos_arr,
                            SE_TYU_SCUTTLE_2D_VOL_PC,
                            false,
                        ));
                    }
                }
            }
        }
        ActiveEnemy::LyingFigure(scu) if !is_dead => {
            if scu.state == ScuState::Crawl {
                // `enSCUSoundCrawl` (`SLUS 0x00164ed0` / `sh2pc 0x004c4870`).
                sound.signs_timer_ticks -= df;
                if sound.signs_timer_ticks <= 0.0 {
                    sound.signs_timer_ticks = 20.0;
                    if en_check_water(stage_id, pos) {
                        out.push(EnemySfxEvent::call(
                            SE_ENEMY_WATER_STEP,
                            pos_arr,
                            SE_SCU_CRAWL_WATER_VOL_PC,
                            false,
                        ));
                    } else if is_3d_prio {
                        let c = (sh_rand_f32(rng_state) * 8.0) as u32;
                        // `sh2pc.exe` `0x004c4921..0x004c492f` passes `se_id = 0` to
                        // `enSoundCall3D(1.0, 0x0, pos)` for `c >= 6`, which is a silent no-op.
                        if c < 6 {
                            out.push(EnemySfxEvent::call(
                                SE_SCU_CRAWL_BASE + c,
                                pos_arr,
                                1.0,
                                false,
                            ));
                        }
                    } else {
                        let c = ((sh_rand_f32(rng_state) * 6.0) as u32).min(5);
                        out.push(EnemySfxEvent::call(
                            SE_SCU_CRAWL_BASE + c,
                            pos_arr,
                            1.0,
                            false,
                        ));
                    }
                }
            } else if scu.state != ScuState::Down {
                let is_stand = scu.anim.current_clip().start_frame
                    == crate::ai::creatures::anim::LyingFigureAnimClips::STAND.start_frame;
                step_sound_life(
                    sound,
                    is_stand,
                    SE_SCU_LIFE_BASE,
                    8,
                    pos_arr,
                    rng_state,
                    dt,
                    out,
                );
            }
        }
        ActiveEnemy::Nurse(nse) if !is_dead => {
            let st_id = nse.state as u8;
            if sound.prev_state_id != Some(st_id) {
                // `enNSECtrlAttack` (`SLUS 0x001583a0:524`): `enNSESoundAttackVoice` on attack entry.
                if nse.state == NseState::Attack {
                    let v = ((sh_rand_f32(rng_state) * 6.0) as u32).min(5);
                    out.push(EnemySfxEvent::call(
                        SE_NSE_ATTACK_VOICE_BASE + v,
                        pos_arr,
                        1.0,
                        false,
                    ));
                }
                sound.prev_state_id = Some(st_id);
            }
            // `enNSECtrlWander` (`SLUS 0x00157a00:260-262`): `0.002` chance per frame while patrolling.
            if nse.state == crate::ai::creatures::nurse::NseState::Wander
                && nse.sub_state == 1
                && sh_rand_f32(rng_state) < 0.002
            {
                let v = ((sh_rand_f32(rng_state) * 4.0) as u32).min(3);
                out.push(EnemySfxEvent::call(
                    SE_NSE_VOICE_BASE + v,
                    pos_arr,
                    SE_NSE_VOICE_VOL,
                    false,
                ));
            }
            if nse.state != NseState::Down {
                sound.signs_timer_ticks -= df;
                if sound.signs_timer_ticks <= 0.0 {
                    sound.signs_timer_ticks = 60.0;
                    let v = next_non_repeating(rng_state, &mut sound.last_variant, 4, 20, 3);
                    out.push(EnemySfxEvent::call(
                        SE_NSE_SIGNS_BASE + v,
                        pos_arr,
                        SE_NSE_SIGNS_VOL,
                        false,
                    ));
                }
            }
        }
        ActiveEnemy::AbstractDaddy(_) if !is_dead => {
            sound.signs_timer_ticks -= df;
            if sound.signs_timer_ticks <= 0.0 {
                sound.signs_timer_ticks = 120.0;
                let v = next_non_repeating(rng_state, &mut sound.last_variant, 8, 20, 7);
                out.push(EnemySfxEvent::call(
                    SE_PAP_SIGNS_BASE + v,
                    pos_arr,
                    SE_PAP_SIGNS_VOL,
                    false,
                ));
            }
        }
        ActiveEnemy::Mandarin(_) if !is_dead => {
            sound.signs_timer_ticks -= df;
            if sound.signs_timer_ticks <= 0.0 {
                sound.signs_timer_ticks = 60.0;
                let v = next_non_repeating(rng_state, &mut sound.last_variant, 4, 20, 3);
                out.push(EnemySfxEvent::call(
                    SE_ARM_SIGNS_BASE + v,
                    pos_arr,
                    1.0,
                    false,
                ));
            }
        }
        ActiveEnemy::PyramidHead(red) if !is_dead => {
            step_sound_life(
                sound,
                red.state == RedState::Stand,
                SE_RED_ONI_LIFE_BASE,
                2,
                pos_arr,
                rng_state,
                dt,
                out,
            );
        }
        ActiveEnemy::TwinPyramidHead(oni) if !is_dead => {
            step_sound_life(
                sound,
                oni.state == OniState::Wait,
                SE_RED_ONI_LIFE_BASE,
                2,
                pos_arr,
                rng_state,
                dt,
                out,
            );
        }
        ActiveEnemy::FleshLips(ike) if !is_dead => {
            let st_id = ike.state as u8;
            if sound.prev_state_id != Some(st_id) {
                // `enIKECtrlSwing` (`SLUS 0x001511b0` / `en_ike.c:586,597`): `enIKESoundSwing`.
                if ike.state == IkeState::Swing {
                    let v = (sh_rand_step(rng_state) >> 20) & 3;
                    out.push(EnemySfxEvent::call(
                        SE_IKE_SWING_BASE + v,
                        pos_arr,
                        1.0,
                        false,
                    ));
                }
                sound.prev_state_id = Some(st_id);
            }
            if is_grappling {
                sound.choke_timer_ticks -= df;
                if sound.choke_timer_ticks <= 0.0 {
                    sound.choke_timer_ticks = 120.0;
                    let v = (sh_rand_step(rng_state) >> 10) & 1;
                    out.push(EnemySfxEvent::call(
                        SE_IKE_CHOKE_BASE + v,
                        pos_arr,
                        1.0,
                        false,
                    ));
                }
            }
            sound.signs_timer_ticks -= df;
            if sound.signs_timer_ticks <= 0.0 {
                sound.signs_timer_ticks = 60.0;
                let v = next_non_repeating(rng_state, &mut sound.last_variant, 6, 20, 0);
                out.push(EnemySfxEvent::call(
                    SE_IKE_SIGNS_BASE + v,
                    pos_arr,
                    1.0,
                    false,
                ));
            }
        }
        ActiveEnemy::MaryBoss(bos) if !is_dead => {
            sound.signs_timer_ticks -= df;
            if sound.signs_timer_ticks <= 0.0 {
                if bos.is_phase2_floor {
                    // Retail PC `sh2pc.exe` `FUN_004b4b00` (`0x004b4b00`):
                    // `timer = enCalcTimer(0xf0) + (i32)shSway1f(-enCalcTimer(0x5a), 1.0)`.
                    let sway = sh_sway1f(rng_state, -90.0, 1.0);
                    sound.signs_timer_ticks = (240.0 + sway).max(1.0);
                    out.push(EnemySfxEvent::call(
                        SE_BOS_PHASE2,
                        pos_arr,
                        SE_BOS_PHASE2_VOL,
                        false,
                    ));
                } else {
                    // `enBOSSoundSigns` (`SLUS 0x001412d0` / `sh2pc 0x004b4a70`).
                    sound.signs_timer_ticks = 60.0;
                    let v = next_non_repeating(rng_state, &mut sound.last_variant, 4, 20, 3);
                    out.push(EnemySfxEvent::call(
                        SE_BOS_SIGNS_BASE + v,
                        pos_arr,
                        SE_BOS_SIGNS_VOL,
                        v == 0,
                    ));
                }
            }
        }
        ActiveEnemy::RoomInsect(ins) if is_insect_sound_owner => {
            // `en_insect.c` (`0x0027d640..0x0027d8a0` / `sh2pc 0x004abf3e..0x004ac2b0`).
            if ins.despawn_all {
                if sound.ins_loop_active {
                    sound.ins_loop_active = false;
                    out.push(EnemySfxEvent::stop(SE_INSECT_BUZZ));
                }
                sound.ins_last_state = Some(ins.state);
                return;
            }
            match ins.state {
                InsectState::Approach => {
                    if sound.ins_last_state != Some(InsectState::Approach) && !sound.ins_loop_active
                    {
                        sound.ins_loop_active = true;
                        out.push(EnemySfxEvent::call(SE_INSECT_BUZZ, pos_arr, 1.0, true));
                    }
                }
                InsectState::Attack | InsectState::Escape => {
                    if !sound.ins_loop_active {
                        sound.ins_loop_active = true;
                        out.push(EnemySfxEvent::call(SE_INSECT_BUZZ, pos_arr, 1.0, true));
                    } else {
                        out.push(EnemySfxEvent::pos_change(SE_INSECT_BUZZ, pos_arr, 1.0));
                    }
                }
                _ => {
                    if sound.ins_loop_active {
                        sound.ins_loop_active = false;
                        out.push(EnemySfxEvent::stop(SE_INSECT_BUZZ));
                    }
                }
            }
            sound.ins_last_state = Some(ins.state);
        }
        _ => {}
    }
}

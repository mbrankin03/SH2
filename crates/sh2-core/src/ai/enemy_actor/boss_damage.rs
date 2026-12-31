//! Authentic 1:1 PS2/PC boss damage dispatch (`en{RED,IKE,PAP,EDB,ONI,BOS}SetDamage` /
//! `en{IKE,PAP}CtrlDamage` / `enBOSCheckDamage`).
//!
//! Routed directly from [`EnemyActor::receive_hit_with_overflow_and_rng`] and
//! [`EnemyActor::receive_hyper_spray_hit`] so boss controllers are never bypassed by generic
//! regular-enemy damage logic.

use super::*;
use crate::ai::creatures::pyramid_head::RED_SLOW_TIME_TICKS;

/// Try applying a player weapon hit to a boss via its authentic 1:1 PS2/PC damage handler.
///
/// Returns `Some(twin_overflow)` when handled by a boss controller, or `None` to fall through
/// to regular-enemy damage (`LyingFigure`, `Mannequin`, `Nurse`, `Creeper`, `Mandarin`, `RoomInsect`).
pub(super) fn try_receive_boss_hit(
    actor: &mut EnemyActor,
    atk: &AttackSpec,
    attack_dir_xz: [f32; 2],
    difficulty: DifficultyLevel,
    knockdown_roll: f32,
) -> Option<Option<(u32, f32)>> {
    let species = actor.species();
    if !matches!(
        species,
        EnemySpecies::PyramidHead
            | EnemySpecies::FleshLips
            | EnemySpecies::AbstractDaddy
            | EnemySpecies::Eddie
            | EnemySpecies::TwinPyramidHead
            | EnemySpecies::MaryBoss
    ) {
        return None;
    }

    let proto_atk = normalize_attack_id_for_reaction(atk.id);
    let rel_angle = relative_hit_angle_rad(attack_dir_xz, actor.yaw());
    let was_downed = actor.is_downed();
    let is_grappling = actor.is_grappling_player;

    // Early invulnerability guards verified 1:1 against `en*SetDamage` / `en*CtrlDamage`:
    match &actor.controller {
        ActiveEnemy::PyramidHead(e)
            if e.is_event_actor
                || e.is_hugging_player
                || is_grappling
                || e.state == RedState::Leave
                || e.battle_end_complete =>
        {
            return Some(None);
        }
        ActiveEnemy::FleshLips(e)
            if e.is_hugging_player
                || is_grappling
                || matches!(
                    e.state,
                    IkeState::Wait | IkeState::Dead | IkeState::TakePlayer
                ) =>
        {
            return Some(None);
        }
        ActiveEnemy::AbstractDaddy(e)
            if e.is_event_actor
                || e.is_hugging_player
                || is_grappling
                || matches!(e.state, PapState::LastMove | PapState::Dying)
                || (e.state == PapState::Down && e.sub_state == 2) =>
        {
            return Some(None);
        }
        ActiveEnemy::Eddie(e) if e.state == EdbState::Dead || e.room1_escaped_event => {
            return Some(None);
        }
        ActiveEnemy::TwinPyramidHead(e)
            if e.is_event_actor || matches!(e.state, OniState::Suicide | OniState::Dead) =>
        {
            return Some(None);
        }
        ActiveEnemy::MaryBoss(e)
            if e.is_hugging_player
                || is_grappling
                || (e.state == BosState::Dead && !e.is_phase2_floor)
                || (e.is_phase2_floor && e.sub_state >= 1) =>
        {
            return Some(None);
        }
        _ => {}
    }

    // Phase 2 Mary (`enBOSCtrlDead` `SLUS 0x00140820` / `sh2pc 0x004b4ca0`):
    // Any single hit triggers the 120-tick fadeout -> `flag(508)` ending transition.
    if let ActiveEnemy::MaryBoss(e) = &mut actor.controller {
        if e.is_phase2_floor {
            e.receive_hit(atk.ap, proto_atk, false, 0);
            if atk.ap > 0.0 {
                actor.pending_player_hit_applied = true;
                actor.record_hit_snapshot(atk.id, attack_dir_xz);
            }
            return Some(None);
        }
    }

    let Some(scaled_ap) =
        actor
            .stats_mut()
            .check_damage(species, atk.id as u16, atk.ap, was_downed, None)
    else {
        return Some(None);
    };

    // `shBattleGetResult` (`SLUS_202.28` `0x001233a0:1671`): any accepted hit with `fStack_8 > 0.0`
    // dispatches `shBattleSetSoundDamage` (`0x001207c0`) / `sh2pc.exe` `FUN_005435c0` (`0x005435c0`),
    // even when non-boss Pyramid Head only drains endurance (`enREDSetDamage` `0x0015f480`).
    if scaled_ap > 0.0 {
        actor.pending_player_hit_applied = true;
        actor.record_hit_snapshot(atk.id, attack_dir_xz);
    }

    let regular_down_secs = actor.down_time_seconds(difficulty);
    let mut reset_attack_work = false;

    let result = match &mut actor.controller {
        // `enREDSetDamage` (`SLUS 0x0015f480` / `sh2pc 0x004bf270`):
        // Never applies `enSetHitBack` or flinch; non-boss drains endurance only; boss drains HP
        // and enters `Leave` when HP <= 0 (letting an active `Attack` swing finish first per `en_red.c:648-651`).
        // IMPORTANT (`SH2-408`): never reset `attack_work` mid-swing while `RedState::Attack`
        // continues so Great Knife swept blade tracking (`prev_weapon_tip`) stays intact.
        ActiveEnemy::PyramidHead(e) => {
            if e.is_boss_encounter {
                e.stats.reduce_hp(scaled_ap);
            } else {
                e.stats.endurance = (e.stats.endurance - scaled_ap).max(0.0);
            }
            if proto_atk == 0x0e {
                e.stats.endurance = 0.0;
            }
            e.slow_timer_ticks = RED_SLOW_TIME_TICKS[difficulty.as_index()];
            if e.is_boss_encounter && e.stats.health <= 0.0 && e.state != RedState::Attack {
                e.state = RedState::Leave;
                e.sub_state = 0;
                e.active_attack_id = None;
                reset_attack_work = true;
            }
            Some(None)
        }

        // `enIKECtrlDamage` (`SLUS 0x00152670`):
        // Routes directly into `FleshLipsController::receive_hit`, applies halved hitback (`* 0.5`),
        // and plays directional flinch clip when entering `IkeState::Damage`.
        ActiveEnemy::FleshLips(e) => {
            e.receive_hit(scaled_ap, proto_atk, false);
            if atk.sp > 0.0 && !matches!(proto_atk, 0x12 | 0x17 | 0x18) {
                e.stats.set_hit_back(attack_dir_xz, atk.sp * 0.5);
            }
            let entered_damage = e.state == IkeState::Damage;
            let entered_dead = e.state == IkeState::Dead;
            if entered_damage || entered_dead || e.state == IkeState::Kick {
                reset_attack_work = true;
            }
            if entered_damage {
                actor.apply_reaction_clip(EnemyReactionKind::Flinch, atk.id, rel_angle);
            } else if entered_dead {
                // `enIKECtrlDead` (`0x001528d0`) glides to edge in `sub 1|2` using `GLIDE_ADVANCE`
                // before playing `FALL_DEATH` in `sub 3|4`.
                actor.fallback_anim.sync_flesh_lips(e);
            }
            Some(None)
        }

        // `enPAPCtrlDamage` (`SLUS 0x0015b640` / `sh2pc 0x004b78f0`) & `enPAPCtrlRush`
        // (`0x0015ae80` / `sh2pc 0x004b7390`):
        // Light hits (`1 | 2`) during Rush deal `0.4×` damage without interrupting Rush until
        // lethal or the 8th hit (`rush_hit_count >= 8` at `sh2pc 0x004b7411..0x004b7417`).
        // Boss `PapState::Down` uses `0.0` floor timer (`en_pap.c:914-915` / `sh2pc 0x004b7be0`).
        ActiveEnemy::AbstractDaddy(e) => {
            e.last_damage_kind = proto_atk;
            if e.state == PapState::Rush && matches!(proto_atk, 1 | 2) {
                e.stats.reduce_hp(scaled_ap * 0.4);
                e.rush_hit_count = e.rush_hit_count.saturating_add(1);
                if e.stats.health > 0.0
                    && e.rush_hit_count
                        < crate::ai::creatures::abstract_daddy::PAP_RUSH_ARMOR_BREAK_HITS_PC
                {
                    return Some(None);
                }
            } else {
                e.stats.reduce_hp(scaled_ap);
            }
            reset_attack_work = true;
            if atk.sp > 0.0 && !matches!(proto_atk, 0x12 | 0x17 | 0x18) {
                e.stats.set_hit_back(attack_dir_xz, atk.sp);
            } else {
                e.stats.hitback_speed = 0.0;
            }
            let hp_depleted = e.stats.health <= 0.0;
            let knockdown = !hp_depleted && e.stats.should_knockdown(knockdown_roll);
            e.sub_state = 0;
            e.anim_finished = false;
            e.active_attack_id = None;
            if hp_depleted {
                e.stats.health = 0.0;
                e.stats.endurance = 0.0;
                e.stats.down_timer = 0.0;
                e.state = if e.is_boss {
                    PapState::LastMove
                } else {
                    PapState::Dying
                };
                actor.apply_reaction_clip(EnemyReactionKind::KnockdownFall, atk.id, rel_angle);
            } else if knockdown {
                e.stats.down_timer = if e.is_boss {
                    // `enPAPCtrlDown` (`SLUS 0x0015baf0:914-915` / `sh2pc 0x004b7be0:2745-2746`):
                    // Labyrinth Boss passes `0` to `enSetTimer` (stands back up immediately after falling).
                    0.0
                } else {
                    regular_down_secs
                };
                e.state = PapState::Down;
                actor.apply_reaction_clip(EnemyReactionKind::KnockdownFall, atk.id, rel_angle);
            } else {
                // `enPAPCtrlDamage` (`SLUS_202.28` `0x0015b640`, `en_pap.c:795`: `work + 0x50` /
                // `sh2pc.exe` `FUN_004b78f0` `0x004b78f0`, `sh2pc_004b0000.c:2641`: `work + 0x54`,
                // `+0x04` PC offset shift): exits flinch when `*(int *)(work + 0x14) == -1 && hitback_speed == 0.0`.
                e.state = PapState::Damage;
                e.sub_state = 1;
                let clip = actor.apply_reaction_clip(EnemyReactionKind::Flinch, atk.id, rel_angle);
                actor.stats_mut().flinch_timer = clip.duration_seconds();
            }
            Some(None)
        }

        // `enEDBSetDamage` (`SLUS 0x0014cc60` / `sh2pc 0x004b0c60`):
        // Routes directly into `EddieController::receive_hit` (aiming/punching super-armor,
        // `afford` decrement, Room 1 `Escape2` flee vs Room 2 `Dead`).
        ActiveEnemy::Eddie(e) => {
            let prev_state = e.state;
            e.receive_hit(scaled_ap, proto_atk, false, 0, difficulty);
            if atk.sp > 0.0 && !matches!(proto_atk, 0x12 | 0x17 | 0x18) {
                e.stats.set_hit_back(attack_dir_xz, atk.sp);
            } else {
                e.stats.hitback_speed = 0.0;
            }
            if e.state == EdbState::Damage {
                e.active_attack_id = None;
                reset_attack_work = true;
                let reaction = if e.stats.health <= 0.0 && e.phase == 1 {
                    EnemyReactionKind::Death
                } else {
                    EnemyReactionKind::Flinch
                };
                actor.apply_reaction_clip(reaction, atk.id, rel_angle);
            } else if e.state != prev_state {
                e.active_attack_id = None;
                reset_attack_work = true;
            }
            Some(None)
        }

        // `enONISetDamage` (`SLUS 0x0022b370` / `sh2pc 0x004bc8b0`):
        // Routes directly into `TwinPyramidHeadController::receive_hit`. Never applies hitback
        // and never forces `OniState::Dead` on HP <= 0 (so `enONICtrlDamage` transitions both twins
        // into `OniState::Suicide`).
        ActiveEnemy::TwinPyramidHead(t) => {
            let twin_id = t.id;
            let overflow = t.receive_hit(scaled_ap, proto_atk, false, 0, difficulty);
            if t.state == OniState::Damage {
                t.active_attack_id = None;
                reset_attack_work = true;
                actor.apply_reaction_clip(EnemyReactionKind::Flinch, atk.id, rel_angle);
            }
            Some((overflow > 0.0).then_some((twin_id, overflow)))
        }

        // `enBOSCheckDamage` (`SLUS 0x00140bc0` / `sh2pc 0x004b4d90`):
        // Routes directly into `MaryBossController::receive_hit` (PC 2×/5× weapon multipliers,
        // `Distance -> Approach` / `Attack -> Distance` interrupts, Phase 1 death).
        ActiveEnemy::MaryBoss(e) => {
            let prev_state = e.state;
            e.receive_hit(scaled_ap, proto_atk, false, 0);
            if e.state == BosState::Dead {
                e.active_attack_id = None;
                reset_attack_work = true;
                actor.apply_reaction_clip(EnemyReactionKind::Death, atk.id, rel_angle);
            } else if !matches!(proto_atk, 1 | 2) || prev_state == BosState::Approach {
                if e.state != prev_state {
                    reset_attack_work = true;
                }
                // `sh2pc 0x004b4d90`: play slot 8 (`5807`) damage flinch on qualifying hits.
                actor.apply_reaction_clip(EnemyReactionKind::Flinch, atk.id, rel_angle);
            }
            Some(None)
        }

        _ => None,
    };

    if reset_attack_work {
        actor.attack_work.init();
        actor.maria_attack_work.init();
    }
    result
}

/// Try applying a Hyper Spray aerosol hit to a boss via its authentic 1:1 PS2/PC handler.
///
/// Returns `Some(hit_applied)` when handled, or `None` to fall through to regular enemies.
pub(super) fn try_receive_boss_hyper_spray(
    actor: &mut EnemyActor,
    atk: &AttackSpec,
    color: HyperSprayColor,
    difficulty: DifficultyLevel,
) -> Option<bool> {
    let species = actor.species();
    if !matches!(
        species,
        EnemySpecies::PyramidHead
            | EnemySpecies::FleshLips
            | EnemySpecies::AbstractDaddy
            | EnemySpecies::Eddie
            | EnemySpecies::TwinPyramidHead
            | EnemySpecies::MaryBoss
    ) {
        return None;
    }

    // `enGetSprayPower` (`SLUS_202.28` `0x00142e00`) / `sh2pc.exe` `FUN_004a67b0` (`0x004a67b0`):
    // Green (`2`), Purple (`-1`), White (`0`), Yellow (`1` remapped to `0`).
    let spray_power: i8 = match color {
        HyperSprayColor::Green => 2,
        HyperSprayColor::Purple => -1,
        HyperSprayColor::White | HyperSprayColor::Yellow => 0,
    };
    let proto_atk = normalize_attack_id_for_reaction(atk.id);
    let was_downed = actor.is_downed();

    // Phase 2 Mary finishing spray triggers ending immediately.
    if let ActiveEnemy::MaryBoss(e) = &mut actor.controller {
        if e.is_phase2_floor && e.sub_state == 0 {
            e.receive_hit(atk.ap, proto_atk, true, spray_power);
            return Some(true);
        }
    }
    if actor.is_dead() {
        return Some(false);
    }

    let Some(scaled_ap) =
        actor
            .stats_mut()
            .check_damage(species, atk.id as u16, atk.ap, was_downed, Some(color))
    else {
        return Some(false);
    };

    actor.attack_work.init();
    actor.maria_attack_work.init();

    match &mut actor.controller {
        // `enIKECtrlDamage` (`SLUS 0x00152670` L840-846): any Hyper Spray hit kills Flesh Lips.
        ActiveEnemy::FleshLips(e) => {
            if e.is_hugging_player || actor.is_grappling_player {
                return Some(false);
            }
            e.receive_hit(scaled_ap, proto_atk, true);
            Some(true)
        }
        // `enPAPInitData` (`en_pap.c:98,104`): regular Hotel Abstract Daddies are NOT bosses and
        // are instant-killed by lethal Hyper Spray; Labyrinth Boss enters `Confuse`.
        ActiveEnemy::AbstractDaddy(e) => {
            if e.is_event_actor || e.is_hugging_player || actor.is_grappling_player {
                return Some(false);
            }
            if !e.is_boss && color.is_lethal_to_regular_enemies() {
                e.stats.health = 0.0;
                e.stats.endurance = 0.0;
                e.state = PapState::Dying;
                e.sub_state = 0;
                e.active_attack_id = None;
            } else {
                e.stats.reduce_hp(scaled_ap);
                if e.stats.health <= 0.0 {
                    e.state = if e.is_boss {
                        PapState::LastMove
                    } else {
                        PapState::Dying
                    };
                    e.sub_state = 0;
                    e.active_attack_id = None;
                } else {
                    e.state = PapState::Confuse;
                    e.sub_state = 0;
                    e.active_attack_id = None;
                }
            }
            Some(true)
        }
        // `sh2pc.exe` `FUN_004b0c60` (`0x004b0c60`, `0x004b0c81..0x004b0cd5`) /
        // `SLUS_202.28` `enEDBSetDamage` (`0x0014cc60`): Room 1 finishes on `spray_power != 0`
        // (Purple `-1` / Green `2`); Room 2 finishes on `spray_power == 2` (Green) and slows to
        // `0.1` on `spray_power == -1` (Purple).
        ActiveEnemy::Eddie(e) => {
            e.receive_hit(scaled_ap, proto_atk, true, spray_power, difficulty);
            Some(true)
        }
        // `enBOSCheckDamage` (`SLUS 0x00140bc0` / `sh2pc 0x004b4d90`): Green Hyper Spray kills Phase 1.
        ActiveEnemy::MaryBoss(e) => {
            if e.is_hugging_player || actor.is_grappling_player {
                return Some(false);
            }
            e.receive_hit(scaled_ap, proto_atk, true, spray_power);
            Some(true)
        }
        // `enONISetDamage` (`SLUS 0x0022b370` L1035): `spray_power >= 2` zeroes HP, else `Confuse`.
        ActiveEnemy::TwinPyramidHead(t) => {
            let _ = t.receive_hit(scaled_ap, proto_atk, true, spray_power, difficulty);
            Some(true)
        }
        // `enREDSetDamage` (`SLUS 0x0015f480` / `enCheckSpray` `0x001425a0`):
        // Qualifying Hyper Spray (Purple/Green; White rejected by `check_damage`) triggers `Confuse`.
        ActiveEnemy::PyramidHead(e) => {
            if e.is_event_actor || e.state == RedState::Leave {
                return Some(false);
            }
            e.state = RedState::Confuse;
            e.sub_state = 0;
            e.active_attack_id = None;
            Some(true)
        }
        _ => None,
    }
}

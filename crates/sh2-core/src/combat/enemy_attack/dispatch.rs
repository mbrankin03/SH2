//! Core per-dispatcher enemy attack evaluation (`shBattleAttackByEnemy*` `0x00122310..0x00122eb0`).

use glam::{Mat4, Vec3};

use crate::ai::creatures::{EnemySize, EnemySpecies};
use crate::combat::attack_list::AttackSpec;
use crate::combat::enemy_attack_origin::{
    compute_enemy_attack_start_pos, compute_scu_fog_ray_origin,
};
use crate::combat::hitboxes::{generate_hyper_spray_rays, CombatHitbox, SweptBladeQuad};
use crate::combat::targeting::GuardState;

use super::{
    apply_hit_with_guard, enemy_fog_range_at_frame, select_enemy_dispatcher,
    strike_sfx_for_retail_attack_id, EnemyAttackDispatcher, EnemyAttackGuardInput,
    EnemyAttackOutcome, EnemyAttackWork,
};

/// Variant of [`super::dispatch_enemy_attack_ex`] accepting an explicit live `enSetNewSize` radius
/// override (`enemy_radius_override`, e.g. `150.0` mm during Abstract Daddy `enPAPCtrlAttack`
/// `0x0015b160` instead of standing `400.0` mm) when skeletal bone matrices are absent (`SH2-408`).
#[allow(clippy::too_many_arguments)]
pub fn dispatch_enemy_attack_with_radius(
    species: EnemySpecies,
    atk: &AttackSpec,
    work: &mut EnemyAttackWork,
    anim_frame: u8,
    enemy_pos: Vec3,
    enemy_yaw: f32,
    player_pos: Vec3,
    player_yaw: f32,
    player_guard: &mut GuardState,
    guard_input: EnemyAttackGuardInput,
    difficulty: u8,
    is_outdoor: bool,
    rng_bits: u32,
    bone_world_matrices: Option<&[Mat4]>,
    enemy_radius_override: Option<f32>,
) -> EnemyAttackOutcome {
    let Some(dispatcher) = select_enemy_dispatcher(atk) else {
        return EnemyAttackOutcome::default();
    };

    let forward = Vec3::new(enemy_yaw.sin(), 0.0, enemy_yaw.cos());
    let mut enemy_size = EnemySize::standing_for(species);
    if let Some(radius) = enemy_radius_override {
        enemy_size.radius = radius;
    }
    // `enSetHitColumn` (`SLUS_202.28` `0x001440c0`): ceiling/hovering bosses (`FleshLips`
    // `enIKEInitData` `0x001500b0` `center_y = 300`, `MaryBoss` `enBOSInitData` `0x0013fa10`
    // `center_y = 100`) extend downward (`+Y` into James's `[-1700, 0]` hitbox), whereas grounded
    // enemies extend `-Y`.
    let fallback_y_offset = match species {
        EnemySpecies::FleshLips | EnemySpecies::MaryBoss => enemy_size.center_y,
        _ => -enemy_size.center_y,
    };
    // When skeletal bone matrices are absent, extend `effective_max_range` by the `+500 mm`
    // weapon-bone length (`shGetEnemyREDAttackPos` `0x0011ccd0` / `shGetEnemyONIAttackPos`
    // `0x00221340`) without shifting `fallback_origin` past point-blank targets.
    let weapon_reach_offset = if bone_world_matrices.is_none() {
        match (species, atk.id) {
            (EnemySpecies::TwinPyramidHead, 55 | 56) | (EnemySpecies::PyramidHead, 50 | 51) => {
                500.0
            }
            _ => 0.0,
        }
    } else {
        0.0
    };
    let effective_max_range = atk.max_range + weapon_reach_offset;
    let fallback_origin =
        enemy_pos + Vec3::new(0.0, fallback_y_offset, 0.0) + forward * enemy_size.radius;
    // Resolve bone-driven attack origin/direction via `shGetEnemyAttackStartPos` (`0x00122150`)
    // when skeletal bone matrices are provided, otherwise fall back to `enSetSize` (`0x001426e0`).
    let (attack_origin, attack_dir) = bone_world_matrices
        .and_then(|mats| {
            compute_enemy_attack_start_pos(
                species,
                atk.id,
                0,
                enemy_pos,
                enemy_yaw,
                player_pos,
                |idx| mats.get(idx).copied(),
            )
        })
        .map_or((fallback_origin, forward), |r| (r.origin, r.dir));
    // James standing collision cylinder (`enGetPlayerSize` = 200.0 mm radius, 1700.0 mm tall).
    let player_hitbox = CombatHitbox::new_standing(player_pos, 200.0, 1700.0);

    let in_window = anim_frame >= atk.first_hit_frame && anim_frame <= atk.last_hit_frame;
    let mut outcome = EnemyAttackOutcome {
        attack_id: atk.id,
        ..EnemyAttackOutcome::default()
    };

    match dispatcher {
        EnemyAttackDispatcher::Slash => {
            // `shBattleAttackByEnemySlash` (`0x00122310`): swept blade quad every active frame.
            let quad = SweptBladeQuad::new(
                attack_origin,
                attack_dir,
                atk.min_range,
                effective_max_range,
                work.prev_weapon_tip,
            );
            work.prev_weapon_tip = Some(quad.curr_tip);

            if in_window {
                if !work.sfx_played {
                    if matches!(atk.id, 50 | 51) {
                        outcome.sfx_id = Some(0x3eea);
                    }
                    work.sfx_played = true;
                }
                if player_hitbox.intersects_swept_quad(&quad) {
                    apply_hit_with_guard(
                        &mut outcome,
                        atk,
                        enemy_yaw,
                        player_yaw,
                        player_guard,
                        guard_input,
                        difficulty,
                    );
                }
            }
        }

        EnemyAttackDispatcher::Strike => {
            // `shBattleAttackByEnemyStrike` (`0x00122550`): single-hit swept melee quad.
            let prev_tip = work.prev_weapon_tip;
            let quad = SweptBladeQuad::new(
                attack_origin,
                attack_dir,
                atk.min_range,
                effective_max_range,
                prev_tip,
            );
            work.prev_weapon_tip = Some(quad.curr_tip);

            if in_window && !work.hit_already {
                if !work.sfx_played {
                    outcome.sfx_id = strike_sfx_for_retail_attack_id(atk.id);
                    work.sfx_played = true;
                }
                if prev_tip.is_some() && player_hitbox.intersects_swept_quad(&quad) {
                    work.hit_already = true;
                    apply_hit_with_guard(
                        &mut outcome,
                        atk,
                        enemy_yaw,
                        player_yaw,
                        player_guard,
                        guard_input,
                        difficulty,
                    );
                    // `PlayerCheckDamage` (`SLUS_202.28` `0x00108560`, `m3_play.c:5011-5025`) +
                    // `sh2pc.exe` `0x005340b0`: the 5 grab-initiating Strike IDs (`53` PH, `60`
                    // Flesh Lips, `63` Abstract Daddy, `65` Mary Tentacle, `68` Mary Moth) deal
                    // their initial strike AP and immediately enter the Type-6 hug grapple.
                    if outcome.hit_player
                        && !outcome.guarded
                        && matches!(atk.id, 53 | 60 | 63 | 65 | 68)
                    {
                        outcome.is_hug = true;
                    }
                }
            }
        }

        EnemyAttackDispatcher::Fog => {
            // `shBattleAttackByEnemyFog` (`0x00122950`): 5-ray acid cone with expanding reach.
            if in_window && !work.hit_already {
                let range = enemy_fog_range_at_frame(atk, anim_frame, is_outdoor);
                if !work.sfx_played {
                    outcome.sfx_id = Some(12_000);
                    work.sfx_played = true;
                }
                if range > 0.0 {
                    let hit =
                        if bone_world_matrices.is_some() && species == EnemySpecies::LyingFigure {
                            (0..5u16).any(|ray_idx| {
                                compute_scu_fog_ray_origin(enemy_pos, enemy_yaw, ray_idx)
                                    .is_some_and(|ray| {
                                        player_hitbox
                                            .intersects_ray(ray.origin, ray.dir, 0.0, range)
                                            .is_some()
                                    })
                            })
                        } else {
                            generate_hyper_spray_rays(attack_dir)
                                .into_iter()
                                .any(|dir| {
                                    player_hitbox
                                        .intersects_ray(attack_origin, dir, 0.0, range)
                                        .is_some()
                                })
                        };
                    if hit {
                        work.hit_already = true;
                        outcome.is_fog = true;
                        apply_hit_with_guard(
                            &mut outcome,
                            atk,
                            enemy_yaw,
                            player_yaw,
                            player_guard,
                            guard_input,
                            difficulty,
                        );
                    }
                }
            }
        }

        EnemyAttackDispatcher::Bite => {
            // `shBattleAttackByEnemyBite` (`0x00122b80`): no-op.
        }

        EnemyAttackDispatcher::Hug => {
            // `shBattleAttackByEnemyHug` (`0x00122b90`): swept grab check.
            let prev_tip = work.prev_weapon_tip;
            let quad = SweptBladeQuad::new(
                attack_origin,
                attack_dir,
                atk.min_range,
                effective_max_range,
                prev_tip,
            );
            work.prev_weapon_tip = Some(quad.curr_tip);

            if prev_tip.is_some() && player_hitbox.intersects_swept_quad(&quad) {
                outcome.hit_player = true;
                outcome.is_hug = true;
            }
        }

        EnemyAttackDispatcher::Needle => {
            // `shBattleAttackByEnemyNeedle` (`0x00122d10` / `sh2pc 0x00540000.c:3371`):
            // 2-ray needle/tentacle probe with randomized SFX `(shRandI() >> 10 & 1) + 0x2fdc`
            // (`0x2fdc` or `0x2fdd`).
            let right = Vec3::new(enemy_yaw.cos(), 0.0, -enemy_yaw.sin());
            if !work.sfx_played {
                outcome.sfx_id = Some(0x2fdc + ((rng_bits >> 10) & 1));
                work.sfx_played = true;
            }
            let lateral_offset = enemy_size.radius * 0.5;
            for (sub_idx, side) in [(0u16, -1.0_f32), (1u16, 1.0_f32)] {
                let (origin, dir) = bone_world_matrices
                    .and_then(|mats| {
                        compute_enemy_attack_start_pos(
                            species,
                            atk.id,
                            sub_idx,
                            enemy_pos,
                            enemy_yaw,
                            player_pos,
                            |idx| mats.get(idx).copied(),
                        )
                    })
                    .map_or(
                        (attack_origin + right * (side * lateral_offset), attack_dir),
                        |r| (r.origin, r.dir),
                    );
                if player_hitbox
                    .intersects_ray(origin, dir, atk.min_range, atk.max_range)
                    .is_some()
                {
                    apply_hit_with_guard(
                        &mut outcome,
                        atk,
                        enemy_yaw,
                        player_yaw,
                        player_guard,
                        guard_input,
                        difficulty,
                    );
                    break;
                }
            }
        }

        EnemyAttackDispatcher::Shot => {
            // `shBattleAttackByEnemyShot` (`0x00122eb0`): single-shot firearm ray.
            if in_window && !work.hit_already {
                work.hit_already = true;
                let mut eff_max = atk.max_range;
                if species == EnemySpecies::Eddie {
                    outcome.sfx_id = Some(0x4719);
                    // `enNIKInitData` (`0x0014dd40`): hanging meat slabs in `ps193` block Eddie's bullets!
                    if let Some(meat_dist) = crate::ai::creatures::eddie::ray_nearest_eddie_meat_hit(
                        attack_origin,
                        attack_dir,
                        atk.min_range,
                        eff_max,
                    ) {
                        eff_max = meat_dist;
                    }
                }
                if player_hitbox
                    .intersects_ray(attack_origin, attack_dir, atk.min_range, eff_max)
                    .is_some()
                {
                    apply_hit_with_guard(
                        &mut outcome,
                        atk,
                        enemy_yaw,
                        player_yaw,
                        player_guard,
                        guard_input,
                        difficulty,
                    );
                }
            }
            if anim_frame > atk.last_hit_frame {
                work.hit_already = false;
            }
        }
    }

    // `shBattleAttackByEnemy{Slash,Strike,Fog,Needle,Shot}` (`SLUS_202.28` `0x00122310..0x00122eb0`
    // / `sh2pc.exe` `0x00544c20`): every `SeCallPos` passes `&fStack_70` / `&local_68` filled by
    // `shGetEnemyAttackStartPos` (`attack_origin`, e.g. bone `0x1f` muzzle for Eddie).
    if outcome.sfx_id.is_some() {
        outcome.sfx_pos = Some(attack_origin);
    }

    outcome
}

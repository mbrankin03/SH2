//! Skeletal animation sampling, `.cls` facial morphing, secondary cloth/hair physics, enemy
//! skinning, and planar mirror reflection matrices.

mod actors;
mod cutscene_actors;
mod post_pose;
mod sockets;

pub(super) use actors::{evaluate_companion_maria_skinning, evaluate_enemy_skinning_with_dt};
pub(crate) use actors::{EnemySkinSnapshot, SkinnedEnemyDraw};
pub(super) use cutscene_actors::evaluate_cutscene_actors_skinning;

use crate::state::AppState;
use sh2_assets::formats::anm::{
    blend_frame_in_place, compute_skin_matrices_with_inv_into, evaluate_pose_into,
    evaluate_split_body_pose_into, interpolate_frames_into, AnimationFile, AnimationFrame,
};
use sh2_ui::menu::TestRoomKind;

/// Mirror reflection plane coordinate along X in `er01.map` (`PlayerSetReverseMode` at `0x24c190`: `mirror_mode = 0`, `wall_pos = -20000.0`).
pub(super) const ER01_MIRROR_WALL_X: f32 = -20000.0;

/// Reflects a 4x4 row-major skinning matrix across the vertical mirror plane `X = wall_x`.
#[inline]
pub(super) fn reflect_skin_matrix_across_x(m: [[f32; 4]; 4], wall_x: f32) -> [[f32; 4]; 4] {
    let mut refl = m;
    refl[0][0] = -m[0][0];
    refl[0][1] = -m[0][1];
    refl[0][2] = -m[0][2];
    refl[0][3] = 2.0 * wall_x - m[0][3];
    refl
}

/// Samples and optionally crossfades a `(prev_cursor, cur_cursor, blend)` tuple from `anm` into
/// `out_a` using `scratch_b` without heap allocation.
#[inline]
fn sample_blended_frame_into(
    anm: &AnimationFile,
    prev_cursor: Option<(u32, u32, f32)>,
    cur_cursor: (u32, u32, f32),
    blend: f32,
    out_a: &mut AnimationFrame,
    scratch_b: &mut AnimationFrame,
) {
    let frame_count = anm.frames.len();
    let f0 = (cur_cursor.0 as usize) % frame_count;
    let f1 = (cur_cursor.1 as usize) % frame_count;
    interpolate_frames_into(&anm.frames[f0], &anm.frames[f1], cur_cursor.2, out_a);
    if let Some(prev) = prev_cursor {
        if blend < 1.0 {
            let pf0 = (prev.0 as usize) % frame_count;
            let pf1 = (prev.1 as usize) % frame_count;
            interpolate_frames_into(&anm.frames[pf0], &anm.frames[pf1], prev.2, scratch_b);
            blend_frame_in_place(scratch_b, blend, out_a);
        }
    }
}

pub(super) fn evaluate_player_skinning(
    state: &mut AppState,
    alpha: f32,
    is_paused: bool,
    ticks_processed: u32,
    player_pos: glam::Vec3,
    player_yaw: f32,
) {
    state.combat_arena.player_bone_pose = sh2_core::combat::PlayerCombatBonePose::default();
    let combat_active_room = state.active_test_room == TestRoomKind::CombatArena
        || state.campaign_orchestrator.is_some();
    let grappling_enemy_id = if !state.active_maria && combat_active_room {
        state
            .combat_arena
            .grappling_enemy_idx
            .and_then(|idx| state.combat_arena.ai.enemies.get(idx))
            .map(|e| e.id())
    } else {
        None
    };

    let active_grapple_anm_overlay = if !state.active_maria && combat_active_room {
        state.combat_arena.active_grapple_james_anm_overlay()
    } else {
        None
    };
    let active_death_anm_overlay = if !state.active_maria
        && combat_active_room
        && active_grapple_anm_overlay.is_none()
        && matches!(
            state.combat_arena.player.mode,
            sh2_core::combat::CombatMode::Dying | sh2_core::combat::CombatMode::Dead
        ) {
        Some(sh2_core::animation::JamesStageClips::DEATH_COLLAPSE_ANM_REL_PATH)
    } else {
        None
    };
    let active_pickup_anm_overlay = if !state.active_maria {
        state.sim_core.active_event_anim_overlay_path()
    } else {
        None
    };
    let active_stage_anm_overlay = active_grapple_anm_overlay
        .or(active_death_anm_overlay)
        .or(active_pickup_anm_overlay);
    if let Some(rel_path) = active_stage_anm_overlay {
        let _ = state.ensure_james_anm_path(rel_path);
    }
    let equipped_weapon = state.combat_arena.player.weapon;
    let active_weapon_anm_rel = if active_stage_anm_overlay.is_none() {
        if state.active_maria {
            let weapon_anm_path = sh2_core::animation::maria_weapon_anm_rel_path(equipped_weapon);
            let _ = state.ensure_maria_anm_path(weapon_anm_path);
            Some(weapon_anm_path)
        } else {
            let weapon_anm_path = sh2_core::animation::james_weapon_anm_rel_path(equipped_weapon);
            let _ = state.ensure_james_anm_path(weapon_anm_path);
            Some(weapon_anm_path)
        }
    } else {
        None
    };
    let has_apart_stair_anm = grappling_enemy_id == Some(4)
        && state
            .ensure_james_anm_path("chr/james/jms_apart_stair.anm")
            .is_some();

    let auth_player_pos = state.sim_core.scenario.player_position;
    let auth_player_yaw = state.sim_core.scenario.player_yaw;

    #[cfg(feature = "dev-tools")]
    let mirror_anim_cursor = crate::retail_mirror_hud::active_mirror_player_anim_cursor(state);
    #[cfg(not(feature = "dev-tools"))]
    let mirror_anim_cursor: Option<(u32, u32, f32)> = None;
    let mut active_char = if state.active_maria {
        state.maria.as_mut().or(state.character.as_mut())
    } else {
        state.character.as_mut().or(state.maria.as_mut())
    };

    state.skin_matrices_scratch.clear();
    type Mat4Row = [[f32; 4]; 4];
    let mut weapon_attach_world: Option<(Mat4Row, Mat4Row)> = None;
    if let Some(ref mut c) = active_char {
        let (prev_cursor, cur_cursor, blend) = if let Some(mirror_cur) = mirror_anim_cursor {
            (None, mirror_cur, 1.0)
        } else {
            state
                .sim_core
                .animation
                .evaluate_blended_cursor_at_alpha(alpha)
        };

        let active_anm = if mirror_anim_cursor.is_some() {
            &c.anm
        } else {
            active_stage_anm_overlay
                .or(active_weapon_anm_rel)
                .and_then(|rel| state.james_anm_cache.get(rel))
                .and_then(|opt| opt.as_ref())
                .unwrap_or(&c.anm)
        };

        let frame_count = active_anm.frames.len();
        if frame_count > 0 {
            sample_blended_frame_into(
                active_anm,
                prev_cursor,
                cur_cursor,
                blend,
                &mut c.frame_scratch_a,
                &mut c.frame_scratch_b,
            );
            let use_split_body = state.upper_body_split_active
                && !state.active_maria
                && active_stage_anm_overlay.is_none();
            if use_split_body {
                let (u_prev, u_cur, u_blend) = state
                    .upper_body_animation
                    .evaluate_blended_cursor_at_alpha(alpha);
                sample_blended_frame_into(
                    active_anm,
                    u_prev,
                    u_cur,
                    u_blend,
                    &mut state.upper_frame_scratch_a,
                    &mut state.upper_frame_scratch_b,
                );
            }

            let secondary_physics_enabled = state
                .menu_ctrl
                .options_menu
                .original_config
                .game
                .enable_secondary_physics;
            let foot_ik_enabled = is_foot_ik_active(
                state
                    .menu_ctrl
                    .options_menu
                    .original_config
                    .game
                    .enable_foot_ik,
                state.combat_arena.player.mode,
            );
            if !is_paused && ticks_processed > 0 {
                let dt_physics = 1.0 / 60.0;
                let head_rig = if state.active_maria {
                    sh2_core::modern_camera::CharacterHeadRigSpec::MARIA
                } else {
                    sh2_core::modern_camera::CharacterHeadRigSpec::JAMES
                };
                let eye_pos =
                    auth_player_pos + glam::Vec3::new(0.0, head_rig.fallback_model_eye.y, 0.0);

                let enable_sh2ee_world_fixes = state
                    .menu_ctrl
                    .options_menu
                    .original_config
                    .game
                    .enable_sh2ee_world_fixes;
                state.look_candidates_scratch.clear();
                state.look_candidates_scratch.extend(
                    state
                        .combat_arena
                        .ai
                        .enemies
                        .iter()
                        .filter(|enemy| enemy.is_subcharacter_targetable())
                        .map(|enemy| {
                            let mut pos = enemy.position();
                            // Exact `enSetHitColumn` (`0x001440c0`) `*(enemy + 0xa4)` eye/target Y offset.
                            pos.y += sh2_core::animation::enemy_look_target_y_offset_mm(
                                enemy.species(),
                                enemy.is_downed(),
                            );
                            sh2_core::LookTargetCandidate {
                                kind: sh2_core::LookTargetKind::Enemy,
                                prop_kind: 0x0200,
                                position: pos,
                                is_combat_target: state.combat_arena.player.mode
                                    == sh2_core::CombatMode::Ready
                                    && !enemy.is_dead(),
                                is_active: !enemy.is_dead(),
                            }
                        }),
                );
                if let Some(ref orch) = state.campaign_orchestrator {
                    if let Some(ref manifest) = orch.active_manifest {
                        // Exact `ConnectCharaWorkAdminIn` (`0x001cb8c0`) + `EventItemConditionCheck`
                        // (`0x001ab1a0`) + `StayObjectFunction` (`0x00102eb0`, `y - 150.0`).
                        let active_pickups = sh2_core::world::resolve_active_room_pickups(
                            &manifest.room_pickups,
                            &state.sim_core.scenario.flags,
                            state.sim_core.scenario.action_difficulty,
                            manifest.is_outdoor,
                            auth_player_pos.to_array(),
                        );
                        for active in active_pickups {
                            state
                                .look_candidates_scratch
                                .push(sh2_core::LookTargetCandidate {
                                    kind: sh2_core::LookTargetKind::ItemOrProp,
                                    prop_kind: active.chr_id as i16,
                                    position: glam::Vec3::new(
                                        active.position_mm[0],
                                        active.stay_state.shadow_y_mm,
                                        active.position_mm[2],
                                    ),
                                    is_combat_target: false,
                                    is_active: true,
                                });
                        }
                    }
                }

                let look_ctx = sh2_core::animation::PlayerLookContext {
                    position: auth_player_pos,
                    eye_position: eye_pos,
                    body_center_y_mm:
                        sh2_core::animation::PlayerLookContext::body_center_y_from_feet(
                            auth_player_pos.y,
                        ),
                    yaw_rad: auth_player_yaw,
                    search_area: sh2_core::animation::PlayerSearchArea::for_player(
                        state.active_maria,
                        state.sim_core.scenario.has_flag(251),
                        state.sim_core.scenario.is_flashlight_active(),
                        state.sim_core.scenario.action_difficulty,
                    ),
                };
                let chosen_target = sh2_core::animation::select_head_look_target_with_los(
                    look_ctx,
                    &state.look_candidates_scratch,
                    &state.sim_core.scenario.flags,
                    enable_sh2ee_world_fixes,
                    |from, to| {
                        state
                            .sim_core
                            .collision
                            .check_hit_eyes(
                                from,
                                to,
                                sh2_core::collision::EyeRayMode::Thru,
                                None,
                                &[],
                            )
                            .is_none()
                    },
                );
                // `PlayerCheckNeckAngle` (`0x00108e10` L1524-1538) + `PlayerCheckBothArmsAngle`
                // (`0x00109260` L1598-1614): locked combat target (`_DAT_003c83c4`) takes priority
                // over the passive search-area target (`_DAT_003c83c8`) for both head and arms.
                let locked_enemy = state
                    .combat_arena
                    .locked_target_idx
                    .and_then(|idx| state.combat_arena.ai.enemies.get(idx))
                    .filter(|e| !e.is_dead());
                let locked_head_pos = locked_enemy.map(|enemy| {
                    let mut pos = enemy.position();
                    pos.y += sh2_core::animation::enemy_look_target_y_offset_mm(
                        enemy.species(),
                        enemy.is_downed(),
                    );
                    pos
                });
                let locked_arm_pos = locked_enemy.map(|enemy| {
                    let pos = enemy.position();
                    let hb = enemy.hitbox();
                    glam::Vec3::new(pos.x, 0.5 * (hb.top_y + hb.bottom_y), pos.z)
                });
                let is_cutscene = state
                    .drama_demo_session
                    .as_ref()
                    .is_some_and(|s| s.player.locks_gameplay_input());
                let is_combat_aiming_with_target = matches!(
                    state.combat_arena.player.mode,
                    sh2_core::CombatMode::Raise
                        | sh2_core::CombatMode::Ready
                        | sh2_core::CombatMode::Shot
                ) && (locked_head_pos.is_some()
                    || chosen_target.is_some_and(|t| t.is_combat_target));
                let head_suppressed = is_cutscene
                    || (state.combat_arena.player.mode != sh2_core::CombatMode::Free
                        && !is_combat_aiming_with_target);

                let arm_weapon_id = state.combat_arena.player.weapon as u8;
                let arm_aiming_or_attacking = !is_cutscene
                    && matches!(
                        state.combat_arena.player.mode,
                        sh2_core::CombatMode::Raise
                            | sh2_core::CombatMode::Ready
                            | sh2_core::CombatMode::Shot
                            | sh2_core::CombatMode::Swing
                            | sh2_core::CombatMode::Rebound
                            | sh2_core::CombatMode::Recover
                    );
                let arm_target_pos = locked_arm_pos.or_else(|| {
                    chosen_target
                        .filter(|t| t.is_combat_target)
                        .map(|t| t.position)
                });
                let head_target_pos = if is_combat_aiming_with_target {
                    locked_head_pos.or_else(|| chosen_target.map(|t| t.position))
                } else {
                    chosen_target.map(|t| t.position)
                };
                c.arms_pitch.manual_pitch_override =
                    if state.sim_core.modern_camera.enable_modern_fps_aiming
                        && state.sim_core.active_camera_mode()
                            == sh2_core::modern_camera::GameplayCameraMode::FirstPerson
                    {
                        Some(-state.sim_core.modern_camera.first_person.look_pitch)
                    } else {
                        None
                    };

                // `PlayerCheckNeckAngle` (`SLUS_202.28` `0x00108e10`, `Chacter/m3_play.c:1564-1573`):
                // when holding Search View (`L2`) in Classic PS2 Rail mode without combat/cutscene
                // suppression, James's head tracks the right stick in lockstep with `vcMakeFarWatchTgtPos`.
                let search_view_look = (!head_suppressed
                    && state.combat_arena.player.mode == sh2_core::CombatMode::Free
                    && state.sim_core.active_camera_mode()
                        == sh2_core::modern_camera::GameplayCameraMode::ClassicPs2Rail
                    && state.sim_core.input.state.search_view_active)
                    .then_some((
                        state.sim_core.input.state.right_stick_x,
                        state.sim_core.input.state.right_stick_y,
                    ));

                for _ in 0..ticks_processed {
                    c.secondary_physics.step_if_enabled(
                        secondary_physics_enabled,
                        dt_physics,
                        auth_player_pos,
                        auth_player_yaw,
                    );
                    c.head_look.step_with_search_view(
                        eye_pos,
                        auth_player_yaw,
                        head_target_pos,
                        search_view_look,
                        head_suppressed,
                        dt_physics,
                    );
                    c.arms_pitch.step(
                        auth_player_pos,
                        arm_target_pos,
                        arm_weapon_id,
                        arm_aiming_or_attacking,
                        dt_physics,
                    );
                }
            }
            if use_split_body {
                evaluate_split_body_pose_into(
                    &c.model.parents,
                    &c.bind_locals,
                    &c.frame_scratch_a,
                    &state.upper_frame_scratch_a,
                    sh2_core::animation::is_james_lower_body_bone,
                    &mut c.pose_scratch,
                );
            } else {
                evaluate_pose_into(
                    &c.model.parents,
                    &c.bind_locals,
                    &c.frame_scratch_a,
                    &mut c.pose_scratch,
                );
            }
            let (neck_bone, head_bone) = if state.active_maria {
                (
                    sh2_core::animation::MARIA_NECK_BONE_INDEX,
                    sh2_core::animation::MARIA_HEAD_BONE_INDEX,
                )
            } else {
                (
                    sh2_core::animation::JAMES_NECK_BONE_INDEX,
                    sh2_core::animation::JAMES_HEAD_BONE_INDEX,
                )
            };
            // Apply procedural neck/head look (`PlayerCheckNeckAngle` 0x00108e10 /
            // `shCharacterAnimePartsControl` 0x00100a40) and secondary physics AFTER
            // `evaluate_pose_into` so keyframed rotations are preserved and composed in row-major order.
            c.head_look.apply_to_pose(
                &mut c.pose_scratch,
                &c.model.parents,
                neck_bone,
                head_bone,
                alpha,
            );
            c.arms_pitch.apply_to_pose(
                &mut c.pose_scratch,
                &c.model.parents,
                state.combat_arena.player.weapon as u8,
                alpha,
            );
            c.secondary_physics.apply_to_pose_if_enabled(
                secondary_physics_enabled,
                &mut c.pose_scratch,
                &c.model.parents,
                alpha,
            );
            let ik_dt = if is_paused {
                0.0
            } else {
                (ticks_processed.max(1) as f32) * (1.0 / 60.0)
            };
            c.foot_ik.solve_if_enabled(
                foot_ik_enabled,
                &state.sim_core.collision,
                player_pos,
                player_yaw,
                ik_dt,
                &c.model.parents,
                &mut c.pose_scratch,
            );
            c.secondary_physics.resolve_thigh_collisions_if_enabled(
                secondary_physics_enabled,
                &mut c.pose_scratch,
                &c.model.parents,
            );
            compute_skin_matrices_with_inv_into(
                &c.pose_scratch,
                &c.model.inv_initial_matrices,
                &mut c.skin_scratch,
            );

            // `PlayerCheckHuggedPos` (`0x0021bdc0`) now drives `player_pos.y` directly during
            // `CombatMode::Held` for all 4 boss grapples; only apply the fallback `-550 mm` lift
            // when `jms_stg_apart_stair.anm` is absent on disk.
            let james_grapple_y_offset = if grappling_enemy_id == Some(4) && !has_apart_stair_anm {
                -550.0
            } else {
                0.0
            };
            let (s, c_yaw) = player_yaw.sin_cos();
            let world_mat = [
                [c_yaw, 0.0, s, player_pos.x],
                [0.0, 1.0, 0.0, player_pos.y + james_grapple_y_offset],
                [-s, 0.0, c_yaw, player_pos.z],
                [0.0, 0.0, 0.0, 1.0],
            ];

            let build_mirror = state.active_test_room == TestRoomKind::RestroomStart
                || state
                    .sim_core
                    .scenario
                    .current_room
                    .eq_ignore_ascii_case("er01");
            sockets::push_world_and_mirror_skin_matrices(
                world_mat,
                &c.skin_scratch,
                build_mirror,
                &mut state.skin_matrices_scratch,
                &mut state.mirror_skin_matrices_scratch,
            );

            // Extract right-hand weapon socket (bone `0x23` = `35`) for both James (`lll_jms.mdl`)
            // and playable Maria (`lxx_mar.mdl`, 36 bones, right hand = bone `35`).
            let right_hand_socket =
                sh2_renderer::skeletal::SkeletalSocketKind::JamesRightHand.spec();
            if let Some(&hand_pose) = c.pose_scratch.get(right_hand_socket.bone_index) {
                weapon_attach_world = Some((world_mat, hand_pose));
            }

            if !state.active_maria {
                sockets::update_james_combat_bone_poses(
                    world_mat,
                    &c.pose_scratch,
                    &mut state.combat_arena.player_bone_pose,
                );
            }
        }
    }

    if let Some((world_mat, hand_pose)) = weapon_attach_world {
        sockets::attach_equipped_weapon_socket(state, equipped_weapon, world_mat, hand_pose);
    }
}

/// Returns `true` when procedural Foot IK (`native-upgrade`) should run on the player skeleton.
///
/// Always returns `false` during [`sh2_core::combat::CombatMode::Held`] so suspended grapple poses
/// (Flesh Lips ceiling choke, Pyramid Head choke lift, Mary tentacle choke, Abstract Daddy hold)
/// never have James's feet pulled down toward the floor (`SH2-408`).
#[inline]
#[must_use]
pub(crate) fn is_foot_ik_active(
    config_enabled: bool,
    combat_mode: sh2_core::combat::CombatMode,
) -> bool {
    config_enabled && combat_mode != sh2_core::combat::CombatMode::Held
}

#[cfg(test)]
mod tests {
    use super::is_foot_ik_active;
    use sh2_core::combat::CombatMode;

    #[test]
    fn test_sh2_408_foot_ik_suppressed_while_held_in_grapple() {
        assert!(!is_foot_ik_active(true, CombatMode::Held));
        assert!(is_foot_ik_active(true, CombatMode::Free));
        assert!(is_foot_ik_active(true, CombatMode::Ready));
        assert!(!is_foot_ik_active(false, CombatMode::Free));
        assert!(!is_foot_ik_active(false, CombatMode::Held));
    }
}

//! Skeletal animation sampling, `.cls` facial morphing, secondary cloth/hair physics, enemy
//! skinning, and planar mirror reflection matrices.

use crate::state::AppState;
use sh2_assets::formats::anm::{
    blend_frame_in_place, compute_skin_matrices_with_inv_into, evaluate_pose_into,
    evaluate_split_body_pose_into, interpolate_frames_into, AnimationFile, AnimationFrame,
};
use sh2_ui::menu::TestRoomKind;

/// Skinned enemy draw payload produced by [`evaluate_enemy_skinning`] for both `CombatArena`
/// and `Campaign` modes (`AGENTS.md` §1).
pub(super) struct SkinnedEnemyDraw {
    pub enemy_id: u32,
    pub species: sh2_core::ai::creatures::EnemySpecies,
    pub skin_matrices: Vec<[[f32; 4]; 4]>,
}

/// Maps an [`sh2_core::ai::creatures::EnemySpecies`] to its [`sh2_core::combat::BestiaryId`]
/// so campaign `Enemy_List` instance IDs (e.g. `id = 4` for Stage 5 First Lying Figure)
/// never collide with bestiary slot indices when resolving grapple height anchors.
#[inline]
const fn bestiary_id_for_species(
    species: sh2_core::ai::creatures::EnemySpecies,
) -> Option<sh2_core::combat::BestiaryId> {
    use sh2_core::ai::creatures::EnemySpecies;
    use sh2_core::combat::BestiaryId;
    match species {
        EnemySpecies::LyingFigure => Some(BestiaryId::LyingFigure),
        EnemySpecies::Mannequin => Some(BestiaryId::Mannequin),
        EnemySpecies::Nurse => Some(BestiaryId::BubbleHeadNurse),
        EnemySpecies::Creeper => Some(BestiaryId::Creeper),
        EnemySpecies::PyramidHead | EnemySpecies::TwinPyramidHead => Some(BestiaryId::PyramidHead),
        EnemySpecies::AbstractDaddy => Some(BestiaryId::AbstractDaddy),
        EnemySpecies::FleshLips => Some(BestiaryId::FleshLips),
        EnemySpecies::Mandarin => Some(BestiaryId::Mandarin),
        EnemySpecies::MaryBoss => Some(BestiaryId::MaryBoss),
        EnemySpecies::Eddie | EnemySpecies::RoomInsect => None,
    }
}

/// Mirror reflection plane coordinate along X in `er01.map` (`PlayerSetReverseMode` at `0x24c190`: `mirror_mode = 0`, `wall_pos = -20000.0`).
const ER01_MIRROR_WALL_X: f32 = -20000.0;

/// Reflects a 4x4 row-major skinning matrix across the vertical mirror plane `X = wall_x`.
#[inline]
fn reflect_skin_matrix_across_x(m: [[f32; 4]; 4], wall_x: f32) -> [[f32; 4]; 4] {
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
    let active_weapon_anm_rel = if !state.active_maria && active_stage_anm_overlay.is_none() {
        let weapon_anm_path = sh2_core::animation::james_weapon_anm_rel_path(equipped_weapon);
        let _ = state.ensure_james_anm_path(weapon_anm_path);
        Some(weapon_anm_path)
    } else {
        None
    };
    let has_apart_stair_anm = grappling_enemy_id == Some(4)
        && state
            .ensure_james_anm_path("chr/james/jms_apart_stair.anm")
            .is_some();

    let auth_player_pos = state.sim_core.scenario.player_position;
    let auth_player_yaw = state.sim_core.scenario.player_yaw;

    let mut active_char = if state.active_maria {
        state.maria.as_mut().or(state.character.as_mut())
    } else {
        state.character.as_mut().or(state.maria.as_mut())
    };

    state.skin_matrices_scratch.clear();
    type Mat4Row = [[f32; 4]; 4];
    let mut weapon_attach_world: Option<(Mat4Row, Mat4Row)> = None;
    if let Some(ref mut c) = active_char {
        let (prev_cursor, cur_cursor, blend) = state
            .sim_core
            .animation
            .evaluate_blended_cursor_at_alpha(alpha);

        let active_anm = active_stage_anm_overlay
            .or(active_weapon_anm_rel)
            .and_then(|rel| state.james_anm_cache.get(rel))
            .and_then(|opt| opt.as_ref())
            .unwrap_or(&c.anm);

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
                .draft_config
                .game
                .enable_secondary_physics;
            let foot_ik_enabled = state
                .menu_ctrl
                .options_menu
                .draft_config
                .game
                .enable_foot_ik;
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
                    .draft_config
                    .game
                    .enable_sh2ee_world_fixes;
                state.look_candidates_scratch.clear();
                state
                    .look_candidates_scratch
                    .extend(state.combat_arena.ai.enemies.iter().map(|enemy| {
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
                    }));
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
                let is_cutscene = state
                    .drama_demo_session
                    .as_ref()
                    .is_some_and(|s| s.player.locks_gameplay_input());
                let is_combat_ready_with_target = state.combat_arena.player.mode
                    == sh2_core::CombatMode::Ready
                    && chosen_target.is_some_and(|t| t.is_combat_target);
                let head_suppressed = is_cutscene
                    || (state.combat_arena.player.mode != sh2_core::CombatMode::Free
                        && !is_combat_ready_with_target);

                for _ in 0..ticks_processed {
                    c.secondary_physics.step_if_enabled(
                        secondary_physics_enabled,
                        dt_physics,
                        auth_player_pos,
                        auth_player_yaw,
                    );
                    c.head_look.step(
                        eye_pos,
                        auth_player_yaw,
                        chosen_target.map(|t| t.position),
                        head_suppressed,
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

            let james_grapple_y_offset = if grappling_enemy_id == Some(4) {
                if has_apart_stair_anm {
                    sh2_core::combat::PS2_HUGGING_POS[1][1]
                } else {
                    -550.0
                }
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

            state.skin_matrices_scratch.reserve(c.skin_scratch.len());
            state.mirror_skin_matrices_scratch.clear();
            let build_mirror = state.active_test_room == TestRoomKind::RestroomStart
                || state
                    .sim_core
                    .scenario
                    .current_room
                    .eq_ignore_ascii_case("er01");
            if build_mirror {
                state
                    .mirror_skin_matrices_scratch
                    .reserve(c.skin_scratch.len());
            }
            for m_skin in &c.skin_scratch {
                let mut combined = [[0.0; 4]; 4];
                for r in 0..4 {
                    for col in 0..4 {
                        combined[r][col] = world_mat[r][0] * m_skin[0][col]
                            + world_mat[r][1] * m_skin[1][col]
                            + world_mat[r][2] * m_skin[2][col]
                            + world_mat[r][3] * m_skin[3][col];
                    }
                }
                state.skin_matrices_scratch.push(combined);
                if build_mirror {
                    state
                        .mirror_skin_matrices_scratch
                        .push(reflect_skin_matrix_across_x(combined, ER01_MIRROR_WALL_X));
                }
            }

            if !state.active_maria {
                let right_hand_socket =
                    sh2_renderer::skeletal::SkeletalSocketKind::JamesRightHand.spec();
                if let Some(&hand_pose) = c.pose_scratch.get(right_hand_socket.bone_index) {
                    weapon_attach_world = Some((world_mat, hand_pose));
                }

                // Extract Kick (`0x1e` = 30) and Tramp/Stomp (`0x1a` = 26) world bone transforms
                // for `shGetJamesFootPos` (`SLUS_202.28` `0x00110b60`).
                let extract_world_pose = |bone_idx: usize| -> Option<(glam::Vec3, [[f32; 3]; 3])> {
                    let local = c.pose_scratch.get(bone_idx)?;
                    let mut m = [[0.0f32; 4]; 4];
                    for r in 0..4 {
                        for col in 0..4 {
                            m[r][col] = world_mat[r][0] * local[0][col]
                                + world_mat[r][1] * local[1][col]
                                + world_mat[r][2] * local[2][col]
                                + world_mat[r][3] * local[3][col];
                        }
                    }
                    let pos = glam::Vec3::new(m[0][3], m[1][3], m[2][3]);
                    let rot = [
                        [m[0][0], m[0][1], m[0][2]],
                        [m[1][0], m[1][1], m[1][2]],
                        [m[2][0], m[2][1], m[2][2]],
                    ];
                    Some((pos, rot))
                };
                if let Some((pos, rot)) =
                    extract_world_pose(sh2_core::combat::JAMES_KICK_BONE_INDEX)
                {
                    state.combat_arena.player_bone_pose.kick_bone_pos = Some(pos);
                    state.combat_arena.player_bone_pose.kick_bone_rot = Some(rot);
                }
                if let Some((pos, rot)) =
                    extract_world_pose(sh2_core::combat::JAMES_TRAMP_BONE_INDEX)
                {
                    state.combat_arena.player_bone_pose.tramp_bone_pos = Some(pos);
                    state.combat_arena.player_bone_pose.tramp_bone_rot = Some(rot);
                }
            }
        }
    }

    // Attach James's equipped external weapon `.mdl` (`wp_*.mdl`) to right-hand bone `0x23` (`35`)
    // matching `SLUS_202.28` `Chacter/m3_wep.c` `shUpdateWeaponMatrixAfterAnime` (`0x00120120`),
    // and publish evaluated weapon bone 0 & bone 1 world transforms for `shGetJamesWeaponPos` (`0x00120220`).
    if !state.active_maria {
        if let Some((world_mat, hand_pose)) = weapon_attach_world {
            if let Some(wp) = state.ensure_james_weapon_asset_mut(equipped_weapon) {
                let socket = sh2_renderer::skeletal::SkeletalSocketKind::JamesRightHand.spec();
                sh2_renderer::skeletal::compute_weapon_skin_matrices_from_hand_pose_into(
                    world_mat,
                    &hand_pose,
                    &wp.model.parents,
                    &wp.bind_locals,
                    &wp.model.inv_initial_matrices,
                    &socket,
                    &mut wp.skin_scratch,
                );

                let mul4 = |a: [[f32; 4]; 4], b: [[f32; 4]; 4]| -> [[f32; 4]; 4] {
                    let mut out = [[0.0f32; 4]; 4];
                    for r in 0..4 {
                        for col in 0..4 {
                            out[r][col] = a[r][0] * b[0][col]
                                + a[r][1] * b[1][col]
                                + a[r][2] * b[2][col]
                                + a[r][3] * b[3][col];
                        }
                    }
                    out
                };
                let bone0_world = mul4(world_mat, hand_pose);
                let bone1_world = if wp.bind_locals.len() >= 2 {
                    mul4(bone0_world, wp.bind_locals[1])
                } else {
                    bone0_world
                };
                state.combat_arena.player_bone_pose.weapon_bone0_pos = Some(glam::Vec3::new(
                    bone0_world[0][3],
                    bone0_world[1][3],
                    bone0_world[2][3],
                ));
                state.combat_arena.player_bone_pose.weapon_bone1_pos = Some(glam::Vec3::new(
                    bone1_world[0][3],
                    bone1_world[1][3],
                    bone1_world[2][3],
                ));
                state.combat_arena.player_bone_pose.weapon_bone1_rot = Some([
                    [bone1_world[0][0], bone1_world[0][1], bone1_world[0][2]],
                    [bone1_world[1][0], bone1_world[1][1], bone1_world[1][2]],
                    [bone1_world[2][0], bone1_world[2][1], bone1_world[2][2]],
                ]);
            }
        }
    }
}

pub(super) fn evaluate_cutscene_actors_skinning(state: &mut AppState) {
    let campaign_in_demo = matches!(
        state.campaign_orchestrator.as_ref().map(|o| &o.phase),
        Some(sh2_core::campaign::CampaignPhase::DramaDemo { .. })
    );
    let Some(ref mut session) = state.drama_demo_session else {
        return;
    };
    if !session.player.locks_gameplay_input() && !campaign_in_demo {
        return;
    }
    let build_mirror = state.active_test_room == TestRoomKind::RestroomStart
        || session.player.info.stage_name == "er01";

    let has_flashlight = state.sim_core.scenario.has_flashlight();
    let enable_cutscene_unequip = state
        .menu_ctrl
        .options_menu
        .draft_config
        .game
        .enable_cutscene_unequip;
    let cutscene_jms_right_hand_pose = sh2_core::effective_right_hand_pose(
        state.combat_arena.player.weapon,
        enable_cutscene_unequip,
        true,
    );
    // Clamp to `[0, max_scene_frame]` (`total_frames - 1`) so sub-frame interpolation on the final
    // tick never blends across into a concatenated next cutscene clip in `.anm`/`.cls` (`SH2-223`).
    let scene_frame = session
        .player
        .scene_frame
        .clamp(0.0, session.player.max_scene_frame());
    for (idx, (actor, asset_opt)) in session
        .player
        .actors
        .iter()
        .zip(session.actor_assets.iter_mut())
        .enumerate()
    {
        let Some(ref mut asset) = asset_opt else {
            continue;
        };
        if !actor.visible {
            continue;
        }
        // `DemoJamesCheckModelParts` (`SLUS_202.28` `0x00104514`): hide pocket flashlight (`0x15` = 21)
        // on cutscene James when the player does not possess the flashlight item yet, and apply
        // `CutsceneUnequip` (`RemoveWeaponFromCutscene.cpp`) to right-hand weapon pose.
        if actor.actor_name.to_ascii_lowercase().contains("jms") {
            asset.gpu_mesh.set_pose_visible(0x15, has_flashlight);
            asset
                .gpu_mesh
                .set_right_hand_pose(cutscene_jms_right_hand_pose);
        }

        // 1. Evaluate `.cls` facial morph cluster weights & upload morphed vertices if present (`clani.c`)
        let cls_frame = actor.global_cls_frame(scene_frame);
        if let Some(ref cls) = asset.cls {
            cls.evaluate_global_frame_into(cls_frame, false, &mut asset.cluster_weights_scratch);
            asset.model.apply_cluster_weights_into(
                &asset.cluster_weights_scratch,
                &mut asset.morphed_positions_scratch,
            );
            asset.gpu_mesh.update_morphed_positions(
                &state.render_ctx.queue,
                &asset.model,
                &asset.morphed_positions_scratch,
                &mut asset.gpu_vertex_scratch,
            );
        }

        // 2. Evaluate `.anm` skeletal bone transforms at `actor_frame` (`scene_frame + anm_frame_offset`),
        // bridging sparse 10 Hz / 15 Hz hold frames (`t == 0`) via `sample_span_at` so motion plays
        // smoothly at full 30/60+ FPS instead of stepping 1 frame and freezing for 2 hold frames.
        if asset.anm.frames.is_empty() {
            continue;
        }
        let actor_frame = actor.global_anm_frame(scene_frame);
        let (f0, f1, frac) = asset.anm.sample_span_at(actor_frame);

        interpolate_frames_into(
            &asset.anm.frames[f0],
            &asset.anm.frames[f1],
            frac,
            &mut asset.frame_scratch_a,
        );
        evaluate_pose_into(
            &asset.model.parents,
            &asset.bind_locals,
            &asset.frame_scratch_a,
            &mut asset.pose_scratch,
        );
        compute_skin_matrices_with_inv_into(
            &asset.pose_scratch,
            &asset.model.inv_initial_matrices,
            &mut asset.skin_scratch,
        );

        let world_mat = actor.world_matrix_row_major();
        if let Some(mirror_buf) = session.actor_mirror_skin_scratch.get_mut(idx) {
            mirror_buf.clear();
            if build_mirror {
                mirror_buf.reserve(asset.skin_scratch.len());
            }
        }
        for m_skin in &mut asset.skin_scratch {
            let orig = *m_skin;
            for r in 0..4 {
                for col in 0..4 {
                    m_skin[r][col] = world_mat[r][0] * orig[0][col]
                        + world_mat[r][1] * orig[1][col]
                        + world_mat[r][2] * orig[2][col]
                        + world_mat[r][3] * orig[3][col];
                }
            }
            if build_mirror {
                if let Some(mirror_buf) = session.actor_mirror_skin_scratch.get_mut(idx) {
                    mirror_buf.push(reflect_skin_matrix_across_x(*m_skin, ER01_MIRROR_WALL_X));
                }
            }
        }
    }
}

pub(super) fn evaluate_enemy_skinning(state: &mut AppState, alpha: f32) -> Vec<SkinnedEnemyDraw> {
    let is_combat_arena = state.active_test_room == TestRoomKind::CombatArena;
    let is_campaign = state.campaign_orchestrator.is_some();
    if (!is_combat_arena && !is_campaign) || state.combat_arena.ai.enemies.is_empty() {
        return Vec::new();
    }

    // Collect enemy pose snapshots before borrowing `enemy_assets` mutably.
    let player_pos = state.sim_core.scenario.player_position;
    let is_outdoor = state.combat_arena.ai.is_outdoor;
    /// Outdoor sleep/draw cull radius squared (`15000.0 mm`, `enCheckSleepIn` `SLUS_202.28`
    /// `0x00142950`, `Enemy/en_common.c:1093-1095`, gated on `BgIsOut(0) != 0`).
    const CAMPAIGN_OUTDOOR_DRAW_CULL_SQ_MM2: f32 = 15_000.0 * 15_000.0;
    /// Exact `sh2chara` sub-character pool capacity (`0x20` = `32`, `SLUS_202.28`
    /// `shCharacterInitSubCharacter` `0x0011dbe0`, `Chacter/m3_sc.c:714-721`).
    const SH2CHARA_SUB_POOL_MAX: usize = 0x20;

    let snapshots: Vec<_> = if is_combat_arena {
        let active_idx = state.combat_enemy_idx % state.combat_arena.ai.enemies.len();
        let enemy = &state.combat_arena.ai.enemies[active_idx];
        let (enemy_pos, enemy_yaw) = enemy.interpolated_pose(alpha);
        vec![(
            enemy.id(),
            enemy.species(),
            enemy_pos,
            enemy_yaw,
            enemy.is_grappling_player,
            enemy.anim().evaluate_blended_cursor_at_alpha(alpha),
        )]
    } else {
        state
            .combat_arena
            .ai
            .enemies
            .iter()
            .filter(|enemy| {
                if enemy.is_sleeping {
                    return false;
                }
                if is_outdoor {
                    let d = enemy.position() - player_pos;
                    if d.x * d.x + d.z * d.z > CAMPAIGN_OUTDOOR_DRAW_CULL_SQ_MM2 {
                        return false;
                    }
                }
                true
            })
            .take(SH2CHARA_SUB_POOL_MAX)
            .map(|enemy| {
                let (enemy_pos, enemy_yaw) = enemy.interpolated_pose(alpha);
                (
                    enemy.id(),
                    enemy.species(),
                    enemy_pos,
                    enemy_yaw,
                    enemy.is_grappling_player,
                    enemy.anim().evaluate_blended_cursor_at_alpha(alpha),
                )
            })
            .collect()
    };

    let mut out = Vec::with_capacity(snapshots.len());
    for (
        enemy_id,
        enemy_species,
        enemy_pos,
        enemy_yaw,
        is_grappling,
        (prev_cursor, cur_cursor, blend),
    ) in snapshots
    {
        if let Some(ea) = state.ensure_enemy_asset_for_species_mut(enemy_species, false) {
            let frame_count = ea.anm.frames.len();
            if frame_count > 0 {
                let f0 = (cur_cursor.0 as usize) % frame_count;
                let f1 = (cur_cursor.1 as usize) % frame_count;
                let frame_alpha = cur_cursor.2;

                interpolate_frames_into(
                    &ea.anm.frames[f0],
                    &ea.anm.frames[f1],
                    frame_alpha,
                    &mut ea.frame_scratch_a,
                );

                if let Some(prev) = prev_cursor {
                    if blend < 1.0 {
                        let pf0 = (prev.0 as usize) % frame_count;
                        let pf1 = (prev.1 as usize) % frame_count;
                        interpolate_frames_into(
                            &ea.anm.frames[pf0],
                            &ea.anm.frames[pf1],
                            prev.2,
                            &mut ea.frame_scratch_b,
                        );
                        blend_frame_in_place(&ea.frame_scratch_b, blend, &mut ea.frame_scratch_a);
                    }
                }

                evaluate_pose_into(
                    &ea.model.parents,
                    &ea.bind_locals,
                    &ea.frame_scratch_a,
                    &mut ea.pose_scratch,
                );
                compute_skin_matrices_with_inv_into(
                    &ea.pose_scratch,
                    &ea.model.inv_initial_matrices,
                    &mut ea.skin_scratch,
                );

                let (es, ec_yaw) = enemy_yaw.sin_cos();
                let y_offset = bestiary_id_for_species(enemy_species)
                    .map(|species| {
                        let anchor = sh2_core::combat::GrappleAnchor::for_species(species);
                        if is_grappling {
                            anchor.vertical_offset
                        } else {
                            anchor.default_height_offset
                        }
                    })
                    .unwrap_or(0.0);
                let ey = enemy_pos.y + y_offset;
                let world_mat = [
                    [ec_yaw, 0.0, es, enemy_pos.x],
                    [0.0, 1.0, 0.0, ey],
                    [-es, 0.0, ec_yaw, enemy_pos.z],
                    [0.0, 0.0, 0.0, 1.0],
                ];

                for m_skin in &mut ea.skin_scratch {
                    let orig = *m_skin;
                    for r in 0..4 {
                        for col in 0..4 {
                            m_skin[r][col] = world_mat[r][0] * orig[0][col]
                                + world_mat[r][1] * orig[1][col]
                                + world_mat[r][2] * orig[2][col]
                                + world_mat[r][3] * orig[3][col];
                        }
                    }
                }

                out.push(SkinnedEnemyDraw {
                    enemy_id,
                    species: enemy_species,
                    skin_matrices: ea.skin_scratch.clone(),
                });
            }
        }
    }

    out
}

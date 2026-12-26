//! Cutscene `.dds`/`.cls` actor skinning and enemy AI skeletal skinning (`CombatArena` & `Campaign`).

use crate::state::AppState;
use sh2_assets::formats::anm::{
    blend_frame_in_place, compute_skin_matrices_with_inv_into, evaluate_pose_into,
    interpolate_frames_into,
};
use sh2_ui::menu::TestRoomKind;

use super::{reflect_skin_matrix_across_x, ER01_MIRROR_WALL_X};

/// Per-frame enemy pose & animation cursor snapshot reused via `AppState::enemy_skin_snapshots_scratch`
/// to avoid per-frame `Vec` allocations during enemy skinning (`SH2-296`).
#[derive(Clone, Copy)]
pub(crate) struct EnemySkinSnapshot {
    pub enemy_idx: usize,
    pub enemy_id: u32,
    pub species: sh2_core::ai::creatures::EnemySpecies,
    pub pos: glam::Vec3,
    pub yaw: f32,
    pub rot_x: f32,
    pub rot_z: f32,
    pub is_grappling: bool,
    pub prev_cursor: Option<(u32, u32, f32)>,
    pub cur_cursor: (u32, u32, f32),
    pub blend: f32,
}

/// Skinned enemy draw payload produced by [`evaluate_enemy_skinning`] for both `CombatArena`
/// and `Campaign` modes (`AGENTS.md` §1).
pub(crate) struct SkinnedEnemyDraw {
    pub enemy_id: u32,
    pub species: sh2_core::ai::creatures::EnemySpecies,
    pub pos: glam::Vec3,
    pub yaw: f32,
    pub skin_matrices: Vec<[[f32; 4]; 4]>,
    /// Column-major world-space bone transforms (`world_mat * pose_scratch[i]`) for PS2 `.kg1`
    /// stencil & drop-shadow extrusion (`sh2shd_add_char` `0x001a20b0`, `SH2-397`).
    pub world_bone_matrices: Vec<[[f32; 4]; 4]>,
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

pub(crate) fn evaluate_cutscene_actors_skinning(state: &mut AppState) {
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
        .original_config
        .game
        .enable_cutscene_unequip;
    let cutscene_jms_right_hand_pose = sh2_core::effective_right_hand_pose(
        state.combat_arena.player.weapon,
        enable_cutscene_unequip,
        true,
    );
    let cutscene_jms_left_hand_pose = sh2_core::effective_left_hand_pose(
        state.combat_arena.player.weapon,
        sh2_core::combat::PlayerHandPoseState::Idle,
        enable_cutscene_unequip,
        true,
    );
    // Clamp to `[0, max_scene_frame]` (`total_frames - 1`) so sub-frame interpolation on the final
    // tick never blends across into a concatenated next cutscene clip in `.anm`/`.cls` (`SH2-223`).
    let scene_frame = session
        .player
        .scene_frame
        .clamp(0.0, session.player.max_scene_frame());
    session.cached_james_chest_light = None;
    session.cached_handgun_muzzle_ray = None;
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
        let lower_name = actor.actor_name.to_ascii_lowercase();
        let is_james = lower_name.contains("jms");
        let is_pyramid_head = actor.anim_info.is_some_and(|info| info.kind_id == 0x0208)
            || lower_name.starts_with("red");
        let is_handgun = actor.anim_info.is_some_and(|info| info.kind_id == 0x040d)
            || lower_name.contains("handgun");
        if is_james {
            asset.gpu_mesh.set_pose_visible(0x15, has_flashlight);
            asset
                .gpu_mesh
                .set_right_hand_pose(cutscene_jms_right_hand_pose);
            asset
                .gpu_mesh
                .set_left_hand_pose(cutscene_jms_left_hand_pose);
        }
        // `shCharacterSetWeaponRED` (`SLUS_202.28` `0x0011caf0` / `sh2pc.exe` `FUN_0053d780`
        // `0x0053d780`, called with `0` at Stage 9 `0x0059909a` during `sankaku1` `demo_no == 14`):
        // hide Great Knife (`pose_index == 3`) on `red.mdl` during unarmed-PH cutscenes.
        if is_pyramid_head {
            sh2_renderer::skeletal::set_enemy_weapon_visible(
                &mut asset.gpu_mesh,
                sh2_renderer::skeletal::EnemyModelKey::Red,
                sh2_core::demo_pyramid_head_has_great_knife(session.player.info.demo_no),
            );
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
        if is_james {
            if let Some(bone3) = asset.pose_scratch.get(3) {
                let wb3 = sh2_assets::formats::anm::mat4_mul(world_mat, *bone3);
                let b3_pos = glam::Vec3::new(wb3[0][3], wb3[1][3], wb3[2][3]);
                let b3_rot = [
                    [wb3[0][0], wb3[0][1], wb3[0][2]],
                    [wb3[1][0], wb3[1][1], wb3[1][2]],
                    [wb3[2][0], wb3[2][1], wb3[2][2]],
                ];
                session.cached_james_chest_light = Some(
                    sh2_core::timing::FlashlightSweepState::compute_chest_bone_light_original(
                        b3_pos, &b3_rot,
                    ),
                );
            }
        }
        if is_handgun {
            if let Some(bone0) = asset.pose_scratch.first() {
                let wb0 = sh2_assets::formats::anm::mat4_mul(world_mat, *bone0);
                session.cached_handgun_muzzle_ray =
                    Some(sh2_core::compute_demo_handgun_muzzle_ray(&wb0));
            }
        }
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

pub(crate) fn evaluate_enemy_skinning(state: &mut AppState, alpha: f32) {
    state.skinned_enemies_count = 0;
    let is_combat_arena = state.active_test_room == TestRoomKind::CombatArena;
    let is_campaign = state.campaign_orchestrator.is_some();
    if (!is_combat_arena && !is_campaign) || state.combat_arena.ai.enemies.is_empty() {
        return;
    }

    // Collect enemy pose snapshots into reusable scratch before borrowing `enemy_assets` mutably.
    let player_pos = state.sim_core.scenario.player_position;
    let is_outdoor = state.combat_arena.ai.is_outdoor;
    /// Outdoor sleep/draw cull radius squared (`15000.0 mm`, `enCheckSleepIn` `SLUS_202.28`
    /// `0x00142950`, `Enemy/en_common.c:1093-1095`, gated on `BgIsOut(0) != 0`).
    const CAMPAIGN_OUTDOOR_DRAW_CULL_SQ_MM2: f32 = 15_000.0 * 15_000.0;
    /// Exact `sh2chara` sub-character pool capacity (`0x20` = `32`, `SLUS_202.28`
    /// `shCharacterInitSubCharacter` `0x0011dbe0`, `Chacter/m3_sc.c:714-721`).
    const SH2CHARA_SUB_POOL_MAX: usize = 0x20;

    state.enemy_skin_snapshots_scratch.clear();
    if is_combat_arena {
        let active_idx = state.combat_enemy_idx % state.combat_arena.ai.enemies.len();
        let enemy = &state.combat_arena.ai.enemies[active_idx];
        let (enemy_pos, enemy_yaw) = enemy.interpolated_pose(alpha);
        let (rot_x, rot_z) = enemy.orientation_xz();
        let (prev_cursor, cur_cursor, blend) = enemy.anim().evaluate_blended_cursor_at_alpha(alpha);
        state.enemy_skin_snapshots_scratch.push(EnemySkinSnapshot {
            enemy_idx: active_idx,
            enemy_id: enemy.id(),
            species: enemy.species(),
            pos: enemy_pos,
            yaw: enemy_yaw,
            rot_x,
            rot_z,
            is_grappling: enemy.is_grappling_player,
            prev_cursor,
            cur_cursor,
            blend,
        });
    } else {
        for (enemy_idx, enemy) in state
            .combat_arena
            .ai
            .enemies
            .iter()
            .enumerate()
            .filter(|(_, enemy)| {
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
        {
            let (enemy_pos, enemy_yaw) = enemy.interpolated_pose(alpha);
            let (rot_x, rot_z) = enemy.orientation_xz();
            let (prev_cursor, cur_cursor, blend) =
                enemy.anim().evaluate_blended_cursor_at_alpha(alpha);
            state.enemy_skin_snapshots_scratch.push(EnemySkinSnapshot {
                enemy_idx,
                enemy_id: enemy.id(),
                species: enemy.species(),
                pos: enemy_pos,
                yaw: enemy_yaw,
                rot_x,
                rot_z,
                is_grappling: enemy.is_grappling_player,
                prev_cursor,
                cur_cursor,
                blend,
            });
        }
    }

    let mut skinned_scratch = std::mem::take(&mut state.skinned_enemies_scratch);
    let snapshot_count = state.enemy_skin_snapshots_scratch.len();
    let mut out_idx = 0usize;
    for snap_i in 0..snapshot_count {
        let snap = state.enemy_skin_snapshots_scratch[snap_i];
        let enemy_id = snap.enemy_id;
        let enemy_species = snap.species;
        let enemy_pos = snap.pos;
        let enemy_yaw = snap.yaw;
        let rot_x = snap.rot_x;
        let rot_z = snap.rot_z;
        let is_grappling = snap.is_grappling;
        let prev_cursor = snap.prev_cursor;
        let cur_cursor = snap.cur_cursor;
        let blend = snap.blend;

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
                // In standalone Combat Arena (`is_combat_arena`), enemies spawn at `y = 0.0` so
                // ceiling/hover species need `default_height_offset` (`-PS2_HUGGING_POS[i][1]`).
                // In live campaign (`!is_combat_arena`), `FleshLipsController` (`-1640.0` mm,
                // `enIKEInitData` `0x00150b50`) and `MaryBossController` (`-16920.7` mm,
                // `stage_end_recovery` `0x007b1388`) already maintain their authentic PS2 world Y
                // coordinate — adding `default_height_offset` again double-offsets them through
                // the ceiling (`SH2-385`).
                let y_offset = if is_combat_arena {
                    bestiary_id_for_species(enemy_species)
                        .map(|species| {
                            let anchor = sh2_core::combat::GrappleAnchor::for_species(species);
                            if is_grappling {
                                anchor.vertical_offset
                            } else {
                                anchor.default_height_offset
                            }
                        })
                        .unwrap_or(0.0)
                } else {
                    0.0
                };
                let ey = enemy_pos.y + y_offset;
                let world_mat = if rot_x != 0.0 || rot_z != 0.0 {
                    // `sceVu0RotMatrix` (`SLUS_202.28` `0x002089b0`) / `UpdateMatrix` (`0x0011d200`):
                    // `R_x(rot_x) * R_y(yaw) * R_z(rot_z)` (`EulerRot::XYZ`) for `enTYUCheckNearWall`
                    // (`0x00167090`) & `enTYUCtrlOnCeiling` (`0x00166050`).
                    let m =
                        glam::Mat4::from_translation(glam::Vec3::new(enemy_pos.x, ey, enemy_pos.z))
                            * glam::Mat4::from_euler(glam::EulerRot::XYZ, rot_x, enemy_yaw, rot_z);
                    m.transpose().to_cols_array_2d()
                } else {
                    [
                        [ec_yaw, 0.0, es, enemy_pos.x],
                        [0.0, 1.0, 0.0, ey],
                        [-es, 0.0, ec_yaw, enemy_pos.z],
                        [0.0, 0.0, 0.0, 1.0],
                    ]
                };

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

                if out_idx == skinned_scratch.len() {
                    skinned_scratch.push(SkinnedEnemyDraw {
                        enemy_id,
                        species: enemy_species,
                        pos: glam::Vec3::ZERO,
                        yaw: 0.0,
                        skin_matrices: Vec::new(),
                        world_bone_matrices: Vec::new(),
                    });
                }
                let slot = &mut skinned_scratch[out_idx];
                slot.enemy_id = enemy_id;
                slot.species = enemy_species;
                slot.pos = glam::Vec3::new(enemy_pos.x, ey, enemy_pos.z);
                slot.yaw = enemy_yaw;
                slot.skin_matrices.clear();
                slot.skin_matrices.extend_from_slice(&ea.skin_scratch);
                slot.world_bone_matrices.clear();
                let world_col = glam::Mat4::from_cols_array_2d(&world_mat).transpose();
                slot.world_bone_matrices.reserve(ea.pose_scratch.len());
                for local_row in &ea.pose_scratch {
                    let local_col = glam::Mat4::from_cols_array_2d(local_row).transpose();
                    slot.world_bone_matrices
                        .push((world_col * local_col).to_cols_array_2d());
                }
                // Feed evaluated world-space bone matrices back into `EnemyActor` so bone-driven
                // attack hitboxes (`shGetEnemyREDAttackPos` bone 36, `shGetEnemyPAPAttackPos`
                // bone 14, `shGetEnemyIKEAttackPos` bone 5) use live poses (`SH2-408`).
                if let Some(actor) = state.combat_arena.ai.enemies.get_mut(snap.enemy_idx) {
                    actor.world_bone_matrices.clear();
                    actor.world_bone_matrices.extend(
                        slot.world_bone_matrices
                            .iter()
                            .map(glam::Mat4::from_cols_array_2d),
                    );
                }
                out_idx += 1;
            }
        }
    }

    state.skinned_enemies_scratch = skinned_scratch;
    state.skinned_enemies_count = out_idx;
}

/// Evaluates skeletal skinning matrices for live companion Maria (`0x0105`, `lll_mar.mdl` +
/// `lll_mar.anm`, `pmaria_anim` `SLUS_202.28` `0x00397090`) into `state.companion_maria.skin_scratch`.
pub(crate) fn evaluate_companion_maria_skinning(state: &mut AppState, alpha: f32) {
    if state.active_maria || !state.combat_arena.ai.maria.is_present {
        if let Some(ref mut mar) = state.companion_maria {
            mar.skin_scratch.clear();
        }
        return;
    }
    let Some(ref mut mar_asset) = state.companion_maria else {
        return;
    };
    let frame_count = mar_asset.anm.frames.len();
    if frame_count == 0 {
        return;
    }
    let (maria_pos, maria_yaw) = state.combat_arena.ai.maria.interpolated_pose(alpha);
    let (prev_cursor, cur_cursor, blend) = state
        .combat_arena
        .ai
        .maria
        .anim
        .evaluate_blended_cursor_at_alpha(alpha);
    let f0 = (cur_cursor.0 as usize) % frame_count;
    let f1 = (cur_cursor.1 as usize) % frame_count;
    interpolate_frames_into(
        &mar_asset.anm.frames[f0],
        &mar_asset.anm.frames[f1],
        cur_cursor.2,
        &mut mar_asset.frame_scratch_a,
    );
    if let Some(prev) = prev_cursor {
        if blend < 1.0 {
            let pf0 = (prev.0 as usize) % frame_count;
            let pf1 = (prev.1 as usize) % frame_count;
            interpolate_frames_into(
                &mar_asset.anm.frames[pf0],
                &mar_asset.anm.frames[pf1],
                prev.2,
                &mut mar_asset.frame_scratch_b,
            );
            blend_frame_in_place(
                &mar_asset.frame_scratch_b,
                blend,
                &mut mar_asset.frame_scratch_a,
            );
        }
    }
    evaluate_pose_into(
        &mar_asset.model.parents,
        &mar_asset.bind_locals,
        &mar_asset.frame_scratch_a,
        &mut mar_asset.pose_scratch,
    );
    compute_skin_matrices_with_inv_into(
        &mar_asset.pose_scratch,
        &mar_asset.model.inv_initial_matrices,
        &mut mar_asset.skin_scratch,
    );

    let (ms, mc) = maria_yaw.sin_cos();
    let world_mat = [
        [mc, 0.0, ms, maria_pos.x],
        [0.0, 1.0, 0.0, maria_pos.y],
        [-ms, 0.0, mc, maria_pos.z],
        [0.0, 0.0, 0.0, 1.0],
    ];
    for m_skin in &mut mar_asset.skin_scratch {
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
}

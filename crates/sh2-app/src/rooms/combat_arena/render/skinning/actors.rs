//! Enemy AI and companion Maria skeletal skinning (`CombatArena` & `Campaign`).

use crate::state::AppState;
use sh2_assets::formats::anm::{
    blend_frame_in_place, compute_skin_matrices_with_inv_into, evaluate_pose_into,
    interpolate_frames_into,
};
use sh2_ui::menu::TestRoomKind;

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
    pub is_dead: bool,
    pub is_downed: bool,
    pub is_non_upright: bool,
    pub anim_clip_finished_or_static: bool,
    pub last_hit_snapshot: Option<sh2_core::ai::EnemyHitSnapshot>,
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

#[inline]
fn is_enemy_non_upright_pose(controller: &sh2_core::ai::ActiveEnemy) -> bool {
    use sh2_core::ai::creatures::mannequin::MknState;
    match controller {
        sh2_core::ai::ActiveEnemy::LyingFigure(e) => e.is_crawling,
        // `enMKNCtrlWaitFall` (`0x00154010`), `enMKNCtrlWaitJump` (`0x00154590`), and
        // `enMKNCtrlMannequin2` (`0x00153e40`) keep `is_downed() == false` while airborne,
        // landing flat, or lying prone/standing up in event sequences (`SH2-517` review).
        sh2_core::ai::ActiveEnemy::Mannequin(e) => {
            matches!(e.state, MknState::Fall | MknState::Fall2 | MknState::Event)
        }
        _ => false,
    }
}

pub(crate) fn evaluate_enemy_skinning_with_dt(state: &mut AppState, alpha: f32, step_dt: f32) {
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
        let anim = enemy.anim();
        let clip = anim.current_clip();
        let anim_clip_finished_or_static =
            clip.start_frame == clip.end_frame || anim.is_clip_finished();
        state.enemy_skin_snapshots_scratch.push(EnemySkinSnapshot {
            enemy_idx: active_idx,
            enemy_id: enemy.id(),
            species: enemy.species(),
            pos: enemy_pos,
            yaw: enemy_yaw,
            rot_x,
            rot_z,
            is_grappling: enemy.is_grappling_player,
            is_dead: enemy.is_dead(),
            is_downed: enemy.is_downed(),
            is_non_upright: is_enemy_non_upright_pose(&enemy.controller),
            anim_clip_finished_or_static,
            last_hit_snapshot: enemy.last_hit_snapshot,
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
            let anim = enemy.anim();
            let clip = anim.current_clip();
            let anim_clip_finished_or_static =
                clip.start_frame == clip.end_frame || anim.is_clip_finished();
            state.enemy_skin_snapshots_scratch.push(EnemySkinSnapshot {
                enemy_idx,
                enemy_id: enemy.id(),
                species: enemy.species(),
                pos: enemy_pos,
                yaw: enemy_yaw,
                rot_x,
                rot_z,
                is_grappling: enemy.is_grappling_player,
                is_dead: enemy.is_dead(),
                is_downed: enemy.is_downed(),
                is_non_upright: is_enemy_non_upright_pose(&enemy.controller),
                anim_clip_finished_or_static,
                last_hit_snapshot: enemy.last_hit_snapshot,
                prev_cursor,
                cur_cursor,
                blend,
            });
        }
    }

    let mut skinned_scratch = std::mem::take(&mut state.skinned_enemies_scratch);
    let enable_enemy_foot_ik = state
        .menu_ctrl
        .options_menu
        .original_config
        .game
        .enable_foot_ik;
    let enable_hit_react = state
        .menu_ctrl
        .options_menu
        .original_config
        .game
        .enable_hit_reaction_springs;
    let enable_corpse_ragdoll = state
        .menu_ctrl
        .options_menu
        .original_config
        .game
        .enable_corpse_ragdoll;
    let low_ram_mode = state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .handheld_low_ram_mode;
    let cutscene_active = state
        .drama_demo_session
        .as_ref()
        .is_some_and(|s| s.player.locks_gameplay_input())
        || state.campaign_orchestrator.as_ref().is_some_and(|o| {
            matches!(
                o.phase,
                sh2_core::campaign::CampaignPhase::DramaDemo { .. }
                    | sh2_core::campaign::CampaignPhase::FmvPlayback { .. }
            )
        });
    let post_pose_dt = if (enable_enemy_foot_ik || enable_hit_react || enable_corpse_ragdoll)
        && !cutscene_active
    {
        step_dt
    } else {
        0.0
    };
    let mut foot_ik_solvers = std::mem::take(&mut state.enemy_foot_ik_solvers);
    let mut corpse_settle_cache = std::mem::take(&mut state.enemy_corpse_settle_cache);
    let mut hit_react_system = std::mem::take(&mut state.enemy_hit_react_system);
    let mut ragdoll_system = std::mem::take(&mut state.enemy_ragdoll_system);
    let mut pose_ik_scratch = std::mem::take(&mut state.enemy_pose_ik_scratch);
    let collision_world = std::mem::take(&mut state.sim_core.collision);
    let mut enemies = std::mem::take(&mut state.combat_arena.ai.enemies);
    let static_bvh = state.static_contact_bvh.take();
    let vis_filter = state.active_map_visibility_filter.take();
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
                if let Some(actor) = enemies.get_mut(snap.enemy_idx) {
                    actor.world_bone_matrices.clear();
                    actor.world_bone_matrices.extend(
                        slot.world_bone_matrices
                            .iter()
                            .map(glam::Mat4::from_cols_array_2d),
                    );
                }
                // Presentation-only post-writeback layer (`SH2-517`..`SH2-520`): strictly updates
                // `slot` skinning & shadow matrices without touching `EnemyActor::world_bone_matrices`.
                if enable_enemy_foot_ik || enable_hit_react || enable_corpse_ragdoll {
                    super::post_pose::apply_enemy_post_pose_modifiers(
                        enable_enemy_foot_ik,
                        enable_hit_react,
                        enable_corpse_ragdoll,
                        low_ram_mode,
                        super::post_pose::EnemyPostPoseGate {
                            enemy_id,
                            species: enemy_species,
                            is_dead: snap.is_dead,
                            is_downed: snap.is_downed,
                            is_grappling: snap.is_grappling,
                            is_crawling: snap.is_non_upright,
                            cutscene_active,
                            anim_clip_finished_or_static: snap.anim_clip_finished_or_static,
                            last_hit_snapshot: snap.last_hit_snapshot,
                        },
                        world_mat,
                        post_pose_dt,
                        &collision_world,
                        static_bvh.as_ref(),
                        vis_filter.as_ref(),
                        &ea.model.parents,
                        &ea.model.inv_initial_matrices,
                        &ea.pose_scratch,
                        &mut pose_ik_scratch,
                        &mut ea.skin_scratch,
                        &mut foot_ik_solvers,
                        &mut corpse_settle_cache,
                        &mut hit_react_system,
                        &mut ragdoll_system,
                        slot,
                    );
                }
                out_idx += 1;
            }
        }
    }

    state.sim_core.collision = collision_world;
    state.combat_arena.ai.enemies = enemies;
    state.static_contact_bvh = static_bvh;
    state.active_map_visibility_filter = vis_filter;
    state.enemy_foot_ik_solvers = foot_ik_solvers;
    state.enemy_corpse_settle_cache = corpse_settle_cache;
    state.enemy_hit_react_system = hit_react_system;
    state.enemy_ragdoll_system = ragdoll_system;
    state.enemy_pose_ik_scratch = pose_ik_scratch;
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

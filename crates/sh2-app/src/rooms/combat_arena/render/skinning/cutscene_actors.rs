//! Cutscene `.dds`/`.cls` actor skeletal skinning, hand-held flashlight resolution
//! (`SLUS_202.28` `shGetJamesLightPos_Calc` `0x0010fae0` / `shGetJamesLightPos_Calc_Hand`
//! `0x0010f840`; retail PC `sh2pc.exe` `FUN_00536d70` / `FUN_00536b90`), and handgun muzzle
//! ray extraction.

use crate::state::AppState;
use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into,
};
use sh2_core::timing::FlashlightSweepState;
use sh2_ui::menu::TestRoomKind;

use super::{reflect_skin_matrix_across_x, ER01_MIRROR_WALL_X};

/// Evaluates `.cls` morphs, `.anm` skeletal bone transforms, mirror reflections, handgun muzzle
/// ray, and James's chest-pocket vs. hand-held (`i_j_light_pos` `0x0418`/`0x0705`) flashlight ray
/// for the active `DramaDemo` session (`SH2-223`, `SH2-355`, `SH2-425`).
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
    // Pre-scan for a visible hand-held flashlight actor (`0x0418` `i_j_light_pos` or fallback
    // `0x0705`) so `DemoJamesCheckModelParts` (`SLUS_202.28` `0x001044d0`, `Chacter/m3_djames.c:26`)
    // hides James's pocket flashlight mesh (`pose_index == 0x15`) while he holds it in his hand.
    let has_hand_flashlight = session
        .player
        .actors
        .iter()
        .zip(session.actor_assets.iter())
        .any(|(actor, asset_opt)| {
            actor.visible
                && asset_opt
                    .as_ref()
                    .is_some_and(|asset| !asset.anm.frames.is_empty())
                && actor.anim_info.is_some_and(|info| {
                    FlashlightSweepState::is_hand_flashlight_kind_id(info.kind_id)
                })
        });

    let mut chest_light = None;
    let mut hand_light_0418 = None;
    let mut hand_light_0705 = None;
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
        // `DemoJamesCheckModelParts` (`SLUS_202.28` `0x001044d0`): hide pocket flashlight (`0x15` = 21)
        // when the player does not possess the flashlight item yet OR when hand-held mode is active
        // (`(*(uint *)(_sh2jms + 4) & 0x8000) != 0`), and apply `CutsceneUnequip`
        // (`RemoveWeaponFromCutscene.cpp`) to right-hand weapon pose.
        let lower_name = actor.actor_name.to_ascii_lowercase();
        let kind_id = actor.anim_info.map_or(0, |info| info.kind_id);
        let is_james = lower_name.contains("jms");
        let is_pyramid_head = kind_id == 0x0208 || lower_name.starts_with("red");
        let is_handgun = kind_id == 0x040d || lower_name.contains("handgun");
        if is_james {
            asset
                .gpu_mesh
                .set_pose_visible(0x15, has_flashlight && !has_hand_flashlight);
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
                chest_light = Some(FlashlightSweepState::compute_chest_bone_light_original(
                    b3_pos, &b3_rot,
                ));
            }
        }
        if FlashlightSweepState::is_hand_flashlight_kind_id(kind_id) {
            if let Some(bone0) = asset.pose_scratch.first() {
                let wb0 = sh2_assets::formats::anm::mat4_mul(world_mat, *bone0);
                let ray = FlashlightSweepState::compute_hand_light_ray(&wb0);
                if kind_id == FlashlightSweepState::HAND_FLASHLIGHT_CHARA_ID {
                    hand_light_0418 = Some(ray);
                } else {
                    hand_light_0705 = Some(ray);
                }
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

    // `shGetJamesLightPos_Calc` (`0x0010fae0`) / `shGetJamesLightPos_Calc_Hand` (`0x0010f840`):
    // prioritize visible `0x0418` (`i_j_light_pos`), fallback `0x0705`, then James bone 3 chest.
    session.cached_james_chest_light = hand_light_0418.or(hand_light_0705).or(chest_light);
}

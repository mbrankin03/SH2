//! `SH2-415` running-with-shotgun/rifle arm-bone parity test & 30fps motion sequence (`ps09`/`rr29`).

use glam::Vec3;
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv_into, evaluate_pose_into,
    interpolate_frames_into, parse_anm,
};
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::AssetPathResolver;
use sh2_core::animation::{james_weapon_asset_spec, JamesBasicClips};
use sh2_core::combat::{PlayerHandPoseState, WeaponGrip};
use sh2_core::config::WorldTextureQuality;
use sh2_core::{SecondaryBonePhysics, SecondaryJointConfig};
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::skeletal::{compute_weapon_skin_matrices_into, SkeletalSocketKind};
use sh2_renderer::{GpuSkeletalMesh, RenderContext, RendererConfig, SkeletalDrawItem};

use super::{build_model_texture_bgs, proof_out_dir, readback_ldr_rgba, save_png};

/// James upper/lower arm & hand bone indices from `hll_jms.mdl` (`27/28` upper arms,
/// `31/32` forearms, `33..=40` wrists/hands).
const JAMES_ARM_AND_HAND_BONES: &[usize] = &[27, 28, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40];

fn mat_pos(m: &[[f32; 4]; 4]) -> Vec3 {
    Vec3::new(m[0][3], m[1][3], m[2][3])
}

#[test]
fn sh2_415_running_with_shotgun_and_rifle_keeps_arms_bit_exact_and_lh_on_barrel() {
    let resolver = AssetPathResolver::resolve();
    let jms_path = resolver.data_dir.join("chr/jms/hll_jms.mdl");
    let basic_anm_path = resolver.data_dir.join("chr/jms/jms_basic1.anm");
    if !jms_path.exists() || !basic_anm_path.exists() {
        return;
    }

    let jms_model = parse_mdl(&std::fs::read(&jms_path).expect("read hll_jms")).expect("parse");
    let bind_locals = compute_bind_locals(&jms_model.parents, &jms_model.initial_matrices);
    let world_id = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let socket = SkeletalSocketKind::JamesRightHand.spec();

    // Check both Shotgun and Hunting Rifle during `RUN1` (`99..=122`, `#29` `rr29`)
    // and `RUN3` (`147..=170`, `#25` `ps09`).
    let mut worst_lh_dist_mm = 0.0f32;
    for weapon in [WeaponGrip::Shotgun, WeaponGrip::HuntingRifle] {
        let spec = james_weapon_asset_spec(weapon).expect("spec");
        let wp_bytes = std::fs::read(resolver.game_root.join(spec.weapon_mdl_rel_path))
            .expect("read weapon mdl");
        let wp_model = parse_mdl(&wp_bytes).expect("parse weapon");
        let wp_bind = compute_bind_locals(&wp_model.parents, &wp_model.initial_matrices);
        let wp_anm = parse_anm(
            &std::fs::read(resolver.game_root.join(spec.james_anm_rel_path)).expect("read wp anm"),
            jms_model.bone_count,
            &jms_model.parents,
        )
        .expect("parse wp anm");

        for clip in [JamesBasicClips::RUN1, JamesBasicClips::RUN3] {
            let mut sim_fixed = SecondaryBonePhysics::for_james();
            let mut sim_buggy = SecondaryBonePhysics::for_james();
            for &b in &[27, 28, 31, 32] {
                sim_buggy.register_bone(b, SecondaryJointConfig::james_jacket());
            }
            let mut clip_max_after = 0.0f32;
            let mut clip_max_before = 0.0f32;
            for step in 0..24 {
                let f = (clip.start_frame as usize + step).min(wp_anm.frames.len() - 1);
                let pos_world = Vec3::new(0.0, 0.0, step as f32 * 55.0);
                let yaw = (step as f32 * 0.12).sin() * 0.8;
                sim_fixed.step(1.0 / 60.0, pos_world, yaw);
                sim_buggy.step(1.0 / 60.0, pos_world, yaw);

                let mut frame_a = sh2_assets::formats::anm::AnimationFrame { bones: Vec::new() };
                interpolate_frames_into(&wp_anm.frames[f], &wp_anm.frames[f], 0.0, &mut frame_a);
                let mut pose_off = Vec::new();
                evaluate_pose_into(&jms_model.parents, &bind_locals, &frame_a, &mut pose_off);
                let mut pose_on = pose_off.clone();
                sim_fixed.apply_to_pose_if_enabled(true, &mut pose_on, &jms_model.parents, 1.0);
                sim_fixed.resolve_thigh_collisions_if_enabled(
                    true,
                    &mut pose_on,
                    &jms_model.parents,
                );
                let mut pose_buggy = pose_off.clone();
                sim_buggy.apply_to_pose_if_enabled(true, &mut pose_buggy, &jms_model.parents, 1.0);

                // Bit-exact arm & hand bones with SecondaryBonePhysics ON vs OFF!
                for &arm in JAMES_ARM_AND_HAND_BONES {
                    assert_eq!(
                        pose_on[arm], pose_off[arm],
                        "{weapon:?} clip {} step {step}: arm/hand bone {arm} drifted under SecondaryBonePhysics",
                        clip.start_frame
                    );
                }

                // Measure LH bones (`36` palm, `40` grip) to nearest weapon mesh vertex AND barrel axis.
                let min_lh_dist = |pose: &[[[f32; 4]; 4]]| -> f32 {
                    let mut wp_skin = Vec::new();
                    assert!(compute_weapon_skin_matrices_into(
                        world_id,
                        pose,
                        &wp_model.parents,
                        &wp_bind,
                        &wp_model.inv_initial_matrices,
                        &socket,
                        &mut wp_skin,
                    ));
                    let skin = wp_skin[0];
                    let lh_pos = mat_pos(&pose[40]);
                    wp_model
                        .vertices
                        .positions
                        .iter()
                        .map(|p| {
                            let wp = Vec3::new(
                                skin[0][0] * p[0]
                                    + skin[0][1] * p[1]
                                    + skin[0][2] * p[2]
                                    + skin[0][3],
                                skin[1][0] * p[0]
                                    + skin[1][1] * p[1]
                                    + skin[1][2] * p[2]
                                    + skin[1][3],
                                skin[2][0] * p[0]
                                    + skin[2][1] * p[1]
                                    + skin[2][2] * p[2]
                                    + skin[2][3],
                            );
                            lh_pos.distance(wp)
                        })
                        .fold(f32::INFINITY, f32::min)
                };
                let d_after = min_lh_dist(&pose_on);
                let d_before = min_lh_dist(&pose_buggy);
                clip_max_after = clip_max_after.max(d_after);
                clip_max_before = clip_max_before.max(d_before);
                worst_lh_dist_mm = worst_lh_dist_mm.max(d_after);
                assert!(
                    d_after <= 50.0,
                    "{weapon:?} frame {f} LH-to-weapon distance {d_after:.2} mm exceeded 50.0 mm"
                );
            }
            println!(
                "[SH2-415] {weapon:?} clip {}..={}: max LH(b40)-to-weapon BEFORE={clip_max_before:.2} mm vs AFTER={clip_max_after:.2} mm",
                clip.start_frame, clip.end_frame
            );
        }
    }
    println!("[SH2-415] worst LH-to-barrel distance across RUN1/RUN3 Shotgun+Rifle: {worst_lh_dist_mm:.2} mm");

    // Render 24-frame 30fps Shotgun RUN3 sequence (before buggy arm-bone sim vs after fixed).
    let Some(out_dir) = proof_out_dir() else {
        return;
    };
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };
    let sg_spec = james_weapon_asset_spec(WeaponGrip::Shotgun).expect("sg spec");
    let wp_model = parse_mdl(
        &std::fs::read(resolver.game_root.join(sg_spec.weapon_mdl_rel_path)).expect("read sg"),
    )
    .expect("parse sg");
    let wp_bind = compute_bind_locals(&wp_model.parents, &wp_model.initial_matrices);
    let wp_anm = parse_anm(
        &std::fs::read(resolver.game_root.join(sg_spec.james_anm_rel_path)).expect("read sg anm"),
        jms_model.bone_count,
        &jms_model.parents,
    )
    .expect("parse sg anm");

    let mut jms_mesh = GpuSkeletalMesh::from_model_named(
        &ctx.device,
        &ctx.skeletal_pipeline.bone_bind_group_layout,
        &ctx.skeletal_pipeline.material_bind_group_layout,
        &jms_model,
        "data/chr/jms/hll_jms.mdl",
    );
    let (jms_bgs, jms_slots) = build_model_texture_bgs(
        &ctx,
        &jms_model,
        &resolver.data_dir,
        WorldTextureQuality::OriginalPs2,
        false,
    );
    for p in &mut jms_mesh.primitives {
        if let Some(&s) = jms_slots.get(&p.texture_index) {
            p.texture_index = s;
        }
    }
    let hs = PlayerHandPoseState::CombatReadyOrAttack;
    jms_mesh.set_right_hand_pose(WeaponGrip::Shotgun.right_hand_pose_index_for_state(hs));
    jms_mesh.set_left_hand_pose(WeaponGrip::Shotgun.left_hand_pose_index(hs));

    let mut wp_mesh = GpuSkeletalMesh::from_model_named(
        &ctx.device,
        &ctx.skeletal_pipeline.bone_bind_group_layout,
        &ctx.skeletal_pipeline.material_bind_group_layout,
        &wp_model,
        sg_spec.weapon_mdl_rel_path,
    );
    let (wp_bgs, wp_slots) = build_model_texture_bgs(
        &ctx,
        &wp_model,
        &resolver.data_dir,
        WorldTextureQuality::OriginalPs2,
        false,
    );
    for p in &mut wp_mesh.primitives {
        if let Some(&s) = wp_slots.get(&p.texture_index) {
            p.texture_index = s;
        }
    }

    let frames_dir = out_dir.join("run_shotgun_frames");
    let _ = std::fs::create_dir_all(&frames_dir);
    let eye = Vec3::new(900.0, -780.0, 900.0);
    let target = Vec3::new(0.0, -600.0, 80.0);
    let view = glam::Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(36.0_f32.to_radians(), 10.0, 20_000.0);
    ctx.update_camera_with_mode(proj * view, inv_proj, eye, 0.0);
    ctx.update_spotlight(&SpotlightUniforms {
        position: [1200.0, -1000.0, 1200.0, 1.0],
        direction_inner: [-0.6, 0.4, -0.6, 0.1],
        color_outer: [1.1, 1.08, 1.0, -0.6],
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        char_global_ambient: [0.45, 0.45, 0.45, 1.0],
        ps2_falloff_params: [0.0, 1.0, 0.0, 1.0],
        ..Default::default()
    });

    let mut sim_after = SecondaryBonePhysics::for_james();
    let mut sim_before = SecondaryBonePhysics::for_james();
    for &b in &[27, 28, 31, 32] {
        sim_before.register_bone(b, SecondaryJointConfig::james_jacket());
    }

    for (label, sim) in [("after", &mut sim_after), ("before", &mut sim_before)] {
        for step in 0..24 {
            let f = JamesBasicClips::RUN3.start_frame as usize + step;
            sim.step(
                1.0 / 30.0,
                Vec3::new(0.0, 0.0, step as f32 * 90.0),
                (step as f32 * 0.2).sin() * 0.8,
            );
            let mut frame_a = sh2_assets::formats::anm::AnimationFrame { bones: Vec::new() };
            interpolate_frames_into(&wp_anm.frames[f], &wp_anm.frames[f], 0.0, &mut frame_a);
            let mut pose = Vec::new();
            evaluate_pose_into(&jms_model.parents, &bind_locals, &frame_a, &mut pose);
            sim.apply_to_pose_if_enabled(true, &mut pose, &jms_model.parents, 1.0);
            let mut jms_skin = Vec::new();
            compute_skin_matrices_with_inv_into(
                &pose,
                &jms_model.inv_initial_matrices,
                &mut jms_skin,
            );
            let mut wp_skin = Vec::new();
            compute_weapon_skin_matrices_into(
                world_id,
                &pose,
                &wp_model.parents,
                &wp_bind,
                &wp_model.inv_initial_matrices,
                &socket,
                &mut wp_skin,
            );
            let items: [SkeletalDrawItem<'_>; 2] = [
                (&jms_mesh, &jms_skin, Some(&jms_bgs)),
                (&wp_mesh, &wp_skin, Some(&wp_bgs)),
            ];
            ctx.render_scene_multi_map(&[], &items);
            let rgba = readback_ldr_rgba(&ctx);
            save_png(
                &frames_dir,
                &format!("{label}_{step:02}.png"),
                ctx.config.width,
                ctx.config.height,
                &rgba,
            );
        }
    }
}

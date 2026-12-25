//! Live in-room 3D `wgpu` GPU capture of the Brookhaven Hospital Flesh Lips x3 boss fight
//! (`hp37`, Stage 22, `--combat-sweep-gpu`).
//!
//! Renders the real retail `data/bg/hp/hp37.map` room, James (`chr/jms/jms.mdl` + `jms.anm`),
//! and all 3 Flesh Lips (`chr/ike/ike.mdl` + `ike.anm` spawned from `STAGE22_FLESH_LIPS_SPAWNS`)
//! driven by the live 60 Hz `AiSubsystem` combat loop, saving 30 fps RGBA PNG frames into
//! `<out_dir>/flesh_lips_hp37/` for visual inspection and looping GIF assembly.

use std::path::Path;
use std::sync::Arc;

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv, evaluate_pose, parse_anm,
};
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::ai::AiSubsystem;
use sh2_core::combat::{compute_grapple_coupling, ATK_SHOTGUN, SPEC_FLESH_LIPS};
use sh2_core::events::stage_programs::act1_bowling_hospital::STAGE22_FLESH_LIPS_SPAWNS;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::post::PostUniforms;
use sh2_renderer::skeletal::GpuSkeletalMesh;
use sh2_renderer::{GpuMap, RenderContext, RendererConfig};

use crate::stage_sweep::enemy_sweep::render::{
    compile_enemy_gpu_mesh, create_readback_staging, readback_ldr_rgba,
};
use crate::stage_sweep::prefetch::prepare_materials_cpu;
use crate::stage_sweep::report::save_rgba_png;

const CAPTURE_WIDTH: u32 = 640;
const CAPTURE_HEIGHT: u32 = 360;
const DT_60HZ: f32 = 1.0 / 60.0;
/// 180 ticks at 60 Hz = 3.0 seconds, captured every 2nd tick -> 90 frames at 30 fps.
const TOTAL_TICKS: usize = 180;

/// Authentic `hp37` James entry position (`catalog_bosses.rs` `FLESH_LIPS_BOSS_JAMES_POSE`).
const JAMES_POS_MM: Vec3 = Vec3::new(-140_000.0, 0.0, -20_200.0);

fn multiply_world_skin(world_mat: [[f32; 4]; 4], skin: &mut [[[f32; 4]; 4]]) {
    for m in skin.iter_mut() {
        let orig = *m;
        for r in 0..4 {
            for col in 0..4 {
                m[r][col] = world_mat[r][0] * orig[0][col]
                    + world_mat[r][1] * orig[1][col]
                    + world_mat[r][2] * orig[2][col]
                    + world_mat[r][3] * orig[3][col];
            }
        }
    }
}

fn yaw_translation_row_major(pos: Vec3, yaw: f32) -> [[f32; 4]; 4] {
    let (s, c) = yaw.sin_cos();
    [
        [c, 0.0, s, pos.x],
        [0.0, 1.0, 0.0, pos.y],
        [-s, 0.0, c, pos.z],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// Captures 90 real 3D `wgpu` frames (30 fps, 3.0s) of the live Brookhaven Hospital (`hp37`)
/// Flesh Lips x3 boss fight into `out_dir/flesh_lips_hp37/frame_NNN.png`.
pub fn capture_flesh_lips_boss_room_frames(out_dir: &Path) -> Result<usize, String> {
    let resolver = AssetPathResolver::resolve();
    let frames_dir = out_dir.join("flesh_lips_hp37");
    std::fs::create_dir_all(&frames_dir)
        .map_err(|e| format!("Failed to create {}: {e}", frames_dir.display()))?;

    let ctx = RenderContext::new_headless(RendererConfig {
        width: CAPTURE_WIDTH,
        height: CAPTURE_HEIGHT,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    })
    .ok_or_else(|| "No headless wgpu GPU adapter available for --combat-sweep-gpu".to_string())?;
    let staging = create_readback_staging(&ctx);

    // 1. Load retail Brookhaven Hospital Flesh Lips room (`data/bg/hp/hp37.map`) + textures
    let loader = TextureLoader::new(resolver.data_dir.clone(), resolver.sh2e_dir.clone());
    let map = loader
        .load_map_for_enhancement("bg/hp/hp37.map", "hp37", false, false)
        .map_err(|e| format!("load_map(hp37.map) failed: {e}"))?;
    let gpu_map = GpuMap::from_map(&ctx.device, &map);
    let prepared_mats = prepare_materials_cpu(&map, &loader, false, ctx.supports_bc_compression());
    let mut map_tex_bgs: Vec<Arc<wgpu::BindGroup>> = Vec::with_capacity(map.materials.len());
    for (idx, prep_opt) in prepared_mats.into_iter().enumerate() {
        let bg = match prep_opt {
            Some((prepared, norm_prep, wrap_u, wrap_v)) => ctx
                .upload_prepared_texture_bind_group_with_normal(
                    &prepared,
                    norm_prep.as_ref(),
                    wrap_u,
                    wrap_v,
                    Some(&format!("hp37_mat_{idx}")),
                ),
            None => Arc::clone(&ctx.default_texture_bind_group),
        };
        map_tex_bgs.push(bg);
    }

    // 2. Load retail Flesh Lips (`chr/ike/ike.mdl` + `ike.anm`) and James (`chr/jms/hhh_jms.mdl` + `jms_basic1.anm`)
    let ike_mdl = parse_mdl(
        &std::fs::read(resolver.data_dir.join("chr/ike/ike.mdl"))
            .map_err(|e| format!("Failed to read ike.mdl: {e}"))?,
    )
    .map_err(|e| format!("parse_mdl(ike.mdl) failed: {e}"))?;
    let ike_anm = parse_anm(
        &std::fs::read(resolver.data_dir.join("chr/ike/ike.anm"))
            .map_err(|e| format!("Failed to read ike.anm: {e}"))?,
        ike_mdl.bone_count,
        &ike_mdl.parents,
    )
    .map_err(|e| format!("parse_anm(ike.anm) failed: {e}"))?;
    let ike_bind = compute_bind_locals(&ike_mdl.parents, &ike_mdl.initial_matrices);
    let (ike_gpu, ike_tex) = compile_enemy_gpu_mesh(&ctx, &ike_mdl);

    let jms_mdl = parse_mdl(
        &std::fs::read(resolver.data_dir.join("chr/jms/hhh_jms.mdl"))
            .map_err(|e| format!("Failed to read hhh_jms.mdl: {e}"))?,
    )
    .map_err(|e| format!("parse_mdl(hhh_jms.mdl) failed: {e}"))?;
    let jms_anm = parse_anm(
        &std::fs::read(resolver.data_dir.join("chr/jms/jms_basic1.anm"))
            .map_err(|e| format!("Failed to read jms_basic1.anm: {e}"))?,
        jms_mdl.bone_count,
        &jms_mdl.parents,
    )
    .map_err(|e| format!("parse_anm(jms_basic1.anm) failed: {e}"))?;
    let jms_bind = compute_bind_locals(&jms_mdl.parents, &jms_mdl.initial_matrices);
    let (jms_gpu, jms_tex) = compile_enemy_gpu_mesh(&ctx, &jms_mdl);

    // 3. Spawn all 3 authentic Stage 22 Flesh Lips into AiSubsystem
    let mut ai = AiSubsystem::default();
    for sp in &STAGE22_FLESH_LIPS_SPAWNS {
        ai.apply_scripted_enemy_spawn(sp);
    }

    // Configure hospital boss room camera INSIDE `hp37` walls (`Z = -21_500..`), framing James +
    // all 3 ceiling-mounted Flesh Lips cages cleanly.
    let eye = Vec3::new(-141_450.0, -1_350.0, -21_350.0);
    let target = Vec3::new(-139_850.0, -1_350.0, -19_450.0);
    let view = Mat4::look_at_rh(eye, target, Vec3::new(0.0, -1.0, 0.0));
    let aspect = (CAPTURE_WIDTH as f32) / (CAPTURE_HEIGHT as f32);
    let proj =
        sh2_renderer::perspective_rh_reverse_z(52.0_f32.to_radians(), aspect, 25.0, 80_000.0);
    ctx.update_camera_with_mode(proj * view, proj.inverse(), eye, 0.0);
    ctx.update_fog(&FogUniforms {
        fog_color: [0.09, 0.10, 0.09, 1.0],
        fog_near: 4_000.0,
        fog_far: 22_000.0,
        ..Default::default()
    });
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        motion_blur_strength: 0.0,
        time: 0.0,
        frame_count: 0,
        flags: 0,
        ..Default::default()
    });

    let mut saved_frames = 0usize;
    let mut jms_frame = 0usize;

    for t in 0..TOTAL_TICKS {
        // Live 60 Hz AI tick for all 3 Flesh Lips
        ai.update(JAMES_POS_MM, 0.0, true, false, true, DT_60HZ);

        // Fire Shotgun at Flesh Lips #0 on ticks 50, 95, 135 to show live flinch/reaction
        if matches!(t, 50 | 95 | 135)
            && !ai.enemies.is_empty()
            && ai.enemies[0].stats().health > 0.0
        {
            ai.apply_hit_to_enemy(0, &ATK_SHOTGUN, [0.0, 1.0]);
        } else {
            for e in &mut ai.enemies {
                e.stats_mut().reset_multi_hit_if_idle();
            }
        }

        if t % 2 != 0 {
            continue;
        }

        // Aim spotlight from camera/James direction to clearly illuminate James + ceiling Flesh Lips
        let light_pos = eye + Vec3::new(150.0, -100.0, 150.0);
        let focus = ai.enemies.first().map(|e| e.position()).unwrap_or(target);
        let dir = (focus - light_pos).normalize_or_zero();
        ctx.update_spotlight(&SpotlightUniforms {
            position: [light_pos.x, light_pos.y, light_pos.z, 1.0],
            direction_inner: [dir.x, dir.y, dir.z, 0.78],
            color_outer: [2.6, 2.45, 2.2, 0.48],
            ambient_tint: [0.48, 0.50, 0.48, 1.0],
            ..Default::default()
        });

        // Skin James (idle breathing loop)
        let j_idx = jms_frame % jms_anm.frames.len().clamp(1, 30);
        jms_frame += 1;
        let j_pose = evaluate_pose(&jms_mdl.parents, &jms_bind, &jms_anm.frames[j_idx]);
        let mut j_skin = compute_skin_matrices_with_inv(&j_pose, &jms_mdl.inv_initial_matrices);
        multiply_world_skin(yaw_translation_row_major(JAMES_POS_MM, 0.0), &mut j_skin);

        // Skin all 3 live Flesh Lips from their real AiSubsystem animation frames & world poses
        let mut enemy_skins: Vec<Vec<[[f32; 4]; 4]>> = Vec::with_capacity(ai.enemies.len());
        for enemy in &ai.enemies {
            let fi = (enemy.anim().current_frame_index() as usize)
                .min(ike_anm.frames.len().saturating_sub(1));
            let pose = evaluate_pose(&ike_mdl.parents, &ike_bind, &ike_anm.frames[fi]);
            let mut skin = compute_skin_matrices_with_inv(&pose, &ike_mdl.inv_initial_matrices);
            multiply_world_skin(
                yaw_translation_row_major(enemy.position(), enemy.yaw()),
                &mut skin,
            );
            enemy_skins.push(skin);
        }

        type SkeletalDrawCall<'a> = (
            &'a GpuSkeletalMesh,
            &'a [[[f32; 4]; 4]],
            Option<&'a [Arc<wgpu::BindGroup>]>,
        );
        let mut draws: Vec<SkeletalDrawCall<'_>> = Vec::with_capacity(1 + enemy_skins.len());
        draws.push((&jms_gpu, j_skin.as_slice(), Some(&jms_tex)));
        for skin in &enemy_skins {
            draws.push((&ike_gpu, skin.as_slice(), Some(&ike_tex)));
        }

        ctx.render_scene(Some(&gpu_map), Some(&map_tex_bgs), &draws);
        let rgba = readback_ldr_rgba(&ctx, &staging)?;
        save_rgba_png(
            &frames_dir.join(format!("frame_{saved_frames:03}.png")),
            CAPTURE_WIDTH,
            CAPTURE_HEIGHT,
            &rgba,
        )?;
        saved_frames += 1;
    }

    // 4. Also capture the authentic 1:1 Flesh Lips ceiling-choke grapple + breakout sequence on James
    let grapple_dir = out_dir.join("flesh_lips_hp37_grapple");
    std::fs::create_dir_all(&grapple_dir)
        .map_err(|e| format!("Failed to create {}: {e}", grapple_dir.display()))?;
    let grapple_anm_rel = SPEC_FLESH_LIPS
        .james_anm_overlay
        .unwrap_or("data/chr/jms/jms_stg_hospital_1fw_b.anm")
        .strip_prefix("data/")
        .unwrap_or("chr/jms/jms_stg_hospital_1fw_b.anm");
    let jms_grapple_anm = parse_anm(
        &std::fs::read(resolver.data_dir.join(grapple_anm_rel))
            .map_err(|e| format!("Failed to read {grapple_anm_rel}: {e}"))?,
        jms_mdl.bone_count,
        &jms_mdl.parents,
    )
    .map_err(|e| format!("parse_anm({grapple_anm_rel}) failed: {e}"))?;

    // 3/4 front-side profile camera on the open east side of `hp37` (clear of the west cabinet),
    // showing James clutching his throat and Flesh Lips's cage/legs clamping him from above.
    let g_eye = JAMES_POS_MM + Vec3::new(1_550.0, -1_250.0, 850.0);
    let g_target = JAMES_POS_MM + Vec3::new(0.0, -1_200.0, 0.0);
    let g_view = Mat4::look_at_rh(g_eye, g_target, Vec3::new(0.0, -1.0, 0.0));
    ctx.update_camera_with_mode(proj * g_view, proj.inverse(), g_eye, 0.0);
    let g_dir = (g_target - g_eye).normalize_or_zero();
    ctx.update_spotlight(&SpotlightUniforms {
        position: [g_eye.x, g_eye.y, g_eye.z, 1.0],
        direction_inner: [g_dir.x, g_dir.y, g_dir.z, 0.80],
        color_outer: [2.7, 2.55, 2.3, 0.50],
        ambient_tint: [0.50, 0.52, 0.50, 1.0],
        ..Default::default()
    });

    let (ike_pos, ike_yaw) = compute_grapple_coupling(
        JAMES_POS_MM,
        0.0,
        SPEC_FLESH_LIPS.anchor_offset,
        SPEC_FLESH_LIPS.facing_mode,
    );
    let j_hold = SPEC_FLESH_LIPS.james_struggle_clip;
    let j_break = SPEC_FLESH_LIPS.james_breakout_clip;
    let c_hold = SPEC_FLESH_LIPS.creature_hold_clip;
    let c_break = SPEC_FLESH_LIPS
        .creature_breakout_clip
        .unwrap_or(SPEC_FLESH_LIPS.creature_hold_clip);

    let hold_frames = 48usize;
    let break_frames = 24usize;
    for gf in 0..(hold_frames + break_frames) {
        let (j_fi, c_fi) = if gf < hold_frames {
            let j_span = (j_hold.end_frame.saturating_sub(j_hold.start_frame) as usize) + 1;
            let c_span = (c_hold.end_frame.saturating_sub(c_hold.start_frame) as usize) + 1;
            (
                (j_hold.start_frame as usize + (gf % j_span))
                    .min(jms_grapple_anm.frames.len().saturating_sub(1)),
                (c_hold.start_frame as usize + (gf % c_span))
                    .min(ike_anm.frames.len().saturating_sub(1)),
            )
        } else {
            let bf = gf - hold_frames;
            let t = (bf as f32) / ((break_frames - 1).max(1) as f32);
            let j_f = j_break.start_frame as f32
                + t * (j_break.end_frame.saturating_sub(j_break.start_frame) as f32);
            let c_f = c_break.start_frame as f32
                + t * (c_break.end_frame.saturating_sub(c_break.start_frame) as f32);
            (
                (j_f.round() as usize).min(jms_grapple_anm.frames.len().saturating_sub(1)),
                (c_f.round() as usize).min(ike_anm.frames.len().saturating_sub(1)),
            )
        };

        let j_pose = evaluate_pose(&jms_mdl.parents, &jms_bind, &jms_grapple_anm.frames[j_fi]);
        let mut j_skin = compute_skin_matrices_with_inv(&j_pose, &jms_mdl.inv_initial_matrices);
        multiply_world_skin(yaw_translation_row_major(JAMES_POS_MM, 0.0), &mut j_skin);

        let c_pose = evaluate_pose(&ike_mdl.parents, &ike_bind, &ike_anm.frames[c_fi]);
        let mut c_skin = compute_skin_matrices_with_inv(&c_pose, &ike_mdl.inv_initial_matrices);
        multiply_world_skin(yaw_translation_row_major(ike_pos, ike_yaw), &mut c_skin);

        let draws = [
            (&jms_gpu, j_skin.as_slice(), Some(jms_tex.as_slice())),
            (&ike_gpu, c_skin.as_slice(), Some(ike_tex.as_slice())),
        ];
        ctx.render_scene(Some(&gpu_map), Some(&map_tex_bgs), &draws);
        let rgba = readback_ldr_rgba(&ctx, &staging)?;
        save_rgba_png(
            &grapple_dir.join(format!("frame_{gf:03}.png")),
            CAPTURE_WIDTH,
            CAPTURE_HEIGHT,
            &rgba,
        )?;
        saved_frames += 1;
    }

    Ok(saved_frames)
}

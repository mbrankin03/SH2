use std::path::PathBuf;

use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::formats::texture::TextureLoader;
use sh2_core::config::FogQuality;
use sh2_core::fog::{evaluate_room_fog_with_fixes, RoomFogContext, R_FOREST_CEMETERY_ID};
use sh2_renderer::fog::{FogUniforms, GpuFogParticle};
use sh2_renderer::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use sh2_renderer::{GpuSkeletalMesh, RenderContext, RendererConfig};

use super::super::harness::readback_ldr_rgba8;
use super::{
    build_chr_texture_bgs, count_fog_bleed_pixels, game_root, mean_luma_in_rect,
    save_ppm_if_requested,
};

#[test]
fn sh2_206_james_and_maria_hair_occlude_3d_fog_particles_vanilla_and_4k() {
    let Some(root) = game_root() else {
        return;
    };
    let png_dir = std::env::var("SH2_206_PNG_DIR").ok().map(PathBuf::from);
    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 512,
        height: 512,
        enable_fog: true,
        enable_post: true,
        ..Default::default()
    }) else {
        return;
    };

    let ca11_env = sh2_core::lighting::lookup_draw_env("CA", 11).expect("CA draw env");
    let ca_eval_van = evaluate_room_fog_with_fixes(
        &RoomFogContext {
            room_id: R_FOREST_CEMETERY_ID,
            ..Default::default()
        },
        false,
    );
    let ca_eval_enh = evaluate_room_fog_with_fixes(
        &RoomFogContext {
            room_id: R_FOREST_CEMETERY_ID,
            ..Default::default()
        },
        true,
    );

    for (tag, rel_mdl) in [
        ("james", "data/chr/jms/hhh_jms.mdl"),
        ("maria", "data/chr/mar/hhh_mar.mdl"),
    ] {
        let mdl_bytes = std::fs::read(root.join(rel_mdl)).expect("read character mdl");
        let model = parse_mdl(&mdl_bytes).expect("parse character mdl");
        let (van_bgs, tid_to_slot) = build_chr_texture_bgs(&ctx, &model, None);
        let (k4_bgs, _) = build_chr_texture_bgs(&ctx, &model, Some(&loader));

        let mut gpu_mesh = GpuSkeletalMesh::from_model(
            &ctx.device,
            &ctx.skeletal_pipeline.bone_bind_group_layout,
            &ctx.skeletal_pipeline.material_bind_group_layout,
            &model,
        );
        for pr in &mut gpu_mesh.primitives {
            if let Some(&slot) = tid_to_slot.get(&(pr.texture_index as u32)) {
                pr.texture_index = slot;
            }
        }

        // Compute transparent hair bounding center in bind pose
        let mut sum = glam::Vec3::ZERO;
        let mut cnt = 0.0f32;
        for (pi, pr) in model.primitives.iter().enumerate() {
            if !pr.is_transparent {
                continue;
            }
            for &[a, b, c] in &model.primitive_triangles(pi) {
                for vi in [a as usize, b as usize, c as usize] {
                    let p = model.vertices.positions[vi];
                    sum += glam::Vec3::new(p[0], p[1], p[2]);
                    cnt += 1.0;
                }
            }
        }
        let hair_center = sum / cnt.max(1.0);
        let eye = hair_center + glam::Vec3::new(160.0, -20.0, -520.0);
        let view_dir = (hair_center - eye).normalize();
        let behind_pos = hair_center + view_dir * 400.0;
        let fog_billboards = [GpuFogParticle {
            world_pos_radius: [behind_pos.x, behind_pos.y, behind_pos.z, 600.0],
            color_alpha: [0.95, 0.96, 0.98, 0.95],
        }];

        let identity = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let skin = vec![identity; model.bone_count.max(1)];

        for (mode_tag, enhanced) in [("vanilla", false), ("4k", true)] {
            let view = glam::Mat4::look_at_rh(eye, hair_center, glam::Vec3::new(0.0, -1.0, 0.0));
            let proj =
                sh2_renderer::perspective_rh_reverse_z(34.0f32.to_radians(), 1.0, 20.0, 50_000.0);
            ctx.update_camera(proj * view, proj.inverse(), eye);

            let mut pool = CharacterLightPool::new();
            let spot = build_cutscene_light_uniforms(
                &mut pool,
                &CutsceneLightInput {
                    draw_env: Some(ca11_env),
                    demo_lights: &[],
                    ambient_tint: [1.0, 1.0, 1.0, 1.0],
                    base_amb_scale: 1.0,
                    is_dark_room: false,
                    cam_eye: eye,
                    actor_pos: glam::Vec3::ZERO,
                    flashlight_suppressed: false,
                    dark_trim: 0.0,
                },
            );
            ctx.update_spotlight(&spot);

            let (eval, quality, bgs) = if enhanced {
                (
                    &ca_eval_enh,
                    FogQuality::ModernVolumetric,
                    k4_bgs.as_slice(),
                )
            } else {
                (&ca_eval_van, FogQuality::ClassicPs2, van_bgs.as_slice())
            };
            let mut fog_u = FogUniforms::from_room_evaluation(eval, quality, false);
            fog_u.screen_fog_uv = [0.5, 0.5, 0.125, 32.0 / 128.0];
            ctx.update_fog(&fog_u);

            let draw = [(&gpu_mesh, skin.as_slice(), Some(bgs))];
            ctx.update_fog_particles(&[]);
            ctx.render_scene(None, None, &draw);
            let base_rgba = readback_ldr_rgba8(&ctx);

            ctx.update_fog_particles(&fog_billboards);
            ctx.render_scene(None, None, &draw);
            let fog_rgba = readback_ldr_rgba8(&ctx);

            save_ppm_if_requested(
                png_dir.as_deref(),
                &format!("sh2_206_{tag}_hair_{mode_tag}"),
                512,
                512,
                &fog_rgba,
            );

            // Verify hair ROI is present and 3D fog billboard behind head does not bleed through
            // hair pixels (even on Maria `tid=1247` where 96.2% of texels have `alpha <= 254`).
            let mean_hair_luma = mean_luma_in_rect(&base_rgba, 512, 180, 160, 330, 310);
            let (hair_px, bled_px) = count_fog_bleed_pixels(
                &base_rgba,
                &fog_rgba,
                512,
                [160, 140, 350, 330],
                mean_hair_luma.min(130.0),
                8.0,
            );
            assert!(
                hair_px > 500,
                "{tag}/{mode_tag}: expected substantial hair pixels in center ROI, got {hair_px}"
            );
            assert_eq!(
                bled_px, 0,
                "{tag}/{mode_tag}: 3D fog billboard behind {tag} bled through {bled_px}/{hair_px} hair pixels"
            );
        }
    }
}

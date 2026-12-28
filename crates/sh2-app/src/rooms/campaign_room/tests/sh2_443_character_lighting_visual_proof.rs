//! Layer 4 offscreen visual proof tests for `SH2-443` ([Lighting Overhaul P5A]):
//! 1. **2nd Parallel Light Matrix (`SLUS_202.28` `UpdateParallels` `0x00126d30`):** verifies that
//!    parallels `3..6` packed into Matrix 1 (`nth_parallel_nlm(1)` / `nth_parallel_lcm(1)`)
//!    visibly illuminate retail James (`chr/jms/hhh_jms.mdl`) through `skeletal_pass` +
//!    `skinning.wgsl` in both Vanilla PS2 (`Ps2Authentic`) and Enhanced (`NativeEnhanced`).
//! 2. **`mat_type == 1` Unlit Material Diffuse (`SLUS_202.28` `MakeCalcPartPacket` `0x0012a130`
//!    vs `sh2pc.exe` `FUN_00501540:1024-1027`):** verifies that retail `chr/item/ali_01.mdl`
//!    (`material_type == 1`, `diffuse = [0.7, 0.7, 0.7]`) is modulated by `0.7` under Vanilla PS2
//!    (`char_light_flags[1] = 0.0`, even with `SH2-439`'s `char_global_ambient[3] = 2.0`) and
//!    unmodulated `1.0` under Retail PC `EnhancedEdition` (`char_light_flags[1] = 1.0`).

use std::collections::HashMap;
use std::sync::Arc;

use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::AssetPathResolver;
use sh2_renderer::light::{CharacterLightPool, SpotlightUniforms};
use sh2_renderer::skeletal::GpuSkeletalMesh;
use sh2_renderer::{RenderContext, RendererConfig};

use super::harness::{count_diff_pixels_gt, readback_ldr, save_preview_png_in_env_dir};

struct LoadedRetailMesh {
    mesh: GpuSkeletalMesh,
    bones: Vec<[[f32; 4]; 4]>,
    tex_groups: Vec<Arc<wgpu::BindGroup>>,
    center: glam::Vec3,
    extent: f32,
}

fn load_retail_skeletal_mesh(ctx: &RenderContext, rel_path: &str) -> Option<LoadedRetailMesh> {
    let resolver = AssetPathResolver::resolve();
    let full = resolver.data_dir.join(rel_path);
    if !full.exists() {
        return None;
    }
    let bytes = std::fs::read(&full).ok()?;
    let mut model = parse_mdl(&bytes).ok()?;
    let mut min_p = glam::Vec3::splat(f32::INFINITY);
    let mut max_p = glam::Vec3::splat(f32::NEG_INFINITY);
    for p in &model.vertices.positions {
        let v = glam::Vec3::from_array(*p);
        min_p = min_p.min(v);
        max_p = max_p.max(v);
    }
    let center = (min_p + max_p) * 0.5;
    let extent = (max_p - min_p).length().max(100.0);

    let mut tids: Vec<u32> = model.textures.keys().copied().collect();
    tids.sort_unstable();
    let mut tid_to_slot = HashMap::new();
    let mut tex_groups = Vec::new();
    for tid in tids {
        let tex = &model.textures[&tid];
        if let Ok(rgba) = tex.to_rgba() {
            let slot = tex_groups.len() as u16;
            tex_groups.push(ctx.create_texture_bind_group(
                tex.width as u32,
                tex.height as u32,
                &rgba,
                Some(rel_path),
            ));
            tid_to_slot.insert(tid, slot);
        }
    }
    for pr in &mut model.primitives {
        if let Some(&slot) = tid_to_slot.get(&u32::from(pr.texture_index)) {
            pr.texture_index = slot;
        }
    }

    let gpu_mesh = GpuSkeletalMesh::from_model(
        &ctx.device,
        &ctx.skeletal_pipeline.bone_bind_group_layout,
        &ctx.skeletal_pipeline.material_bind_group_layout,
        &model,
    );
    let bones = vec![glam::Mat4::IDENTITY.to_cols_array_2d(); model.bone_count.max(1)];
    Some(LoadedRetailMesh {
        mesh: gpu_mesh,
        bones,
        tex_groups,
        center,
        extent,
    })
}

fn mean_foreground_luma(rgba: &[u8], bg: [u8; 3]) -> f32 {
    let mut sum = 0.0_f64;
    let mut count = 0_u64;
    for px in rgba.as_chunks::<4>().0 {
        if px[0].abs_diff(bg[0]) > 4 || px[1].abs_diff(bg[1]) > 4 || px[2].abs_diff(bg[2]) > 4 {
            sum +=
                0.2126 * f64::from(px[0]) + 0.7152 * f64::from(px[1]) + 0.0722 * f64::from(px[2]);
            count += 1;
        }
    }
    if count == 0 {
        0.0
    } else {
        (sum / count as f64) as f32
    }
}

#[test]
fn sh2_443_layer4_second_parallel_matrix_lights_james_on_gpu() {
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 480,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };
    let Some(LoadedRetailMesh {
        mesh,
        bones,
        tex_groups,
        center,
        extent,
    }) = load_retail_skeletal_mesh(&ctx, "chr/jms/hhh_jms.mdl")
    else {
        return;
    };

    ctx.update_post(&sh2_renderer::post::PostUniforms {
        grain_intensity: 0.0,
        ..Default::default()
    });
    let bg = [18, 20, 24];
    ctx.set_room_clear_color(false, Some([bg[0], bg[1], bg[2], 255]));

    let target = center + glam::Vec3::new(0.0, -150.0, 0.0);
    let eye = target + glam::Vec3::new(0.0, -100.0, extent * 1.15);
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(40.0_f32.to_radians(), 20.0, 20_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);

    let base_u = SpotlightUniforms {
        position: [0.0, -50_000.0, 0.0, 0.0],
        direction_inner: [0.0, 1.0, 0.0, -1.0],
        color_outer: [0.08, 0.08, 0.10, -1.0],
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        char_global_ambient: [0.15, 0.15, 0.18, 1.0],
        ..Default::default()
    };
    ctx.update_spotlight(&base_u);
    ctx.update_shadow_config(
        sh2_core::config::ShadowQualityMode::ClassicPs2Stencil,
        0.5,
        1.0,
    );

    // 3 parallels (Matrix 0 only): dim overhead/side fills.
    let mut pool3 = CharacterLightPool::new();
    pool3.set_parallel(0, glam::Vec3::Y, glam::Vec3::new(0.08, 0.08, 0.10));
    pool3.set_parallel(1, glam::Vec3::X, glam::Vec3::new(0.08, 0.08, 0.10));
    pool3.set_parallel(2, glam::Vec3::NEG_X, glam::Vec3::new(0.08, 0.08, 0.10));
    ctx.update_gameplay_character_light_pool(Some((pool3, false, false)));

    let items = [(&mesh, bones.as_slice(), Some(tex_groups.as_slice()))];
    ctx.render_scene_multi_map(&[], &items);
    let rgba_3p_ps2 = readback_ldr(&ctx, "SH2-443 James 3p PS2");

    // 6 parallels (Matrix 0 + 3 bright Matrix 1 lights illuminating James's front/left/right).
    let mut pool6 = CharacterLightPool::new();
    pool6.set_parallel(0, glam::Vec3::Y, glam::Vec3::new(0.08, 0.08, 0.10));
    pool6.set_parallel(1, glam::Vec3::X, glam::Vec3::new(0.08, 0.08, 0.10));
    pool6.set_parallel(2, glam::Vec3::NEG_X, glam::Vec3::new(0.08, 0.08, 0.10));
    pool6.set_parallel(
        3,
        glam::Vec3::new(0.0, 0.2, -1.0).normalize(),
        glam::Vec3::new(1.1, 0.95, 0.75),
    );
    pool6.set_parallel(
        4,
        glam::Vec3::new(0.7, 0.0, -0.7).normalize(),
        glam::Vec3::new(0.45, 0.65, 0.95),
    );
    pool6.set_parallel(
        5,
        glam::Vec3::new(-0.7, 0.0, -0.7).normalize(),
        glam::Vec3::new(0.95, 0.55, 0.35),
    );
    ctx.update_gameplay_character_light_pool(Some((pool6.clone(), false, false)));
    ctx.render_scene_multi_map(&[], &items);
    let rgba_6p_ps2 = readback_ldr(&ctx, "SH2-443 James 6p PS2");

    // Enhanced (`NativeEnhanced` / `specular_scale = 0.5`) with 6 parallels.
    ctx.update_shadow_config(sh2_core::config::ShadowQualityMode::NativePcss, 0.5, 0.5);
    ctx.update_gameplay_character_light_pool(Some((pool6, false, false)));
    ctx.render_scene_multi_map(&[], &items);
    let rgba_6p_enh = readback_ldr(&ctx, "SH2-443 James 6p Enhanced");

    let luma_3p = mean_foreground_luma(&rgba_3p_ps2, bg);
    let luma_6p = mean_foreground_luma(&rgba_6p_ps2, bg);
    let diff_3p_6p = count_diff_pixels_gt(&rgba_3p_ps2, &rgba_6p_ps2, 10);
    assert!(
        luma_6p > luma_3p + 20.0 && diff_3p_6p > 4_000,
        "Matrix 1 parallels 3..6 must visibly illuminate James (luma_3p={luma_3p:.1}, luma_6p={luma_6p:.1}, diff={diff_3p_6p})"
    );

    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_443_james_3p_ps2.png",
        &rgba_3p_ps2,
        640,
        480,
    );
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_443_james_6p_ps2.png",
        &rgba_6p_ps2,
        640,
        480,
    );
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_443_james_6p_enhanced.png",
        &rgba_6p_enh,
        640,
        480,
    );
}

#[test]
fn sh2_443_layer4_mat_type_1_diffuse_ps2_vs_retail_pc() {
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 512,
        height: 512,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };
    let Some(LoadedRetailMesh {
        mesh,
        bones,
        tex_groups,
        center,
        extent,
    }) = load_retail_skeletal_mesh(&ctx, "chr/item/ali_01.mdl")
    else {
        return;
    };

    ctx.update_post(&sh2_renderer::post::PostUniforms {
        grain_intensity: 0.0,
        ..Default::default()
    });
    let bg = [16, 18, 22];
    ctx.set_room_clear_color(false, Some([bg[0], bg[1], bg[2], 255]));

    // `ali_01.mdl` (`cull = 1`) faces `-Z` (`z in [-15.1, 0.0]`), so place camera on `-Z`.
    let eye = center + glam::Vec3::new(0.0, 0.0, -extent * 1.4);
    let view = glam::Mat4::look_at_rh(eye, center, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(40.0_f32.to_radians(), 1.0, 20_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    ctx.update_gameplay_character_light_pool(None);

    let items = [(&mesh, bones.as_slice(), Some(tex_groups.as_slice()))];

    // 1. Vanilla PS2 (`Ps2Authentic`, `char_light_flags[1] = 0.0`, with `SH2-439` `w = 2.0`):
    //    `MakeCalcPartPacket` (`0x0012a130:488-496`) modulates `ali_01.mdl` by `diffuse = 0.7`.
    ctx.update_shadow_config(
        sh2_core::config::ShadowQualityMode::ClassicPs2Stencil,
        0.5,
        1.0,
    );
    let mut u_ps2 = SpotlightUniforms {
        char_global_ambient: [0.3, 0.3, 0.3, 2.0],
        ..Default::default()
    };
    u_ps2.set_mat1_retail_pc_ee(false);
    ctx.update_spotlight(&u_ps2);
    ctx.render_scene_multi_map(&[], &items);
    let rgba_ps2 = readback_ldr(&ctx, "SH2-443 ali_01 PS2");

    // 2. Retail PC (`EnhancedEdition`, `char_light_flags[1] = 1.0`):
    //    `FUN_00501540` (`0x00501540:1024-1027` / `0x0050190b`) keeps unlit `1.0`.
    ctx.update_shadow_config(sh2_core::config::ShadowQualityMode::NativePcss, 0.5, 0.5);
    let mut u_ee = SpotlightUniforms {
        char_global_ambient: [0.3, 0.3, 0.3, 2.0],
        ..Default::default()
    };
    u_ee.set_mat1_retail_pc_ee(true);
    ctx.update_spotlight(&u_ee);
    ctx.render_scene_multi_map(&[], &items);
    let rgba_ee = readback_ldr(&ctx, "SH2-443 ali_01 EE");

    let luma_ps2 = mean_foreground_luma(&rgba_ps2, bg);
    let luma_ee = mean_foreground_luma(&rgba_ee, bg);
    let diff = count_diff_pixels_gt(&rgba_ps2, &rgba_ee, 6);
    assert!(
        luma_ee > luma_ps2 * 1.15 && diff > 500,
        "ali_01.mdl (mat_type=1, diffuse=0.7) must be darker in PS2 ({luma_ps2:.1}) than Retail PC EE ({luma_ee:.1}), diff={diff}"
    );

    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_443_mat1_ali01_ps2.png",
        &rgba_ps2,
        512,
        512,
    );
    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_443_mat1_ali01_ee.png",
        &rgba_ee,
        512,
        512,
    );
}

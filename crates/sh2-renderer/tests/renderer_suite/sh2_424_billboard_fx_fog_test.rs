//! Regression test for `SH2-424` Round 3:
//! Verifies that when `enable_fog` is active:
//! - Distant alpha-blended `billboard_fx` quads (e.g. `SolidWhite` / `SquashedCreeper` decals)
//!   still render in Pass 1d-6 BEFORE `FogComputePipeline` and `encode_water_surface_pass` so they
//!   receive full depth fog (and capture into `water_refraction_target`).
//! - Distant additive `FxTextureSlot::Fire` quads deferred to Pass 2b attenuate via
//!   `fs_additive_fogged` (`rgb * (1.0 - fog_factor)`) so they fade out in dense fog instead of
//!   glowing unfogged, while near additive `Fire` stays vividly orange.

use sh2_renderer::effects::{FxTextureSlot, GpuFxQuad};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::post::PostUniforms;
use sh2_renderer::{RenderContext, RendererConfig};

use super::harness::readback_ldr_rgba8;

#[test]
fn sh2_424_distant_alpha_decal_and_additive_fire_fog_properly_in_dense_fog() {
    let w = 128u32;
    let h = 128u32;
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };
    ctx.set_room_clear_color(true, Some([0, 0, 0, 255]));
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        exposure: 1.0,
        flags: 0,
        ..Default::default()
    });
    ctx.upload_billboard_fx_texture(FxTextureSlot::SolidWhite, &[0, 0, 0, 255], 1, 1);
    ctx.upload_billboard_fx_texture(FxTextureSlot::Fire, &[255, 140, 20, 255], 1, 1);

    let (proj, inv_proj) = ctx.perspective_projection(60.0_f32.to_radians(), 100.0, 50_000.0);
    let view = glam::Mat4::look_at_rh(glam::Vec3::ZERO, glam::Vec3::Z, glam::Vec3::NEG_Y);
    ctx.update_camera(proj * view, inv_proj, glam::Vec3::ZERO);

    ctx.update_fog(&FogUniforms {
        fog_color: [0.7, 0.7, 0.7, 1.0],
        fog_near: 1_000.0,
        fog_far: 5_000.0,
        density: 1.0,
        curve_type: 3, // Linear
        depth_fog_params: [0.0, 0.0, 0.0, 1.0],
        ..Default::default()
    });

    // Distant black alpha quad (left half) + distant bright additive Fire quad (right half)
    // at z = 12_000 mm (well beyond fog_far = 5_000 mm -> fog_factor = 1.0).
    let far_alpha = GpuFxQuad {
        pos_mode: [-4_000.0, 0.0, 12_000.0, 0.0],
        basis_x: [3_500.0, 5_000.0, 0.0, 0.0],
        basis_y: [0.0; 4],
        uv_rect: [0.0, 0.0, 1.0, 1.0],
        color_alpha: [0.0, 0.0, 0.0, 1.0],
    };
    let far_fire = GpuFxQuad {
        pos_mode: [4_000.0, 0.0, 12_000.0, 0.0],
        basis_x: [3_500.0, 5_000.0, 0.0, 0.0],
        basis_y: [0.0; 4],
        uv_rect: [0.0, 0.0, 1.0, 1.0],
        color_alpha: [1.0, 0.6, 0.1, 1.0],
    };
    ctx.update_billboard_fx_batches(
        &[(FxTextureSlot::Fire, &[far_fire])],
        &[(FxTextureSlot::SolidWhite, &[far_alpha])],
    );
    ctx.render_scene(None, None, &[]);
    let rgba = readback_ldr_rgba8(&ctx);
    let px = |x: u32, y: u32| -> [u8; 3] {
        let i = ((y * w + x) * 4) as usize;
        [rgba[i], rgba[i + 1], rgba[i + 2]]
    };

    let left_far = px(w / 4, h / 2);
    let right_far = px(w * 3 / 4, h / 2);
    // Distant black alpha quad ran pre-fog in Pass 1d-6 -> FogComputePipeline fogged it gray.
    assert!(
        left_far[0] > 140 && left_far[1] > 140 && left_far[2] > 140,
        "Distant alpha decal must be fogged by FogComputePipeline (got {left_far:?})"
    );
    // Distant additive Fire faded to 0 in `fs_additive_fogged` -> stays neutral gray fog.
    assert!(
        right_far[0].abs_diff(right_far[2]) < 15,
        "Distant additive Fire must fade out in dense fog (got {right_far:?})"
    );

    // Near additive Fire at z = 500 mm (< fog_near = 1_000 mm -> fog_factor = 0.0) stays orange.
    let near_fire = GpuFxQuad {
        pos_mode: [0.0, 0.0, 500.0, 0.0],
        basis_x: [400.0, 400.0, 0.0, 0.0],
        basis_y: [0.0; 4],
        uv_rect: [0.0, 0.0, 1.0, 1.0],
        color_alpha: [1.0, 0.6, 0.1, 1.0],
    };
    ctx.update_billboard_fx_batches(&[(FxTextureSlot::Fire, &[near_fire])], &[]);
    ctx.render_scene(None, None, &[]);
    let near_rgba = readback_ldr_rgba8(&ctx);
    let ni = (((h / 2) * w + (w / 2)) * 4) as usize;
    assert!(
        i32::from(near_rgba[ni]) > i32::from(near_rgba[ni + 2]) + 40,
        "Near additive Fire must remain unattenuated orange (got [{}, {}, {}])",
        near_rgba[ni],
        near_rgba[ni + 1],
        near_rgba[ni + 2]
    );
}

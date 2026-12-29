//! Layer 3 deterministic GPU integration test for `SH2-442` 1:1 PS2 Shadow-After-Fog order
//! (`SLUS_202.28` `Draw_Character_And_Shadow` `0x001a0500`, `sh2gfw_ShadowControl_Main` `0x00176ac0`).
//!
//! Verifies that on a dense-fog outdoor floor (`ob01`, `fog_factor > 0.7`), Pass 1.5b drop
//! shadows darken the already-fogged `fog_color_view` framebuffer rather than being washed back
//! up toward fog color by `FogComputePipeline`.

use glam::{Mat4, Vec3};
use sh2_assets::AssetPathResolver;
use sh2_core::config::WorldTextureQuality;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::shadow::{ShadowCompositeMode, ShadowDrawOrder, ShadowVolumeVertex};
use sh2_renderer::{RenderContext, RendererConfig};

use super::harness::readback_ldr;
use crate::assets::{load_map_for_quality_from_roots_with_fixes, MapTierAssets};

const TEST_W: u32 = 256;
const TEST_H: u32 = 192;

fn patch_mean_luma(rgba: &[u8], w: u32, cx: u32, cy: u32, half: u32) -> f32 {
    let mut sum = 0.0_f64;
    let mut n = 0_u64;
    for y in cy.saturating_sub(half)..=(cy + half) {
        for x in cx.saturating_sub(half)..=(cx + half) {
            let idx = ((y * w + x) * 4) as usize;
            let r = f64::from(rgba[idx]);
            let g = f64::from(rgba[idx + 1]);
            let b = f64::from(rgba[idx + 2]);
            sum += 0.2126 * r + 0.7152 * g + 0.0722 * b;
            n += 1;
        }
    }
    (sum / n.max(1) as f64) as f32
}

#[test]
fn sh2_442_dense_fog_shadow_darkens_after_fog() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.is_dir() {
        return;
    }

    let ctx = RenderContext::new_headless(RendererConfig {
        width: TEST_W,
        height: TEST_H,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    })
    .expect("headless GPU context");

    let map = load_map_for_quality_from_roots_with_fixes(
        "bg/ob/ob01.map",
        "ob01",
        WorldTextureQuality::OriginalPs2,
        false,
    )
    .expect("load ob01.map");
    let map_assets = MapTierAssets::from_map(&ctx, map);

    // Position camera 2.6 m above the open `ob01` parking-lot asphalt looking straight down at
    // `floor_center` so nothing obstructs the floor and dense fog (`fog_near = 300 mm`,
    // `fog_far = 2800 mm`, `fog_factor ≈ 0.90`) dominates the floor pixel.
    let floor_center = Vec3::new(2_925.87, 431.67, -867.89);
    let cam_eye = floor_center + Vec3::new(0.0, -2_500.0, -500.0);
    let view = Mat4::look_at_rh(cam_eye, floor_center, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 25.0, 20_000.0);
    ctx.update_camera(proj * view, inv_proj, cam_eye);

    // Dense bright daytime fog (`ob01`-style neutral gray fog color `0.65`, linear curve `3`,
    // `ambient_fog_coupling = 0.0` so fog color is evaluated directly without dark-room ambient).
    let fog = FogUniforms {
        fog_color: [0.65, 0.65, 0.65, 1.0],
        fog_near: 300.0,
        fog_far: 2_800.0,
        density: 1.0,
        curve_type: 3, // linear
        ambient_fog_coupling: 0.0,
        depth_fog_params: [0.0, 0.0, 0.0, 1.0],
        layer_transparencies: [0.0; 4],
        ..Default::default()
    };
    ctx.update_fog(&fog);
    ctx.set_room_clear_color(false, Some([166, 166, 166, 255]));
    ctx.set_shadow_draw_order(ShadowDrawOrder::CharacterBeforeShadow);
    ctx.set_shadow_composite_mode(ShadowCompositeMode::Multiplicative);
    ctx.set_contact_gtao_enabled(true);

    // Frame A: Unshadowed dense-fog floor.
    ctx.update_shadow_volumes(&[], &[], 0.5);
    ctx.render_scene(
        Some(&map_assets.gpu_map),
        Some(&map_assets.texture_bind_groups),
        &[],
    );
    let unshadowed_rgba = readback_ldr(&ctx, "sh2_442_fog_unshadowed");
    let unshadowed_luma = patch_mean_luma(&unshadowed_rgba, TEST_W, TEST_W / 2, TEST_H / 2, 12);

    // Frame B: Large floor drop-shadow quad covering `floor_center` (`y = 431.67 - 60.0` to clear
    // the sloped `ob01` parking-lot asphalt in PS2 -Y-up space) with opacity `0.5`.
    let y = floor_center.y - 60.0;
    let half = 1_600.0;
    let p0 = [floor_center.x - half, y, floor_center.z - half];
    let p1 = [floor_center.x + half, y, floor_center.z - half];
    let p2 = [floor_center.x + half, y, floor_center.z + half];
    let p3 = [floor_center.x - half, y, floor_center.z + half];
    let v = |position: [f32; 3]| ShadowVolumeVertex {
        position,
        alpha: 1.0,
    };
    let drop_tris = [
        v(p0),
        v(p1),
        v(p2),
        v(p0),
        v(p2),
        v(p3),
        // Double-sided winding so floor-drop pass hits regardless of cull orientation
        v(p0),
        v(p2),
        v(p1),
        v(p0),
        v(p3),
        v(p2),
    ];
    ctx.update_shadow_volumes(&[], &drop_tris, 0.5);
    ctx.render_scene(
        Some(&map_assets.gpu_map),
        Some(&map_assets.texture_bind_groups),
        &[],
    );
    let shadowed_rgba = readback_ldr(&ctx, "sh2_442_fog_shadowed");
    let shadowed_luma = patch_mean_luma(&shadowed_rgba, TEST_W, TEST_W / 2, TEST_H / 2, 12);

    assert!(
        unshadowed_luma > 50.0,
        "Expected bright dense-fog ob01 floor baseline (> 50 luma), got {unshadowed_luma:.2}"
    );
    // If shadows were applied BEFORE fog (`mix(C*0.5, F, 0.86)`), shadowed luma would stay washed
    // out at >92% of `unshadowed_luma`. With 1:1 PS2 Shadow-After-Fog (`0x001a0500`), linear HDR
    // is multiplied by `0.5` after fog, yielding ~`0.5^(1/2.2) ≈ 0.73` of sRGB `unshadowed_luma`.
    let ratio = shadowed_luma / unshadowed_luma;
    eprintln!(
        "[SH2-442] dense-fog shadow-after-fog ob01: unshadowed={unshadowed_luma:.2}, shadowed={shadowed_luma:.2}, ratio={ratio:.3}"
    );
    assert!(
        ratio < 0.82,
        "SH2-442 shadow-after-fog violation: shadowed floor in dense fog was washed out by fog \
         (unshadowed={unshadowed_luma:.2}, shadowed={shadowed_luma:.2}, ratio={ratio:.3}; \
         expected ratio < 0.82 matching PS2 Draw_Character_And_Shadow 0x001a0500)"
    );
}

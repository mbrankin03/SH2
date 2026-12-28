//! Headless GPU test verifying single-hit floor drop-shadow compositing (`SH2-423`):
//! 10 stacked overlapping drop-shadow quads with `alpha = 1.0` and `opacity = 0.5` MUST darken
//! a lit surface exactly ONCE (`BlendOperation::Max`), never compounding `1 - (1 - 0.5)^10 -> 1.0`.

use glam::{Mat4, Vec3};
use sh2_renderer::shadow::ShadowVolumeVertex;
use sh2_renderer::{RenderContext, RendererConfig};

use super::super::harness::readback_ldr;

#[test]
fn drop_shadow_overlapping_layers_darken_at_most_once() {
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 128,
        height: 128,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        eprintln!("[SH2-423] Skipping single-hit GPU test (no adapter)");
        return;
    };

    // Orthographic-like downward view at `y = 0` covering `[-400, 400]` in X/Z.
    let eye = Vec3::new(0.0, -500.0, 0.0);
    let target = Vec3::new(0.0, 0.0, 0.0);
    let view = Mat4::look_at_rh(eye, target, Vec3::Z);
    let (proj, inv_proj) = ctx.perspective_projection(90.0_f32.to_radians(), 10.0, 5000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    ctx.set_room_clear_color(false, Some([200, 200, 200, 0x40]));
    ctx.set_contact_gtao_enabled(false);
    ctx.set_clustered_lighting_enabled(false);
    ctx.update_post(&sh2_renderer::post::PostUniforms {
        grain_intensity: 0.0,
        exposure: 1.0,
        flags: sh2_renderer::post::POST_FLAG_PS2_LCG_NOISE,
        ..Default::default()
    });

    let make_quads = |count: usize| -> Vec<ShadowVolumeVertex> {
        let mut verts = Vec::with_capacity(count * 6);
        let q = [
            [-400.0, -16.0, -400.0],
            [400.0, -16.0, -400.0],
            [400.0, -16.0, 400.0],
            [-400.0, -16.0, -400.0],
            [400.0, -16.0, 400.0],
            [-400.0, -16.0, 400.0],
        ];
        for _ in 0..count {
            for pos in q {
                verts.push(ShadowVolumeVertex {
                    position: pos,
                    alpha: 1.0,
                });
            }
        }
        verts
    };

    // Baseline frame: 0 drop-shadow verts.
    ctx.update_shadow_volumes(&[], &[], 0.5);
    ctx.render_scene_multi_map(&[], &[]);
    let base = readback_ldr(&ctx, "drop_single_hit_base");
    let base_px = base[(64 * 128 + 64) * 4];
    assert!(base_px > 100, "expected bright clear pixel, got {base_px}");

    // 1 quad vs 10 stacked quads at opacity = 0.5 MUST produce identical single-hit darkening.
    let one = make_quads(1);
    ctx.update_shadow_volumes(&[], &one, 0.5);
    ctx.render_scene_multi_map(&[], &[]);
    let single = readback_ldr(&ctx, "drop_single_hit_1x");
    let single_px = single[(64 * 128 + 64) * 4];

    let ten = make_quads(10);
    ctx.update_shadow_volumes(&[], &ten, 0.5);
    ctx.render_scene_multi_map(&[], &[]);
    let stacked = readback_ldr(&ctx, "drop_single_hit_10x");
    let stacked_px = stacked[(64 * 128 + 64) * 4];

    assert!(
        single_px < base_px - 20,
        "single drop-shadow quad must visibly darken clear background (base={base_px}, single={single_px})"
    );
    assert!(
        single_px.abs_diff(stacked_px) <= 1,
        "10 overlapping drop-shadow quads must match 1 quad exactly (single={single_px}, stacked={stacked_px}, base={base_px})"
    );
}

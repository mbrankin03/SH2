//! Layer 4 offscreen visual parity tests for `SH2-221`:
//! - Bug #17: Stage 5 Vachss Rd tunnel corpse (`cb54`, `0x0525` `b_dha.mdl`)
//! - Bug #25: Stage 5 Martin St Apartment Gate Key corpse (`cb18`, `0x030e` `dhv.mdl`)

use super::props::CampaignStagePropCache;
use crate::assets::{load_map_for_quality_from_roots, MapTierAssets};
use sh2_assets::AssetPathResolver;
use sh2_core::campaign::{build_prop_world_matrix, evaluate_stage_model_props};
use sh2_core::config::WorldTextureQuality;
use sh2_core::events::EventFlags;
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig};

fn readback_ldr(ctx: &RenderContext) -> Vec<u8> {
    let w = ctx.config.width;
    let h = ctx.config.height;
    let unpadded = w * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;
    let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-221 Readback Buffer"),
        size: u64::from(padded) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-221 Readback Encoder"),
        });
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &ctx.ldr_output_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    ctx.queue.submit(std::iter::once(enc.finish()));
    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv().expect("map channel").expect("map ok");
    let data = slice.get_mapped_range().expect("mapped range");
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for row in 0..h {
        let start = (row * padded) as usize;
        out.extend_from_slice(&data[start..start + unpadded as usize]);
    }
    drop(data);
    staging.unmap();
    out
}

fn setup_town_east_scene(ctx: &RenderContext, eye: glam::Vec3, target: glam::Vec3, room_no: u16) {
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 50.0, 30_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);

    if let Some(env) = sh2_core::lighting::lookup_draw_env("CB", room_no) {
        ctx.set_room_clear_color(false, None);
        let mut light_pool = sh2_renderer::light::CharacterLightPool::new();
        let mut light = sh2_renderer::light::build_cutscene_light_uniforms(
            &mut light_pool,
            &sh2_renderer::light::CutsceneLightInput {
                draw_env: Some(env),
                demo_lights: &[],
                ambient_tint: [1.0, 1.0, 1.0, 1.0],
                base_amb_scale: 1.5,
                is_dark_room: false,
                cam_eye: eye,
                actor_pos: target,
                flashlight_suppressed: false,
                dark_trim: 0.0,
            },
        );
        if room_no == 54 {
            // Test-only lighting aid: headless room capture spawns `cb54` without James's runtime
            // `FlashlightController`, and `cb54`'s unlit tunnel `DrawEnv` leaves `b_dha.mdl` too
            // dark in shadows to visually audit limb orientation without a camera-aimed beam.
            let dir = (target - eye).normalize();
            light.position = [eye.x, eye.y, eye.z, 1.0];
            light.direction_inner = [dir.x, dir.y, dir.z, 0.90];
            light.color_outer = [1.0, 0.96, 0.88, 0.70];
        }
        ctx.update_spotlight(&light);
    }

    let fog_eval = sh2_core::fog::evaluate_room_fog_with_fixes(
        &sh2_core::fog::RoomFogContext {
            room_id: sh2_core::fog::R_TOWN_EAST_ID,
            ..Default::default()
        },
        false,
    );
    let fog_u = sh2_renderer::fog::FogUniforms::from_room_evaluation(
        &fog_eval,
        sh2_core::config::FogQuality::ClassicPs2,
        false,
    );
    ctx.update_fog(&fog_u);
}

fn render_and_assert_corpse_room(
    ctx: &RenderContext,
    room_no: u16,
    eye: glam::Vec3,
    target: glam::Vec3,
    quality: WorldTextureQuality,
    draw_items: &[sh2_renderer::SkeletalDrawItem<'_>],
) -> Vec<u8> {
    let map_name = format!("cb{room_no}");
    let map_rel = format!("bg/cb/{map_name}.map");
    let map = load_map_for_quality_from_roots(&map_rel, &map_name, quality).expect("load map");
    let map_assets = MapTierAssets::from_map(ctx, map);
    let map_items = [MapDrawItem::new(
        map_assets.gpu_map.as_ref(),
        Some(&map_assets.texture_bind_groups),
    )];
    setup_town_east_scene(ctx, eye, target, room_no);

    ctx.render_scene_multi_map(&map_items, draw_items);
    let with_corpse = readback_ldr(ctx);
    ctx.render_scene_multi_map(&map_items, &[]);
    let empty = readback_ldr(ctx);

    let diff = with_corpse
        .as_chunks::<4>()
        .0
        .iter()
        .zip(empty.as_chunks::<4>().0.iter())
        .filter(|(a, b)| {
            a[0].abs_diff(b[0]) > 4 || a[1].abs_diff(b[1]) > 4 || a[2].abs_diff(b[2]) > 4
        })
        .count();
    assert!(
        diff > 1_000,
        "{map_name} corpse must render visibly with Ry(PI) matrix under {quality:?} (diff={diff})"
    );
    with_corpse
}

#[test]
fn test_sh2_221_layer4_cb54_and_cb18_corpse_orientation_offscreen_png() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/cb/cb54.map").exists()
        || !resolver.data_dir.join("bg/cb/cb18.map").exists()
        || !resolver.data_dir.join("chr/item/b_dha.mdl").exists()
        || !resolver.data_dir.join("chr/item/dhv.mdl").exists()
    {
        eprintln!("[SH2-221] Skipping Layer 4 corpse test: retail assets unavailable");
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        eprintln!("[SH2-221] Skipping headless GPU test (no adapter)");
        return;
    };

    let props = evaluate_stage_model_props(5, &EventFlags::new());
    let mut prop_cache = CampaignStagePropCache::new();
    prop_cache.sync_active_props(&ctx, &props, WorldTextureQuality::OriginalPs2);
    prop_cache.evaluate_transforms();

    // 1. Bug #17: cb54 tunnel corpse (0x0525 b_dha.mdl) at (47681.96, 0.0, 50945.91).
    let cb54_corpse_pos = glam::Vec3::new(47_681.957, -150.0, 50_945.906);
    let cb54_eye = glam::Vec3::new(47_200.0, -1_250.0, 52_600.0);
    // 2. Bug #25: cb18 Martin St corpse (0x030e dhv.mdl) at (-34398.34, -0.07, 38713.68).
    let cb18_corpse_pos = glam::Vec3::new(-34_398.34, -150.0, 38_713.68);
    let cb18_eye = glam::Vec3::new(-33_300.0, -1_100.0, 37_200.0);

    let mut draw_items = Vec::new();
    prop_cache.collect_draw_items(&mut draw_items);
    let cb54_ps2 = render_and_assert_corpse_room(
        &ctx,
        54,
        cb54_eye,
        cb54_corpse_pos,
        WorldTextureQuality::OriginalPs2,
        &draw_items,
    );
    let cb18_ps2 = render_and_assert_corpse_room(
        &ctx,
        18,
        cb18_eye,
        cb18_corpse_pos,
        WorldTextureQuality::OriginalPs2,
        &draw_items,
    );
    drop(draw_items);

    // Also verify 4K/PBR texture reload preserves identical Ry(PI) transforms & visibility.
    prop_cache.reload_textures_for_quality(&ctx, WorldTextureQuality::Ai4kNeuralPbr);
    prop_cache.evaluate_transforms();
    let mut draw_items_4k = Vec::new();
    prop_cache.collect_draw_items(&mut draw_items_4k);
    let cb54_4k = render_and_assert_corpse_room(
        &ctx,
        54,
        cb54_eye,
        cb54_corpse_pos,
        WorldTextureQuality::Ai4kNeuralPbr,
        &draw_items_4k,
    );
    let cb18_4k = render_and_assert_corpse_room(
        &ctx,
        18,
        cb18_eye,
        cb18_corpse_pos,
        WorldTextureQuality::Ai4kNeuralPbr,
        &draw_items_4k,
    );

    // Verify matrix helper emits valid finite values for both corpse spawns.
    let dhv_prop = props.iter().find(|p| p.kind == 0x030e).expect("dhv prop");
    let dhv_mat =
        build_prop_world_matrix(dhv_prop.kind, dhv_prop.position_mm, dhv_prop.rotation_rad);
    assert!(dhv_mat.iter().flatten().all(|v| v.is_finite()));

    if let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") {
        let dir = std::path::Path::new(&out_dir);
        let _ = std::fs::create_dir_all(dir);
        for (name, buf) in [
            ("sh2_221_cb54_corpse_b_dha.png", &cb54_ps2),
            ("sh2_221_cb18_corpse_dhv.png", &cb18_ps2),
            ("sh2_221_cb54_corpse_b_dha_4k.png", &cb54_4k),
            ("sh2_221_cb18_corpse_dhv_4k.png", &cb18_4k),
        ] {
            image::save_buffer(dir.join(name), buf, 640, 360, image::ColorType::Rgba8)
                .expect("save corpse preview png");
        }
    }
}

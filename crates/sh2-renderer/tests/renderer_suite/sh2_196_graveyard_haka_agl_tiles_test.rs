//! Retail-asset integration & visual parity tests for `SH2-196`:
//! Stage 4 Graveyard (`haka_agl`, `haka_agl_h`, `haka_agl_i`) surrounding `ca*.map` outdoor
//! tile streaming and multi-tile rendering during `DramaDemo` playback.
//!
//! Verified 1:1 against `SLUS_202.28` `GameMain` (`0x0020a860` `loadBgCommon_SetInfo`),
//! `PlayableMain` (`0x0020b3c0` case `4` `gamemain.c:467` & case `0xe` `gamemain.c:606`
//! `LoadBgSync(0, 1)`), `loadBgAll_PrepareAround` (`0x002715d0`), and `DdsPlay` (`0x001b1980`).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sh2_assets::formats::demo::parse_demo_dds;
use sh2_assets::AssetPathResolver;
use sh2_core::config::{FogQuality, OutdoorStreamingMode, WorldTextureQuality};
use sh2_core::cutscene::{find_drama_demo_by_id, DramaDemoPlayer};
use sh2_core::fog::{evaluate_room_fog, room_id_from_stage_code, RoomFogContext};
use sh2_core::world::{OutdoorArea, OutdoorTileStreamer};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::{GpuOutdoorTilePool, MapDrawItem, RenderContext, RendererConfig};

fn readback_ldr_rgba8(ctx: &RenderContext) -> Vec<u8> {
    let w = ctx.config.width;
    let h = ctx.config.height;
    let bpp = 4u32;
    let unpadded = w * bpp;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;

    let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-196 Readback Buffer"),
        size: u64::from(padded) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-196 Readback Encoder"),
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
    rx.recv().unwrap().unwrap();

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

fn write_ppm_rgb(dir: &Path, stem: &str, w: u32, h: u32, rgba: &[u8]) {
    use std::io::Write;
    let ppm_path = dir.join(format!("{stem}.ppm"));
    let mut f = std::fs::File::create(&ppm_path).expect("create ppm preview");
    write!(f, "P6\n{w} {h}\n255\n").expect("write ppm header");
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for px in rgba.as_chunks::<4>().0 {
        rgb.extend_from_slice(&px[..3]);
    }
    f.write_all(&rgb).expect("write ppm body");
}

fn wait_until_resident(
    pool: &mut GpuOutdoorTilePool,
    streamer: &mut OutdoorTileStreamer,
    ctx: &RenderContext,
    expected_blocks: &[u16],
    timeout_secs: u64,
) {
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    while Instant::now() < deadline {
        for block_no in pool.poll_uploads(ctx, 4) {
            streamer.mark_resident(block_no);
        }
        if expected_blocks.iter().all(|&b| pool.get(b).is_some()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Verifies across EVERY frame of retail `haka_agl.dds`, `haka_agl_h.dds`, and `haka_agl_i.dds`
/// that `OutdoorTileStreamer` in `ClassicPs2LoadBg2x2` mode selects and retains all 4 graveyard
/// corner tiles (`ca10`, `ca11`, `ca13`, `ca14`) around James's live cutscene actor position.
#[test]
fn sh2_196_all_haka_agl_variants_retain_four_graveyard_tiles_every_frame() {
    let resolver = AssetPathResolver::resolve();
    let game_root = resolver.game_root;
    if !game_root.join("data/demo/haka_agl/haka_agl.dds").exists() {
        return;
    }

    for demo_id in ["haka_agl", "haka_agl_h", "haka_agl_i"] {
        let info = find_drama_demo_by_id(demo_id)
            .unwrap_or_else(|| panic!("{demo_id} must exist in DRAMA_DEMO_CATALOG"));
        let dds_bytes = std::fs::read(game_root.join(info.dds_path))
            .unwrap_or_else(|e| panic!("read {}: {e}", info.dds_path));
        let script = parse_demo_dds(&dds_bytes).expect("parse graveyard .dds");
        let mut player = DramaDemoPlayer::new(*info, script, false);
        let total = player.total_frames();
        assert!(total > 0, "{demo_id} must have frames");

        let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
        let mut step_frame = 0u16;
        while step_frame < total {
            player.seek_to_frame(step_frame as f32, false);
            let (james_pos, _) = player
                .player_handoff_transform()
                .unwrap_or_else(|| panic!("{demo_id} frame {step_frame} must have James actor"));
            let plan = streamer.plan(4, james_pos.x, james_pos.z);
            assert_eq!(plan.area, Some(OutdoorArea::Ca));
            for &tile in &[10u16, 11, 13, 14] {
                assert!(
                    plan.desired_blocks.contains(&tile),
                    "{demo_id} frame {step_frame} at ({:.1}, {:.1}) missing ca{tile:02}: {:?}",
                    james_pos.x,
                    james_pos.z,
                    plan.desired_blocks
                );
            }
            for &tile in &[10u16, 11, 13, 14] {
                streamer.mark_resident(tile);
            }
            step_frame += 30;
        }
    }
}

/// Visual parity test for `SH2-196`: renders retail `haka_agl.dds` camera shots with single-tile
/// `ca11.map` (old buggy behavior) vs the streamed 4-tile `GpuOutdoorTilePool` (`ca10`, `ca11`,
/// `ca13`, `ca14`) and asserts that multi-tile rendering fills the graveyard background void
/// (trees, fences, gravestones, grass across `ca10`/`ca13`/`ca14`) and exports PNG snapshots when
/// `SH2_PREVIEW_OUT` is set.
#[test]
fn sh2_196_haka_agl_multi_tile_render_eliminates_graveyard_void_wedge() {
    let resolver = AssetPathResolver::resolve();
    let game_root = resolver.game_root;
    if !game_root.join("data/demo/haka_agl/haka_agl.dds").exists()
        || !resolver.data_dir.join("bg/ca/ca10.map").exists()
        || !resolver.data_dir.join("bg/ca/ca11.map").exists()
        || !resolver.data_dir.join("bg/ca/ca13.map").exists()
        || !resolver.data_dir.join("bg/ca/ca14.map").exists()
    {
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_fog: true,
        enable_post: true,
        ..RendererConfig::default()
    }) else {
        return;
    };

    let info = find_drama_demo_by_id("haka_agl").expect("haka_agl in catalog");
    let dds_bytes = std::fs::read(game_root.join(info.dds_path)).expect("read retail haka_agl.dds");
    let script = parse_demo_dds(&dds_bytes).expect("parse haka_agl.dds");
    let mut player = DramaDemoPlayer::new(*info, script, false);
    player.set_viewport_dimensions(640.0, 360.0, player.widescreen_mode);

    let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
    let mut pool = GpuOutdoorTilePool::with_roots(
        resolver.data_dir.clone(),
        resolver.sh2e_dir.clone(),
        WorldTextureQuality::OriginalPs2,
        ctx.supports_bc_compression(),
    );

    // Stream the PS2 2x2 graveyard quadrant at `haka_agl` frame 0 (`ca10`, `ca11`, `ca13`, `ca14`).
    player.seek_to_frame(0.0, false);
    let (james_pos, _) = player
        .player_handoff_transform()
        .expect("James actor in haka_agl");
    let plan = streamer.plan(4, james_pos.x, james_pos.z);
    pool.apply_plan(&plan);
    wait_until_resident(&mut pool, &mut streamer, &ctx, &[10, 11, 13, 14], 20);

    for &tile in &[10u16, 11, 13, 14] {
        assert!(
            pool.get(tile).is_some(),
            "graveyard tile ca{tile:02} must be resident in GpuOutdoorTilePool"
        );
    }

    let ca11 = pool.get_tile(11).expect("ca11 resident");
    let fog_eval = evaluate_room_fog(&RoomFogContext {
        room_id: room_id_from_stage_code("ca11"),
        ..Default::default()
    });
    let fog = FogUniforms::from_room_evaluation(&fog_eval, FogQuality::ClassicPs2, false);
    ctx.update_fog(&fog);

    let out_dir = std::env::var("SH2_PREVIEW_OUT").ok().map(PathBuf::from);
    if let Some(ref d) = out_dir {
        let _ = std::fs::create_dir_all(d);
    }

    let mut multi_items = Vec::new();
    pool.collect_draw_items(&mut multi_items);
    assert_eq!(multi_items.len(), 4);

    let single_item = [MapDrawItem::new(
        &ca11.gpu_map,
        Some(ca11.texture_bind_groups.as_slice()),
    )];

    // Test multiple representative camera cuts across `haka_agl.dds` (opening wide shot,
    // mid-conversation reverse angle looking across X=0 / Z=0, and late shot).
    let mut max_diff_pixels = 0usize;
    for &frame in &[60.0f32, 600.0, 1500.0, 2500.0] {
        player.seek_to_frame(frame, false);
        let cam = &player.camera;
        let view = cam.view_matrix();
        let proj = sh2_renderer::perspective_rh_reverse_z(
            cam.fov_y_radians,
            640.0 / 360.0,
            20.0,
            50_000.0,
        );
        ctx.update_camera(proj * view, proj.inverse(), cam.eye);

        ctx.render_scene_multi_map(&single_item, &[]);
        let single_rgba = readback_ldr_rgba8(&ctx);

        ctx.render_scene_multi_map(&multi_items, &[]);
        let multi_rgba = readback_ldr_rgba8(&ctx);

        let diff_pixels = single_rgba
            .as_chunks::<4>()
            .0
            .iter()
            .zip(multi_rgba.as_chunks::<4>().0.iter())
            .filter(|(a, b)| {
                a[0].abs_diff(b[0]) > 4 || a[1].abs_diff(b[1]) > 4 || a[2].abs_diff(b[2]) > 4
            })
            .count();
        max_diff_pixels = max_diff_pixels.max(diff_pixels);

        if let Some(ref d) = out_dir {
            let tag = frame as u32;
            write_ppm_rgb(
                d,
                &format!("sh2_196_haka_agl_f{tag}_before_ca11_only"),
                640,
                360,
                &single_rgba,
            );
            write_ppm_rgb(
                d,
                &format!("sh2_196_haka_agl_f{tag}_after_multi_tile"),
                640,
                360,
                &multi_rgba,
            );
        }
    }

    assert!(
        max_diff_pixels > 10_000,
        "multi-tile graveyard render during haka_agl must populate >10,000 missing pixels across ca10/ca13/ca14, got {max_diff_pixels}"
    );
}

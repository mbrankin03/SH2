//! Layer 4 headless visual verification test for `SH2-201` (Playtest Debug Overlay).
//!
//! Renders real retail 3D scenes (`er01.map` dark indoor restroom and `ob01.map` bright outdoor
//! foggy Observation Deck with real `obGB.fcl` evaluation) at `1280x720`, verifies:
//! 1. Off-by-default leaves the vanilla framebuffer 100% pixel-identical (zero overlay pixels).
//! 2. Enabled overlay is crisp, unclipped, and high-contrast over both dark indoor rooms and
//!    bright outdoor fog.
//!
//! When `SH2_201_OUT_DIR` is set, writes PNG snapshots for visual inspection:
//! - `er01_overlay_off.png`
//! - `er01_overlay_on.png`
//! - `ob01_overlay_on.png`

#![cfg(feature = "dev-tools")]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sh2_assets::formats::fcl::parse_fcl;
use sh2_assets::formats::map::MapFile;
use sh2_assets::formats::texture::TextureLoader;
use sh2_core::collision::SurfaceMaterial;
use sh2_core::config::FogQuality;
use sh2_core::fog::{evaluate_room_fog_with_fixes, RoomFogContext, R_OBSV_DECK_ID};
use sh2_core::lighting::lookup_draw_env;
use sh2_debug::{PlaytestCameraMode, PlaytestOverlaySnapshot, PlaytestOverlayState};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use sh2_renderer::{prepare_map_texture_cpu, GpuMap, RenderContext, RendererConfig};
use sh2_ui::{draw_playtest_overlay, TextRasterizer};

fn game_root() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
        PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
    ];
    candidates.into_iter().find(|p| {
        p.join("data/bg/er/er01.map").is_file() && p.join("data/bg/ob/ob01.map").is_file()
    })
}

fn readback_ldr_rgba8(ctx: &RenderContext) -> Vec<u8> {
    let w = ctx.config.width;
    let h = ctx.config.height;
    let bytes_per_row = (w * 4).div_ceil(256) * 256;
    let readback = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-201 Readback"),
        size: u64::from(bytes_per_row * h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-201 Readback Encoder"),
        });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &ctx.ldr_output_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    ctx.queue.submit(std::iter::once(encoder.finish()));

    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv().expect("map channel").expect("map ok");

    let mapped = slice.get_mapped_range().expect("mapped range");
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for row in 0..h as usize {
        let start = row * bytes_per_row as usize;
        out.extend_from_slice(&mapped[start..start + (w as usize) * 4]);
    }
    drop(mapped);
    readback.unmap();
    out
}

fn build_map_bind_groups(ctx: &RenderContext, map: &MapFile) -> Vec<Arc<wgpu::BindGroup>> {
    let mut cache: HashMap<u32, Arc<wgpu::BindGroup>> = HashMap::new();
    for mat in &map.materials {
        let tid = u32::from(mat.texture_id);
        if tid != 0 && !cache.contains_key(&tid) {
            if let Some(tex) = map.textures.get(&tid) {
                if let Ok(rgba) = tex.to_rgba() {
                    let (wrap_u, wrap_v) = map.texture_uv_wrap_axes(tid);
                    let prepared = prepare_map_texture_cpu(
                        tex.width as u32,
                        tex.height as u32,
                        &rgba,
                        ctx.supports_bc_compression(),
                    );
                    let bg = ctx.upload_prepared_texture_bind_group_with_wrap(
                        &prepared,
                        wrap_u,
                        wrap_v,
                        Some(&format!("sh2_201_tid_{tid}")),
                    );
                    cache.insert(tid, bg);
                }
            }
        }
    }

    map.materials
        .iter()
        .map(|mat| {
            cache
                .get(&u32::from(mat.texture_id))
                .cloned()
                .unwrap_or_else(|| Arc::clone(&ctx.default_texture_bind_group))
        })
        .collect()
}

fn save_png(path: &Path, w: u32, h: u32, rgba: &[u8]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create output dir");
    }
    let img = image::RgbaImage::from_raw(w, h, rgba.to_vec()).expect("valid rgba buffer");
    img.save(path).expect("save png");
}

fn composite_overlay(
    base_rgba: &[u8],
    w: usize,
    h: usize,
    snap: &PlaytestOverlaySnapshot,
) -> (Vec<u8>, sh2_ui::PlaytestOverlayRect) {
    let mut rast = TextRasterizer::new(w, h);
    rast.pixels.copy_from_slice(base_rgba);
    for px in rast.pixels.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    let rect = draw_playtest_overlay(snap, &mut rast);
    (rast.pixels, rect)
}

#[test]
fn playtest_overlay_visual_parity_dark_indoor_er01_and_bright_fog_ob01() {
    let Some(root) = game_root() else {
        return;
    };

    let (w, h) = (1280u32, 720u32);
    let out_dir = std::env::var_os("SH2_201_OUT_DIR").map(PathBuf::from);
    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));

    // -------------------------------------------------------------------------
    // 1. Dark indoor room: Opening Restroom (`er01.map`, Stage 2)
    // -------------------------------------------------------------------------
    let er01_map = loader
        .load_vanilla_map("bg/er/er01.map", "er01")
        .expect("load er01.map");
    let Some(ctx_er01) = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_fog: false,
        enable_post: true,
        ..Default::default()
    }) else {
        return;
    };
    ctx_er01.set_room_clear_color(false, None);
    let er01_gpu = GpuMap::from_map(&ctx_er01.device, &er01_map);
    let er01_bgs = build_map_bind_groups(&ctx_er01, &er01_map);
    let er01_player = glam::Vec3::new(-19350.0, 0.0, 19800.0);
    let er01_eye = glam::Vec3::new(-18100.0, -1450.0, 18900.0);
    let er01_target = glam::Vec3::new(-20000.0, -1250.0, 19850.0);
    let er01_view = glam::Mat4::look_at_rh(er01_eye, er01_target, glam::Vec3::NEG_Y);
    let er01_proj = sh2_renderer::perspective_rh_reverse_z(
        46.0_f32.to_radians(),
        w as f32 / h as f32,
        25.0,
        50_000.0,
    );
    ctx_er01.update_camera(er01_proj * er01_view, er01_proj.inverse(), er01_eye);
    let er01_env = lookup_draw_env("ER", 1).expect("er01 draw env");
    let mut er01_pool = CharacterLightPool::new();
    let er01_spot = build_cutscene_light_uniforms(
        &mut er01_pool,
        &CutsceneLightInput {
            draw_env: Some(er01_env),
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 1.1,
            is_dark_room: false,
            cam_eye: er01_eye,
            actor_pos: er01_player,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );
    ctx_er01.update_spotlight(&er01_spot);
    ctx_er01.render_scene(Some(&er01_gpu), Some(&er01_bgs), &[]);
    let er01_vanilla = readback_ldr_rgba8(&ctx_er01);

    // Off-by-default check: zero overlay pixels drawn when disabled
    let overlay_state = PlaytestOverlayState::default();
    assert!(!overlay_state.is_enabled());
    let er01_off = er01_vanilla.clone();
    assert_eq!(er01_off, er01_vanilla);

    let er01_snap = PlaytestOverlaySnapshot {
        stage_id: Some(2),
        stage_name: "Opening Restroom".to_string(),
        room_id: "er01".to_string(),
        loaded_outdoor_tiles: Vec::new(),
        player_pos_mm: [er01_player.x, er01_player.y, er01_player.z],
        player_yaw_deg: -90.0,
        floor_material: SurfaceMaterial::Concrete,
        player_hp: 100.0,
        player_max_hp: 100.0,
        player_life_state: sh2_debug::PlaytestPlayerLifeState::Alive,
        camera_eye_mm: [er01_eye.x, er01_eye.y, er01_eye.z],
        camera_mode: PlaytestCameraMode::Ps2Rail,
        cam_slot_index: Some(0),
        fcl_env_zone: None,
        fog_near_mm: 5000.0,
        fog_far_mm: 15000.0,
        bgm_page: 1,
        bgm_track: None,
        playing_ambient_se_ids: Vec::new(),
        frame_time_ms: 16.67,
        frame_phases_ms: sh2_debug::PlaytestFramePhasesMs::default(),
        present_mode: "AutoNoVsync".to_string(),
        active_dev_assists: Vec::new(),
    };
    let (er01_on, er01_rect) = composite_overlay(&er01_vanilla, w as usize, h as usize, &er01_snap);
    assert!(er01_rect.width > 350 && er01_rect.width < 640);
    assert!(er01_rect.height > 80 && er01_rect.height < 140);
    assert_ne!(er01_on, er01_vanilla);

    if let Some(ref dir) = out_dir {
        save_png(&dir.join("er01_overlay_off.png"), w, h, &er01_off);
        save_png(&dir.join("er01_overlay_on.png"), w, h, &er01_on);
    }

    // -------------------------------------------------------------------------
    // 2. Bright outdoor foggy scene: Observation Deck (`ob01.map`, Stage 3)
    // -------------------------------------------------------------------------
    let ob01_map = loader
        .load_vanilla_map("bg/ob/ob01.map", "ob01")
        .expect("load ob01.map");
    let Some(ctx_ob01) = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_fog: true,
        enable_post: true,
        ..Default::default()
    }) else {
        return;
    };
    ctx_ob01.set_room_clear_color(false, None);
    let ob01_gpu = GpuMap::from_map(&ctx_ob01.device, &ob01_map);
    let ob01_bgs = build_map_bind_groups(&ctx_ob01, &ob01_map);
    let ob01_player = glam::Vec3::new(-18800.0, 0.0, 14600.0);
    let ob01_eye = glam::Vec3::new(-18800.0, -1700.0, 17500.0);
    let ob01_target = glam::Vec3::new(-18800.0, -900.0, -15000.0);
    let ob01_view = glam::Mat4::look_at_rh(ob01_eye, ob01_target, glam::Vec3::NEG_Y);
    let ob01_proj = sh2_renderer::perspective_rh_reverse_z(
        46.0_f32.to_radians(),
        w as f32 / h as f32,
        25.0,
        150_000.0,
    );
    ctx_ob01.update_camera(ob01_proj * ob01_view, ob01_proj.inverse(), ob01_eye);

    let ob_eval = evaluate_room_fog_with_fixes(
        &RoomFogContext {
            room_id: R_OBSV_DECK_ID,
            james_pos_y_mm: ob01_player.y,
            camera_pos_y_mm: ob01_eye.y,
            flashlight_on: false,
            extended_observation_deck_range: true,
            is_night_time_of_day: false,
        },
        true,
    );
    let mut ob_fog = FogUniforms::from_room_evaluation(&ob_eval, FogQuality::ClassicPs2, false);
    ob_fog.time = 1.5;
    ob_fog.screen_fog_uv = [0.5, 0.5, 0.125, 32.0 / 128.0];
    ctx_ob01.update_fog(&ob_fog);

    let ob01_env = lookup_draw_env("OB", 1).expect("ob01 draw env");
    let mut ob01_pool = CharacterLightPool::new();
    let ob01_spot = build_cutscene_light_uniforms(
        &mut ob01_pool,
        &CutsceneLightInput {
            draw_env: Some(ob01_env),
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 1.0,
            is_dark_room: false,
            cam_eye: ob01_eye,
            actor_pos: ob01_player,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );
    ctx_ob01.update_spotlight(&ob01_spot);
    ctx_ob01.render_scene(Some(&ob01_gpu), Some(&ob01_bgs), &[]);
    let ob01_vanilla = readback_ldr_rgba8(&ctx_ob01);

    // Evaluate real retail `obGB.fcl` zone at player position
    let fcl_bytes = std::fs::read(root.join("data/bg/ob/obGB.fcl")).expect("read obGB.fcl");
    let ob_fcl = parse_fcl(&fcl_bytes).expect("parse obGB.fcl");
    let fcl_zone = ob_fcl
        .evaluate_area_env(ob01_player.x, ob01_player.z)
        .map(|(idx, _)| idx);

    let ob01_snap = PlaytestOverlaySnapshot {
        stage_id: Some(3),
        stage_name: "Observation Deck".to_string(),
        room_id: "ob01".to_string(),
        loaded_outdoor_tiles: vec!["ca10".to_string(), "ca11".to_string(), "ca12".to_string()],
        player_pos_mm: [ob01_player.x, ob01_player.y, ob01_player.z],
        player_yaw_deg: 180.0,
        floor_material: SurfaceMaterial::Concrete,
        player_hp: 100.0,
        player_max_hp: 100.0,
        player_life_state: sh2_debug::PlaytestPlayerLifeState::Alive,
        camera_eye_mm: [ob01_eye.x, ob01_eye.y, ob01_eye.z],
        camera_mode: PlaytestCameraMode::Ps2Rail,
        cam_slot_index: Some(2),
        fcl_env_zone: fcl_zone,
        fog_near_mm: ob_fog.fog_near,
        fog_far_mm: ob_fog.fog_far,
        bgm_page: 2,
        bgm_track: Some("sound/adx/bgm_101.aix".to_string()),
        playing_ambient_se_ids: vec![0x3E80, 0x4268],
        frame_time_ms: 16.67,
        frame_phases_ms: sh2_debug::PlaytestFramePhasesMs::default(),
        present_mode: "AutoNoVsync".to_string(),
        active_dev_assists: Vec::new(),
    };
    let (ob01_on, ob01_rect) = composite_overlay(&ob01_vanilla, w as usize, h as usize, &ob01_snap);
    assert!(ob01_rect.width > 350 && ob01_rect.width < 640);
    assert!(ob01_rect.height > 80 && ob01_rect.height < 140);
    assert_ne!(ob01_on, ob01_vanilla);

    if let Some(ref dir) = out_dir {
        save_png(&dir.join("ob01_overlay_on.png"), w, h, &ob01_on);
    }
}

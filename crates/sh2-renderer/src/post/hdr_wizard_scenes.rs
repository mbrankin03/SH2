//! Offscreen 3D retail scene renderer for the 3-column Brightness & HDR Calibration Wizard (`SH2-97`).
//!
//! Renders three genuine in-engine Silent Hill 2 3D scenes at `640x1080` (1/3 of a 1920x1080
//! display each, zero stretching or aspect-ratio cropping):
//! 1. **Left 1/3 — Silent Hill Town East (`cb52`):** Foggy daytime street before the Vachss Rd
//!    Lying Figure / blood-on-floor alley (`R_TOWN_EAST_ID` retail depth + screen fog).
//! 2. **Center 1/3 — Wood Side Apartments (`ap22`):** 1F entrance lobby facing the doorway,
//!    testing dim indoor shadow preservation alongside doorway highlights.
//! 3. **Right 1/3 — Toluca Prison (`ps21`):** Dark prison corridor with James's flashlight
//!    spotlight casting bright specular highlights against true `0.000 nit` OLED shadows.

use std::sync::Arc;
use std::time::{Duration, Instant};

use glam::{Mat3, Mat4, Vec3};
use sh2_assets::formats::texture::TextureLoader;
use sh2_assets::AssetPathResolver;
use sh2_core::config::{FogQuality, OutdoorStreamingMode, WorldTextureQuality};
use sh2_core::fog::{
    evaluate_room_fog_with_fixes, RoomFogContext, CA_FOG_ENV_ALPHA_U8,
    PS2_DEFAULT_FOG_VOLUME_HALF_EXTENT_MM, R_TOWN_EAST_ID,
};
use sh2_core::lighting::lookup_draw_env;
use sh2_core::world::OutdoorTileStreamer;

use crate::fog::{
    FogUniforms, ScreenFogState, ScreenFogStepInput, PS2_DEFAULT_FOG_WIND_VEC,
    PS2_FOG_DEFAULT_COLOR_ALPHA_U8,
};
use crate::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use crate::{GpuMap, GpuOutdoorTilePool, RenderContext, RendererConfig};

/// Native column resolution for each 1/3 panel of a 1920x1080 calibration screen.
pub const WIZARD_SCENE_W: u32 = 640;
/// Native column height for each 1/3 panel of a 1920x1080 calibration screen.
pub const WIZARD_SCENE_H: u32 = 1080;

/// Three rendered 3D RGBA8 scenes (`width`, `height`, `rgba`) for the HDR calibration wizard.
pub struct RenderedWizardScenes {
    /// Width of each rendered panel in pixels.
    pub width: usize,
    /// Height of each rendered panel in pixels.
    pub height: usize,
    /// Left 1/3: Silent Hill Town East foggy daytime street (`cb52`).
    pub town_fog: Option<Vec<u8>>,
    /// Center 1/3: Wood Side Apartments entrance facing the door (`ap22`).
    pub apartments_entrance: Option<Vec<u8>>,
    /// Right 1/3: Toluca Prison dark corridor with flashlight highlights (`ps21`).
    pub toluca_prison: Option<Vec<u8>>,
}

fn readback_ldr_rgba8(ctx: &RenderContext) -> Vec<u8> {
    let w = ctx.config.width;
    let h = ctx.config.height;
    let unpadded = w * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;

    let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-97 Wizard Scene Readback"),
        size: u64::from(padded) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-97 Wizard Readback Encoder"),
        });
    enc.copy_texture_to_buffer(
        wgpu::ImageCopyTexture {
            texture: &ctx.ldr_output_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::ImageCopyBuffer {
            buffer: &staging,
            layout: wgpu::ImageDataLayout {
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
    ctx.device.poll(wgpu::Maintain::Wait);
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    if rx.recv().ok().and_then(Result::ok).is_some() {
        let data = slice.get_mapped_range();
        for row in 0..h {
            let start = (row * padded) as usize;
            out.extend_from_slice(&data[start..start + unpadded as usize]);
        }
        drop(data);
    }
    staging.unmap();
    out
}

type UploadedMap = (GpuMap, Vec<Arc<wgpu::BindGroup>>, (Vec3, Vec3));

fn upload_single_map(
    ctx: &RenderContext,
    loader: &TextureLoader,
    map_rel: &str,
    room: &str,
) -> Option<UploadedMap> {
    let map = loader.load_vanilla_map(map_rel, room).ok()?;
    let (mut bmin, mut bmax) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for b in &map.batches {
        for &p in &b.positions {
            let v = Vec3::from_array(p);
            bmin = bmin.min(v);
            bmax = bmax.max(v);
        }
    }
    let gpu_map = GpuMap::from_map(&ctx.device, &map);
    let mut tex_bgs = Vec::with_capacity(map.materials.len());
    for mat in &map.materials {
        let bg = if let Some(tex) = map.textures.get(&u32::from(mat.texture_id)) {
            if let Ok(rgba) = tex.to_rgba() {
                ctx.create_texture_bind_group(
                    tex.width as u32,
                    tex.height as u32,
                    &rgba,
                    Some(&format!("wizard_{room}_mat_{}", tex_bgs.len())),
                )
            } else {
                Arc::clone(&ctx.default_texture_bind_group)
            }
        } else {
            Arc::clone(&ctx.default_texture_bind_group)
        };
        tex_bgs.push(bg);
    }
    Some((gpu_map, tex_bgs, (bmin, bmax)))
}

fn render_town_east_fog(resolver: &AssetPathResolver, loader: &TextureLoader) -> Option<Vec<u8>> {
    if !resolver.data_dir.join("bg/cb/cb52.map").is_file() {
        return None;
    }
    let mut ctx = RenderContext::new_headless(RendererConfig {
        width: WIZARD_SCENE_W,
        height: WIZARD_SCENE_H,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    })?;
    if let Ok(fog_tex) = loader.load_texture("pic/effect/fog.tex") {
        ctx.upload_fog_noise_texture(&fog_tex.rgba, fog_tex.width as u32, fog_tex.height as u32);
    }

    // Silent Hill Town East foggy street (`cb57` Sanders/Lindsey St, before the Vachss Rd
    // blood-on-floor / Lying Figure alley).
    let plr = Vec3::new(55_977.8, 0.0, -17_014.0);
    let cam = Vec3::new(56_454.5, -1_480.0, -19_401.4);
    let target = Vec3::new(54_800.0, -1_100.0, -14_500.0);

    let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
    let plan = streamer.plan(5, plr.x, plr.z);
    let mut pool = GpuOutdoorTilePool::with_roots(
        resolver.data_dir.clone(),
        resolver.sh2e_dir.clone(),
        WorldTextureQuality::OriginalPs2,
        ctx.supports_bc_compression(),
    );
    pool.apply_plan(&plan);
    let deadline = Instant::now() + Duration::from_secs(12);
    while Instant::now() < deadline {
        for block_no in pool.poll_uploads(&ctx, 4) {
            streamer.mark_resident(block_no);
        }
        if plan
            .desired_blocks
            .iter()
            .all(|&b| pool.get_tile(b).is_some())
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut draw_items = Vec::new();
    pool.collect_draw_items(&mut draw_items);
    if draw_items.is_empty() {
        return None;
    }

    let (proj, inv_proj) = ctx.perspective_projection(54.0_f32.to_radians(), 25.0, 80_000.0);
    let view = Mat4::look_at_rh(cam, target, Vec3::NEG_Y);
    ctx.update_camera(proj * view, inv_proj, cam);
    ctx.set_room_clear_color(false, None);
    let mut light_pool = CharacterLightPool::new();
    let mut spot = build_cutscene_light_uniforms(
        &mut light_pool,
        &CutsceneLightInput {
            draw_env: lookup_draw_env("CB", 0),
            demo_lights: &[],
            ambient_tint: [1.0; 4],
            base_amb_scale: 1.55,
            is_dark_room: false,
            cam_eye: cam,
            actor_pos: target,
            flashlight_suppressed: true,
        },
    );
    spot.map_ambient_c19 = [0.45, 0.46, 0.48, 1.0];
    spot.map_base_color_c20 = [0.85, 0.87, 0.89, 1.0];
    spot.parallel_dirs[0] = [0.0, 1.0, 0.0, 1.0];
    spot.parallel_colors[0] = [1.15, 1.18, 1.20, 1.0];
    ctx.update_spotlight(&spot);

    let mut screen_state = ScreenFogState::default();
    let screen_eval = screen_state.step(&ScreenFogStepInput {
        cam_delta: Vec3::ZERO,
        area_size: PS2_DEFAULT_FOG_VOLUME_HALF_EXTENT_MM,
        wind_vec: PS2_DEFAULT_FOG_WIND_VEC,
        dt_scale: 1.0,
        world_view_rot: Mat3::from_mat4(view),
        fog_color_a: PS2_FOG_DEFAULT_COLOR_ALPHA_U8,
        fog_alpha_param: CA_FOG_ENV_ALPHA_U8,
    });
    let fog_eval = evaluate_room_fog_with_fixes(
        &RoomFogContext {
            room_id: R_TOWN_EAST_ID,
            ..Default::default()
        },
        true,
    );
    let mut fog_u = FogUniforms::from_room_evaluation(&fog_eval, FogQuality::ClassicPs2, false);
    fog_u.screen_fog_uv = screen_state.to_gpu_vec4(&screen_eval);
    ctx.update_fog(&fog_u);
    ctx.render_scene_multi_map(&draw_items, &[]);
    Some(readback_ldr_rgba8(&ctx))
}

fn render_apartments_entrance(
    resolver: &AssetPathResolver,
    loader: &TextureLoader,
    ctx: &RenderContext,
) -> Option<Vec<u8>> {
    // Wood Side Apartments entrance (`ap22`) facing directly toward the door (backed up from
    // `sh2_243` door pose `(-98821.4, -2621.8, -18261.6)`, yaw `-8.5 deg`, framing the full door
    // and stairwell walls cleanly above the calibration sliders).
    let (gpu_map, tex_bgs, _) = upload_single_map(ctx, loader, "bg/ap/ap22.map", "ap22")?;
    let _ = resolver;
    let yaw = (-8.5_f32).to_radians();
    let forward = Vec3::new(yaw.sin(), 0.02, yaw.cos()).normalize();
    let door_eye = Vec3::new(-98_821.4, -2_621.8, -18_261.6);
    let eye = door_eye - forward * 650.0 + Vec3::new(0.0, -180.0, 0.0);
    let target = door_eye + forward * 1_500.0;
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(58.0_f32.to_radians(), 25.0, 30_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    ctx.set_room_clear_color(true, None);

    let mut pool = CharacterLightPool::new();
    let mut spot = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: lookup_draw_env("AP", 22),
            demo_lights: &[],
            ambient_tint: [1.0; 4],
            base_amb_scale: 1.0,
            is_dark_room: false,
            cam_eye: eye,
            actor_pos: target,
            flashlight_suppressed: false,
        },
    );
    spot.position = [eye.x, eye.y, eye.z, 1.0];
    spot.direction_inner = [forward.x, forward.y, forward.z, 0.85];
    spot.color_outer = [1.85, 1.75, 1.55, 0.45];
    spot.set_ps2_falloff(800.0, 6_500.0, false);
    ctx.update_spotlight(&spot);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    Some(readback_ldr_rgba8(ctx))
}

fn render_toluca_prison(loader: &TextureLoader, ctx: &RenderContext) -> Option<Vec<u8>> {
    let (gpu_map, tex_bgs, (bmin, bmax)) =
        upload_single_map(ctx, loader, "bg/ps/ps21.map", "ps21")?;
    let center = (bmin + bmax) * 0.5;
    let extent = (bmax - bmin).max(Vec3::splat(1_000.0));
    // Frame along the longest corridor axis of Toluca Prison North (`ps21`) so dark cellblock
    // shadows drop to true OLED black while the flashlight beam carves crisp specular highlights.
    let (eye, target) = if extent.z >= extent.x {
        (
            Vec3::new(center.x, bmax.y - 1_450.0, center.z - extent.z * 0.22),
            Vec3::new(center.x, bmax.y - 1_250.0, center.z + extent.z * 0.25),
        )
    } else {
        (
            Vec3::new(center.x - extent.x * 0.22, bmax.y - 1_450.0, center.z),
            Vec3::new(center.x + extent.x * 0.25, bmax.y - 1_250.0, center.z),
        )
    };
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(56.0_f32.to_radians(), 25.0, 50_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    ctx.set_room_clear_color(true, None);

    let mut pool = CharacterLightPool::new();
    let mut spot = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: lookup_draw_env("PS", 21),
            demo_lights: &[],
            ambient_tint: [0.35, 0.36, 0.40, 1.0],
            base_amb_scale: 0.25,
            is_dark_room: false,
            cam_eye: eye,
            actor_pos: target,
            flashlight_suppressed: false,
        },
    );
    // Active PS2 `Spot1Parallel2` flashlight cone aimed down the Toluca Prison corridor so
    // foreground columns, tables, and the overhead fixture catch crisp highlights while the deep
    // corridor behind drops into true `0.000 nit` OLED black.
    let dir = (target - eye).normalize_or_zero();
    spot.position = [eye.x, eye.y - 100.0, eye.z, 1.0];
    spot.direction_inner = [dir.x, dir.y, dir.z, 0.88];
    spot.color_outer = [3.6, 3.25, 2.55, 0.55];
    spot.fill_and_range = [0.04, 11_000.0, 1.0, 0.0];
    spot.map_ambient_c19 = [0.05, 0.05, 0.06, 1.0];
    spot.set_ps2_falloff(500.0, 7_500.0, false);
    ctx.update_spotlight(&spot);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    Some(readback_ldr_rgba8(ctx))
}

/// Renders all 3 retail 3D Silent Hill 2 calibration scenes offscreen for `SH2-97`.
///
/// Safe to call lazily once when the player opens the Brightness & HDR Calibration Wizard;
/// returns `None` fields gracefully if retail assets or a headless GPU adapter are unavailable.
#[must_use]
pub fn render_hdr_wizard_scenes() -> RenderedWizardScenes {
    let resolver = AssetPathResolver::resolve();
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let town_fog = render_town_east_fog(&resolver, &loader);
    let (apartments_entrance, toluca_prison) = if let Some(ctx) =
        RenderContext::new_headless(RendererConfig {
            width: WIZARD_SCENE_W,
            height: WIZARD_SCENE_H,
            enable_hdr: true,
            enable_fog: false,
            enable_post: true,
        }) {
        (
            render_apartments_entrance(&resolver, &loader, &ctx),
            render_toluca_prison(&loader, &ctx),
        )
    } else {
        (None, None)
    };
    RenderedWizardScenes {
        width: WIZARD_SCENE_W as usize,
        height: WIZARD_SCENE_H as usize,
        town_fog,
        apartments_entrance,
        toluca_prison,
    }
}

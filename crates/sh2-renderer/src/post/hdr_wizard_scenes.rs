//! Offscreen 3D retail scene renderer for the 3-column Brightness & HDR Calibration Wizard (`SH2-97`).
//!
//! Renders three genuine in-engine Silent Hill 2 3D scenes at `640x1080` (1/3 of a 1920x1080
//! display each, zero stretching or aspect-ratio cropping):
//! 1. **Stage 1 (Left 1/3 — Daytime Fog):** Observation Deck (`bg/ob/ob01.map`, Toluca Lake sign,
//!    lookout wall, pine trees, and misty lake/mountains with `R_OBSV_DECK_ID` retail fog).
//! 2. **Stage 2 (Center 1/3 — Dim Indoor):** Opening Restroom (`bg/er/er01.map`, overhead light,
//!    grimy tile walls, door, urinals, and sink) behind the live 6-row slider stack.
//! 3. **Stage 3 (Right 1/3 — Dark & Highlights):** Wood Side / Blue Creek Apartments (`bg/ap/ap22.map`,
//!    dark lobby shadows, stairwell light pool, balcony railing, and corkboard).

use std::sync::Arc;

use glam::{Mat3, Mat4, Vec3};
use sh2_assets::formats::texture::TextureLoader;
use sh2_assets::AssetPathResolver;
use sh2_core::config::FogQuality;
use sh2_core::fog::{
    evaluate_room_fog_with_fixes, RoomFogContext, CA_FOG_ENV_ALPHA_U8,
    PS2_DEFAULT_FOG_VOLUME_HALF_EXTENT_MM, R_OBSV_DECK_ID,
};
use sh2_core::lighting::lookup_draw_env;

use crate::fog::{
    FogUniforms, ScreenFogState, ScreenFogStepInput, PS2_DEFAULT_FOG_WIND_VEC,
    PS2_FOG_DEFAULT_COLOR_ALPHA_U8,
};
use crate::light::{build_cutscene_light_uniforms, CharacterLightPool, CutsceneLightInput};
use crate::{GpuMap, RenderContext, RendererConfig};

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
    /// Stage 1 (Left 1/3): Observation Deck (`ob01`) daytime fog & Toluca Lake lookout.
    pub town_fog: Option<Vec<u8>>,
    /// Stage 2 (Center 1/3): Opening Restroom (`er01`) dim indoor scene behind the sliders.
    pub apartments_entrance: Option<Vec<u8>>,
    /// Stage 3 (Right 1/3): Apartments 1F lobby (`ap22`) dark shadows & stairwell highlights.
    pub toluca_prison: Option<Vec<u8>>,
}

type UploadedMap = (GpuMap, Vec<Arc<wgpu::BindGroup>>);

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
    if let Err(err) = ctx.device.poll(wgpu::PollType::wait_indefinitely()) {
        log::warn!("GPU poll failed during HDR wizard scene readback: {err}");
    }
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    if rx.recv().ok().and_then(Result::ok).is_some() {
        match slice.get_mapped_range() {
            Ok(data) => {
                for row in 0..h {
                    let start = (row * padded) as usize;
                    out.extend_from_slice(&data[start..start + unpadded as usize]);
                }
                drop(data);
            }
            Err(err) => {
                log::warn!("HDR wizard scene readback get_mapped_range failed: {err}");
            }
        }
    }
    staging.unmap();
    out
}

fn upload_single_map(
    ctx: &RenderContext,
    loader: &TextureLoader,
    map_rel: &str,
    room: &str,
) -> Option<UploadedMap> {
    let map = loader.load_vanilla_map(map_rel, room).ok()?;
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
    Some((gpu_map, tex_bgs))
}

/// Stage 1 (Left 1/3): Observation Deck (`bg/ob/ob01.map`) daytime fog & Toluca Lake sign.
fn render_observation_deck(loader: &TextureLoader) -> Option<Vec<u8>> {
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
    let (gpu_map, tex_bgs) = upload_single_map(&ctx, loader, "bg/ob/ob01.map", "ob01")?;

    // Observation Deck lookout pose (`CAM: (4310.3, -876.0, -4425.1)`, angled at `-22 deg` so the
    // purple TOLUCA LAKE sign, brick lookout wall, pine trees, and misty lake sit cleanly in frame).
    let eye = Vec3::new(4_310.3, -876.0, -4_425.1);
    let yaw = (-22.0_f32).to_radians();
    let forward = Vec3::new(yaw.sin(), 0.02, yaw.cos()).normalize();
    let target = eye + forward * 5_000.0;
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(62.0_f32.to_radians(), 25.0, 120_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    ctx.set_room_clear_color(false, None);

    let mut pool = CharacterLightPool::new();
    let mut spot = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: lookup_draw_env("OB", 1),
            demo_lights: &[],
            ambient_tint: [1.0; 4],
            base_amb_scale: 1.45,
            is_dark_room: false,
            cam_eye: eye,
            actor_pos: target,
            flashlight_suppressed: true,
            dark_trim: 0.0,
        },
    );
    spot.map_ambient_c19 = [0.42, 0.43, 0.45, 1.0];
    spot.map_base_color_c20 = [0.85, 0.86, 0.88, 1.0];
    spot.parallel_dirs[0] = [0.0, 1.0, 0.0, 1.0];
    spot.parallel_colors[0] = [1.10, 1.12, 1.15, 1.0];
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
            room_id: R_OBSV_DECK_ID,
            ..Default::default()
        },
        true,
    );
    let mut fog_u = FogUniforms::from_room_evaluation(&fog_eval, FogQuality::ClassicPs2, false);
    fog_u.screen_fog_uv = screen_state.to_gpu_vec4(&screen_eval);
    ctx.update_fog(&fog_u);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    Some(readback_ldr_rgba8(&ctx))
}

/// Stage 2 (Center 1/3): Opening Restroom (`bg/er/er01.map`) dim indoor scene behind the sliders.
fn render_opening_restroom(loader: &TextureLoader, ctx: &RenderContext) -> Option<Vec<u8>> {
    let (gpu_map, tex_bgs) = upload_single_map(ctx, loader, "bg/er/er01.map", "er01")?;

    // Exact Opening Restroom FPS pose (`CAM: (-19004.2, -841.7, 21003.3)`, `YAW: -165.9 deg`),
    // framing the overhead fluorescent fixture, exit door, urinals, tile walls, and sink.
    let eye = Vec3::new(-19_004.2, -841.7, 21_003.3);
    let yaw = (-165.9_f32).to_radians();
    let forward = Vec3::new(yaw.sin(), 0.05, yaw.cos()).normalize();
    let target = eye + forward * 3_500.0;
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(68.0_f32.to_radians(), 25.0, 40_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    ctx.set_room_clear_color(true, None);

    let mut pool = CharacterLightPool::new();
    let mut spot = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: lookup_draw_env("ER", 1),
            demo_lights: &[],
            ambient_tint: [1.0; 4],
            base_amb_scale: 1.55,
            is_dark_room: false,
            cam_eye: eye,
            actor_pos: target,
            flashlight_suppressed: true,
            dark_trim: 0.0,
        },
    );
    spot.map_ambient_c19 = [0.34, 0.33, 0.31, 1.0];
    spot.map_base_color_c20 = [0.85, 0.84, 0.80, 1.0];
    spot.parallel_dirs[0] = [0.0, 1.0, 0.0, 1.0];
    spot.parallel_colors[0] = [0.95, 0.94, 0.90, 1.0];
    ctx.update_spotlight(&spot);
    ctx.render_scene(Some(&gpu_map), Some(&tex_bgs), &[]);
    Some(readback_ldr_rgba8(ctx))
}

/// Stage 3 (Right 1/3): Wood Side / Blue Creek Apartments (`bg/ap/ap22.map`) dark lobby & highlights.
fn render_apartments_dark_lobby(loader: &TextureLoader, ctx: &RenderContext) -> Option<Vec<u8>> {
    let (gpu_map, tex_bgs) = upload_single_map(ctx, loader, "bg/ap/ap22.map", "ap22")?;

    // Exact Apartments 1F lobby FPS pose (`CAM: (-98984.0, -841.6, -22737.3)`, `YAW: -38.7 deg`),
    // framing pitch-black OLED shadows, stairwell light pool, balcony railing, and corkboard.
    let eye = Vec3::new(-98_984.0, -841.6, -22_737.3);
    let yaw = (-38.7_f32).to_radians();
    let forward = Vec3::new(yaw.sin(), 0.0, yaw.cos()).normalize();
    let target = eye + forward * 4_500.0;
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(64.0_f32.to_radians(), 25.0, 40_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    ctx.set_room_clear_color(true, None);

    let mut pool = CharacterLightPool::new();
    let mut spot = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: lookup_draw_env("AP", 22),
            demo_lights: &[],
            ambient_tint: [0.35, 0.36, 0.40, 1.0],
            base_amb_scale: 0.35,
            is_dark_room: false,
            cam_eye: eye,
            actor_pos: target,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );
    // Warm stairwell/flashlight highlight contrasting against pitch-black OLED lobby shadows.
    spot.position = [eye.x, eye.y - 120.0, eye.z, 1.0];
    spot.direction_inner = [forward.x, forward.y + 0.08, forward.z, 0.88];
    spot.color_outer = [2.6, 2.35, 1.95, 0.55];
    spot.fill_and_range = [0.03, 9_500.0, 1.0, 0.0];
    spot.map_ambient_c19 = [0.05, 0.05, 0.06, 1.0];
    spot.set_ps2_falloff(600.0, 7_500.0, false);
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
    let town_fog = render_observation_deck(&loader);
    let (apartments_entrance, toluca_prison) = if let Some(ctx) =
        RenderContext::new_headless(RendererConfig {
            width: WIZARD_SCENE_W,
            height: WIZARD_SCENE_H,
            enable_hdr: true,
            enable_fog: false,
            enable_post: true,
        }) {
        (
            render_opening_restroom(&loader, &ctx),
            render_apartments_dark_lobby(&loader, &ctx),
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

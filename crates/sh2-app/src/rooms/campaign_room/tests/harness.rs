//! Shared headless `wgpu` readback, camera/lighting/fog setup, pixel diff, and PNG/PPM preview
//! helpers for `campaign_room` Layer 4 visual verification tests.

use sh2_renderer::fog::FogUniforms;
use sh2_renderer::RenderContext;
use sh2_ui::TextRasterizer;

/// Reads back `ctx.ldr_output_texture` into a tightly packed RGBA8 CPU buffer, handling
/// `wgpu::COPY_BYTES_PER_ROW_ALIGNMENT` staging row unpadding.
pub(super) fn readback_ldr(ctx: &RenderContext, label: &str) -> Vec<u8> {
    let w = ctx.config.width;
    let h = ctx.config.height;
    let unpadded = w * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;
    let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: u64::from(padded) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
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

/// Saves an RGBA8 buffer as PNG under the directory named by `env_var` when set.
pub(super) fn save_preview_png_in_env_dir(
    env_var: &str,
    filename: &str,
    rgba: &[u8],
    width: u32,
    height: u32,
) {
    if let Ok(out_dir) = std::env::var(env_var) {
        let dir = std::path::Path::new(&out_dir);
        let _ = std::fs::create_dir_all(dir);
        image::save_buffer(
            dir.join(filename),
            rgba,
            width,
            height,
            image::ColorType::Rgba8,
        )
        .unwrap_or_else(|e| panic!("save {filename}: {e}"));
    }
}

/// Writes a [`TextRasterizer`] RGBA buffer out as a binary P6 PPM preview file.
pub(super) fn write_ppm(path: &std::path::Path, rast: &TextRasterizer) {
    let mut out = Vec::with_capacity(32 + rast.width * rast.height * 3);
    out.extend_from_slice(format!("P6\n{} {}\n255\n", rast.width, rast.height).as_bytes());
    for px in rast.pixels.as_chunks::<4>().0 {
        out.extend_from_slice(&px[0..3]);
    }
    std::fs::write(path, out).expect("write preview ppm");
}

/// Counts pixels where any RGB channel differs by strictly more than `channel_threshold`.
pub(super) fn count_diff_pixels_gt(a: &[u8], b: &[u8], channel_threshold: u8) -> usize {
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0.iter())
        .filter(|(pa, pb)| {
            pa[0].abs_diff(pb[0]) > channel_threshold
                || pa[1].abs_diff(pb[1]) > channel_threshold
                || pa[2].abs_diff(pb[2]) > channel_threshold
        })
        .count()
}

/// Computes mean Rec. 709 luma across foreground pixels differing from `bg` by more than 4/255.
pub(super) fn mean_foreground_luma(rgba: &[u8], bg: [u8; 3]) -> f32 {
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

/// Applies daytime `DrawEnvData` lighting for `(stage_code, room_num)` to `ctx`.
pub(super) fn setup_daytime_draw_env_lighting(
    ctx: &RenderContext,
    stage_code: &str,
    room_num: u16,
    eye: glam::Vec3,
    target: glam::Vec3,
) {
    if let Some(env) = sh2_core::lighting::lookup_draw_env(stage_code, room_num) {
        ctx.set_room_clear_color(false, None);
        let mut light_pool = sh2_renderer::light::CharacterLightPool::new();
        let light = sh2_renderer::light::build_cutscene_light_uniforms(
            &mut light_pool,
            &sh2_renderer::light::CutsceneLightInput {
                draw_env: Some(env),
                demo_lights: &[],
                ambient_tint: [1.0, 1.0, 1.0, 1.0],
                base_amb_scale: 1.5,
                is_dark_room: false,
                cam_eye: eye,
                actor_pos: target,
                flashlight_suppressed: true,
                dark_trim: 0.0,
            },
        );
        ctx.update_spotlight(&light);
    }
}

/// Evaluates and uploads strict Classic PS2 room fog for `room_id`.
pub(super) fn setup_classic_ps2_fog(ctx: &RenderContext, room_id: u32) -> FogUniforms {
    let fog_eval = sh2_core::fog::evaluate_room_fog_with_fixes(
        &sh2_core::fog::RoomFogContext {
            room_id,
            ..Default::default()
        },
        false,
    );
    let fog_u = FogUniforms::from_room_evaluation(
        &fog_eval,
        sh2_core::config::FogQuality::ClassicPs2,
        false,
    );
    ctx.update_fog(&fog_u);
    fog_u
}

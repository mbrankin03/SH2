//! GPU-composited Title Logo (`TitleSpr[0]`) and PC software mouse cursor layers (`SH2-385`).
//!
//! Eliminates per-frame 23 MB 4K CPU rasterization and PCIe texture uploads on mouse movement
//! and Title Screen logo pulsing so 4K/240Hz menus stay locked at native refresh rate.

use wgpu::util::DeviceExt;

use crate::state::AppState;

/// Cached GPU texture + 32-byte uniform tint buffer for the enhanced `SILENT HILL 2` pulsing
/// title logo (`start01e.tex` `TitleSpr[0]`, `2048×384` RGBA8).
pub(crate) struct TitleLogoGpuSurface {
    _texture: wgpu::Texture,
    uniform_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl TitleLogoGpuSurface {
    fn from_button_sprites(state: &AppState) -> Option<Self> {
        let atlas = state.button_sprites.as_ref()?;
        let rect = sh2_ui::AuthenticButtonSprite::TitleLogo.atlas_rect();
        if atlas.width < rect.width || atlas.height < rect.height {
            return None;
        }
        let byte_len = rect.width * rect.height * 4;
        if atlas.rgba.len() < byte_len {
            return None;
        }
        let pixels: &[u8] = if atlas.width == rect.width && rect.x == 0 && rect.y == 0 {
            &atlas.rgba[..byte_len]
        } else {
            return None;
        };

        let texture = state
            .render_ctx
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("Title Logo GPU Sprite Texture"),
                size: wgpu::Extent3d {
                    width: rect.width as u32,
                    height: rect.height as u32,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
        state.render_ctx.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some((rect.width * 4) as u32),
                rows_per_image: Some(rect.height as u32),
            },
            wgpu::Extent3d {
                width: rect.width as u32,
                height: rect.height as u32,
                depth_or_array_layers: 1,
            },
        );
        let init_uniforms: [f32; 8] = [1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0];
        let uniform_buffer =
            state
                .render_ctx
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Title Logo GPU Tint Uniforms"),
                    contents: bytemuck::cast_slice(&init_uniforms),
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = state.blitter.create_bind_group_with_uniform_buffer(
            &state.render_ctx.device,
            &view,
            &uniform_buffer,
        );
        Some(Self {
            _texture: texture,
            uniform_buffer,
            bind_group,
        })
    }
}

/// Blits the pulsing enhanced `SILENT HILL 2` title logo directly on the GPU (`SH2-385`).
/// Global fade-in/fade-out is handled uniformly by the fullscreen scrim in `title_overlay.rs`.
pub(crate) fn render_pulsing_title_logo_gpu(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
    bg_uv_rect: (f32, f32, f32, f32),
    bg_vp: (f32, f32, f32, f32),
) {
    if state.title_logo_gpu.is_none() {
        state.title_logo_gpu = TitleLogoGpuSurface::from_button_sprites(state);
    }
    let Some(ref logo_gpu) = state.title_logo_gpu else {
        return;
    };
    let (tint, logo_vp) = sh2_ui::menu::pulsing_title_logo_gpu_params(
        state.menu_ctrl.title_sm.elapsed_timer,
        bg_uv_rect,
        bg_vp,
    );
    let uniforms: [f32; 8] = [tint[0], tint[1], tint[2], tint[3], 0.0, 0.0, 1.0, 1.0];
    state.render_ctx.queue.write_buffer(
        &logo_gpu.uniform_buffer,
        0,
        bytemuck::cast_slice(&uniforms),
    );
    state.blitter.render_with_bind_group_in_viewport(
        encoder,
        &logo_gpu.bind_group,
        surface_view,
        wgpu::LoadOp::Load,
        logo_vp,
    );
}

/// Logical template width (px) of the `native-upgrade` PC software cursor (`draw_pc_mouse_cursor`).
const CURSOR_TEMPLATE_W: u32 = 13;
/// Logical template height (px) of the `native-upgrade` PC software cursor (`draw_pc_mouse_cursor`).
const CURSOR_TEMPLATE_H: u32 = 19;
/// Baked texture supersample factor for crisp 4K GPU cursor blitting (`native-upgrade`).
const CURSOR_TEX_SCALE: u32 = 4;

/// Cached 52×76 RGBA8 GPU texture for the PC software mouse cursor (15.8 KB VRAM, 0 CPU work/frame).
pub(crate) struct SoftwareCursorGpuSurface {
    _texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

impl SoftwareCursorGpuSurface {
    fn new(state: &AppState) -> Self {
        let w = CURSOR_TEMPLATE_W * CURSOR_TEX_SCALE;
        let h = CURSOR_TEMPLATE_H * CURSOR_TEX_SCALE;
        let mut rast = sh2_ui::TextRasterizer::new(w as usize, h as usize);
        // Rasterize the canonical 13×19 pointer at `(0, 0)` with 4× integer scale by matching
        // `draw_pc_mouse_cursor`'s `scale = (height / 448).round().max(1)` formula via a tiny
        // temporary or directly filling the exact 13×19 template at `CURSOR_TEX_SCALE`.
        const CURSOR_ROWS: [&str; 19] = [
            "1000000000000",
            "1100000000000",
            "1210000000000",
            "1221000000000",
            "1222100000000",
            "1222210000000",
            "1222221000000",
            "1222222100000",
            "1222222210000",
            "1222222221000",
            "1222222222100",
            "1222222111110",
            "1222122100000",
            "1221122100000",
            "1210012210000",
            "1100012210000",
            "1000001221000",
            "0000001221000",
            "0000000110000",
        ];
        for (ry, row) in CURSOR_ROWS.iter().enumerate() {
            for (rx, ch) in row.bytes().enumerate() {
                let color = match ch {
                    b'1' => [0x00, 0x00, 0x00, 0xff],
                    b'2' => [0xf4, 0xf4, 0xf4, 0xff],
                    _ => continue,
                };
                rast.fill_rect(
                    rx * CURSOR_TEX_SCALE as usize,
                    ry * CURSOR_TEX_SCALE as usize,
                    CURSOR_TEX_SCALE as usize,
                    CURSOR_TEX_SCALE as usize,
                    color,
                );
            }
        }
        let texture = state
            .render_ctx
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("PC Software Mouse Cursor Texture"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
        state.render_ctx.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &rast.pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = state
            .blitter
            .create_bind_group(&state.render_ctx.device, &view);
        Self {
            _texture: texture,
            bind_group,
        }
    }
}

/// Blits the PC software mouse cursor directly onto `surface_view` on the GPU when visible
/// (`SH2-385`), keeping mouse movement 100% free of CPU UI re-rasterization.
pub(crate) fn render_software_cursor_gpu(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
    cursor_pos: Option<(f64, f64)>,
) {
    let Some((mx, my)) = cursor_pos else {
        return;
    };
    let win_w = state.surface_config.width.max(1) as f32;
    let win_h = state.surface_config.height.max(1) as f32;
    let x = mx as f32;
    let y = my as f32;
    if x < 0.0 || y < 0.0 || x >= win_w || y >= win_h {
        return;
    }
    if state.software_cursor_gpu.is_none() {
        state.software_cursor_gpu = Some(SoftwareCursorGpuSurface::new(state));
    }
    let Some(ref cursor_gpu) = state.software_cursor_gpu else {
        return;
    };
    let scale = (win_h / 448.0).round().max(1.0);
    let draw_w = (CURSOR_TEMPLATE_W as f32 * scale).min(win_w - x);
    let draw_h = (CURSOR_TEMPLATE_H as f32 * scale).min(win_h - y);
    if draw_w <= 0.0 || draw_h <= 0.0 {
        return;
    }
    state.blitter.render_ldr_with_bind_group_in_viewport(
        encoder,
        &cursor_gpu.bind_group,
        surface_view,
        wgpu::LoadOp::Load,
        (x, y, draw_w, draw_h),
    );
}

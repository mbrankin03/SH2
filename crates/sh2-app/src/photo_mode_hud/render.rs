//! Lazy GPU overlay texture and swapchain blitting for Photo Mode HUD & safe-frame guides (`SH2-89`).

use sh2_ui::{draw_photo_mode_overlay, TextRasterizer};

use crate::bug_reporter_hud::render::OVERLAY_TEXTURE_FORMAT;
use crate::state::AppState;

/// Lazily-allocated fullscreen GPU overlay surface for Photo Mode (0 bytes VRAM when inactive).
pub(crate) struct PhotoModeOverlaySurface {
    pub width: u32,
    pub height: u32,
    pub rasterizer: TextRasterizer,
    pub texture: wgpu::Texture,
    pub bind_group: wgpu::BindGroup,
    pub last_revision: u64,
}

impl PhotoModeOverlaySurface {
    fn new(state: &AppState, width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        let rasterizer = TextRasterizer::new(w as usize, h as usize);
        let texture = state
            .render_ctx
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("SH2-89 Photo Mode Overlay Texture"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: OVERLAY_TEXTURE_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = state
            .blitter
            .create_bind_group(&state.render_ctx.device, &view);
        Self {
            width: w,
            height: h,
            rasterizer,
            texture,
            bind_group,
            last_revision: u64::MAX,
        }
    }
}

/// Renders the Photo Mode HUD & safe-frame frustum guides onto `surface_view` when active.
pub(crate) fn render_photo_mode_if_active(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
) {
    if !state.photo_mode.active {
        state.photo_mode_hud.surface = None;
        return;
    }
    if state.photo_mode.pending_screenshot {
        return;
    }

    let surf_w = state.surface_config.width.max(1);
    let surf_h = state.surface_config.height.max(1);
    let needs_alloc = match state.photo_mode_hud.surface.as_ref() {
        Some(s) => s.width != surf_w || s.height != surf_h,
        None => true,
    };
    if needs_alloc {
        state.photo_mode_hud.surface = Some(PhotoModeOverlaySurface::new(state, surf_w, surf_h));
    }

    let base_grain_pct = state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .grain_intensity;
    let rev = state.photo_mode.revision;
    if let Some(ref mut surf) = state.photo_mode_hud.surface {
        if surf.last_revision != rev {
            draw_photo_mode_overlay(&state.photo_mode, base_grain_pct, &mut surf.rasterizer);
            state.render_ctx.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &surf.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &surf.rasterizer.pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(surf.width * 4),
                    rows_per_image: Some(surf.height),
                },
                wgpu::Extent3d {
                    width: surf.width,
                    height: surf.height,
                    depth_or_array_layers: 1,
                },
            );
            surf.last_revision = rev;
        }
        state
            .blitter
            .render_ldr_with_bind_group(encoder, &surf.bind_group, surface_view);
    }
}

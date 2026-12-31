//! Lazy GPU surface management and swapchain blitting for the `SH2-43` Playtest Bug Reporter
//! modal and post-save confirmation toast.

use sh2_ui::{
    draw_bug_reporter_modal_with_thumbnail, draw_bug_reporter_toast, modal_viewport_rect,
    TextRasterizer, BUG_REPORTER_HEIGHT, BUG_REPORTER_WIDTH, BUG_TOAST_HEIGHT, BUG_TOAST_WIDTH,
};

use crate::state::AppState;

/// Lazily-allocated GPU surface for the Playtest Bug Reporter modal (0 bytes VRAM when closed).
pub(crate) struct BugReporterModalSurface {
    pub width: u32,
    pub height: u32,
    pub rasterizer: TextRasterizer,
    pub texture: wgpu::Texture,
    pub bind_group: wgpu::BindGroup,
    pub last_revision: u64,
}

impl BugReporterModalSurface {
    fn new(state: &AppState) -> Self {
        let width = BUG_REPORTER_WIDTH as u32;
        let height = BUG_REPORTER_HEIGHT as u32;
        let rasterizer = TextRasterizer::new(BUG_REPORTER_WIDTH, BUG_REPORTER_HEIGHT);
        let (texture, bind_group) =
            create_overlay_texture(state, width, height, "SH2-43 Bug Reporter Modal Texture");
        Self {
            width,
            height,
            rasterizer,
            texture,
            bind_group,
            last_revision: u64::MAX,
        }
    }
}

/// Lazily-allocated GPU surface for the transient post-save toast banner.
pub(crate) struct BugReporterToastSurface {
    pub width: u32,
    pub height: u32,
    pub rasterizer: TextRasterizer,
    pub texture: wgpu::Texture,
    pub bind_group: wgpu::BindGroup,
    pub last_message: String,
}

impl BugReporterToastSurface {
    fn new(state: &AppState) -> Self {
        let width = BUG_TOAST_WIDTH as u32;
        let height = BUG_TOAST_HEIGHT as u32;
        let rasterizer = TextRasterizer::new(BUG_TOAST_WIDTH, BUG_TOAST_HEIGHT);
        let (texture, bind_group) =
            create_overlay_texture(state, width, height, "SH2-43 Bug Reporter Toast Texture");
        Self {
            width,
            height,
            rasterizer,
            texture,
            bind_group,
            last_message: String::new(),
        }
    }
}

/// GPU texture format for the CPU-rasterized Bug Reporter modal & toast overlays (`SH2-243`).
///
/// Must remain non-sRGB `Rgba8Unorm` storing display-space sRGB pixels because both overlays
/// present through [`sh2_renderer::SurfaceBlitter::render_ldr_with_bind_group_in_viewport`]
/// (`fs_main_srgb_input` on sRGB swapchains). Using `Rgba8UnormSrgb` here would trigger a
/// double sRGB->linear decode (`x^2.2` twice), darkening the modal UI and captured thumbnail.
pub(crate) const OVERLAY_TEXTURE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

fn create_overlay_texture(
    state: &AppState,
    width: u32,
    height: u32,
    label: &'static str,
) -> (wgpu::Texture, wgpu::BindGroup) {
    let texture = state
        .render_ctx
        .device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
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
    (texture, bind_group)
}

fn upload_rgba(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    pixels: &[u8],
    width: u32,
    height: u32,
) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
}

/// Renders the centered Bug Reporter modal (once screenshot capture is complete) and/or the
/// bottom-right confirmation toast banner over the swapchain.
pub(crate) fn render_bug_reporter_if_active(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
) {
    let win_w = state.surface_config.width.max(1) as f32;
    let win_h = state.surface_config.height.max(1) as f32;

    // 1. Centered modal (skipped on the single screenshot-capture frame so the PNG is unobstructed)
    if state.bug_reporter.is_open && !state.bug_reporter.pending_screenshot {
        if state.bug_reporter_hud.modal_surface.is_none() {
            state.bug_reporter_hud.modal_surface = Some(BugReporterModalSurface::new(state));
        }
        let rev = state.bug_reporter.dirty_revision;
        let thumb = state
            .bug_reporter_hud
            .captured_frame
            .as_ref()
            .map(|f| (f.rgba.as_slice(), f.width, f.height));
        if let Some(ref mut surf) = state.bug_reporter_hud.modal_surface {
            if surf.last_revision != rev {
                draw_bug_reporter_modal_with_thumbnail(
                    &state.bug_reporter,
                    thumb,
                    &mut surf.rasterizer,
                );
                upload_rgba(
                    &state.render_ctx.queue,
                    &surf.texture,
                    &surf.rasterizer.pixels,
                    surf.width,
                    surf.height,
                );
                surf.last_revision = rev;
            }
        }

        if let Some(ref surf) = state.bug_reporter_hud.modal_surface {
            let vp = modal_viewport_rect(win_w, win_h);
            state.blitter.render_ldr_with_bind_group_in_viewport(
                encoder,
                &surf.bind_group,
                surface_view,
                wgpu::LoadOp::Load,
                vp,
            );
        }
    }

    // 2. Transient confirmation toast (bottom-right)
    if let Some(toast_msg) = state.bug_reporter.status_toast.clone() {
        if state.bug_reporter_hud.toast_surface.is_none() {
            state.bug_reporter_hud.toast_surface = Some(BugReporterToastSurface::new(state));
        }
        if let Some(ref mut surf) = state.bug_reporter_hud.toast_surface {
            if surf.last_message != toast_msg {
                draw_bug_reporter_toast(&toast_msg, &mut surf.rasterizer);
                upload_rgba(
                    &state.render_ctx.queue,
                    &surf.texture,
                    &surf.rasterizer.pixels,
                    surf.width,
                    surf.height,
                );
                surf.last_message = toast_msg;
            }
        }
        if let Some(ref surf) = state.bug_reporter_hud.toast_surface {
            let margin = 16.0_f32.min(win_w * 0.25).min(win_h * 0.25);
            let max_w = (win_w - margin * 2.0).max(1.0).min(win_w);
            let max_h = (win_h - margin * 2.0).max(1.0).min(win_h);
            let draw_w = (surf.width as f32).min(max_w).max(1.0);
            let draw_h = (surf.height as f32).min(max_h).max(1.0);
            let vx = (win_w - draw_w - margin).clamp(0.0, (win_w - draw_w).max(0.0));
            let vy = (win_h - draw_h - margin).clamp(0.0, (win_h - draw_h).max(0.0));
            state.blitter.render_ldr_with_bind_group_in_viewport(
                encoder,
                &surf.bind_group,
                surface_view,
                wgpu::LoadOp::Load,
                (vx, vy, draw_w, draw_h),
            );
        }
    } else if state.bug_reporter_hud.toast_surface.is_some() {
        state.bug_reporter_hud.toast_surface = None;
    }
}

#[cfg(test)]
mod tests {
    use super::OVERLAY_TEXTURE_FORMAT;

    /// Regression test (`SH2-243`, playtest `N07`): `render_bug_reporter_if_active` presents
    /// both modal and toast textures via `SurfaceBlitter::render_ldr_with_bind_group_in_viewport`,
    /// which runs `fs_main_srgb_input` on sRGB swapchains. The source overlay texture must
    /// therefore be non-sRGB `Rgba8Unorm` so hardware sampling does not double-decode sRGB.
    #[test]
    fn overlay_texture_format_matches_ldr_blitter_unorm_contract() {
        assert_eq!(OVERLAY_TEXTURE_FORMAT, wgpu::TextureFormat::Rgba8Unorm);
        assert!(
            !OVERLAY_TEXTURE_FORMAT.has_srgb_suffix(),
            "overlay texture must not use an sRGB format when blitted through render_ldr_with_bind_group_in_viewport"
        );
    }
}

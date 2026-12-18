//! GPU surface management and swapchain blitting for the Developer Console GUI overlay.

use sh2_ui::{draw_dev_console_gui, TextRasterizer, DEV_CONSOLE_HEIGHT, DEV_CONSOLE_WIDTH};

use crate::state::AppState;

/// Lazily-allocated GPU texture for the Developer Console GUI (0 bytes VRAM while closed).
pub(crate) struct DevConsoleSurface {
    pub width: u32,
    pub height: u32,
    pub rasterizer: TextRasterizer,
    pub texture: wgpu::Texture,
    pub bind_group: wgpu::BindGroup,
    pub last_revision: u64,
    pub last_stage_id: Option<u16>,
    pub last_room_id: String,
}

impl DevConsoleSurface {
    fn new(state: &AppState) -> Self {
        let width = DEV_CONSOLE_WIDTH as u32;
        let height = DEV_CONSOLE_HEIGHT as u32;
        let rasterizer = TextRasterizer::new(DEV_CONSOLE_WIDTH, DEV_CONSOLE_HEIGHT);
        let texture = state
            .render_ctx
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("Developer Console GUI Texture"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = state
            .blitter
            .create_bind_group(&state.render_ctx.device, &view);
        Self {
            width,
            height,
            rasterizer,
            texture,
            bind_group,
            last_revision: u64::MAX,
            last_stage_id: None,
            last_room_id: String::new(),
        }
    }
}

/// Renders the Developer Console GUI centered over the swapchain view when open.
pub(crate) fn render_dev_console_if_open(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
) {
    if !state.dev_console.enabled || !state.dev_console.is_open {
        return;
    }

    let stage_id = if state.sim_core.scenario.current_stage > 0 {
        Some(state.sim_core.scenario.current_stage)
    } else {
        None
    };
    let room_id = state.sim_core.scenario.current_room.clone();
    let rev = state.dev_console.dirty_revision;

    if state.dev_console_surface.is_none() {
        state.dev_console_surface = Some(DevConsoleSurface::new(state));
    }

    if let Some(ref mut surf) = state.dev_console_surface {
        let needs_refresh = surf.last_revision != rev
            || surf.last_stage_id != stage_id
            || surf.last_room_id != room_id;
        if needs_refresh {
            draw_dev_console_gui(
                &state.dev_console,
                &state.dev_assists,
                stage_id,
                &room_id,
                &mut surf.rasterizer,
            );
            state.render_ctx.queue.write_texture(
                wgpu::ImageCopyTexture {
                    texture: &surf.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &surf.rasterizer.pixels,
                wgpu::ImageDataLayout {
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
            surf.last_stage_id = stage_id;
            surf.last_room_id = room_id;
        }
    }

    let Some(ref surf) = state.dev_console_surface else {
        return;
    };

    let win_w = state.surface_config.width.max(1) as f32;
    let win_h = state.surface_config.height.max(1) as f32;
    let scale = ((win_w * 0.92) / (surf.width as f32))
        .min((win_h * 0.90) / (surf.height as f32))
        .clamp(0.5, 1.5);
    let draw_w = (surf.width as f32 * scale).min(win_w);
    let draw_h = (surf.height as f32 * scale).min(win_h);
    let vx = ((win_w - draw_w) * 0.5).max(0.0);
    let vy = ((win_h - draw_h) * 0.5).max(0.0);

    state.blitter.render_ldr_with_bind_group_in_viewport(
        encoder,
        &surf.bind_group,
        surface_view,
        wgpu::LoadOp::Load,
        (vx, vy, draw_w, draw_h),
    );
}

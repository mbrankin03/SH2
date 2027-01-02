//! GPU-composited pulsing `allow_l`/`allow_r` (`SLUS_202.28` `0x002196c0`/`0x00219bd0`,
//! `sh2pc.exe` `FUN_00460a00`/`FUN_00460e80`) selection arrows for the Options menu (`SH2-530`).
//!
//! Eliminates per-frame CPU rasterization and 23–33 MB PCIe uploads on steady-state Options
//! frames by caching two tiny 64×128 RGBA8 lavender triangle textures (64 KB VRAM total) and
//! updating only two 32-byte alpha-tint uniform buffers per frame.

use wgpu::util::DeviceExt;

use crate::state::AppState;
use sh2_ui::options::ArrowDir;

/// Supersampled baked texture width (px) for each pulsing arrow triangle.
const ARROW_TEX_W: u32 = 64;
/// Supersampled baked texture height (px) for each pulsing arrow triangle.
const ARROW_TEX_H: u32 = 128;

/// Exact `SLUS_202.28` `allow_l`/`allow_r` (`0x002196c0`/`0x00219bd0`) & `sh2pc.exe`
/// `FUN_00460a00`/`FUN_00460e80` (`0x00460a00`) lavender RGB (`0xb0, 0xa0, 0xff`) at full alpha.
const ARROW_LAVENDER_OPAQUE: [u8; 4] = [0xb0, 0xa0, 0xff, 0xff];

struct ArrowGpuQuad {
    _texture: wgpu::Texture,
    uniform_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl ArrowGpuQuad {
    fn new(state: &AppState, dir: ArrowDir) -> Self {
        let mut rast = sh2_ui::TextRasterizer::new(ARROW_TEX_W as usize, ARROW_TEX_H as usize);
        let w = ARROW_TEX_W as f32;
        let h = ARROW_TEX_H as f32;
        let verts = match dir {
            ArrowDir::Left => [(0.0, h * 0.5), (w, 0.0), (w, h)],
            ArrowDir::Right => [(w, h * 0.5), (0.0, 0.0), (0.0, h)],
            ArrowDir::Up => [(w * 0.5, 0.0), (0.0, h), (w, h)],
            ArrowDir::Down => [(w * 0.5, h), (0.0, 0.0), (w, 0.0)],
        };
        rast.fill_triangle(verts, ARROW_LAVENDER_OPAQUE);

        let texture = state
            .render_ctx
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("Options Pulsing Arrow GPU Texture"),
                size: wgpu::Extent3d {
                    width: ARROW_TEX_W,
                    height: ARROW_TEX_H,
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
                bytes_per_row: Some(ARROW_TEX_W * 4),
                rows_per_image: Some(ARROW_TEX_H),
            },
            wgpu::Extent3d {
                width: ARROW_TEX_W,
                height: ARROW_TEX_H,
                depth_or_array_layers: 1,
            },
        );
        let init_uniforms: [f32; 8] = [1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0];
        let uniform_buffer =
            state
                .render_ctx
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Options Pulsing Arrow Tint Uniforms"),
                    contents: bytemuck::cast_slice(&init_uniforms),
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = state.blitter.create_bind_group_with_uniform_buffer(
            &state.render_ctx.device,
            &view,
            &uniform_buffer,
        );
        Self {
            _texture: texture,
            uniform_buffer,
            bind_group,
        }
    }
}

/// Cached GPU triangle textures + per-arrow tint uniform buffers for pulsing Options `< >` arrows
/// (`SH2-530`).
pub(crate) struct OptionsArrowsGpuSurface {
    left: ArrowGpuQuad,
    right: ArrowGpuQuad,
}

impl OptionsArrowsGpuSurface {
    fn new(state: &AppState) -> Self {
        Self {
            left: ArrowGpuQuad::new(state, ArrowDir::Left),
            right: ArrowGpuQuad::new(state, ArrowDir::Right),
        }
    }
}

/// Maps an [`sh2_ui::OptionsPulsingArrow`] from `rast_vp` pixels into an orbited presentation
/// viewport `(vp_x, vp_y, vp_w, vp_h)`.
#[inline]
pub(crate) fn map_arrow_to_viewport(
    arrow: &sh2_ui::OptionsPulsingArrow,
    rast_vp: (usize, usize),
    orbited_vp: (f32, f32, f32, f32),
) -> (f32, f32, f32, f32) {
    let sx = orbited_vp.2 / rast_vp.0.max(1) as f32;
    let sy = orbited_vp.3 / rast_vp.1.max(1) as f32;
    (
        orbited_vp.0 + arrow.x * sx,
        orbited_vp.1 + arrow.y * sy,
        arrow.w * sx,
        arrow.h * sy,
    )
}

/// Composites the active pulsing `allow_l`/`allow_r` arrows directly on the GPU over the static
/// Options overlay (`SH2-530`), aligned 1:1 with `ps2_ui_orbited_viewport(ui_vp)` for OLED care.
pub(crate) fn render_options_arrows_gpu(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
    ui_vp: (f32, f32, f32, f32),
) {
    let rast_vp = (
        state.inventory_rasterizer.width,
        state.inventory_rasterizer.height,
    );
    let font = sh2_ui::AtlasFont::shared(None);
    let Some(arrows) = sh2_ui::options_pulsing_arrows(&state.menu_ctrl.options_menu, font, rast_vp)
    else {
        return;
    };
    if state.options_arrows_gpu.is_none() {
        state.options_arrows_gpu = Some(OptionsArrowsGpuSurface::new(state));
    }
    let Some(ref arrows_gpu) = state.options_arrows_gpu else {
        return;
    };
    let orbited_vp = state.ps2_ui_orbited_viewport(ui_vp);
    for arrow in &arrows {
        let quad = match arrow.dir {
            ArrowDir::Left => &arrows_gpu.left,
            ArrowDir::Right => &arrows_gpu.right,
            _ => continue,
        };
        let arrow_vp = map_arrow_to_viewport(arrow, rast_vp, orbited_vp);
        if arrow_vp.2 <= 0.0 || arrow_vp.3 <= 0.0 {
            continue;
        }
        let alpha = f32::from(arrow.alpha) / 255.0;
        let uniforms: [f32; 8] = [1.0, 1.0, 1.0, alpha, 0.0, 0.0, 1.0, 1.0];
        state.render_ctx.queue.write_buffer(
            &quad.uniform_buffer,
            0,
            bytemuck::cast_slice(&uniforms),
        );
        state.blitter.render_with_bind_group_in_viewport(
            encoder,
            &quad.bind_group,
            surface_view,
            wgpu::LoadOp::Load,
            arrow_vp,
        );
    }
}

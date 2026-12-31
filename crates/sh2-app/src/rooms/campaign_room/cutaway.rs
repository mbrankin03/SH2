//! Fullscreen native-resolution 2D cutaway still & animated sprite overlay rendering for unified
//! Campaign mode (`SH2-157` / `SH2-162`).
//!
//! Reuses [`crate::rooms::story_progression_room::hud_common::blit_cutaway_into_rasterizer`]
//! and `AppState::story_progression_room.cutaway_cache` so retail cutaway `.tex` loading,
//! `FullscreenImageLayout` aspect-ratio framing, `OverlaySpriteQuad` compositing (e.g.,
//! `out_p_incar.tex` + `out/p_incar_map.tex` at `(-48.375, -31.625)` with alpha fade), and
//! SH2:EE pillarbox bars have a single source of truth — rendered at full native window resolution
//! (up to `3840x2160`) rather than downscaled into the fixed `1280x720` debug HUD buffer.

mod compositor;

pub(crate) use compositor::CutawayCompositor;

use crate::rooms::cutaway_blit::blit_cutaway_into_rasterizer;
use crate::rooms::cutaway_cache::CutawayLruCache;
use crate::state::AppState;
use sh2_assets::{CutawayTextureAsset, CutawayViewportTransform};
use sh2_core::{riddle_level_index, CutawayAspectMode, CutawayQuality, OverlaySpriteQuad};
use sh2_ui::TextRasterizer;

/// Exact fullscreen black dim overlay alpha (`64 / 128 = 0.50 -> 128 / 255`) drawn over cutaway
/// stills while an item/inspection message is active.
///
/// Verified 1:1 against `SLUS_202.28` `EvSubPictureFilter` (`0x001acdf0`) + `EvSubPictureEnd`
/// (`0x001ace70`, `Event/event_sub.c:590-604`: `R=0, G=0, B=0, FIX = (int)(_ev_filter * 64.0)`)
/// and retail `sh2pc.exe` `0x005a0b3d` (Stage 3 `out_p_incar` map pickup step 2).
pub(crate) const EV_SUB_PICTURE_FILTER_ALPHA_U8: u8 = 128;

/// Maximum native cutaway surface width (4K UHD).
const MAX_NATIVE_CUTAWAY_WIDTH: u32 = 3840;
/// Maximum native cutaway surface height (4K UHD).
const MAX_NATIVE_CUTAWAY_HEIGHT: u32 = 2160;

pub(crate) use sh2_core::cutaway::{
    has_baked_ps2_letterbox_bars, PS2_CUTAWAY_LETTERBOX_HEIGHT_RATIO,
};

/// Computes the exact destination quad transform for `base_tex` inside `(vp_w, vp_h)` under
/// `fs_layout`, expanding square `512x512`-authored PS2/PC cutaways with baked `64/512` top/bottom
/// padding (`has_baked_ps2_letterbox_bars`) so their active `512x384` artwork fills 100% of the
/// active `4:3` pillarbox height (zero 4-sided windowboxing) or 100% of the `16:9` widescreen
/// viewport while keeping `-256..+256` [`OverlaySpriteQuad`] overlays pixel-locked (`SH2-162`).
#[must_use]
pub(crate) fn compute_cutaway_draw_rect(
    vp_w: f32,
    vp_h: f32,
    fs_layout: &sh2_core::FullscreenImageLayout,
    base_tex: &CutawayTextureAsset,
) -> CutawayViewportTransform {
    let vw = vp_w.max(1.0);
    let vh = vp_h.max(1.0);
    if fs_layout.is_widescreen_cropped {
        return CutawayViewportTransform {
            offset_x: fs_layout.draw_x,
            offset_y: fs_layout.draw_y,
            draw_width: fs_layout.draw_w,
            draw_height: fs_layout.draw_h,
            scale_x: fs_layout.draw_w / vw,
            scale_y: fs_layout.draw_h / vh,
        };
    }

    if has_baked_ps2_letterbox_bars(
        &base_tex.texture.rgba,
        base_tex.texture.width,
        base_tex.texture.height,
    ) {
        let canvas_w = fs_layout.canvas.canvas_width();
        let canvas_h = fs_layout.canvas.canvas_height();
        let draw_w = canvas_w;
        let draw_h = canvas_h * PS2_CUTAWAY_LETTERBOX_HEIGHT_RATIO;
        let offset_x = fs_layout.canvas.canvas_left;
        let offset_y = fs_layout.canvas.canvas_top + (canvas_h - draw_h) * 0.5;
        return CutawayViewportTransform {
            offset_x,
            offset_y,
            draw_width: draw_w,
            draw_height: draw_h,
            scale_x: draw_w / vw,
            scale_y: draw_h / vh,
        };
    }

    base_tex.compute_viewport_transform(vw, vh)
}

/// Native-resolution CPU/GPU cutaway surface owned by [`AppState`] and dropped whenever no
/// cutaway is active or on room transitions (`SH2-175`).
pub(crate) struct NativeCutawaySurface {
    width: u32,
    height: u32,
    compositor: CutawayCompositor,
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

impl NativeCutawaySurface {
    fn new(state: &AppState, width: u32, height: u32) -> Self {
        let compositor = CutawayCompositor::new(width, height);
        let texture = state
            .render_ctx
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("Campaign Native Cutaway Texture"),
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
                texture_binding_view_dimension: None,
            });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = state.blitter.create_bind_group_with_uniform_buffer(
            &state.render_ctx.device,
            &view,
            &state.menu_uniform_buffer,
        );
        Self {
            width,
            height,
            compositor,
            texture,
            bind_group,
        }
    }
}

/// Returns `true` when `sim_core.scenario.cutaway_overlay` currently has an active 2D cutaway
/// background picture (e.g., `"out_p_incar"`).
#[must_use]
pub(crate) fn has_active_cutaway(state: &AppState) -> bool {
    state
        .sim_core
        .scenario
        .cutaway_overlay
        .active_picture()
        .is_some()
}

/// Renders a cutaway still (`base_pic`) and all active `OverlaySpriteQuad` overlays fullscreen
/// into an arbitrary target [`TextRasterizer`] (e.g., native `1920x1080` or `3840x2160`) with
/// opaque black pillarbox backdrop (`SH2-162`).
pub(crate) fn render_cutaway_frame_into_rasterizer(
    rast: &mut TextRasterizer,
    cache: &mut CutawayLruCache,
    base_pic: &str,
    quality: CutawayQuality,
    aspect_mode: CutawayAspectMode,
    quads: &[OverlaySpriteQuad],
) -> CutawayViewportTransform {
    let w = rast.width;
    let h = rast.height;
    // Clear fullscreen backdrop to opaque black so 3D scene pixels never bleed around pillarboxes.
    rast.fill_rect(0, 0, w, h, [0, 0, 0, 255]);
    blit_cutaway_into_rasterizer(
        rast,
        cache,
        0,
        0,
        w,
        h,
        base_pic,
        quality,
        aspect_mode,
        quads,
    )
}

/// Returns `true` only when a cutaway picture is actively mounted, the screen fade is completely
/// clear, no cutaway entry/exit fade transition is in flight, and no drama cutscene fade is active.
///
/// Mirrors `SLUS_202.28` `EvSubFileLoadAndFadeOut` (`0x001ac780`) / `EvSubPictureDisplay`
/// (`0x001aca00`) and retail `sh2pc.exe` `FUN_0058ea10` (`0x0058ea10`:
/// `if (DAT_01f7a948 == 8) { FUN_004a2a50(4); }`) so `carsol.tex` never renders over the 3D scene
/// before a cutaway opens or during entry/exit/drama fades across all 10 cursor cutaways (`SH2-455`).
#[must_use]
pub(super) fn should_render_cutaway_cursor(
    has_cutaway: bool,
    fade_is_fully_clear: bool,
    cutaway_fade_idle: bool,
    drama_fade_alpha: f32,
) -> bool {
    has_cutaway && fade_is_fully_clear && cutaway_fade_idle && drama_fade_alpha <= 0.005
}

/// Pairs an active cutaway cursor snapshot with its explicit `CutawayCursorRect`, preventing
/// fallback to `CutawayCursorRect::for_ps2_4x3_viewport` when no cutaway surface rect exists.
#[must_use]
pub(super) fn resolve_cutaway_cursor<T>(
    show_cutaway_cursor: bool,
    active: Option<&T>,
    cutaway_cursor_rect: Option<sh2_ui::CutawayCursorRect>,
) -> Option<(&T, sh2_ui::CutawayCursorRect)> {
    show_cutaway_cursor
        .then_some(active)?
        .zip(cutaway_cursor_rect)
}

/// Returns the active native cutaway's `512×512` projection rect scaled into `(hud_w, hud_h)`
/// so `sh2-ui::puzzle_hud` positions `carsol.tex` pixel-locked to the underlying cutaway (`SH2-350`).
#[must_use]
pub(crate) fn active_cutaway_cursor_rect(
    state: &AppState,
    hud_w: usize,
    hud_h: usize,
) -> Option<sh2_ui::CutawayCursorRect> {
    let surface = state.native_cutaway_surface.as_ref()?;
    let vp = surface.compositor.viewport_transform();
    let sx = (hud_w as f32) / (surface.width.max(1) as f32);
    let sy = (hud_h as f32) / (surface.height.max(1) as f32);
    Some(sh2_ui::CutawayCursorRect {
        offset_x: vp.offset_x * sx,
        offset_y: vp.offset_y * sy,
        draw_width: vp.draw_width * sx,
        draw_height: vp.draw_height * sy,
    })
}

/// Renders the active `state.sim_core.scenario.cutaway_overlay` at full native window resolution
/// (`state.surface_config.width x state.surface_config.height`, clamped to `3840x2160`) and blits
/// it edge-to-edge onto `surface_view` (`SH2-162`).
pub(crate) fn render_campaign_cutaway_native(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
) {
    let Some(base_pic) = state
        .sim_core
        .scenario
        .cutaway_overlay
        .active_picture()
        .map(str::to_string)
    else {
        state.native_cutaway_surface = None;
        return;
    };

    // Ensure `frame_sprites` are up-to-date for the current flags/puzzle/alpha/elevator/roach state.
    let riddle_idx = riddle_level_index(state.sim_core.scenario.riddle_difficulty);
    let extra = if base_pic == "dls_p_panelrun" {
        match state.sim_core.scenario.prog_runner.active_puzzle_hud(
            &state.sim_core.scenario.flags,
            &state.sim_core.scenario.puzzle_state,
            &state.sim_core.scenario.inventory_mgr,
        ) {
            Some(sh2_core::events::stage_programs::ActivePuzzleHudSnapshot::RoachKeypad {
                entered_len,
                ..
            }) => i32::from(entered_len),
            _ => 0,
        }
    } else {
        sh2_core::events::stage_programs::elevator_floor_mask(
            state.sim_core.scenario.active_elevator.as_ref(),
        )
    };
    let quads = state
        .sim_core
        .scenario
        .cutaway_overlay
        .evaluate_frame(
            &state.sim_core.scenario.flags,
            &state.sim_core.scenario.puzzle_state,
            riddle_idx,
            extra,
        )
        .to_vec();

    let video = &state.menu_ctrl.options_menu.original_config.video;
    let (quality, aspect_mode) =
        if video.texture_quality == sh2_core::config::WorldTextureQuality::OriginalPs2 {
            (
                CutawayQuality::OriginalPs2,
                CutawayAspectMode::Fit4x3Pillarbox,
            )
        } else {
            (video.cutaway_quality, video.cutaway_aspect_mode)
        };

    let target_w = state
        .surface_config
        .width
        .clamp(1, MAX_NATIVE_CUTAWAY_WIDTH);
    let target_h = state
        .surface_config
        .height
        .clamp(1, MAX_NATIVE_CUTAWAY_HEIGHT);

    let needs_alloc = state
        .native_cutaway_surface
        .as_ref()
        .is_none_or(|s| s.width != target_w || s.height != target_h);
    if needs_alloc {
        state.native_cutaway_surface = Some(NativeCutawaySurface::new(state, target_w, target_h));
    }
    let Some(surface) = state.native_cutaway_surface.as_mut() else {
        return;
    };
    if let Some((dirty_y0, dirty_y1)) = surface.compositor.update(
        &mut state.cutaway_cache,
        &base_pic,
        quality,
        aspect_mode,
        &quads,
    ) {
        let stride = 4 * surface.width as usize;
        let dirty_h = (dirty_y1 - dirty_y0) as u32;
        let byte_start = dirty_y0 * stride;
        let byte_end = dirty_y1 * stride;
        state.render_ctx.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &surface.texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: dirty_y0 as u32,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &surface.compositor.rasterizer.pixels[byte_start..byte_end],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * surface.width),
                rows_per_image: Some(dirty_h),
            },
            wgpu::Extent3d {
                width: surface.width,
                height: dirty_h,
                depth_or_array_layers: 1,
            },
        );
    }

    state.blitter.render_with_bind_group_and_load_op(
        encoder,
        &surface.bind_group,
        surface_view,
        wgpu::LoadOp::Load,
    );
}

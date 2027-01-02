//! GPU draw-list builder for the 1:1 PS2 / SH2:EE Fullscreen Paper Map (`Event/chizu.c`,
//! `SH2-543`).
//!
//! Produces exact 1:1 clipped quads and rotated triangles for all 4 Paper Map layers:
//! 1. Base map sheet (`ChizuDisplay` `0x001c7ba0` / `sh2pc.exe` `FUN_0049efe0` + SH2:EE
//!    `5464x4096`) clipped against `active_clipper`,
//! 2. Dual-layer red marker decals (`ChizuMarkerDraw` `0x001c7e90` / `0x0049b430`),
//! 3. Directional floor/wing connect arrows (`ChizuConnectArrowDraw` `0x001c88f0` / `0x0049d2d0`),
//! 4. 2-layer rotated player heading arrow (`ChizuCurrentPositionDraw` `0x001c9000` / `0x0049d750`),
//!
//! plus pure black `SetBlackPillarBoxes` bars and `Event/chizu.c:107` fade-in scrim alpha.

#![forbid(unsafe_code)]

use crate::gpu_primitives::{Ui2dQuad, Ui2dTri};
use crate::map::markers::active_markers_for_map;
use crate::map::position::{chizu_arrow_yaw_offset, chizu_should_draw_player_arrow};
use crate::map::tables::{
    chizu_connect_check, MapDirection, CHIZU_ARROW_DEF_POS, CHIZU_ARROW_TEX_UVS,
    CHIZU_PLAYER_ARROW_UVS,
};
use crate::map::viewer::{
    PaperMapViewer, CHIZU_VIRTUAL_HEIGHT, CHIZU_VIRTUAL_WIDTH, TRANSCRIBE_FADE_TARGET_ALPHA,
};
use crate::map::MapCanvasClipper;
use sh2_core::events::EventFlags;

use super::{build_sheet_clipper, PaperMapPlayerState};

/// Complete GPU draw list for one frame of the Fullscreen Paper Map (`SH2-543`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PaperMapGpuDrawList {
    /// Clipped base map sheet quad (samples `cached_map_sheet_gpu`).
    pub sheet_quad: Option<Ui2dQuad>,
    /// Solid parchment fallback quad when no map sheet texture is loaded.
    pub fallback_paper_quad: Option<Ui2dQuad>,
    /// Clipped `ChizuMarkerDraw` red-pen decal quads (samples `cached_map_marks_gpu`).
    pub marker_quads: Vec<Ui2dQuad>,
    /// Clipped `ChizuConnectArrowDraw` directional arrow quads (samples `cached_map_cursor_gpu`).
    pub connect_arrow_quads: Vec<Ui2dQuad>,
    /// 2-layer rotated `ChizuCurrentPositionDraw` triangles (samples `cached_map_cursor_gpu`).
    pub player_arrow_tris: Vec<Ui2dTri>,
    /// Pure black `SetBlackPillarBoxes` masking quads outside `active_clipper`.
    pub pillarbox_quads: Vec<Ui2dQuad>,
    /// `Event/chizu.c:107` fullscreen black fade-in scrim alpha (`0..=255`).
    pub fade_scrim_alpha: u8,
}

/// Builds the 1:1 GPU draw list for [`super::draw_paper_map`] in `viewport` pixel coordinates.
///
/// `sheet_dims` is `Some((tex_w, tex_h))` for the active map sheet texture (`1024x1024` vanilla
/// or `5464x4096` SH2:EE HD widescreen), or `None` if unavailable.
#[must_use]
pub fn build_paper_map_gpu_draw_list(
    viewer: &PaperMapViewer,
    flags: &EventFlags,
    player: PaperMapPlayerState,
    sheet_dims: Option<(usize, usize)>,
    has_mark_atlas: bool,
    has_cursor_atlas: bool,
    viewport: (usize, usize),
) -> PaperMapGpuDrawList {
    let mut out = PaperMapGpuDrawList::default();
    if !viewer.is_open || viewport.0 == 0 || viewport.1 == 0 {
        return out;
    }

    let vw = viewport.0 as f32;
    let vh = viewport.1 as f32;
    let paper_clipper = MapCanvasClipper::new_4x3(vw, vh);
    let paper_w = paper_clipper.layout.canvas_right - paper_clipper.layout.canvas_left;
    let paper_h = paper_clipper.layout.canvas_bottom - paper_clipper.layout.canvas_top;
    let paper_cx = 0.5 * (paper_clipper.layout.canvas_left + paper_clipper.layout.canvas_right);
    let paper_cy = 0.5 * (paper_clipper.layout.canvas_top + paper_clipper.layout.canvas_bottom);

    let map_tex_aspect = match sheet_dims {
        Some((sw, sh)) if sw > 0 && sh > 0 => (sh as f32) / (sw as f32),
        _ => 1.0,
    };
    let sheet_w = paper_w / map_tex_aspect;
    let sheet_h = paper_h * (CHIZU_VIRTUAL_WIDTH / CHIZU_VIRTUAL_HEIGHT);
    let sheet_x0 = paper_cx - 0.5 * sheet_w;
    let sheet_x1 = paper_cx + 0.5 * sheet_w;
    let sheet_y0 = paper_cy - 0.5 * sheet_h;
    let sheet_y1 = paper_cy + 0.5 * sheet_h;
    let active_clipper = build_sheet_clipper(vw, vh, &paper_clipper, sheet_x0, sheet_x1);

    // 1. Base map sheet (`ChizuDisplay` 0x001c7ba0 / `FUN_0049efe0`), clipped against `active_clipper`
    let (u0, v0, u1, v1) = viewer.sheet_uv_rect_for_aspect(map_tex_aspect);
    if sheet_dims.is_some() {
        if let Some((cx0, cy0, cx1, cy1, cu0, cv0, cu1, cv1)) =
            active_clipper.clip_decal_quad(sheet_x0, sheet_y0, sheet_x1, sheet_y1, u0, v0, u1, v1)
        {
            out.sheet_quad = Some(Ui2dQuad::textured_alpha(
                [cx0, cy0, cx1, cy1],
                [cu0, cv0, cu1, cv1],
                255,
            ));
        }
    } else {
        out.fallback_paper_quad = Some(Ui2dQuad::solid(
            paper_clipper.layout.canvas_left,
            paper_clipper.layout.canvas_top,
            paper_clipper.layout.canvas_right,
            paper_clipper.layout.canvas_bottom,
            [186, 172, 142, 255],
        ));
    }

    // 2. Dual-layer red marker pen decals (`ChizuMarkerDraw` 0x001c7e90 / 0x0049b430)
    if has_mark_atlas {
        let cw = paper_w;
        let ch = paper_h;
        let scale = viewer.marker_scale();
        let (nat_w, nat_h) = if matches!(viewer.current_map_id, 4..=11) {
            (256.0f32, 512.0f32)
        } else {
            (512.0f32, 512.0f32)
        };
        let markers = active_markers_for_map(viewer.current_map_id, flags);
        for mark in &markers {
            let (mx0, my0) = viewer.project_ps2_to_viewport(mark.x_ps2, mark.y_ps2, &paper_clipper);
            let mw = (mark.width_px * scale) * (cw / CHIZU_VIRTUAL_WIDTH);
            let mh = (mark.height_px * scale) * (ch / CHIZU_VIRTUAL_HEIGHT);
            let alpha_mul = if viewer.transcribing_flag_id == Some(mark.flag_id) {
                (viewer.transcription_alpha as f32) / (TRANSCRIBE_FADE_TARGET_ALPHA as f32)
            } else {
                1.0
            };
            let alpha_u8 = (alpha_mul.clamp(0.0, 1.0) * 255.0).round() as u8;
            if alpha_u8 == 0 {
                continue;
            }
            let mu0 = (mark.uv_px[0] as f32) / nat_w;
            let mv0 = (mark.uv_px[1] as f32) / nat_h;
            let mu1 = (mark.uv_px[2] as f32) / nat_w;
            let mv1 = (mark.uv_px[3] as f32) / nat_h;
            if let Some((cx0, cy0, cx1, cy1, cu0, cv0, cu1, cv1)) =
                active_clipper.clip_decal_quad(mx0, my0, mx0 + mw, my0 + mh, mu0, mv0, mu1, mv1)
            {
                out.marker_quads.push(Ui2dQuad::textured_alpha(
                    [cx0, cy0, cx1, cy1],
                    [cu0, cv0, cu1, cv1],
                    alpha_u8,
                ));
            }
        }
    }

    // 3. Directional floor/wing connect arrows (`ChizuConnectArrowDraw` 0x001c88f0 / 0x0049d2d0)
    if has_cursor_atlas && viewer.zoom_t <= 0.5 {
        let alpha_mul = ((128.0 - viewer.zoom_t * 256.0).clamp(0.0, 128.0)) / 128.0;
        let alpha_u8 = (alpha_mul * 255.0).round() as u8;
        if alpha_u8 > 0 {
            let scale = viewer.zoom_factor();
            let dirs = [
                MapDirection::Up,
                MapDirection::Down,
                MapDirection::Right,
                MapDirection::Left,
            ];
            for (dir_idx, dir) in dirs.into_iter().enumerate() {
                if chizu_connect_check(
                    viewer.current_map_id,
                    dir,
                    flags,
                    viewer.selected_map_id,
                    viewer.is_maria_scenario,
                )
                .is_none()
                {
                    continue;
                }
                let key = (viewer.current_map_id as usize) * 4 + dir_idx;
                let [ax, ay] = match key {
                    0x29 | 0x2d => [-216.0, 151.0],
                    0x35 => [-240.0, 172.0],
                    _ => CHIZU_ARROW_DEF_POS[dir_idx],
                };
                let uv = CHIZU_ARROW_TEX_UVS[dir_idx];
                let w_ps2 = ((uv[2] as i32 - uv[0] as i32) as f32) * scale;
                let h_ps2 = ((uv[3] as i32 - uv[1] as i32) as f32) * scale;
                let (vx0, vy0) = viewer.project_ps2_to_viewport(ax, ay, &paper_clipper);
                let vx1 = vx0 + w_ps2 * (paper_w / CHIZU_VIRTUAL_WIDTH);
                let vy1 = vy0 + h_ps2 * (paper_h / CHIZU_VIRTUAL_HEIGHT);
                let au0 = (uv[0] as f32) / 256.0;
                let av0 = (uv[1] as f32) / 128.0;
                let au1 = (uv[2] as f32) / 256.0;
                let av1 = (uv[3] as f32) / 128.0;
                if let Some((cx0, cy0, cx1, cy1, cu0, cv0, cu1, cv1)) =
                    active_clipper.clip_decal_quad(vx0, vy0, vx1, vy1, au0, av0, au1, av1)
                {
                    out.connect_arrow_quads.push(Ui2dQuad::textured_alpha(
                        [cx0, cy0, cx1, cy1],
                        [cu0, cv0, cu1, cv1],
                        alpha_u8,
                    ));
                }
            }
        }
    }

    // 4. Textured 2-layer rotated player heading arrow (`ChizuCurrentPositionDraw` 0x001c9000)
    if has_cursor_atlas
        && chizu_should_draw_player_arrow(
            viewer.current_map_id,
            viewer.selected_map_id,
            player.room_id,
            flags,
        )
    {
        let angle = player.yaw_rad + chizu_arrow_yaw_offset(viewer.current_map_id, player.room_id);
        let s = angle.sin();
        let c = angle.cos();
        let base_corners = [
            (c * -10.0 - s * -16.0, c * -16.0 + s * -10.0),
            (c * 10.0 - s * -16.0, c * -16.0 + s * 10.0),
            (c * -10.0 - s * 16.0, c * 16.0 + s * -10.0),
            (c * 10.0 - s * 16.0, c * 16.0 + s * 10.0),
        ];
        for layer in [1usize, 0usize] {
            let (ox, oy) = if layer == 1 { (2.0, 0.5) } else { (0.0, 0.0) };
            let mut v = [[0.0f32; 2]; 4];
            for (i, (lx, ly)) in base_corners.iter().enumerate() {
                let px_ps2 = (lx + ox) * 0.8 + player.pos_ps2.0;
                let py_ps2 = (ly + oy) + player.pos_ps2.1;
                let (px, py) = viewer.project_ps2_to_viewport(px_ps2, py_ps2, &paper_clipper);
                v[i] = [px, py];
            }
            let uv_q4 = CHIZU_PLAYER_ARROW_UVS[layer];
            let pu0 = (uv_q4[0] as f32 / 16.0) / 256.0;
            let pv0 = (uv_q4[1] as f32 / 16.0) / 128.0;
            let pu1 = (uv_q4[2] as f32 / 16.0) / 256.0;
            let pv1 = (uv_q4[3] as f32 / 16.0) / 128.0;
            let white = [255, 255, 255, 255];
            out.player_arrow_tris.push(Ui2dTri::textured(
                [v[0], v[1], v[3]],
                [[pu0, pv0], [pu1, pv0], [pu1, pv1]],
                white,
            ));
            out.player_arrow_tris.push(Ui2dTri::textured(
                [v[0], v[3], v[2]],
                [[pu0, pv0], [pu1, pv1], [pu0, pv1]],
                white,
            ));
        }
    }

    // 5. Pure black widescreen/ultrawide pillarbox bars (`SetBlackPillarBoxes`)
    for bar in active_clipper.black_pillarbox_bars() {
        if bar.is_non_empty() {
            out.pillarbox_quads.push(Ui2dQuad::solid(
                bar.x0,
                bar.y0,
                bar.x1,
                bar.y1,
                [0, 0, 0, 255],
            ));
        }
    }

    // 6. `Event/chizu.c:107` (`ScreenEffectFadeStart(0, 4)`) fade-in scrim
    if viewer.screen_fade_alpha > 0.001 {
        out.fade_scrim_alpha = (viewer.screen_fade_alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    }

    out
}

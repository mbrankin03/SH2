//! Shared cutaway `.tex` loading and viewport overlay compositing helpers used by both
//! unified Campaign mode (`campaign_room::cutaway`) and (`dev-tools`) Story Progression Studio.

use std::path::PathBuf;

use crate::rooms::cutaway_cache::CutawayLruCache;
use sh2_assets::{CutawayTextureAsset, CutawayViewportTransform, DecodedTexture, TextureLoader};
use sh2_core::OverlaySpriteQuad;

/// Loads a retail cutaway still or sprite sheet `.tex` from `mods/sh2_4k_textures/`, `mods/4k_cutaways/`, `sh2e/pic/`, or `data/pic/`.
pub(crate) fn load_cutaway_tex(
    pic_or_sheet: &str,
    quality: sh2_core::CutawayQuality,
) -> Option<CutawayTextureAsset> {
    let tier = match quality {
        sh2_core::CutawayQuality::Ai4kMaster => sh2_assets::CutawayPackTier::Ai4kMaster,
        sh2_core::CutawayQuality::Sh2eeHd => sh2_assets::CutawayPackTier::Sh2eeHd,
        sh2_core::CutawayQuality::OriginalPs2 => sh2_assets::CutawayPackTier::OriginalPs2,
    };
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let pack_4k = resolver.resolve_4k_cutaway_pack_dir();
    let base_roots = [
        resolver.game_root.clone(),
        PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
    ];
    for base in &base_roots {
        let loader = TextureLoader::new(base.join("data"), Some(base.join("sh2e")));
        if let Ok(tex) =
            loader.load_cutaway_texture_with_tier(pic_or_sheet, tier, pack_4k.as_deref())
        {
            return Some(tex);
        }
    }
    None
}

/// Ensures `pic_or_sheet` is present in `cache`.
pub(crate) fn ensure_cutaway_cached(
    cache: &mut CutawayLruCache,
    pic_or_sheet: &str,
    quality: sh2_core::CutawayQuality,
) {
    if cache.contains_key(pic_or_sheet, quality) {
        return;
    }
    let asset = load_cutaway_tex(pic_or_sheet, quality).unwrap_or(CutawayTextureAsset {
        texture: DecodedTexture {
            width: 1,
            height: 1,
            rgba: vec![28, 34, 48, 255],
        },
        original_width: 512,
        original_height: 512,
        is_sh2ee_hd: quality != sh2_core::CutawayQuality::OriginalPs2,
    });
    cache.insert((pic_or_sheet.to_string(), quality), asset);
}

/// Clips an axis-aligned 2-triangle quad `[(x, y, u, v); 6]` against `[vx0..vx1, vy0..vy1]`.
pub(crate) fn clip_quad_triangles_to_viewport(
    tris: &[(f32, f32, f32, f32); 6],
    vx0: f32,
    vy0: f32,
    vx1: f32,
    vy1: f32,
) -> Option<[(f32, f32, f32, f32); 6]> {
    let x0 = tris[0].0;
    let y0 = tris[0].1;
    let u0 = tris[0].2;
    let v0 = tris[0].3;
    let x1 = tris[2].0;
    let y1 = tris[2].1;
    let u1 = tris[2].2;
    let v1 = tris[2].3;
    let dx = x1 - x0;
    let dy = y1 - y0;
    if dx.abs() < 1e-4 || dy.abs() < 1e-4 {
        return None;
    }
    let cx0 = x0.max(vx0);
    let cy0 = y0.max(vy0);
    let cx1 = x1.min(vx1);
    let cy1 = y1.min(vy1);
    if cx1 <= cx0 || cy1 <= cy0 {
        return None;
    }
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let cu0 = lerp(u0, u1, (cx0 - x0) / dx);
    let cu1 = lerp(u0, u1, (cx1 - x0) / dx);
    let cv0 = lerp(v0, v1, (cy0 - y0) / dy);
    let cv1 = lerp(v0, v1, (cy1 - y0) / dy);
    Some([
        (cx0, cy0, cu0, cv0),
        (cx1, cy0, cu1, cv0),
        (cx1, cy1, cu1, cv1),
        (cx0, cy0, cu0, cv0),
        (cx1, cy1, cu1, cv1),
        (cx0, cy1, cu0, cv1),
    ])
}

/// Blits a cutaway still (`base_pic`) and active `OverlaySpriteQuad` overlays into `rast`
/// inside `(vp_x, vp_y, vp_w, vp_h)` with authentic `FullscreenImageLayout` aspect-ratio framing
/// and SH2:EE black pillarbox bars (no debug border).
#[allow(clippy::too_many_arguments)]
pub(crate) fn blit_cutaway_into_rasterizer(
    rast: &mut sh2_ui::TextRasterizer,
    cache: &mut CutawayLruCache,
    vp_x: usize,
    vp_y: usize,
    vp_w: usize,
    vp_h: usize,
    base_pic: &str,
    quality: sh2_core::CutawayQuality,
    aspect_mode: sh2_core::CutawayAspectMode,
    quads: &[OverlaySpriteQuad],
) -> CutawayViewportTransform {
    let fs_layout =
        sh2_core::FullscreenImageLayout::compute(vp_w as f32, vp_h as f32, base_pic, aspect_mode);

    let mut vp_transform = CutawayViewportTransform {
        offset_x: fs_layout.draw_x,
        offset_y: fs_layout.draw_y,
        draw_width: fs_layout.draw_w,
        draw_height: fs_layout.draw_h,
        scale_x: fs_layout.draw_w / (vp_w.max(1) as f32),
        scale_y: fs_layout.draw_h / (vp_h.max(1) as f32),
    };

    let vx0 = vp_x as f32;
    let vy0 = vp_y as f32;
    let cx0 = vx0 + fs_layout.canvas.canvas_left;
    let cy0 = vy0 + fs_layout.canvas.canvas_top;
    let cx1 = vx0 + fs_layout.canvas.canvas_right;
    let cy1 = vy0 + fs_layout.canvas.canvas_bottom;

    // Ensure `base_pic` is loaded immediately before blitting so overlay sheets never evict it
    // under tight byte budgets (`low_ram_profile` 16 MiB / desktop 64 MiB; `SH2-510`).
    ensure_cutaway_cached(cache, base_pic, quality);
    if let Some(base_tex) = cache.get(base_pic, quality) {
        let (rgba, tw, th) = (
            base_tex.texture.rgba.as_slice(),
            base_tex.texture.width,
            base_tex.texture.height,
        );
        vp_transform = crate::rooms::campaign_room::cutaway::compute_cutaway_draw_rect(
            vp_w as f32,
            vp_h as f32,
            &fs_layout,
            base_tex,
        );
        let x0 = vx0 + vp_transform.offset_x;
        let y0 = vy0 + vp_transform.offset_y;
        let x1 = x0 + vp_transform.draw_width;
        let y1 = y0 + vp_transform.draw_height;
        let needs_clip = x0 < cx0 || y0 < cy0 || x1 > cx1 || y1 > cy1;
        if needs_clip {
            let base_tris = [
                (x0, y0, 0.0, 0.0),
                (x1, y0, 1.0, 0.0),
                (x1, y1, 1.0, 1.0),
                (x0, y0, 0.0, 0.0),
                (x1, y1, 1.0, 1.0),
                (x0, y1, 0.0, 1.0),
            ];
            if let Some(clipped) = clip_quad_triangles_to_viewport(&base_tris, cx0, cy0, cx1, cy1) {
                rast.blit_overlay_triangles(&clipped, rgba, tw, th, 1.0);
            }
        } else {
            let dst_x = vp_x + (vp_transform.offset_x.round().max(0.0) as usize);
            let dst_y = vp_y + (vp_transform.offset_y.round().max(0.0) as usize);
            let dst_w = (vp_transform.draw_width.round().max(1.0) as usize).min(vp_w);
            let dst_h = (vp_transform.draw_height.round().max(1.0) as usize).min(vp_h);
            rast.blit_rgba_scaled(dst_x, dst_y, dst_w, dst_h, rgba, tw, th, 1.0);
        }
    }

    let draw_x = vx0 + vp_transform.offset_x;
    let draw_y = vy0 + vp_transform.offset_y;
    let clip_rect = [cx0, cy0, cx1, cy1];
    for quad in quads {
        ensure_cutaway_cached(cache, quad.sheet_name, quality);
        if let Some(sheet_tex) = cache.get(quad.sheet_name, quality) {
            let tris = quad.to_viewport_triangles(
                draw_x,
                draw_y,
                vp_transform.draw_width,
                vp_transform.draw_height,
            );
            rast.blit_overlay_triangles_clipped(
                &tris,
                &sheet_tex.texture.rgba,
                sheet_tex.texture.width,
                sheet_tex.texture.height,
                quad.alpha,
                clip_rect,
            );
        }
    }

    for bar in &fs_layout.black_bars {
        if bar.is_non_empty() {
            rast.fill_rect(
                vp_x + (bar.x0.floor().max(0.0) as usize),
                vp_y + (bar.y0.floor().max(0.0) as usize),
                bar.width().ceil() as usize,
                bar.height().ceil() as usize,
                [0, 0, 0, 255],
            );
        }
    }

    vp_transform
}

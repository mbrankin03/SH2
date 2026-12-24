//! Deterministic 64-bit render state fingerprints for the Memo Reader (`SH2-177`, `SH2-308`).

use crate::fingerprint::UiFingerprintHasher;
use crate::memo::render::{MemoRenderContext, MemoRenderTextures};
use crate::memo::MemoReader;

/// Computes a deterministic 64-bit state fingerprint for [`super::render::draw_memo_reader`] (`SH2-177`).
#[must_use]
pub fn memo_render_fingerprint(
    reader: &MemoReader,
    has_mes_table: bool,
    textures: MemoRenderTextures<'_>,
    ctx: Option<MemoRenderContext<'_>>,
    viewport: (usize, usize),
) -> u64 {
    let mut h = UiFingerprintHasher::with_tag(0x4D45_4D4F_5244_5231);
    h.write_usize(viewport.0);
    h.write_usize(viewport.1);
    h.write_bool(reader.is_open);
    h.write_u8(reader.phase as u8);
    h.write_usize(reader.selected_index);
    h.write_i32(reader.disp_point);
    h.write_usize(reader.current_page);
    h.write_f32(reader.dim_alpha);
    h.write_f32(reader.screen_fade_alpha);
    h.write_usize(reader.entries.len());
    for entry in &reader.entries {
        h.write_usize(entry.index);
    }
    h.write_bool(has_mes_table);
    h.write_opt_texture(textures.backdrop_rgba);
    h.write_opt_texture(textures.layer_rgba);
    match ctx {
        Some(c) => {
            h.write_u8(1);
            h.write_bytes(c.flags.as_bytes());
            h.write_bytes(c.puzzle.raw());
            h.write_u8(c.riddle as u8);
        }
        None => h.write_u8(0),
    }
    h.finish()
}

/// Computes a deterministic 64-bit fingerprint for the GPU-composited Memo Reader foreground pass
/// ([`super::render::draw_memo_reader_foreground`], `SH2-308`).
///
/// Unlike [`memo_render_fingerprint`], excludes `screen_fade_alpha` (handled on GPU via
/// `draw_fullscreen_dim_scrim`) and omits `dim_alpha` whenever `layer_rgba` is `None` (the 4K
/// backdrop brightness is modulated on GPU via `SurfaceBlitter` uniform tint, so `MemoDisplay`
/// dimming `0x80 -> 0x40` triggers zero CPU re-rasterization or texture uploads).
#[must_use]
pub fn memo_foreground_render_fingerprint(
    reader: &MemoReader,
    has_mes_table: bool,
    layer_rgba: Option<(&[u8], usize, usize)>,
    ctx: Option<MemoRenderContext<'_>>,
    viewport: (usize, usize),
) -> u64 {
    let mut h = UiFingerprintHasher::with_tag(0x4D45_4D4F_4647_3330);
    h.write_usize(viewport.0);
    h.write_usize(viewport.1);
    h.write_bool(reader.is_open);
    h.write_u8(reader.phase as u8);
    h.write_usize(reader.selected_index);
    h.write_i32(reader.disp_point);
    h.write_usize(reader.current_page);
    if layer_rgba.is_some() {
        h.write_u8(reader.backdrop_brightness_ps2());
    }
    h.write_usize(reader.entries.len());
    for entry in &reader.entries {
        h.write_usize(entry.index);
    }
    h.write_bool(has_mes_table);
    h.write_opt_texture(layer_rgba);
    match ctx {
        Some(c) => {
            h.write_u8(1);
            h.write_bytes(c.flags.as_bytes());
            h.write_bytes(c.puzzle.raw());
            h.write_u8(c.riddle as u8);
        }
        None => h.write_u8(0),
    }
    h.finish()
}

//! Zero-allocation block-level binary alpha-cutout detector for `.map` `BatchGroup::Opaque`
//! materials (`sh2pc.exe` `FUN_005b4cc0` `0x005b4cc0`: `D3DRS_ALPHATESTENABLE = 1`,
//! `D3DCMP_GREATER`, `D3DRS_ALPHAREF = 0`, disabled when `FUN_005b2ce0() == 2`;
//! `crates/sh2-renderer/src/pipeline/msaa.rs:102`).
//!
//! Note: `KIND_DXT4` is treated conservatively with the BC3 alpha block decoder (grime-glass
//! roughness textures normally belong to `BatchGroup::Transparent` or carry non-zero clamped
//! alpha).

use sh2_assets::formats::map::{MapFile, MapTexture};

/// Zero-allocation block-level test returning `true` if `tex` contains any texel with
/// `alpha == 0` that would trigger `sh2pc.exe` `FUN_005b4cc0` (`0x005b4cc0`) alpha-test discard
/// (`D3DCMP_GREATER`, `AREF = 0`).
#[must_use]
pub(super) fn texture_has_alpha_cutout(tex: &MapTexture) -> bool {
    if tex.width == 0 || tex.height == 0 {
        return false;
    }
    match tex.kind {
        MapTexture::KIND_RGBA8 | MapTexture::KIND_BGRA8 => {
            let exp_len = tex.width.saturating_mul(tex.height).saturating_mul(4);
            let slice = &tex.data[..exp_len.min(tex.data.len())];
            slice.as_chunks::<4>().0.iter().any(|px| px[3] == 0)
        }
        MapTexture::KIND_DXT1 => dxt1_has_zero_alpha(&tex.data),
        MapTexture::KIND_DXT3 => dxt3_has_zero_alpha(&tex.data),
        MapTexture::KIND_DXT4 | MapTexture::KIND_DXT5 => bc3_has_zero_alpha(&tex.data),
        _ => false,
    }
}

/// BC1 (`c0 <= c1` enables 1-bit transparent black at palette index 3).
fn dxt1_has_zero_alpha(data: &[u8]) -> bool {
    for chunk in data.as_chunks::<8>().0 {
        let c0 = u16::from_le_bytes([chunk[0], chunk[1]]);
        let c1 = u16::from_le_bytes([chunk[2], chunk[3]]);
        if c0 > c1 {
            continue;
        }
        let idx_bits = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
        for i in 0..16 {
            if ((idx_bits >> (2 * i)) & 3) == 3 {
                return true;
            }
        }
    }
    false
}

/// BC2 explicit 4-bit alpha per pixel in bytes `0..8`.
fn dxt3_has_zero_alpha(data: &[u8]) -> bool {
    for chunk in data.as_chunks::<16>().0 {
        for &b in &chunk[0..8] {
            if (b & 0x0f) == 0 || (b >> 4) == 0 {
                return true;
            }
        }
    }
    false
}

/// BC3 interpolated 8-step (`a0 > a1`) or 6-step + `{0, 255}` (`a0 <= a1`) alpha block.
fn bc3_has_zero_alpha(data: &[u8]) -> bool {
    for chunk in data.as_chunks::<16>().0 {
        let a0 = u32::from(chunk[0]);
        let a1 = u32::from(chunk[1]);
        if a0 > a1 && a1 > 0 {
            continue;
        }
        let mut pal = [0u8; 8];
        pal[0] = a0 as u8;
        pal[1] = a1 as u8;
        if a0 > a1 {
            for i in 1..7 {
                pal[i + 1] = (((7 - i as u32) * a0 + i as u32 * a1) / 7) as u8;
            }
        } else {
            for i in 1..5 {
                pal[i + 1] = (((5 - i as u32) * a0 + i as u32 * a1) / 5) as u8;
            }
            pal[6] = 0;
            pal[7] = 255;
        }
        let mut bits = 0u64;
        for i in 0..6 {
            bits |= u64::from(chunk[2 + i]) << (8 * i);
        }
        for i in 0..16 {
            let sel = ((bits >> (3 * i)) & 7) as usize;
            if pal[sel] == 0 {
                return true;
            }
        }
    }
    false
}

/// Computes per-material cutout flags once per material (`texture_id == 0` stays solid).
pub(super) fn classify_cutout_materials(map: &MapFile) -> Vec<bool> {
    map.materials
        .iter()
        .map(|mat| {
            if mat.is_untextured() {
                return false;
            }
            map.textures
                .get(&u32::from(mat.texture_id))
                .is_some_and(texture_has_alpha_cutout)
        })
        .collect()
}

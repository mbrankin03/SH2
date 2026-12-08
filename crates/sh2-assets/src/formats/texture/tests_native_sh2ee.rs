//! Unit and retail-asset parity tests for `SH2-270`:
//! Native-resolution `sh2e/` parity texture merge when `WorldTextureQuality::OriginalPs2` is
//! paired with `enable_sh2ee_world_fixes == true`.
//!
//! Ground truth:
//! - Retail PC `data/bg/ob/ob01.map` `batch[81]` (`BatchGroup::Decal`, `geo=0`, `mat=21`,
//!   `mode=0x1`, `tid=4660`, `512x512` DXT3, `mip=0`) draws the ground grate quad at
//!   `X=[17500, 18000], Y=-20, Z=[-3500, -2750]` with UVs `(0.50/512, 256.50/512)` to
//!   `(95.50/512, 319.50/512)` (`96x64` sub-rect `[0..96, 256..320]`).
//! - Retail PC `data/bg/ob/ob01.map` `tid=4660` has a corrupted 1-texel outer alpha border
//!   (`y=256`, `y=319`, `x=0`, `x=95`) introduced in the Creature Labs PC port.
//! - `sh2e/bg/ob/ob01.map` `tid=4660` preserves the exact native `512x512` DXT3 resolution while
//!   zeroing alpha (`A=0`) on all four border edges.

use std::collections::HashMap;

use super::map_model::merge_native_res_sh2e_textures;
use super::TextureLoader;
use crate::formats::map::MapTexture;

fn make_rgba_map_texture(id: u32, width: usize, height: usize, pixel: [u8; 4]) -> MapTexture {
    let count = width * height;
    let mut data = Vec::with_capacity(count * 4);
    for _ in 0..count {
        data.extend_from_slice(&pixel);
    }
    MapTexture {
        id,
        width,
        height,
        kind: MapTexture::KIND_RGBA8,
        data,
    }
}

#[test]
fn merge_native_res_sh2e_textures_replaces_same_dims_and_rejects_upscales() {
    let mut target = HashMap::new();
    // 512x512 decal with non-zero alpha border (transparent interior, semi-opaque marker).
    let mut orig_decal = make_rgba_map_texture(4660, 512, 512, [100, 100, 100, 128]);
    orig_decal.data[3] = 0; // non-opaque so `is_fully_opaque()` is false
    target.insert(4660, orig_decal);
    // 512x512 wall texture that SH2:EE upscaled to 2048x2048.
    target.insert(
        1001,
        make_rgba_map_texture(1001, 512, 512, [10, 20, 30, 255]),
    );

    let mut donor = HashMap::new();
    // Same-resolution 512x512 SH2:EE parity fix (alpha zeroed).
    donor.insert(
        4660,
        make_rgba_map_texture(4660, 512, 512, [100, 100, 100, 0]),
    );
    // Higher-resolution 2048x2048 SH2:EE HD upscale (must be rejected in OriginalPs2).
    donor.insert(
        1001,
        make_rgba_map_texture(1001, 2048, 2048, [99, 99, 99, 255]),
    );
    // SH2:EE-only texture ID absent from vanilla `data/` (must be ignored).
    donor.insert(
        9999,
        make_rgba_map_texture(9999, 256, 256, [255, 0, 255, 255]),
    );

    merge_native_res_sh2e_textures(&mut target, donor);

    let merged_decal = target.get(&4660).expect("tid 4660 present");
    assert_eq!((merged_decal.width, merged_decal.height), (512, 512));
    assert_eq!(
        merged_decal.data[7], 0,
        "matching 512x512 native-res sh2e texture must replace vanilla texture"
    );

    let wall = target.get(&1001).expect("tid 1001 present");
    assert_eq!(
        (wall.width, wall.height),
        (512, 512),
        "2048x2048 sh2e upscale must be rejected in OriginalPs2 native-res parity merge"
    );
    assert_eq!(
        &wall.data[0..4],
        &[10, 20, 30, 255],
        "vanilla 512x512 wall texels must remain untouched when sh2e donor is upscaled"
    );
    assert!(
        !target.contains_key(&9999),
        "sh2e-only texture IDs absent from vanilla target must not be inserted"
    );
}

/// Returns `(max_top_y256, max_bottom_y319, max_left_x0, max_right_x95)` alpha values along the
/// 1-texel outer border of the `ob01.map` `tid=4660` `[0..96, 256..320]` ground grate sub-rect.
fn ob01_grate_border_max_alpha(tex: &MapTexture) -> (u8, u8, u8, u8) {
    let rgba = tex.to_rgba().expect("decode ob01 tid=4660 DXT3");
    let w = tex.width;
    let alpha_at = |x: usize, y: usize| rgba[(y * w + x) * 4 + 3];

    let top = (0..96).map(|x| alpha_at(x, 256)).max().unwrap_or(0);
    let bottom = (0..96).map(|x| alpha_at(x, 319)).max().unwrap_or(0);
    let left = (256..320).map(|y| alpha_at(0, y)).max().unwrap_or(0);
    let right = (256..320).map(|y| alpha_at(95, y)).max().unwrap_or(0);
    (top, bottom, left, right)
}

#[test]
fn retail_ob01_grate_tid_4660_native_sh2ee_parity_merge_fixes_border_without_upscaling() {
    let resolver = crate::AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ob/ob01.map").is_file() {
        return;
    }
    let Some(sh2e_dir) = resolver.sh2e_dir.as_deref() else {
        return;
    };
    if !sh2e_dir.join("bg/ob/ob01.map").is_file() {
        return;
    }

    let loader = TextureLoader::new(&resolver.data_dir, Some(sh2e_dir));
    let raw_pc = loader
        .load_map_for_enhancement_with_fixes("bg/ob/ob01.map", "ob01", false, false, false)
        .expect("load strict vanilla PC ob01.map");
    let ps2_parity = loader
        .load_map_for_enhancement_with_fixes("bg/ob/ob01.map", "ob01", false, false, true)
        .expect("load OriginalPs2 + enable_sh2ee_world_fixes ob01.map");

    // Geometry and material table must remain 100% identical to vanilla `data/bg/ob/ob01.map`.
    assert_eq!(ps2_parity.materials.len(), raw_pc.materials.len());
    assert_eq!(ps2_parity.batches.len(), raw_pc.batches.len());
    assert_eq!(ps2_parity.textures.len(), raw_pc.textures.len());

    // Every single texture must preserve exact native `data/bg/ob/ob01.map` dimensions (zero HD upscales).
    for (tid, orig_tex) in &raw_pc.textures {
        let parity_tex = ps2_parity
            .textures
            .get(tid)
            .expect("all vanilla textures preserved");
        assert_eq!(
            (parity_tex.width, parity_tex.height),
            (orig_tex.width, orig_tex.height),
            "tid={tid} must preserve exact native data/ dimensions under OriginalPs2 + world fixes"
        );
    }

    // 1. Strict Vanilla PC (`enable_sh2ee_world_fixes = false`): retains raw retail PC non-zero alpha border.
    let raw_grate = raw_pc.textures.get(&4660).expect("raw tid=4660");
    assert_eq!((raw_grate.width, raw_grate.height), (512, 512));
    let (raw_t, raw_b, raw_l, raw_r) = ob01_grate_border_max_alpha(raw_grate);
    assert!(
        raw_t > 0 && raw_b > 0 && raw_l > 0 && raw_r > 0,
        "strict Vanilla PC ob01 tid=4660 must retain raw retail PC non-zero border alpha (got top={raw_t}, bottom={raw_b}, left={raw_l}, right={raw_r})"
    );

    // 2. OriginalPs2 + `enable_sh2ee_world_fixes = true`: matches `sh2e/bg/ob/ob01.map` with A=0 on all 4 edges.
    let fixed_grate = ps2_parity.textures.get(&4660).expect("fixed tid=4660");
    assert_eq!((fixed_grate.width, fixed_grate.height), (512, 512));
    let (fix_t, fix_b, fix_l, fix_r) = ob01_grate_border_max_alpha(fixed_grate);
    assert_eq!(
        (fix_t, fix_b, fix_l, fix_r),
        (0, 0, 0, 0),
        "OriginalPs2 + enable_sh2ee_world_fixes must zero alpha on all 4 ob01 tid=4660 grate border edges"
    );
}

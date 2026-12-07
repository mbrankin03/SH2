//! Unit and retail-asset regression tests for `SH2-243` (`N13` `ap22.map` door grey square holes):
//! verifying that HD overrides (`sh2e/` and `Ai4kMaster`) replacing strictly opaque retail `.map`
//! textures have their alpha forced to `255`, while genuine alpha-cutout textures (`ob01` foliage,
//! `cb64` chain-link fence) retain their transparent cutout texels untouched.

use crate::formats::dxt::{decode_dxt, encode_dxt_rgba, force_opaque_bc3_blocks};
use crate::formats::map::MapTexture;
use crate::formats::texture::TextureLoader;
use crate::AssetPathResolver;

#[test]
fn force_opaque_bc3_blocks_zeroes_stray_alpha_holes_without_mutating_rgb() {
    // 4x4 block with distinct RGB pixels and stray alpha == 0 / alpha == 64 holes.
    let mut src_rgba = vec![0u8; 4 * 4 * 4];
    for (i, px) in src_rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        px[0] = (i as u8).saturating_mul(16);
        px[1] = 200u8.saturating_sub((i as u8).saturating_mul(8));
        px[2] = 64u8.saturating_add((i as u8).saturating_mul(10));
        px[3] = if i % 5 == 0 {
            0
        } else if i % 3 == 0 {
            64
        } else {
            255
        };
    }

    let mut bc3 = encode_dxt_rgba(&src_rgba, 4, 4, MapTexture::KIND_DXT5);
    let bc3_color_bytes_before = bc3[8..16].to_vec();
    let before = decode_dxt(&bc3, 4, 4, MapTexture::KIND_DXT5).expect("decode BC3 before");
    assert!(
        before.as_chunks::<4>().0.iter().any(|px| px[3] < 255),
        "encoded BC3 test block must contain transparent/semi-transparent pixels before sanitization"
    );

    force_opaque_bc3_blocks(&mut bc3);
    assert_eq!(
        &bc3[8..16],
        bc3_color_bytes_before.as_slice(),
        "BC3 RGB color block bytes (8..16) must remain bit-identical"
    );
    let after = decode_dxt(&bc3, 4, 4, MapTexture::KIND_DXT5).expect("decode BC3 after");
    for (b, a) in before
        .as_chunks::<4>()
        .0
        .iter()
        .zip(after.as_chunks::<4>().0.iter())
    {
        if b[3] > 0 {
            assert_eq!(a[0], b[0], "BC3 R channel must be bit-identical");
            assert_eq!(a[1], b[1], "BC3 G channel must be bit-identical");
            assert_eq!(a[2], b[2], "BC3 B channel must be bit-identical");
        }
        assert_eq!(a[3], 255, "BC3 alpha channel must be forced to 255");
    }
}

#[test]
fn ap22_door_textures_stay_100_percent_opaque_across_vanilla_sh2e_and_4k() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ap/ap22.map").is_file() {
        return;
    }

    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());

    let vanilla = loader
        .load_vanilla_map("bg/ap/ap22.map", "ap22")
        .expect("load vanilla ap22.map");
    let sh2e = loader
        .load_sh2e_map("bg/ap/ap22.map", "ap22")
        .expect("load sh2e ap22.map");
    let hd4k = loader
        .load_map_with_hd_overrides("bg/ap/ap22.map", "ap22")
        .expect("load 4K ap22.map");

    for tid in [1998u32, 1999u32, 2004u32] {
        let Some(van_tex) = vanilla.textures.get(&tid) else {
            continue;
        };
        if !van_tex.is_fully_opaque() {
            continue;
        }
        for (tier_name, map) in [("vanilla", &vanilla), ("sh2e", &sh2e), ("4k", &hd4k)] {
            let tex = map
                .textures
                .get(&tid)
                .unwrap_or_else(|| panic!("{tier_name} ap22.map missing tid={tid}"));
            let rgba = tex.to_rgba().expect("decode ap22 texture");
            let zero_alpha = rgba.as_chunks::<4>().0.iter().filter(|p| p[3] == 0).count();
            assert_eq!(
                zero_alpha, 0,
                "{tier_name} ap22.map tid={tid} ({}x{}, kind={}) must have 0 alpha==0 holes when vanilla is fully opaque",
                tex.width, tex.height, tex.kind
            );
            if !tex.is_dxt4() {
                assert!(
                    tex.is_fully_opaque(),
                    "{tier_name} ap22.map tid={tid} must report is_fully_opaque() == true"
                );
            }
        }
    }
}

#[test]
fn genuine_alpha_cutouts_in_ob01_and_cb64_remain_transparent_after_overrides() {
    let resolver = AssetPathResolver::resolve();
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());

    // Check `ob01` foliage (`tid=4656`) and `cb64` chain-link fence (`tid=2501`) if present.
    let cases = [
        ("bg/ob/ob01.map", "ob01", 4656u32),
        ("bg/cb/cb64.map", "cb64", 2501u32),
    ];
    for (rel, name, tid) in cases {
        if !resolver.data_dir.join(rel).is_file() {
            continue;
        }
        let vanilla = loader
            .load_vanilla_map(rel, name)
            .expect("load vanilla map");
        let Some(van_tex) = vanilla.textures.get(&tid) else {
            continue;
        };
        assert!(
            !van_tex.is_fully_opaque(),
            "vanilla {name} tid={tid} is a genuine alpha cutout and must not report fully opaque"
        );
        for (tier_name, map) in [
            ("sh2e", loader.load_sh2e_map(rel, name).expect("load sh2e")),
            (
                "4k",
                loader
                    .load_map_with_hd_overrides(rel, name)
                    .expect("load 4k"),
            ),
        ] {
            let tex = map
                .textures
                .get(&tid)
                .unwrap_or_else(|| panic!("{tier_name} {name} missing tid={tid}"));
            let rgba = tex.to_rgba().expect("decode cutout texture");
            let zero_alpha = rgba.as_chunks::<4>().0.iter().filter(|p| p[3] == 0).count();
            assert!(
                zero_alpha > 0,
                "{tier_name} {name} tid={tid} must preserve alpha==0 cutout pixels"
            );
        }
    }
}

use super::*;

#[test]
fn test_alpha_coverage_preserving_mipmap_chain() {
    // Simulate a soft-edged chain-link fence / foliage cutout texture (`64x64`).
    // Each `2x2` cell contains two opaque/semi-opaque wire texels (`160..240`) and two transparent texels (`0`),
    // so naive `2x2` box-averaging drops most cells below `128` (`(180 + 180 + 0 + 0) / 4 = 90 < 128`),
    // causing thin cutouts to thin out and vanish in mipmaps.
    // With `generate_mipmap_chain_rgba` alpha-coverage preservation, mip 1 coverage is restored to match mip 0.
    let w = 64u32;
    let h = 64u32;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let ofs = ((y * w + x) * 4) as usize;
            rgba[ofs] = 180;
            rgba[ofs + 1] = 190;
            rgba[ofs + 2] = 200;
            let cell_idx = ((y / 2) * 37 + (x / 2) * 53) % 100;
            let is_wire_cell = cell_idx < 70; // 70% of 2x2 cells have wire strands
            rgba[ofs + 3] = if is_wire_cell && (x % 2 == 0) {
                (160 + (cell_idx % 80)) as u8
            } else {
                0
            };
        }
    }

    let cov0 = compute_alpha_coverage_rgba(&rgba, ALPHA_CUTOUT_MIP_REF_THRESHOLD);
    assert!(
        (cov0 - 0.35).abs() < 0.05,
        "Expected mip 0 coverage near 0.35, got {cov0}"
    );

    let chain = generate_mipmap_chain_rgba(rgba, w, h);
    assert_eq!(chain.len(), 7); // 64, 32, 16, 8, 4, 2, 1
    let (mip1_w, mip1_h, ref mip1_data) = chain[1];
    assert_eq!((mip1_w, mip1_h), (32, 32));
    let cov1 = compute_alpha_coverage_rgba(mip1_data, ALPHA_CUTOUT_MIP_REF_THRESHOLD);
    assert!(
        (cov1 - cov0).abs() < 0.08,
        "Mip 1 cutout coverage should match mip 0 ({cov0}) instead of collapsing to 0.0 under naive box averaging, got {cov1}"
    );
}

#[test]
fn test_gloss_map_alpha_not_distorted_by_cutout_mipmap_scaling() {
    // Construct a 64x64 non-cutout gloss/specular texture (like Pyramid Head's helmet `1303`/`1307`),
    // where `min_alpha >= 12` (zero transparent cutout texels) and ~84% of pixels have `alpha < 128`.
    // Verify `generate_mipmap_chain_rgba` does NOT apply Castano cutout scaling at threshold 128
    // and preserves the smooth box-averaged gloss alpha distribution across mip levels.
    let w = 64u32;
    let h = 64u32;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let ofs = ((y * w + x) * 4) as usize;
            rgba[ofs] = 120;
            rgba[ofs + 1] = 60;
            rgba[ofs + 2] = 40;
            let highlight = (x % 8 == 0) && (y % 8 == 0);
            rgba[ofs + 3] = if highlight { 220 } else { 16 };
        }
    }

    let chain = generate_mipmap_chain_rgba(rgba, w, h);
    assert_eq!(chain.len(), 7);
    for (lvl, (_, _, ref mip_data)) in chain.iter().enumerate() {
        let min_a = mip_data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|px| px[3])
            .min()
            .unwrap_or(0);
        assert!(
            min_a >= 16,
            "Mip level {lvl} of non-cutout gloss texture must preserve min_alpha >= 16, got {min_a}"
        );
    }
}

#[test]
fn test_load_4k_texture_overrides_from_generated_pack() {
    let resolver = crate::resolver::AssetPathResolver::resolve();
    let Some(pack_dir) = resolver.resolve_4k_texture_pack_dir() else {
        return;
    };
    let loader = TextureLoader::with_4k_dir(&resolver.data_dir, None::<&Path>, Some(&pack_dir));

    // World map (`er01.map`) primary texture `3332` upscaled from 512x512 -> 2048x2048
    let map_tex = loader
        .load_4k_map_texture_override(3332)
        .expect("Expected 4K map texture override for tex_id 3332");
    assert_eq!(map_tex.width, 2048);
    assert_eq!(map_tex.height, 2048);
    assert_eq!(map_tex.rgba.len(), 2048 * 2048 * 4);

    // Optional normal/roughness detail map for `3332` (present in raw pipeline output)
    if let Some(norm_tex) = loader.load_4k_normal_map_override(3332) {
        assert_eq!(norm_tex.width, 2048);
        assert_eq!(norm_tex.height, 2048);
    }

    // Character (`hhh_jms.mdl`) primary texture `1239` upscaled from 512x512 -> 2048x2048
    let chr_tex = loader
        .load_4k_chr_texture_override(1239)
        .expect("Expected 4K character texture override for tex_id 1239");
    assert_eq!(chr_tex.width, 2048);
    assert_eq!(chr_tex.height, 2048);

    // Verify direct reading from the modular DEFLATE/ZIP64 archive (`sh2_4k_albedo.zip` or legacy `sh2_4k_textures.zip`)
    let zip_path = if pack_dir.is_file() {
        pack_dir.clone()
    } else if pack_dir.join("sh2_4k_albedo.zip").is_file() {
        pack_dir.join("sh2_4k_albedo.zip")
    } else {
        pack_dir.join("sh2_4k_textures.zip")
    };
    if zip_path.is_file() {
        let zip_loader =
            TextureLoader::with_4k_dir(&resolver.data_dir, None::<&Path>, Some(&zip_path));
        let zip_map_tex = zip_loader
            .load_4k_map_texture_override(1850)
            .expect("Expected 4K map texture 1850 from 4K albedo zip");
        assert_eq!(zip_map_tex.width, 2048);
        assert_eq!(zip_map_tex.height, 2048);

        let zip_chr_tex = zip_loader
            .load_4k_chr_texture_override(1260)
            .expect("Expected 4K character texture 1260 (Angela) from 4K albedo zip");
        assert_eq!(zip_chr_tex.width, 2048);
        assert_eq!(zip_chr_tex.height, 2048);
    }

    // Verify full `load_map_with_hd_overrides` on Restroom (`bg/er/er01.map`) resolves 2048x2048 4K textures from `mods/`
    if resolver.data_dir.is_dir() {
        let auto_loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
        assert!(
            auto_loader.ai_4k_dir().is_some(),
            "Expected TextureLoader::new to auto-resolve mods/sh2_4k_textures"
        );
        if let (Some(sobel), Some(neural)) = (
            auto_loader.load_4k_normal_map_for_mode(3332, false),
            auto_loader.load_4k_normal_map_for_mode(3332, true),
        ) {
            assert_eq!((sobel.width, sobel.height), (2048, 2048));
            assert_eq!((neural.width, neural.height), (2048, 2048));
            if resolver.resolve_4k_neural_pbr_pack_dir().is_some() {
                assert_ne!(
                    sobel.rgba, neural.rgba,
                    "Neural PBR pack must resolve distinct normal+roughness bytes from Sobel pack"
                );
            }
        }
        let er01_map = auto_loader
            .load_map_with_hd_overrides("bg/er/er01.map", "er01")
            .expect("Should load er01.map with 4K overrides");
        let tex_3332 = er01_map
            .textures
            .get(&3332)
            .expect("er01.map should contain texture 3332");
        assert_eq!((tex_3332.width, tex_3332.height), (2048, 2048));
    }
}

#[test]
fn load_map_for_enhancement_toggles_vanilla_vs_sh2e_geometry() {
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
    let vanilla = loader
        .load_map_for_enhancement("bg/ob/ob01.map", "ob01", false, false)
        .expect("load vanilla ob01.map");
    let sh2ee = loader
        .load_map_for_enhancement("bg/ob/ob01.map", "ob01", true, false)
        .expect("load sh2e ob01.map");

    assert_eq!(vanilla.materials.len(), 27);
    assert_eq!(sh2ee.materials.len(), 31);
}

#[test]
fn normalize_4k_relative_key_maps_effects_pic_and_menu_uniformly() {
    assert_eq!(
        TextureLoader::normalize_4k_relative_key("data/etc/effect/footmark.tbn2"),
        "effect/footmark"
    );
    assert_eq!(
        TextureLoader::normalize_4k_relative_key("sh2e/effect/footmark.tbn2"),
        "effect/footmark"
    );
    assert_eq!(
        TextureLoader::normalize_4k_relative_key("pic/effect/playable0.tbn2"),
        "effect/playable0"
    );
    assert_eq!(
        TextureLoader::normalize_4k_relative_key("pic/etc/start00.tex"),
        "pic/etc/start00"
    );
    assert_eq!(
        TextureLoader::normalize_4k_relative_key("menu/mc/savebg.tbn2"),
        "menu/mc/savebg"
    );
}

#[test]
fn load_texture_for_quality_isolates_vanilla_sh2ee_and_4k_tiers() {
    let resolver = crate::AssetPathResolver::resolve();
    if !resolver.data_dir.join("etc/effect/footmark.tbn2").is_file() {
        return;
    }
    let Some(sh2e_dir) = resolver.sh2e_dir.as_deref() else {
        return;
    };
    let loader = TextureLoader::new(&resolver.data_dir, Some(sh2e_dir));

    // 1. Strict 1:1 Vanilla PS2/PC (`OriginalPs2`): loads data/etc/effect/footmark.tbn2 (64x64)
    let van = loader
        .load_texture_for_quality("etc/effect/footmark.tbn2", false, false)
        .expect("vanilla footmark.tbn2");
    assert_eq!((van.width, van.height), (64, 64));

    // 2. SH2:EE HD (`Sh2eeHd`): loads sh2e/effect/footmark.tbn2 (256x256)
    if sh2e_dir.join("effect/footmark.tbn2").is_file() {
        let hd = loader
            .load_texture_for_quality("effect/footmark.tbn2", true, false)
            .expect("sh2e footmark.tbn2");
        assert_eq!((hd.width, hd.height), (256, 256));
    }

    // 3. 4K AI Master (`Ai4kMaster`): loads mods/sh2_4k_textures/effect/footmark.dds (1024x1024)
    if loader
        .load_4k_relative_texture_override("effect/footmark.tbn2")
        .is_some()
    {
        let ai4k = loader
            .load_texture_for_quality("etc/effect/footmark.tbn2", true, true)
            .expect("4K AI footmark.dds");
        assert_eq!((ai4k.width, ai4k.height), (1024, 1024));
    }

    // 4. Cutaway `pic/out/p_incar.tex` preserves original 512x512 UV dimensions across all tiers
    if resolver.data_dir.join("pic/out/p_incar.tex").is_file() {
        let cut_van = loader
            .load_cutaway_texture_for_quality("out_p_incar", false, false)
            .expect("vanilla cutaway");
        assert_eq!(
            (cut_van.original_width, cut_van.original_height),
            (512, 512)
        );
        assert_eq!((cut_van.texture.width, cut_van.texture.height), (512, 512));

        let cut_4k = loader
            .load_cutaway_texture_for_quality("out_p_incar", true, true)
            .expect("4K cutaway");
        assert_eq!((cut_4k.original_width, cut_4k.original_height), (512, 512));
        assert!(cut_4k.texture.width >= 2048);
    }
}

#[test]
fn test_load_4k_named_override_from_dir() {
    let tmp = std::env::temp_dir().join(format!(
        "sh2_114_named_override_{}_{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join("ps2/etc")).unwrap();

    let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([10, 20, 30, 255]));
    let png_path = tmp.join("ps2/etc/start00.png");
    img.save(&png_path).unwrap();

    let loader = TextureLoader::with_4k_dir(&tmp, None::<&Path>, Some(&tmp));
    let decoded = loader
        .load_4k_named_override("ps2", "etc/start00.tex")
        .expect("Expected load_4k_named_override to resolve ps2/etc/start00.png");
    assert_eq!((decoded.width, decoded.height), (4, 4));
    assert!(loader
        .load_4k_named_override("ps2", "etc/missing")
        .is_none());

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn load_blood_texture_decodes_retail_bloodtex0() {
    let resolver = crate::AssetPathResolver::resolve();
    if !resolver
        .data_dir
        .join("pic/effect/bloodtex0.tbn2")
        .is_file()
    {
        return;
    }
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let decoded = loader
        .load_blood_texture(false, false)
        .expect("decode vanilla bloodtex0.tbn2");
    assert_eq!((decoded.width, decoded.height), (512, 512));
    assert_eq!(decoded.rgba.len(), 512 * 512 * 4);

    // Verify non-zero alpha exists in:
    // 1. Top-left splatter/pool quadrant (0..256, 0..256)
    // 2. Bottom-left footprint quadrant (0..128, 384..512)
    // 3. Bottom-right spray puff quadrant (256..512, 256..512)
    let has_alpha_in_rect = |x0: usize, y0: usize, x1: usize, y1: usize| -> bool {
        (y0..y1).any(|y| {
            (x0..x1).any(|x| {
                let a = decoded.rgba[(y * 512 + x) * 4 + 3];
                a > 128
            })
        })
    };
    assert!(has_alpha_in_rect(0, 0, 256, 256));
    assert!(has_alpha_in_rect(0, 384, 128, 512));
    assert!(has_alpha_in_rect(256, 256, 512, 512));
}

#[test]
fn test_sanitize_4k_cutout_alpha_removes_circular_wrap_bleed_and_preserves_opaque() {
    // 2x2 vanilla cutout: left column alpha=0, right column alpha=255.
    let vanilla = vec![
        10, 20, 10, 0, 30, 80, 30, 255, // row 0
        10, 20, 10, 0, 30, 80, 30, 255, // row 1
    ];
    // 4x4 upscaled with circular-wrap bleed on left column (alpha=59)
    let mut upscaled = vec![0u8; 4 * 4 * 4];
    for y in 0..4 {
        for x in 0..4 {
            let ofs = (y * 4 + x) * 4;
            upscaled[ofs] = 30;
            upscaled[ofs + 1] = 80;
            upscaled[ofs + 2] = 30;
            upscaled[ofs + 3] = if x == 0 { 59 } else { 255 };
        }
    }
    TextureLoader::sanitize_4k_cutout_alpha_against_vanilla(&mut upscaled, 4, 4, &vanilla, 2, 2);
    for y in 0..4 {
        // Leftmost column (maps solely to vanilla x=0 where alpha=0) must be zeroed.
        assert_eq!(upscaled[(y * 4) * 4 + 3], 0);
        // Rightmost column (maps to vanilla x=1 where alpha=255) must be preserved.
        assert_eq!(upscaled[(y * 4 + 3) * 4 + 3], 255);
    }

    // Opaque vanilla texture (no alpha < 4) must leave upscaled alpha untouched.
    let opaque_van = vec![255u8; 2 * 2 * 4];
    let mut opaque_up = vec![128u8; 4 * 4 * 4];
    TextureLoader::sanitize_4k_cutout_alpha_against_vanilla(
        &mut opaque_up,
        4,
        4,
        &opaque_van,
        2,
        2,
    );
    assert!(opaque_up.iter().all(|&b| b == 128));
}

#[test]
fn test_sanitize_4k_cutout_alpha_strips_zero_gutter_atlas_seam_bleed() {
    // Simulates `ob.map` `tid=4656` zero-gutter atlas seam:
    // vanilla row y=0 is fully transparent (pine bough margin, alpha=0),
    // vanilla row y=1 is opaque neon-green (#00FF00, alpha=255).
    let vanilla = vec![
        0, 0, 0, 0, 0, 0, 0, 0, // row y=0: transparent
        0, 255, 0, 255, 0, 255, 0, 255, // row y=1: opaque neon green
    ];
    // 4x upscaled (8x8): AI upscaler smeared alpha=26 into y=2 and alpha=92 into y=3
    // (matching `4656.dds` y=1406..1407 inside vanilla row y=351).
    let mut upscaled = vec![0u8; 8 * 8 * 4];
    for y in 0..8 {
        let a = match y {
            0 | 1 => 0,
            2 => 26,
            3 => 92,
            4 => 163,
            5 => 228,
            _ => 255,
        };
        for x in 0..8 {
            let ofs = (y * 8 + x) * 4;
            upscaled[ofs] = 0;
            upscaled[ofs + 1] = 250;
            upscaled[ofs + 2] = 8;
            upscaled[ofs + 3] = a;
        }
    }
    TextureLoader::sanitize_4k_cutout_alpha_against_vanilla(&mut upscaled, 8, 8, &vanilla, 2, 2);
    // Every upscaled row belonging to vanilla y=0 (rows 0..4) must be strictly alpha == 0.
    for y in 0..4 {
        for x in 0..8 {
            assert_eq!(
                upscaled[(y * 8 + x) * 4 + 3],
                0,
                "upscaled row {y} inside transparent vanilla row 0 must have alpha=0"
            );
        }
    }
    // Upscaled rows belonging to vanilla y=1 (rows 4..8) retain their alpha.
    for y in 4..8 {
        assert!(upscaled[(y * 8) * 4 + 3] > 0);
    }
}

#[test]
fn test_mipmap_zero_alpha_texels_do_not_darken_cutout_rgb() {
    // 2x2 texture: 1 opaque green texel + 3 transparent black texels.
    let rgba = vec![
        80, 140, 60, 255, // opaque green
        0, 0, 0, 0, // transparent black
        0, 0, 0, 0, // transparent black
        0, 0, 0, 0, // transparent black
    ];
    let chain = generate_mipmap_chain_rgba(rgba, 2, 2);
    assert_eq!(chain.len(), 2);
    let (_, _, ref mip1) = chain[1];
    assert_eq!(mip1[0], 80);
    assert_eq!(mip1[1], 140);
    assert_eq!(mip1[2], 60);
}

#[test]
fn test_merge_shared_area_textures_merges_only_referenced_material_tids() {
    let resolver = crate::AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ob/ob01.map").is_file()
        || !resolver.data_dir.join("bg/ob/ob.map").is_file()
    {
        return;
    }
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let ob01 = loader
        .load_vanilla_map("bg/ob/ob01.map", "ob01")
        .expect("load vanilla ob01.map");
    let referenced: std::collections::HashSet<u32> = ob01
        .materials
        .iter()
        .map(|m| u32::from(m.texture_id))
        .filter(|&tid| tid != 0)
        .collect();
    // Every referenced material texture must be present (including shared `ob.map` textures).
    for &tid in &referenced {
        assert!(
            ob01.textures.contains_key(&tid),
            "Expected referenced tid={tid} to be present in ob01.map after shared bank merge"
        );
    }
    // Unreferenced shared-bank textures from `ob.map` must NOT be merged into `ob01.map`.
    let raw_ob01 = crate::formats::map::parse_map(
        &fs::read(resolver.data_dir.join("bg/ob/ob01.map")).unwrap(),
        "ob01",
    )
    .unwrap();
    let raw_ob_shared = crate::formats::map::parse_map_textures_only(
        &fs::read(resolver.data_dir.join("bg/ob/ob.map")).unwrap(),
        None,
    )
    .unwrap();
    let unreferenced_shared: Vec<u32> = raw_ob_shared
        .keys()
        .copied()
        .filter(|tid| !referenced.contains(tid) && !raw_ob01.textures.contains_key(tid))
        .collect();
    for tid in unreferenced_shared {
        assert!(
            !ob01.textures.contains_key(&tid),
            "Unreferenced shared texture tid={tid} should not be merged into ob01.map"
        );
    }
}

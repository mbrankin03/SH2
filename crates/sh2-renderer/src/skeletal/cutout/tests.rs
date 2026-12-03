use super::*;

#[test]
fn dilate_transparent_border_rgb_fills_black_zero_alpha_gutter_without_altering_alpha() {
    // 3x1 strip: [blonde hair (120, 96, 64, 255), black cutout (0, 0, 0, 0), black cutout (0, 0, 0, 0)]
    let mut rgba = vec![
        120, 96, 64, 255, // x = 0 (hair)
        0, 0, 0, 0, // x = 1 (1-texel gutter)
        0, 0, 0, 0, // x = 2 (2-texel gutter)
    ];
    dilate_transparent_border_rgb(3, 1, &mut rgba, 2);

    // Pixel 0 unchanged
    assert_eq!(&rgba[0..4], &[120, 96, 64, 255]);
    // Pixels 1 & 2 inherit hair RGB while keeping alpha == 0
    assert_eq!(&rgba[4..8], &[120, 96, 64, 0]);
    assert_eq!(&rgba[8..12], &[120, 96, 64, 0]);
}

#[test]
fn refine_4k_chr_texture_transfers_sh2e_pink_tips_and_cleans_cutout_gutter() {
    // 2x1 vanilla: [blonde tip (168, 148, 110, 255), black cutout gutter (0, 0, 0, 0)]
    let van = vec![168, 148, 110, 255, 0, 0, 0, 0];
    // 2x1 SH2:EE: [pink-dyed tip (168, 108, 94, 255), black cutout gutter (0, 0, 0, 0)]
    let sh2e = vec![168, 108, 94, 255, 0, 0, 0, 0];
    // 4x1 4K upscaled from vanilla with dark gutter bleed on pixel 1 (`alpha = 140`, darkened RGB)
    let mut dst_4k = vec![
        170, 150, 112, 255, // interior strand
        60, 50, 35, 140, // upscaler gutter-bled fringe
        0, 0, 0, 0, // cutout
        0, 0, 0, 0, // cutout
    ];

    refine_4k_chr_texture_from_sources(
        2,
        1,
        &van,
        Some((2, 1, sh2e.as_slice())),
        4,
        1,
        &mut dst_4k,
    );

    // Interior pixel gains SH2:EE's rose-pink ratio (`R` stays ~170, `G` drops ~110)
    assert!(dst_4k[0] >= 165);
    assert!(dst_4k[1] <= 115);
    assert!(
        dst_4k[0] as i32 - dst_4k[1] as i32 >= 50,
        "Expected rose-pink R-G spread >= 50, got {:?}",
        &dst_4k[0..4]
    );
    // Fringe pixel (`sx = 0.25`, `src_a = 191.25 >= 127.5`) is decontaminated from `(60, 50, 35)`
    // up to bright pink-blonde AND its noisy upscaler alpha (`140`) is reconstructed cleanly to `255`!
    assert!(
        dst_4k[4] >= 150,
        "Expected gutter-decontaminated red >= 150, got {:?}",
        &dst_4k[4..8]
    );
    assert_eq!(dst_4k[7], 255);
    // Cutout pixels (`sx = 0.75`, `src_a = 63.75 < 127.5`) remain strictly `alpha == 0` with
    // clean dilated hair RGB instead of black `(0, 0, 0)`.
    assert_eq!(dst_4k[11], 0);
    assert!(dst_4k[8] >= 150);
}

#[test]
fn scaled_border_dilation_passes_scales_proportionally_for_hd_and_4k() {
    assert_eq!(scaled_border_dilation_passes(1024, 512, 1024, 512, 2), 2);
    assert_eq!(scaled_border_dilation_passes(1024, 512, 2048, 1024, 2), 4);
    assert_eq!(scaled_border_dilation_passes(1024, 512, 4096, 2048, 2), 8);
    assert_eq!(scaled_border_dilation_passes(256, 256, 1024, 1024, 2), 8);
    // Extreme 8K/16K custom packs are capped to `MAX_BORDER_DILATION_PASSES` (`24`).
    assert_eq!(
        scaled_border_dilation_passes(256, 256, 8192, 8192, 2),
        MAX_BORDER_DILATION_PASSES
    );
    assert_eq!(
        scaled_border_dilation_passes(256, 256, 16384, 16384, 2),
        MAX_BORDER_DILATION_PASSES
    );
    assert_eq!(scaled_border_dilation_passes(0, 0, 1024, 1024, 2), 2);
    assert_eq!(scaled_border_dilation_passes(256, 256, 1024, 1024, 0), 0);
}

#[test]
fn refine_4k_chr_texture_transfers_sh2e_colors_when_sh2e_resolution_differs_from_vanilla() {
    // 2x1 vanilla: [blonde (168, 148, 110, 255), cutout (0, 0, 0, 0)]
    let van = vec![168, 148, 110, 255, 0, 0, 0, 0];
    // 4x1 SH2:EE (2x wider than vanilla): pink-dyed tips across pixels 0..2, cutout at 2..4
    let sh2e_2x = vec![
        168, 108, 94, 255, // x = 0
        168, 108, 94, 255, // x = 1
        0, 0, 0, 0, // x = 2
        0, 0, 0, 0, // x = 3
    ];
    // 8x1 4K (4x wider than vanilla)
    let mut dst_4k = vec![
        170, 150, 112, 255, // 0
        170, 150, 112, 255, // 1
        170, 150, 112, 240, // 2 (noisy upscaler alpha)
        60, 50, 35, 90, // 3 (darkened upscaler fringe)
        0, 0, 0, 40, // 4 (stray upscaler alpha dot in cutout)
        0, 0, 0, 0, // 5
        0, 0, 0, 0, // 6
        0, 0, 0, 0, // 7
    ];

    refine_4k_chr_texture_from_sources(
        2,
        1,
        &van,
        Some((4, 1, sh2e_2x.as_slice())),
        8,
        1,
        &mut dst_4k,
    );

    // SH2:EE rose-pink tint transferred despite `4x1 != 2x1` resolution mismatch
    assert!(dst_4k[0] >= 165);
    assert!(dst_4k[1] <= 115);
    assert!(dst_4k[0] as i32 - dst_4k[1] as i32 >= 50);
    // Binary silhouette reconstructed cleanly: pixels 0..4 are solid 255, pixels 4..8 are 0
    for i in 0..4 {
        assert_eq!(dst_4k[i * 4 + 3], 255, "pixel {i} should be opaque 255");
    }
    for i in 4..8 {
        assert_eq!(dst_4k[i * 4 + 3], 0, "pixel {i} should be cutout 0");
    }
}

#[test]
fn refine_4k_chr_texture_clamps_stray_upscaler_specks_on_smooth_alpha_textures() {
    // 4x1 smooth-alpha vanilla (`tid = 1247` style): 50% intermediate alpha -> not binary cutout
    let van = vec![
        160, 130, 100, 200, // x = 0 (smooth hair)
        160, 130, 100, 120, // x = 1 (soft fringe)
        0, 0, 0, 0, // x = 2 (transparent background)
        0, 0, 0, 0, // x = 3 (transparent background)
    ];
    // 8x1 4K with intact smooth hair at 0..4 and a hallucinated white speck at pixel 6 (`a = 180`)
    let mut dst_4k = vec![
        160, 130, 100, 205, // 0
        160, 130, 100, 195, // 1
        160, 130, 100, 140, // 2
        160, 130, 100, 95, // 3
        0, 0, 0, 0, // 4
        0, 0, 0, 0, // 5
        255, 255, 255, 180, // 6: hallucinated speck strictly outside vanilla silhouette
        0, 0, 0, 0, // 7
    ];

    refine_4k_chr_texture_from_sources(4, 1, &van, None, 8, 1, &mut dst_4k);

    // Interior smooth alpha preserved bit-identically
    assert_eq!(dst_4k[3], 205);
    assert_eq!(dst_4k[11], 140);
    // Hallucinated background speck strictly outside vanilla silhouette clamped to 0
    assert_eq!(dst_4k[6 * 4 + 3], 0);
}

#[test]
fn refine_4k_chr_texture_preserves_tiny_smooth_eyelash_island_on_mostly_opaque_sheet() {
    // 100x2 sheet (200 texels): 198 opaque skin texels (99%) + 1 smooth-alpha eyelash texel
    // (`a = 128`) + 1 fully transparent texel (`a = 0`). Evaluating mid-alpha relative to
    // non-opaque (`a < 255`) texels yields 50% smooth alpha -> MUST NOT be binarized!
    let mut van = vec![0u8; 200 * 4];
    for i in 0..198 {
        van[i * 4..i * 4 + 4].copy_from_slice(&[200, 165, 145, 255]);
    }
    van[198 * 4..198 * 4 + 4].copy_from_slice(&[40, 30, 25, 128]); // smooth eyelash
    van[199 * 4..199 * 4 + 4].copy_from_slice(&[0, 0, 0, 0]); // transparent gutter

    // 100x2 destination matching vanilla dimensions with smooth alpha `128` at pixel 198
    let mut dst = van.clone();
    refine_4k_chr_texture_from_sources(100, 2, &van, None, 100, 2, &mut dst);

    // Smooth eyelash alpha `128` must remain untouched (NOT binarized to 0 or 255).
    assert_eq!(dst[198 * 4 + 3], 128);
    assert_eq!(dst[199 * 4 + 3], 0);
}

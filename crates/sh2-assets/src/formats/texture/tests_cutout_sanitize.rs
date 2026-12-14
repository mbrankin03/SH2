//! Deterministic and retail-asset unit tests for bilinear vanilla cutout alpha gating
//! (`TextureLoader::sanitize_4k_cutout_alpha_against_vanilla`, `SH2-315`, `SH2-149`).

use super::TextureLoader;
use crate::AssetPathResolver;

#[test]
fn bilinear_cutout_gating_eliminates_4x4_stair_stepping_on_diagonal_and_isolated_texels() {
    // 2x2 vanilla binary cutout with a diagonal/concave corner:
    //   (0,0): a=0    (1,0): a=255
    //   (0,1): a=255  (1,1): a=255
    let vanilla = vec![
        0, 0, 0, 0, 80, 120, 40, 255, // row 0
        80, 120, 40, 255, 80, 120, 40, 255, // row 1
    ];
    // 4x upscaled (8x8) with uniform opaque alpha=255 everywhere before gating.
    let mut upscaled = [80u8, 120, 40, 255].repeat(8 * 8);
    TextureLoader::sanitize_4k_cutout_alpha_against_vanilla(&mut upscaled, 8, 8, &vanilla, 2, 2);

    // Outer transparent corner (0,0) has bilinear presence 0.0 < 0.5 -> zeroed.
    assert_eq!(upscaled[3], 0);
    // Inner diagonal sub-texel (3,3) inside vanilla (0,0) has fx=0.375, fy=0.375:
    // presence = 1 - 0.625^2 = 0.609375 >= 0.5 -> preserved (eliminates 4x4 square notch!).
    assert_eq!(
        upscaled[(3 * 8 + 3) * 4 + 3],
        255,
        "diagonal inner corner (3,3) must follow smooth bilinear contour instead of 4x4 stair-step"
    );

    // Convex isolated 1-texel opaque dot surrounded by transparent texels (3x3 vanilla -> 12x12 up):
    let mut dot_van = vec![0u8; 3 * 3 * 4];
    // Center texel (x=1, y=1) -> flat index 4.
    dot_van[4 * 4 + 3] = 255;
    let mut dot_up = [120u8, 100, 50, 255].repeat(12 * 12);
    TextureLoader::sanitize_4k_cutout_alpha_against_vanilla(&mut dot_up, 12, 12, &dot_van, 3, 3);

    // Center 4x4 block is rows 4..8, cols 4..8.
    // The 4 outer corners of that 4x4 block have presence = 0.625 * 0.625 = 0.390625 < 0.5 -> chamfered!
    for (x, y) in [(4, 4), (7, 4), (4, 7), (7, 7)] {
        assert_eq!(
            dot_up[(y * 12 + x) * 4 + 3],
            0,
            "isolated dot corner ({x},{y}) must chamfer instead of forming a 4x4 square"
        );
    }
    // The 12 interior/edge sub-texels have presence >= 0.546875 -> preserved so small leaves never vanish.
    let kept_in_center = (4..8)
        .flat_map(|y| (4..8).map(move |x| (x, y)))
        .filter(|&(x, y)| dot_up[(y * 12 + x) * 4 + 3] == 255)
        .count();
    assert_eq!(kept_in_center, 12);
}

#[test]
fn bilinear_cutout_gating_preserves_semi_transparent_vanilla_regions() {
    // 2x2 vanilla texture with cutout (a=0) on left column and intentional semi-transparent
    // grime/glass (a=64) on right column. Binary presence (a > 0) keeps the right column intact.
    let vanilla = vec![
        0, 0, 0, 0, 200, 200, 200, 64, // row 0
        0, 0, 0, 0, 200, 200, 200, 64, // row 1
    ];
    let mut upscaled = [200u8, 200, 200, 64].repeat(8 * 8);
    TextureLoader::sanitize_4k_cutout_alpha_against_vanilla(&mut upscaled, 8, 8, &vanilla, 2, 2);

    for y in 0..8 {
        for x in 0..4 {
            assert_eq!(upscaled[(y * 8 + x) * 4 + 3], 0);
        }
        for x in 4..8 {
            assert_eq!(upscaled[(y * 8 + x) * 4 + 3], 64);
        }
    }
}

#[test]
fn bilinear_cutout_gating_handles_boundary_dimensions_identity_and_non_integer_scales() {
    // 1. Zero dimensions, undersized slices, and overflow dimensions must be safe no-ops.
    let mut buf = vec![42u8; 16];
    let van_2x2 = vec![0u8; 16];
    TextureLoader::sanitize_4k_cutout_alpha_against_vanilla(&mut buf, 0, 2, &van_2x2, 2, 2);
    TextureLoader::sanitize_4k_cutout_alpha_against_vanilla(&mut buf, 2, 2, &van_2x2, 0, 2);
    TextureLoader::sanitize_4k_cutout_alpha_against_vanilla(&mut buf, 4, 4, &van_2x2, 2, 2);
    TextureLoader::sanitize_4k_cutout_alpha_against_vanilla(
        &mut buf,
        usize::MAX,
        2,
        &van_2x2,
        2,
        2,
    );
    assert!(buf.iter().all(|&b| b == 42));

    // 2. 1x1 vanilla transparent cutout (`max_vx = 0.0`, `max_vy = 0.0`) zeroes entire 4x4 target.
    let van_1x1_zero = [0u8, 0, 0, 0];
    let mut up_4x4 = [90u8, 120, 60, 200].repeat(4 * 4);
    TextureLoader::sanitize_4k_cutout_alpha_against_vanilla(&mut up_4x4, 4, 4, &van_1x1_zero, 1, 1);
    assert!(up_4x4.as_chunks::<4>().0.iter().all(|px| px[3] == 0));

    // 3. 1:1 identity scaling (`up_w == van_w && up_h == van_h`): exact per-texel binary mask.
    let van_id = vec![
        10, 20, 30, 0, 10, 20, 30, 255, // row 0
        10, 20, 30, 255, 10, 20, 30, 0, // row 1
    ];
    let mut up_id = [10u8, 20, 30, 180].repeat(2 * 2);
    TextureLoader::sanitize_4k_cutout_alpha_against_vanilla(&mut up_id, 2, 2, &van_id, 2, 2);
    assert_eq!([up_id[3], up_id[7], up_id[11], up_id[15]], [0, 180, 180, 0]);

    // 4. Non-integer scale ratio (`2x2` -> `3x3`): left col transparent, right col opaque.
    //    For x=0: fx = 0.5*(2/3)-0.5 = -1/6 -> clamped 0.0 -> presence 0.0 (< 0.5 -> zeroed).
    //    For x=1: fx = 1.5*(2/3)-0.5 = 0.5  -> presence 0.5 (>= 0.5 -> preserved).
    //    For x=2: fx = 2.5*(2/3)-0.5 = 7/6  -> clamped 1.0 -> presence 1.0 (>= 0.5 -> preserved).
    let van_cols = vec![
        0, 0, 0, 0, 50, 100, 50, 255, // row 0
        0, 0, 0, 0, 50, 100, 50, 255, // row 1
    ];
    let mut up_3x3 = [50u8, 100, 50, 255].repeat(3 * 3);
    TextureLoader::sanitize_4k_cutout_alpha_against_vanilla(&mut up_3x3, 3, 3, &van_cols, 2, 2);
    for y in 0..3 {
        assert_eq!(up_3x3[(y * 3) * 4 + 3], 0);
        assert_eq!(up_3x3[(y * 3 + 1) * 4 + 3], 255);
        assert_eq!(up_3x3[(y * 3 + 2) * 4 + 3], 255);
    }
}

#[test]
fn retail_ca11_2391_and_ob01_4656_bilinear_cutout_and_original_ps2_parity() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ca/ca11.map").is_file()
        || !resolver.data_dir.join("bg/ob/ob01.map").is_file()
    {
        return;
    }
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    if loader.load_4k_map_texture_dds(2391).is_none()
        || loader.load_4k_map_texture_dds(4656).is_none()
    {
        return;
    }

    // 1. OriginalPs2 mode must leave `ca11.map` `tid=2391` completely untouched at 1024x512.
    let ca11_ps2 = loader
        .load_map_for_enhancement("bg/ca/ca11.map", "ca11", false, false)
        .expect("load vanilla ca11");
    let van_2391 = ca11_ps2.textures.get(&2391).expect("vanilla ca11 tid=2391");
    assert_eq!((van_2391.width, van_2391.height), (1024, 512));

    // 2. 4K AI Master `ca11.map` `tid=2391` (4096x2048): bilinear gating must eliminate rigid
    //    4x4 block-aligned boundaries (producing partial 4x4 blocks along diagonal leaf silhouettes).
    let ca11_4k = loader
        .load_map_for_enhancement("bg/ca/ca11.map", "ca11", true, true)
        .expect("load 4k ca11");
    let up_2391 = ca11_4k.textures.get(&2391).expect("4k ca11 tid=2391");
    assert_eq!((up_2391.width, up_2391.height), (4096, 2048));
    let up_rgba = up_2391.to_rgba().expect("decode 4k 2391");
    let mut partial_4x4_blocks = 0usize;
    for by in 0..(2048 / 4) {
        for bx in 0..(4096 / 4) {
            let mut non_zero = 0u8;
            for dy in 0..4 {
                let row = (by * 4 + dy) * 4096;
                for dx in 0..4 {
                    if up_rgba[(row + bx * 4 + dx) * 4 + 3] > 0 {
                        non_zero += 1;
                    }
                }
            }
            if non_zero > 0 && non_zero < 16 {
                partial_4x4_blocks += 1;
            }
        }
    }
    assert!(
        partial_4x4_blocks > 10_000,
        "4K ca11 tid=2391 must have smooth sub-block leaf silhouettes (got {partial_4x4_blocks} partial 4x4 blocks)"
    );

    // 3. Regression guard on `ob01.map` `tid=4656` (2048x2048 vs 512x512):
    //    Zero-gutter seam row `y=351 [a=0]` (upscaled rows `1404..1408`) adjacent to
    //    `y=352 [a=255, #00FF00]` must remain strictly `alpha == 0` where vanilla row 351 is 0
    //    and vanilla row 350 is 0 across the horizontal seam.
    let ob01_van = loader
        .load_map_for_enhancement("bg/ob/ob01.map", "ob01", false, false)
        .expect("load vanilla ob01");
    let van_4656_rgba = ob01_van
        .textures
        .get(&4656)
        .expect("vanilla ob01 tid=4656")
        .to_rgba()
        .expect("decode vanilla 4656");
    let ob01_4k = loader
        .load_map_for_enhancement("bg/ob/ob01.map", "ob01", true, true)
        .expect("load 4k ob01");
    let up_4656_rgba = ob01_4k
        .textures
        .get(&4656)
        .expect("4k ob01 tid=4656")
        .to_rgba()
        .expect("decode 4k 4656");
    let mut checked_seam_cols = 0usize;
    for vx in 1..511 {
        let row351_clear = van_4656_rgba[(351 * 512 + vx - 1) * 4 + 3] == 0
            && van_4656_rgba[(351 * 512 + vx) * 4 + 3] == 0
            && van_4656_rgba[(351 * 512 + vx + 1) * 4 + 3] == 0;
        let row352_opaque = van_4656_rgba[(352 * 512 + vx) * 4 + 3] > 0;
        if row351_clear && row352_opaque {
            checked_seam_cols += 1;
            for uy in 1404..1408 {
                for ux in (vx * 4)..((vx + 1) * 4) {
                    assert_eq!(
                        up_4656_rgba[(uy * 2048 + ux) * 4 + 3],
                        0,
                        "ob01 tid=4656 zero-gutter seam leaked at ({ux}, {uy})"
                    );
                }
            }
        }
    }
    assert!(
        checked_seam_cols > 0,
        "expected ob01 tid=4656 row 351/352 zero-gutter seam columns"
    );
}

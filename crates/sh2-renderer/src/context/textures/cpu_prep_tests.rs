use super::*;

#[test]
fn prepare_map_texture_cpu_keeps_native_cutout_at_1_mip_and_caps_4k_at_512() {
    // Native 512x512 cutout atlas: strict 1-mip PS2/PC parity (`MXL = 0`, `Levels = 1`).
    let mut native = vec![255u8; 512 * 512 * 4];
    native[3] = 0; // transparent cutout texel
    let prep_native = prepare_map_texture_cpu(512, 512, &native, false);
    assert!(prep_native.use_bilinear_1x);
    assert_eq!(prep_native.mip_levels.len(), 1);
    assert_eq!(
        (prep_native.mip_levels[0].0, prep_native.mip_levels[0].1),
        (512, 512)
    );

    // 4K 2048x2048 cutout atlas (e.g. `4660.dds` power lines / `4656.dds` pine boughs):
    // capped at `512x512` (2048 -> 1024 -> 512 = 3 levels) with 1x bilinear filtering so
    // thin wires never alias out while zero-gutter 512x512 sub-rect boundaries stay isolated.
    let mut atlas_4k = vec![0u8; 2048 * 2048 * 4];
    for y in 2040..2044 {
        for x in 0..2048 {
            atlas_4k[(y * 2048 + x) * 4 + 3] = 255;
        }
    }
    let prep_4k = prepare_map_texture_cpu(2048, 2048, &atlas_4k, false);
    assert!(prep_4k.use_bilinear_1x);
    assert_eq!(prep_4k.mip_levels.len(), 3);
    assert_eq!(
        (prep_4k.mip_levels[0].0, prep_4k.mip_levels[0].1),
        (2048, 2048)
    );
    assert_eq!(
        (prep_4k.mip_levels[1].0, prep_4k.mip_levels[1].1),
        (1024, 1024)
    );
    assert_eq!(
        (prep_4k.mip_levels[2].0, prep_4k.mip_levels[2].1),
        (512, 512)
    );
    let mip512 = &prep_4k.mip_levels[2].2;
    assert!(
        mip512[(510 * 512 + 256) * 4 + 3] > 200,
        "4-texel wire must survive into 512x512 mip level"
    );
}

#[test]
fn sh2_486_packed_atlas_enhanced_policy_and_vanilla_ps2_parity() {
    // 1. Cutout packed atlas in Enhanced mode keeps the 512 mip floor (zero-gutter foliage
    //    bleed guard, verified on `ca11` `tid=4656`) while enabling 16x aniso (`!use_bilinear_1x`).
    let mut native_cutout = vec![200u8; 512 * 512 * 4];
    native_cutout[3] = 0;
    let prep_512 = prepare_map_texture_cpu_with_policy(
        512,
        512,
        native_cutout.clone(),
        false,
        true,
        MapCutoutMipPolicy::EnhancedCoveragePreserving,
    );
    assert!(!prep_512.use_bilinear_1x);
    assert_eq!(prep_512.mip_levels.len(), 1);
    assert_eq!(
        (prep_512.mip_levels[0].0, prep_512.mip_levels[0].1),
        (512, 512)
    );

    // 2048x2048 cutout packed atlas (`4660.dds` / `4656.dds`) keeps 512 floor + 16x aniso.
    let mut atlas_2k = vec![0u8; 2048 * 2048 * 4];
    for px in atlas_2k.as_chunks_mut::<4>().0.iter_mut().step_by(4) {
        px[0] = 180;
        px[1] = 180;
        px[2] = 180;
        px[3] = 255;
    }
    let prep_2k = prepare_map_texture_cpu_with_policy(
        2048,
        2048,
        atlas_2k,
        false,
        true,
        MapCutoutMipPolicy::EnhancedCoveragePreserving,
    );
    assert!(!prep_2k.use_bilinear_1x);
    let dims: Vec<(u32, u32)> = prep_2k.mip_levels.iter().map(|m| (m.0, m.1)).collect();
    assert_eq!(dims, vec![(2048, 2048), (1024, 1024), (512, 512)]);

    // 2. Opaque packed atlas in Enhanced mode gets full albedo-only mip chain + 16x aniso.
    let opaque_64 = vec![200u8; 64 * 64 * 4];
    let prep_enh_opaque = prepare_map_texture_cpu_with_policy(
        64,
        64,
        opaque_64.clone(),
        false,
        true,
        MapCutoutMipPolicy::EnhancedCoveragePreserving,
    );
    assert!(!prep_enh_opaque.use_bilinear_1x);
    assert_eq!(prep_enh_opaque.mip_levels.len(), 7); // 64 -> 32 -> 16 -> 8 -> 4 -> 2 -> 1

    // 3. Strict VanillaPs2 keeps Levels = 1 + 1x bilinear on BOTH cutout and opaque packed atlases.
    let prep_van_cutout = prepare_map_texture_cpu_with_policy(
        512,
        512,
        native_cutout,
        false,
        true,
        MapCutoutMipPolicy::VanillaPs2,
    );
    assert!(prep_van_cutout.use_bilinear_1x);
    assert_eq!(prep_van_cutout.mip_levels.len(), 1);

    let prep_van_opaque = prepare_map_texture_cpu_with_policy(
        64,
        64,
        opaque_64,
        false,
        true,
        MapCutoutMipPolicy::VanillaPs2,
    );
    assert!(prep_van_opaque.use_bilinear_1x);
    assert_eq!(prep_van_opaque.mip_levels.len(), 1);
}

#[test]
fn sh2_470_wrapping_cutout_enhanced_generates_coverage_preserving_mips_to_4x4() {
    // 256x256 soft-edged chain-link / grate cutout matching `sh2-assets` Castano test semantics
    // so mip1 has continuous intermediate alpha bins for exact coverage preservation.
    let (w, h) = (256u32, 256u32);
    let mut grate = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            grate[i] = 160;
            grate[i + 1] = 155;
            grate[i + 2] = 150;
            let cell_idx = ((y / 2) * 37 + (x / 2) * 53) % 100;
            let is_wire_cell = cell_idx < 70;
            grate[i + 3] = if is_wire_cell && (x % 2 == 0) {
                (160 + (cell_idx % 80)) as u8
            } else {
                0
            };
        }
    }

    let prep_enh = prepare_map_texture_cpu_with_policy(
        w,
        h,
        grate.clone(),
        false,
        false,
        MapCutoutMipPolicy::EnhancedCoveragePreserving,
    );
    assert!(
        !prep_enh.use_bilinear_1x,
        "wrapping enhanced cutout uses 16x aniso"
    );
    let dims: Vec<(u32, u32)> = prep_enh.mip_levels.iter().map(|m| (m.0, m.1)).collect();
    assert_eq!(
        dims,
        vec![
            (256, 256),
            (128, 128),
            (64, 64),
            (32, 32),
            (16, 16),
            (8, 8),
            (4, 4)
        ]
    );
    let cov0 = sh2_assets::formats::texture::compute_alpha_coverage_rgba(
        &prep_enh.mip_levels[0].2,
        sh2_assets::formats::texture::ALPHA_CUTOUT_MIP_REF_THRESHOLD,
    );
    let cov1 = sh2_assets::formats::texture::compute_alpha_coverage_rgba(
        &prep_enh.mip_levels[1].2,
        sh2_assets::formats::texture::ALPHA_CUTOUT_MIP_REF_THRESHOLD,
    );
    assert!(
        (cov1 - cov0).abs() <= 0.05,
        "Castano coverage-preserving mip1 ({cov1}) must match mip0 ({cov0})"
    );

    // BC3 path also generates down to 4x4 with `use_bilinear_1x = false`.
    let prep_bc3 = prepare_map_texture_cpu_with_policy(
        w,
        h,
        grate.clone(),
        true,
        false,
        MapCutoutMipPolicy::EnhancedCoveragePreserving,
    );
    assert!(!prep_bc3.use_bilinear_1x);
    assert_eq!(prep_bc3.compression, TextureCompressionLayout::Bc3);
    assert_eq!(prep_bc3.mip_levels.last().map(|m| (m.0, m.1)), Some((4, 4)));

    // Strict `VanillaPs2` mode keeps `Levels = 1` + `use_bilinear_1x = true` even for wrapping cutouts.
    let prep_vanilla = prepare_map_texture_cpu_with_policy(
        w,
        h,
        grate,
        false,
        false,
        MapCutoutMipPolicy::VanillaPs2,
    );
    assert!(prep_vanilla.use_bilinear_1x);
    assert_eq!(prep_vanilla.mip_levels.len(), 1);
    assert_eq!(
        (prep_vanilla.mip_levels[0].0, prep_vanilla.mip_levels[0].1),
        (256, 256)
    );
}

#[test]
fn sh2_470_wrapping_cutout_edge_dimensions_and_uniform_alpha_never_empty() {
    // `< 4x4` (2x2) wrapping cutout always retains level 0 instead of returning empty `mip_levels`.
    let tiny_2x2 = vec![0u8; 2 * 2 * 4];
    let prep_2x2 = prepare_map_texture_cpu_with_policy(
        2,
        2,
        tiny_2x2,
        false,
        false,
        MapCutoutMipPolicy::EnhancedCoveragePreserving,
    );
    assert_eq!(prep_2x2.mip_levels.len(), 1);
    assert_eq!((prep_2x2.mip_levels[0].0, prep_2x2.mip_levels[0].1), (2, 2));

    // Thin rectangular (`8x2` -> `[(8, 2)]`; `32x8` -> `[(32, 8), (16, 4)]`).
    let mut rect_8x2 = vec![0u8; 8 * 2 * 4];
    rect_8x2[3] = 255;
    let prep_8x2 = prepare_map_texture_cpu_with_policy(
        8,
        2,
        rect_8x2,
        false,
        false,
        MapCutoutMipPolicy::EnhancedCoveragePreserving,
    );
    assert_eq!(
        prep_8x2
            .mip_levels
            .iter()
            .map(|m| (m.0, m.1))
            .collect::<Vec<_>>(),
        vec![(8, 2)]
    );

    let mut rect_32x8 = vec![0u8; 32 * 8 * 4];
    rect_32x8[3] = 255;
    let prep_32x8 = prepare_map_texture_cpu_with_policy(
        32,
        8,
        rect_32x8,
        false,
        false,
        MapCutoutMipPolicy::EnhancedCoveragePreserving,
    );
    assert_eq!(
        prep_32x8
            .mip_levels
            .iter()
            .map(|m| (m.0, m.1))
            .collect::<Vec<_>>(),
        vec![(32, 8), (16, 4)]
    );

    // All-transparent (`mip0_coverage == 0.0`): Castano skipped cleanly, stops at 4x4.
    let all_trans = vec![0u8; 32 * 32 * 4];
    let prep_trans = prepare_map_texture_cpu_with_policy(
        32,
        32,
        all_trans,
        false,
        false,
        MapCutoutMipPolicy::EnhancedCoveragePreserving,
    );
    assert_eq!(
        prep_trans
            .mip_levels
            .iter()
            .map(|m| (m.0, m.1))
            .collect::<Vec<_>>(),
        vec![(32, 32), (16, 16), (8, 8), (4, 4)]
    );

    // All-opaque wrapping texture takes the opaque path down to 1x1.
    let all_opaque = vec![255u8; 16 * 16 * 4];
    let prep_opaque = prepare_map_texture_cpu_with_policy(
        16,
        16,
        all_opaque,
        false,
        false,
        MapCutoutMipPolicy::EnhancedCoveragePreserving,
    );
    assert_eq!(
        prep_opaque.mip_levels.last().map(|m| (m.0, m.1)),
        Some((1, 1))
    );
}

#[test]
fn normal_roughness_mipmap_chain_preserves_unweighted_normals_and_linear_roughness() {
    // 4x4 block mixing a glossy low-roughness tilted normal (`a = 0` clamped to 1) with
    // a matte flat normal (`a = 200`). Alpha-weighted downsampling would ignore the low-`a`
    // normal, and Castano cutout scaling would distort roughness.
    let mut rgba = vec![0u8; 4 * 4 * 4];
    for y in 0..4 {
        for x in 0..4 {
            let i = (y * 4 + x) * 4;
            if x < 2 {
                // Tilted +X normal (~(0.707, 0, 0.707)) with roughness = 0
                rgba[i] = 218;
                rgba[i + 1] = 128;
                rgba[i + 2] = 218;
                rgba[i + 3] = 0;
            } else {
                // Flat normal (0, 0, 1) with roughness = 200
                rgba[i] = 128;
                rgba[i + 1] = 128;
                rgba[i + 2] = 255;
                rgba[i + 3] = 200;
            }
        }
    }

    let chain = generate_normal_roughness_mipmap_chain_rgba(rgba, 4, 4);
    assert_eq!(chain.len(), 3); // 4x4 -> 2x2 -> 1x1
                                // Level 0 clamps alpha == 0 to 1 so BC3 never discards RGB
    assert_eq!(chain[0].2[3], 1);
    // 1x1 mip averages the two halves unweighted by alpha: nx > 0.3, roughness ~ 100
    let p = &chain[2].2;
    assert!(
        p[0] > 160,
        "low-roughness tilted normal must contribute equally to mip RGB, got nx={}",
        p[0]
    );
    assert!(
        (95..=106).contains(&p[3]),
        "roughness must average linearly (~100), got {}",
        p[3]
    );
    // Unit-length check on decoded normal vector
    let nx = p[0] as f32 / 127.5 - 1.0;
    let ny = p[1] as f32 / 127.5 - 1.0;
    let nz = p[2] as f32 / 127.5 - 1.0;
    let len = (nx * nx + ny * ny + nz * nz).sqrt();
    assert!(
        (len - 1.0).abs() < 0.03,
        "mipmapped normal must be re-normalized, got len={len}"
    );
}

use super::*;

#[test]
fn tier1_multi_mip_bc7_passes_through_without_cpu_decode() {
    let mip0 = vec![0xAAu8; 4 * 4 * 16];
    let mip1 = vec![0xBBu8; 2 * 2 * 16];
    let mip2 = vec![0xCCu8; 16];
    let dds = PrecompressedDds {
        width: 16,
        height: 16,
        format: DdsBcFormat::Bc7,
        mip_levels: vec![
            (16, 16, mip0.clone()),
            (8, 8, mip1.clone()),
            (4, 4, mip2.clone()),
        ],
    };
    let prepared = prepare_precompressed_dds_cpu(dds, false, true).expect("BC7 fast path");
    assert_eq!(prepared.format, wgpu::TextureFormat::Bc7RgbaUnorm);
    assert_eq!(prepared.mip_levels.len(), 3);
    assert_eq!(prepared.mip_levels[0].2, mip0);
    assert_eq!(prepared.mip_levels[1].2, mip1);
    assert_eq!(prepared.mip_levels[2].2, mip2);
}

#[test]
fn tier2_single_mip_bc3_preserves_exact_level0_bytes() {
    let rgba = [128u8, 128, 255, 200].repeat(16 * 16);
    let bc3 = encode_dxt_rgba(&rgba, 16, 16, 5);
    let dds = PrecompressedDds {
        width: 16,
        height: 16,
        format: DdsBcFormat::Bc3,
        mip_levels: vec![(16, 16, bc3.clone())],
    };
    let prepared = prepare_precompressed_dds_cpu(dds, true, true).expect("BC3 level-0 passthrough");
    assert_eq!(prepared.format, wgpu::TextureFormat::Bc3RgbaUnorm);
    assert_eq!(prepared.mip_levels.len(), 3); // 16x16, 8x8, 4x4
    assert_eq!(
        prepared.mip_levels[0].2, bc3,
        "Level 0 BC3 bytes must pass through untouched without CPU re-encoding"
    );
}

#[test]
fn empty_mip_levels_returns_none_without_panicking() {
    let dds = PrecompressedDds {
        width: 16,
        height: 16,
        format: DdsBcFormat::Bc7,
        mip_levels: Vec::new(),
    };
    assert!(prepare_precompressed_dds_cpu(dds, false, true).is_none());
}

#[test]
fn precompressed_dds_falls_back_to_rgba_when_bc_unsupported() {
    let rgba = [200u8, 100, 50, 255].repeat(16 * 16);
    let bc1 = encode_dxt_rgba(&rgba, 16, 16, 1);
    let dds = PrecompressedDds {
        width: 16,
        height: 16,
        format: DdsBcFormat::Bc1,
        mip_levels: vec![(16, 16, bc1)],
    };
    let prepared =
        prepare_precompressed_dds_cpu(dds, false, false).expect("RGBA fallback when !supports_bc");
    assert_eq!(prepared.format, wgpu::TextureFormat::Rgba8Unorm);
    assert_eq!(prepared.compression, TextureCompressionLayout::Uncompressed);
}

#[test]
fn precompressed_dds_2k_rgba8_fallback_caps_resolution_to_1024_when_bc_unsupported() {
    // 2048x2048 BC1 surface on an ASTC-only GPU (`supports_bc == false`) must box-filter
    // down to 1024x1024 before mip generation to avoid 4x–8x RGBA8 VRAM OOM spikes.
    let bc1_2k = vec![0xFFu8; (2048 / 4) * (2048 / 4) * 8];
    let dds = PrecompressedDds {
        width: 2048,
        height: 2048,
        format: DdsBcFormat::Bc1,
        mip_levels: vec![(2048, 2048, bc1_2k)],
    };
    let prepared = prepare_precompressed_dds_cpu(dds, false, false)
        .expect("capped RGBA8 fallback when !supports_bc");
    assert_eq!(prepared.format, wgpu::TextureFormat::Rgba8Unorm);
    assert_eq!(prepared.compression, TextureCompressionLayout::Uncompressed);
    assert_eq!(prepared.width, RGBA8_FALLBACK_MAX_DIM);
    assert_eq!(prepared.height, RGBA8_FALLBACK_MAX_DIM);
    assert_eq!(
        (prepared.mip_levels[0].0, prepared.mip_levels[0].1),
        (RGBA8_FALLBACK_MAX_DIM, RGBA8_FALLBACK_MAX_DIM)
    );
}

#[test]
fn map_texture_cutout_preserves_bilinear_1x_and_native_single_mip() {
    let mut rgba = [120u8, 180, 90, 255].repeat(16 * 16);
    rgba[3] = 0; // cutout transparent pixel
    let bc3 = encode_dxt_rgba(&rgba, 16, 16, 5);
    let map_tex = MapTexture {
        id: 4656,
        width: 16,
        height: 16,
        kind: MapTexture::KIND_DXT5,
        data: bc3.clone(),
    };
    let prepared = prepare_map_texture_from_map_tex(map_tex, true).expect("BC3 native cutout");
    assert!(prepared.use_bilinear_1x);
    assert_eq!(prepared.mip_levels.len(), 1);
    assert_eq!(prepared.mip_levels[0].2, bc3);
}

#[test]
fn sh2_470_dxt5_wrapping_cutout_respects_policy_and_isolates_packed_atlas() {
    // Soft-edged chain-link / grate cutout matching `sh2-assets` Castano test semantics so mip1
    // has intermediate alpha bins and coverage preservation is measurable after BC3 re-encoding.
    let mut rgba = vec![0u8; 64 * 64 * 4];
    for y in 0..64 {
        for x in 0..64 {
            let i = (y * 64 + x) * 4;
            rgba[i] = 170;
            rgba[i + 1] = 170;
            rgba[i + 2] = 170;
            let cell_idx = ((y / 2) * 37 + (x / 2) * 53) % 100;
            let is_wire_cell = cell_idx < 70;
            rgba[i + 3] = if is_wire_cell && (x % 2 == 0) {
                (160 + (cell_idx % 80)) as u8
            } else {
                0
            };
        }
    }
    let bc3 = encode_dxt_rgba(&rgba, 64, 64, 5);
    let make_tex = || MapTexture {
        id: 4700,
        width: 64,
        height: 64,
        kind: MapTexture::KIND_DXT5,
        data: bc3.clone(),
    };

    let enh_wrap = prepare_map_texture_from_map_tex_with_policy(
        make_tex(),
        true,
        false,
        MapCutoutMipPolicy::EnhancedCoveragePreserving,
    )
    .expect("enhanced wrapping BC3 cutout");
    assert!(!enh_wrap.use_bilinear_1x);
    assert_eq!(enh_wrap.mip_levels.len(), 5); // 64 -> 32 -> 16 -> 8 -> 4
    assert_eq!(enh_wrap.mip_levels[0].2, bc3);
    // Decode mip 0 and mip 1 from BC3 blocks to prove Castano coverage survives BC3 re-encoding.
    let dec0 = decode_dxt(&enh_wrap.mip_levels[0].2, 64, 64, 5).expect("decode mip0 bc3");
    let dec1 = decode_dxt(&enh_wrap.mip_levels[1].2, 32, 32, 5).expect("decode mip1 bc3");
    let cov0 = sh2_assets::formats::texture::compute_alpha_coverage_rgba(
        &dec0,
        sh2_assets::formats::texture::ALPHA_CUTOUT_MIP_REF_THRESHOLD,
    );
    let cov1 = sh2_assets::formats::texture::compute_alpha_coverage_rgba(
        &dec1,
        sh2_assets::formats::texture::ALPHA_CUTOUT_MIP_REF_THRESHOLD,
    );
    assert!(
        (cov1 - cov0).abs() <= 0.08,
        "BC3 mip1 coverage ({cov1}) must preserve mip0 coverage ({cov0})"
    );

    let enh_atlas = prepare_map_texture_from_map_tex_with_policy(
        make_tex(),
        true,
        true,
        MapCutoutMipPolicy::EnhancedCoveragePreserving,
    )
    .expect("cutout packed atlas keeps 512 floor + 16x aniso");
    assert!(!enh_atlas.use_bilinear_1x);
    assert_eq!(enh_atlas.mip_levels.len(), 1);

    let vanilla_atlas = prepare_map_texture_from_map_tex_with_policy(
        make_tex(),
        true,
        true,
        MapCutoutMipPolicy::VanillaPs2,
    )
    .expect("vanilla packed atlas stays single mip + 1x bilinear");
    assert!(vanilla_atlas.use_bilinear_1x);
    assert_eq!(vanilla_atlas.mip_levels.len(), 1);

    let vanilla_wrap = prepare_map_texture_from_map_tex_with_policy(
        make_tex(),
        true,
        false,
        MapCutoutMipPolicy::VanillaPs2,
    )
    .expect("vanilla wrapping cutout stays single mip");
    assert!(vanilla_wrap.use_bilinear_1x);
    assert_eq!(vanilla_wrap.mip_levels.len(), 1);

    // Opaque BC1 packed atlas: Enhanced gets full albedo mips + 16x aniso; VanillaPs2 keeps 1 mip + 1x bilinear.
    let opaque_rgba = [180u8, 170, 160, 255].repeat(64 * 64);
    let bc1 = encode_dxt_rgba(&opaque_rgba, 64, 64, 1);
    let make_bc1 = || MapTexture {
        id: 4702,
        width: 64,
        height: 64,
        kind: MapTexture::KIND_DXT1,
        data: bc1.clone(),
    };
    let enh_bc1_atlas = prepare_map_texture_from_map_tex_with_policy(
        make_bc1(),
        true,
        true,
        MapCutoutMipPolicy::EnhancedCoveragePreserving,
    )
    .expect("enhanced opaque BC1 packed atlas gets full albedo mips");
    assert!(!enh_bc1_atlas.use_bilinear_1x);
    assert_eq!(enh_bc1_atlas.mip_levels.len(), 5); // 64 -> 32 -> 16 -> 8 -> 4

    let van_bc1_atlas = prepare_map_texture_from_map_tex_with_policy(
        make_bc1(),
        true,
        true,
        MapCutoutMipPolicy::VanillaPs2,
    )
    .expect("vanilla opaque BC1 packed atlas stays 1 mip + 1x bilinear");
    assert!(van_bc1_atlas.use_bilinear_1x);
    assert_eq!(van_bc1_atlas.mip_levels.len(), 1);

    // SH2:EE DXT4 grimy-glass alpha stores roughness (not cutout opacity) and must never be
    // forced into the single-mip cutout cap when wrapping in VanillaPs2 mode.
    let dxt4_wrap = prepare_map_texture_from_map_tex_with_policy(
        MapTexture {
            id: 4701,
            width: 64,
            height: 64,
            kind: MapTexture::KIND_DXT4,
            data: bc3,
        },
        true,
        false,
        MapCutoutMipPolicy::VanillaPs2,
    )
    .expect("DXT4 wrapping glass skips cutout cap");
    assert!(!dxt4_wrap.use_bilinear_1x);
    assert_eq!(dxt4_wrap.mip_levels.len(), 5);
}

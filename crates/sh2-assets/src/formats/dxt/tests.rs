use super::*;

#[test]
fn test_bc3_dxt5_c0_le_c1_uses_four_color_interpolation_and_dilates_cutout_rgb() {
    // Construct a 4x4 DXT5 block where:
    // - Alpha block has a0 = 0, a1 = 255 (c0 <= c1 ramp with code 6 = 0, code 7 = 255)
    //   First 8 pixels use alpha code 1 (255), next 8 pixels use alpha code 6 (0).
    // - Color block has c0 <= c1 (e.g. c0 = 0x7BEF mid-gray/pinkish, c1 = 0xFFFF white)
    //   and pixel 0 uses color code 3 (`(p0 + 2*p1)/3`), while pixel 8 (alpha=0) has black RGB.
    let mut block = [0u8; 16];
    block[0] = 0; // a0
    block[1] = 255; // a1
                    // 16 pixels x 3 bits = 48 bits:
                    // pixels 0..8 -> code 1 (alpha = 255)
                    // pixels 8..16 -> code 6 (alpha = 0)
    let mut abits = 0u64;
    for i in 0..8 {
        abits |= 1u64 << (3 * i);
    }
    for i in 8..16 {
        abits |= 6u64 << (3 * i);
    }
    for i in 0..6 {
        block[2 + i] = ((abits >> (8 * i)) & 0xFF) as u8;
    }

    // Color block: c0 = 0xF810 (pink/magenta-ish), c1 = 0xFFFF (white), so c0 <= c1!
    let c0: u16 = 0xF810;
    let c1: u16 = 0xFFFF;
    block[8..10].copy_from_slice(&c0.to_le_bytes());
    block[10..12].copy_from_slice(&c1.to_le_bytes());
    // All 16 pixels select palette index 3 (0b11 per pixel = 0xFFFFFFFF)
    block[12..16].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());

    let rgba = decode_dxt(&block, 4, 4, 5).expect("DXT5 decode should succeed");
    // In DXT5, even when c0 <= c1, palette index 3 MUST be (p0 + 2*p1)/3 (bright pink/white), NOT black (0,0,0)!
    assert!(
        rgba[0] > 200 && rgba[1] > 150 && rgba[2] > 180 && rgba[3] == 255,
        "DXT5 c0<=c1 code 3 pixel should be 4-color interpolated, got {:?}",
        &rgba[0..4]
    );
    // Cutout pixel 8 should preserve alpha == 0 while having dilated non-black RGB
    let px8 = &rgba[8 * 4..9 * 4];
    assert_eq!(px8[3], 0);
    assert!(
        px8[0] > 200 && px8[1] > 150 && px8[2] > 180,
        "Cutout alpha==0 pixel should have dilated RGB from neighbor, got {:?}",
        px8
    );
}

#[test]
fn test_encode_and_decode_dds_rgba_roundtrip() {
    let width = 16usize;
    let height = 16usize;
    let mut rgba = vec![0u8; width * height * 4];
    for i in 0..(width * height) {
        rgba[i * 4] = 120;
        rgba[i * 4 + 1] = 160;
        rgba[i * 4 + 2] = 200;
        rgba[i * 4 + 3] = if i % 2 == 0 { 255 } else { 64 };
    }
    let dds = encode_dds_rgba(&rgba, width, height);
    assert_eq!(&dds[0..4], b"DDS ");
    assert_eq!(&dds[84..88], b"DXT5");
    let (dec_w, dec_h, dec_rgba) = decode_dds_file(&dds).expect("decode encoded DDS");
    assert_eq!((dec_w, dec_h), (width, height));
    assert_eq!(dec_rgba.len(), rgba.len());
    assert!((dec_rgba[0] as i32 - 120).abs() <= 8);
    assert_eq!(dec_rgba[3], 255);
    assert_eq!(dec_rgba[7], 64);
}

#[test]
fn test_bc3_encoder_ignores_zero_alpha_gutter_rgb_while_preserving_bc1_and_all_transparent() {
    // 4x4 block with 8 bright blonde-pink hair pixels (`a == 255`) and 8 black cutout gutter
    // pixels (`(0, 0, 0, 0)`). BC3 (`kind == 5`) must ignore `a == 0` pixels when fitting
    // RGB endpoints so visible hair texels stay bright and undarkened.
    let mut mixed_rgba = Vec::with_capacity(4 * 4 * 4);
    for i in 0..16 {
        if i < 8 {
            let shade = if i % 2 == 0 {
                [184u8, 140, 112, 255]
            } else {
                [168u8, 120, 96, 255]
            };
            mixed_rgba.extend_from_slice(&shade);
        } else {
            mixed_rgba.extend_from_slice(&[0, 0, 0, 0]);
        }
    }

    let bc3 = encode_dxt_rgba(&mixed_rgba, 4, 4, 5);
    assert_eq!(bc3.len(), 16);
    let c0 = u16::from_le_bytes([bc3[8], bc3[9]]);
    let c1 = u16::from_le_bytes([bc3[10], bc3[11]]);
    assert_ne!(
        c1, 0,
        "BC3 min endpoint must not be dragged to black (0x0000) by alpha == 0 gutter texels"
    );
    assert!(
        c0 >= c1,
        "BC3 color endpoints must stay ordered c0 >= c1 ({c0:#06x} vs {c1:#06x})"
    );

    let dec_bc3 = decode_dxt(&bc3, 4, 4, 5).expect("BC3 decode should succeed");
    for i in 0..8 {
        let px = &dec_bc3[i * 4..(i + 1) * 4];
        assert_eq!(px[3], 255);
        assert!(
            px[0] >= 155 && px[1] >= 110 && px[2] >= 85,
            "Visible pixel {i} darkened by alpha==0 gutter: {px:?}"
        );
    }
    for i in 8..16 {
        assert_eq!(dec_bc3[i * 4 + 3], 0);
    }

    // All-transparent 4x4 BC3 block must fall back safely without panicking.
    let all_zero = vec![0u8; 4 * 4 * 4];
    let bc3_zero = encode_dxt_rgba(&all_zero, 4, 4, 5);
    let dec_zero = decode_dxt(&bc3_zero, 4, 4, 5).expect("all-zero BC3 decode");
    assert!(dec_zero.as_chunks::<4>().0.iter().all(|px| px[3] == 0));

    // BC1 (`kind == 1`) continues to fit all 16 pixels (including dark texels) without panicking.
    let bc1 = encode_dxt_rgba(&mixed_rgba, 4, 4, 1);
    assert_eq!(bc1.len(), 8);
    let dec_bc1 = decode_dxt(&bc1, 4, 4, 1).expect("BC1 decode should succeed");
    assert_eq!(dec_bc1.len(), 4 * 4 * 4);
}

#[test]
fn test_bleed_transparent_cutout_rgb_double_buffer_matches_reference() {
    // 12x12 image with two colored islands at opposite corners surrounded by (0,0,0,0)
    // so all 4 dilation passes actively propagate and merge frontiers.
    let (w, h) = (12usize, 12usize);
    let mut initial = vec![0u8; w * h * 4];
    let set_px = |buf: &mut [u8], x: usize, y: usize, rgba: [u8; 4]| {
        let ofs = (y * w + x) * 4;
        buf[ofs..ofs + 4].copy_from_slice(&rgba);
    };
    set_px(&mut initial, 2, 2, [240, 80, 120, 255]);
    set_px(&mut initial, 3, 2, [200, 100, 140, 255]);
    set_px(&mut initial, 9, 9, [40, 180, 60, 255]);
    set_px(&mut initial, 8, 9, [60, 220, 80, 128]);

    // Reference 4-pass full-copy implementation
    let mut reference = initial.clone();
    let mut ref_filled: Vec<bool> = (0..w * h).map(|i| reference[i * 4 + 3] > 0).collect();
    let mut ref_next_rgba = reference.clone();
    let mut ref_next_filled = ref_filled.clone();
    for _ in 0..4 {
        for y in 0..h {
            for x in 0..w {
                let idx = y * w + x;
                if ref_filled[idx] {
                    continue;
                }
                let (mut sr, mut sg, mut sb, mut cnt) = (0u32, 0u32, 0u32, 0u32);
                for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                    for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                        let ni = ny * w + nx;
                        if ref_filled[ni] {
                            sr += reference[ni * 4] as u32;
                            sg += reference[ni * 4 + 1] as u32;
                            sb += reference[ni * 4 + 2] as u32;
                            cnt += 1;
                        }
                    }
                }
                if let (Some(r), Some(g), Some(b)) = (
                    sr.checked_div(cnt),
                    sg.checked_div(cnt),
                    sb.checked_div(cnt),
                ) {
                    ref_next_rgba[idx * 4] = r as u8;
                    ref_next_rgba[idx * 4 + 1] = g as u8;
                    ref_next_rgba[idx * 4 + 2] = b as u8;
                    ref_next_filled[idx] = true;
                }
            }
        }
        reference.copy_from_slice(&ref_next_rgba);
        ref_filled.copy_from_slice(&ref_next_filled);
    }

    let mut actual = initial;
    bleed_transparent_cutout_rgb(&mut actual, w, h);
    assert_eq!(actual, reference);
}

#[test]
fn parse_dds_precompressed_extracts_dxt1_and_dx10_bc7_mips() {
    let rgba = [180u8, 90, 45, 255].repeat(8 * 8);
    let dds_bytes = encode_dds_rgba(&rgba, 8, 8);
    let parsed = parse_dds_precompressed(&dds_bytes).expect("DXT1 DDS should parse");
    assert_eq!((parsed.width, parsed.height), (8, 8));
    assert_eq!(parsed.format, DdsBcFormat::Bc1);
    assert_eq!(parsed.mip_levels.len(), 1);

    // Construct a minimal 2-mip DX10 BC7 DDS (8x8 -> 4x4)
    let mut dx10 = vec![0u8; 148 + (2 * 2 * 16) + 16];
    dx10[0..4].copy_from_slice(b"DDS ");
    dx10[4..8].copy_from_slice(&124u32.to_le_bytes());
    dx10[12..16].copy_from_slice(&8u32.to_le_bytes());
    dx10[16..20].copy_from_slice(&8u32.to_le_bytes());
    dx10[28..32].copy_from_slice(&2u32.to_le_bytes());
    dx10[84..88].copy_from_slice(b"DX10");
    dx10[128..132].copy_from_slice(&98u32.to_le_bytes()); // DXGI_FORMAT_BC7_UNORM
    let bc7 = parse_dds_precompressed(&dx10).expect("DX10 BC7 DDS should parse");
    assert_eq!(bc7.format, DdsBcFormat::Bc7);
    assert_eq!(bc7.mip_levels.len(), 2);
    assert_eq!((bc7.mip_levels[0].0, bc7.mip_levels[0].1), (8, 8));
    assert_eq!((bc7.mip_levels[1].0, bc7.mip_levels[1].1), (4, 4));
}

#[test]
fn parse_dds_precompressed_level0_returns_only_top_mip_matching_full_parse() {
    // 3-mip DXT5 DDS (16x16 -> 8x8 -> 4x4) with distinct non-zero byte patterns per mip.
    let mip0_len = 4 * 4 * 16;
    let mip1_len = 2 * 2 * 16;
    let mip2_len = 16;
    let mut dds = vec![0u8; 128 + mip0_len + mip1_len + mip2_len];
    dds[0..4].copy_from_slice(b"DDS ");
    dds[4..8].copy_from_slice(&124u32.to_le_bytes());
    dds[12..16].copy_from_slice(&16u32.to_le_bytes());
    dds[16..20].copy_from_slice(&16u32.to_le_bytes());
    dds[28..32].copy_from_slice(&3u32.to_le_bytes());
    dds[84..88].copy_from_slice(b"DXT5");
    dds[128..128 + mip0_len].fill(0xA5);
    dds[128 + mip0_len..128 + mip0_len + mip1_len].fill(0x5A);
    dds[128 + mip0_len + mip1_len..].fill(0x3C);

    let full = parse_dds_precompressed(&dds).expect("full parse must keep all mips");
    assert_eq!(full.mip_levels.len(), 3);

    let top = parse_dds_precompressed_level0(&dds).expect("level0 parse must succeed");
    assert_eq!((top.width, top.height), (16, 16));
    assert_eq!(top.format, DdsBcFormat::Bc3);
    assert_eq!(top.mip_levels.len(), 1);
    assert_eq!(top.mip_levels[0], full.mip_levels[0]);
}

#[test]
fn is_opaque_bc1_blocks_distinguishes_opaque_from_punchthrough() {
    // c0 = 0xFFFF > c1 = 0x0000 => 4-color opaque mode
    let opaque_block = [0xFF, 0xFF, 0x00, 0x00, 0, 0, 0, 0];
    assert!(is_opaque_bc1_blocks(&opaque_block));
    // c0 = 0x0000 <= c1 = 0xFFFF => 3-color + transparent punchthrough mode
    let punchthrough_block = [0x00, 0x00, 0xFF, 0xFF, 0, 0, 0, 0];
    assert!(!is_opaque_bc1_blocks(&punchthrough_block));
}

#[test]
fn clamp_nonzero_bc3_alpha_preserves_8step_ramp_for_a0_1_a1_0() {
    // Construct a 4x4 BC3 block with `(a0 = 1, a1 = 0)` (`a0 > a1`, 8-step linear ramp)
    // and pixel indices covering `0..8` including indices `6` and `7`.
    let mut block = [0u8; 16];
    block[0] = 1; // a0
    block[1] = 0; // a1
    let mut bits = 0u64;
    for i in 0..16u64 {
        let sel = i % 8; // exercises all 8 indices including 6 and 7
        bits |= sel << (3 * i);
    }
    for i in 0..6 {
        block[2 + i] = ((bits >> (8 * i)) & 0xFF) as u8;
    }
    // Solid color endpoints (c0 = 0xFFFF, c1 = 0x0000)
    block[8] = 0xFF;
    block[9] = 0xFF;

    clamp_nonzero_bc3_alpha(&mut block);

    // Must remain strictly in 8-step ramp mode (`a0 > a1 >= 1`)
    assert!(block[0] > block[1] && block[1] >= 1);

    let rgba = decode_dxt(&block, 4, 4, 4).expect("decode clamped DXT4 block");
    for (px_idx, px) in rgba.as_chunks::<4>().0.iter().enumerate() {
        let a = px[3];
        assert!(
            (1..=2).contains(&a),
            "pixel {px_idx} (sel={}) decoded alpha={a}, expected in 1..=2 (never 0 or 255)",
            px_idx % 8
        );
    }
}

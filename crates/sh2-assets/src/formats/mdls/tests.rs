use super::*;

#[test]
fn test_model_texture_uncompressed_bgra8_decodes_cleanly() {
    let tex = ModelTexture {
        id: 42,
        width: 2,
        height: 1,
        kind: 0,
        data: vec![
            10, 20, 30, 255, // BGRA -> RGBA [30, 20, 10, 255]
            40, 50, 60, 128, // BGRA -> RGBA [60, 50, 40, 128]
        ],
    };
    let rgba = tex.to_rgba().expect("BGRA8 ModelTexture must decode");
    assert_eq!(rgba, vec![30, 20, 10, 255, 60, 50, 40, 128]);
}

#[test]
fn test_parse_mdl_embedded_uncompressed_bgra8_texture() {
    // Minimal synthetic .mdl: 64B file header + 164B model header + 0x19990901 BGRA8 texture container
    let mdl_ofs = 64usize;
    let tex_ofs = mdl_ofs + 164;
    let mut buf = vec![0u8; tex_ofs];
    buf[0] = 0; // no_tex = 0
    buf[8..12].copy_from_slice(&(tex_ofs as u32).to_le_bytes());
    buf[12..16].copy_from_slice(&(tex_ofs as u32).to_le_bytes());
    buf[16..20].copy_from_slice(&(mdl_ofs as u32).to_le_bytes());
    buf[mdl_ofs..mdl_ofs + 4].copy_from_slice(&MDL_MAGIC);

    // Append 0x19990901 texture container with 1 uncompressed 2x1 BGRA8 sprite (fmt=0x20, comp=0)
    buf.extend_from_slice(&crate::formats::texture::TEX_MAGIC_BYTES);
    buf.extend_from_slice(&[0u8; 12]);
    let mut blk = [0u8; 32];
    blk[0..4].copy_from_slice(&7u32.to_le_bytes()); // tex_id = 7
    blk[4..6].copy_from_slice(&2u16.to_le_bytes());
    blk[6..8].copy_from_slice(&1u16.to_le_bytes());
    blk[12..14].copy_from_slice(&1u16.to_le_bytes()); // nspr = 1
    buf.extend_from_slice(&blk);

    let mut spr = [0u8; 32];
    spr[8..10].copy_from_slice(&2u16.to_le_bytes());
    spr[10..12].copy_from_slice(&1u16.to_le_bytes());
    spr[12] = 0x20; // BGRA8
    spr[13] = 0; // uncompressed
    spr[16..20].copy_from_slice(&8u32.to_le_bytes()); // ds = 8
    spr[30..32].copy_from_slice(&0x9900u16.to_le_bytes());
    buf.extend_from_slice(&spr);
    buf.extend_from_slice(&[10, 20, 30, 255, 40, 50, 60, 128]);

    let mdl = parse_mdl(&buf).expect("synthetic mdl must parse");
    let tex = mdl
        .textures
        .get(&7)
        .expect("embedded BGRA8 texture 7 must exist");
    assert_eq!(tex.kind, 0);
    assert_eq!(
        tex.to_rgba().unwrap(),
        vec![30, 20, 10, 255, 60, 50, 40, 128]
    );
}

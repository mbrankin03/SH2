use super::*;

fn build_deflate_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    use flate2::{write::DeflateEncoder, Compression};
    use std::io::Write;

    let mut out = Vec::new();
    let mut central = Vec::new();
    for &(name, raw) in entries {
        let mut enc = DeflateEncoder::new(Vec::new(), Compression::fast());
        enc.write_all(raw).unwrap();
        let comp = enc.finish().unwrap();

        let offset = out.len() as u32;
        let name_bytes = name.as_bytes();
        let comp_sz = comp.len() as u32;
        let uncomp_sz = raw.len() as u32;
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&8u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&comp_sz.to_le_bytes());
        out.extend_from_slice(&uncomp_sz.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(&comp);

        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&8u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&comp_sz.to_le_bytes());
        central.extend_from_slice(&uncomp_sz.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }
    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    let count = entries.len() as u16;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[test]
fn read_relative_texture_supports_deflate_png() {
    let mut png_bytes = Vec::new();
    let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 128, 255]));
    image::DynamicImage::ImageRgba8(img)
        .write_to(
            &mut std::io::Cursor::new(&mut png_bytes),
            image::ImageFormat::Png,
        )
        .unwrap();

    let zip_bytes = build_deflate_zip(&[("pic/title.png", &png_bytes)]);
    let tmp = std::env::temp_dir().join(format!(
        "sh2_deflate_tex_test_{}_{:?}.zip",
        std::process::id(),
        std::thread::current().id()
    ));
    fs::write(&tmp, &zip_bytes).unwrap();

    let decoded = read_relative_texture_from_stored_zip(&tmp, "pic/title");
    let _ = fs::remove_file(&tmp);

    let tex = decoded.expect("DEFLATE PNG should decode via read_relative_texture_from_stored_zip");
    assert_eq!((tex.width, tex.height), (2, 2));
}

#[test]
fn read_entry_bytes_rejects_oversized_deflate_bomb() {
    // 257 MiB of zeros compresses down to ~260 KB, well under comp_size cap,
    // so only the decompressed `.take(MAX_ZIP_ENTRY_BYTES + 1)` guard catches it.
    let bomb_raw = vec![0u8; 257 * 1024 * 1024];
    let zip_bytes = build_deflate_zip(&[("bomb.bin", &bomb_raw)]);
    drop(bomb_raw);

    let tmp = std::env::temp_dir().join(format!(
        "sh2_deflate_bomb_test_{}_{:?}.zip",
        std::process::id(),
        std::thread::current().id()
    ));
    fs::write(&tmp, &zip_bytes).unwrap();

    let res = read_entry_bytes_from_stored_zip(&tmp, "bomb.bin");
    let _ = fs::remove_file(&tmp);

    assert!(res.is_none(), "Oversized DEFLATE payload must be rejected");
}

#[test]
fn read_mod_entry_bytes_o1_case_insensitive_and_wrapper_stripped_parity() {
    let zip_bytes = build_deflate_zip(&[
        ("MyMod/SH2E/pic/Title.PNG", b"WRAP_SH2E"),
        ("MyMod/Data/pic/Title.PNG", b"WRAP_DATA"),
        ("MyMod/pic/OnlyRoot.dds", b"WRAP_ROOT"),
        ("a/b/pic/TooDeep.dds", b"TOO_DEEP"),
    ]);
    let tmp = std::env::temp_dir().join(format!(
        "sh2_o1_mod_zip_test_{}_{:?}.zip",
        std::process::id(),
        std::thread::current().id()
    ));
    fs::write(&tmp, &zip_bytes).unwrap();

    // Case-insensitive + wrapper-stripped `sh2e/` beats `data/`
    assert_eq!(
        read_mod_entry_bytes_from_stored_zip(&tmp, "PIC/title.png").as_deref(),
        Some(b"WRAP_SH2E".as_slice())
    );
    // Single-wrapper bare root match
    assert_eq!(
        read_mod_entry_bytes_from_stored_zip(&tmp, "pic/onlyroot.DDS").as_deref(),
        Some(b"WRAP_ROOT".as_slice())
    );
    // Multi-level wrapper (`a/b/...`) must NOT match single-wrapper stripping
    assert!(read_mod_entry_bytes_from_stored_zip(&tmp, "pic/toodeep.dds").is_none());
    // Missing key returns None in O(1)
    assert!(read_mod_entry_bytes_from_stored_zip(&tmp, "pic/missing.dds").is_none());

    let _ = fs::remove_file(&tmp);
}

#[test]
fn global_zip_cache_reuses_arc_and_invalidates_on_file_update() {
    let tmp = std::env::temp_dir().join(format!(
        "sh2_global_zip_cache_test_{}_{:?}.zip",
        std::process::id(),
        std::thread::current().id()
    ));
    let zip_v1 = build_deflate_zip(&[("map/100.dds", b"V1")]);
    fs::write(&tmp, &zip_v1).unwrap();

    let idx1 = get_or_build_global_zip_index(&tmp).expect("first parse");
    let idx2 = get_or_build_global_zip_index(&tmp).expect("cached hit");
    assert!(
        Arc::ptr_eq(&idx1, &idx2),
        "Repeated lookups must share the same Arc<ZipEntryIndex> without re-parsing"
    );

    let zip_v2 = build_deflate_zip(&[("map/100.dds", b"V2_LONGER"), ("map/101.dds", b"NEW")]);
    fs::write(&tmp, &zip_v2).unwrap();

    let idx3 = get_or_build_global_zip_index(&tmp).expect("invalidated re-parse");
    assert!(
        !Arc::ptr_eq(&idx1, &idx3),
        "Changed archive length must invalidate cached index"
    );
    assert!(idx3.entries_lower.contains_key("map/101.dds"));
    let _ = fs::remove_file(&tmp);
}

#[test]
fn zip_index_records_uncomp_size_deduplicates_lowercase_names_and_parses_zip64() {
    // 1. Lowercase entry shares the exact same Arc<str> between original_names & entries_lower
    //    and records `uncomp_size` for DEFLATE preallocation.
    let raw_payload = b"hello silent hill 2 preallocated deflate payload!".repeat(32);
    let zip_bytes =
        build_deflate_zip(&[("map/200.dds", &raw_payload), ("Mixed/Case.DDS", b"MIXED")]);
    let tmp = std::env::temp_dir().join(format!(
        "sh2_zip_dedup_test_{}_{:?}.zip",
        std::process::id(),
        std::thread::current().id()
    ));
    fs::write(&tmp, &zip_bytes).unwrap();

    let idx = build_stored_zip_central_directory_index(&tmp).expect("index");
    let loc = idx.entries_lower.get("map/200.dds").copied().expect("loc");
    assert_eq!(loc.uncomp_size, raw_payload.len() as u64);

    let (map_key, _) = idx
        .entries_lower
        .get_key_value("map/200.dds")
        .expect("map key");
    assert!(
        Arc::ptr_eq(map_key, &idx.original_names[0]),
        "Lowercase entry should share one Arc<str> between original_names and entries_lower"
    );
    assert_eq!(
        read_indexed_entry_bytes(&tmp, &idx, "map/200.dds").as_deref(),
        Some(raw_payload.as_slice())
    );
    let _ = fs::remove_file(&tmp);

    // 2. ZIP64 extra field (`0x0001`) properly extracts 64-bit `uncomp_size`, `comp_size`, and `local_hdr_ofs`.
    let raw64 = b"ZIP64_PAYLOAD_TEST";
    let mut z64 = Vec::new();
    let name = b"big/file.bin";
    z64.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
    z64.extend_from_slice(&45u16.to_le_bytes());
    z64.extend_from_slice(&0u16.to_le_bytes());
    z64.extend_from_slice(&0u16.to_le_bytes()); // store
    z64.extend_from_slice(&0u16.to_le_bytes());
    z64.extend_from_slice(&0u16.to_le_bytes());
    z64.extend_from_slice(&0u32.to_le_bytes());
    z64.extend_from_slice(&(raw64.len() as u32).to_le_bytes());
    z64.extend_from_slice(&(raw64.len() as u32).to_le_bytes());
    z64.extend_from_slice(&(name.len() as u16).to_le_bytes());
    z64.extend_from_slice(&0u16.to_le_bytes());
    z64.extend_from_slice(name);
    z64.extend_from_slice(raw64);

    let cd_ofs = z64.len() as u32;
    let mut extra = Vec::new();
    extra.extend_from_slice(&0x0001u16.to_le_bytes());
    extra.extend_from_slice(&24u16.to_le_bytes());
    extra.extend_from_slice(&(raw64.len() as u64).to_le_bytes()); // uncomp_size
    extra.extend_from_slice(&(raw64.len() as u64).to_le_bytes()); // comp_size
    extra.extend_from_slice(&0u64.to_le_bytes()); // local_hdr_ofs

    let mut cd = Vec::new();
    cd.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
    cd.extend_from_slice(&45u16.to_le_bytes());
    cd.extend_from_slice(&45u16.to_le_bytes());
    cd.extend_from_slice(&0u16.to_le_bytes());
    cd.extend_from_slice(&0u16.to_le_bytes());
    cd.extend_from_slice(&0u16.to_le_bytes());
    cd.extend_from_slice(&0u16.to_le_bytes());
    cd.extend_from_slice(&0u32.to_le_bytes());
    cd.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes()); // comp_size -> ZIP64
    cd.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes()); // uncomp_size -> ZIP64
    cd.extend_from_slice(&(name.len() as u16).to_le_bytes());
    cd.extend_from_slice(&(extra.len() as u16).to_le_bytes());
    cd.extend_from_slice(&0u16.to_le_bytes());
    cd.extend_from_slice(&0u16.to_le_bytes());
    cd.extend_from_slice(&0u16.to_le_bytes());
    cd.extend_from_slice(&0u32.to_le_bytes());
    cd.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes()); // local_hdr_ofs -> ZIP64
    cd.extend_from_slice(name);
    cd.extend_from_slice(&extra);

    let cd_sz = cd.len() as u32;
    z64.extend_from_slice(&cd);
    z64.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    z64.extend_from_slice(&0u16.to_le_bytes());
    z64.extend_from_slice(&0u16.to_le_bytes());
    z64.extend_from_slice(&1u16.to_le_bytes());
    z64.extend_from_slice(&1u16.to_le_bytes());
    z64.extend_from_slice(&cd_sz.to_le_bytes());
    z64.extend_from_slice(&cd_ofs.to_le_bytes());
    z64.extend_from_slice(&0u16.to_le_bytes());

    let tmp64 = std::env::temp_dir().join(format!(
        "sh2_zip64_uncomp_test_{}_{:?}.zip",
        std::process::id(),
        std::thread::current().id()
    ));
    fs::write(&tmp64, &z64).unwrap();
    let idx64 = build_stored_zip_central_directory_index(&tmp64).expect("zip64 index");
    let loc64 = idx64
        .entries_lower
        .get("big/file.bin")
        .copied()
        .expect("loc64");
    assert_eq!(loc64.uncomp_size, raw64.len() as u64);
    assert_eq!(loc64.comp_size, raw64.len() as u64);
    assert_eq!(loc64.local_hdr_ofs, 0);
    assert_eq!(
        read_indexed_entry_bytes(&tmp64, &idx64, "big/file.bin").as_deref(),
        Some(raw64.as_slice())
    );
    let _ = fs::remove_file(&tmp64);
}

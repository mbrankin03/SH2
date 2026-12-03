use super::*;
use std::sync::Arc;

#[test]
fn vfs_prioritizes_mods_over_sh2e_and_data_with_zip_and_dir_support() {
    let tmp = std::env::temp_dir().join(format!(
        "sh2_29_vfs_test_{}_{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = fs::remove_dir_all(&tmp);
    let mods_dir = tmp.join("mods");
    let sh2e_dir = tmp.join("sh2e");
    let data_dir = tmp.join("data");
    fs::create_dir_all(mods_dir.join("high_prio/pic")).unwrap();
    fs::create_dir_all(mods_dir.join("low_prio/pic")).unwrap();
    fs::create_dir_all(sh2e_dir.join("pic")).unwrap();
    fs::create_dir_all(data_dir.join("pic")).unwrap();

    fs::write(
        mods_dir.join("high_prio/mod.json"),
        r#"{"name":"High Mod","author":"Tester","version":"1.2","description":"Overrides title","priority":20}"#,
    )
    .unwrap();
    fs::write(mods_dir.join("high_prio/pic/title.png"), b"HIGH_MOD").unwrap();
    fs::write(mods_dir.join("low_prio/pic/title.png"), b"LOW_MOD").unwrap();
    fs::write(mods_dir.join("low_prio/pic/other.dds"), b"LOW_OTHER").unwrap();
    fs::write(sh2e_dir.join("pic/title.png"), b"SH2E").unwrap();
    fs::write(sh2e_dir.join("pic/sh2e_only.dds"), b"SH2E_ONLY").unwrap();
    fs::write(data_dir.join("pic/vanilla.tex"), b"VANILLA").unwrap();

    let zip_bytes = build_test_stored_zip(&[
        (
            "mod.json",
            br#"{"name":"Zip Mod","author":"ZipTester","version":"2.0","description":"Zip override","priority":30}"#,
        ),
        ("pic/title.png", b"ZIP_MOD"),
        ("pic/zip_only.dds", b"ZIP_ONLY"),
    ]);
    fs::write(mods_dir.join("zip_mod.zip"), zip_bytes).unwrap();

    let packages = discover_mods(&mods_dir, &[]);
    assert_eq!(packages.len(), 3);
    assert_eq!(packages[0].id, "zip_mod");
    assert!(packages[0].source.is_zip());
    assert_eq!(packages[0].metadata.name, "Zip Mod");
    assert_eq!(packages[1].id, "high_prio");
    assert_eq!(packages[1].metadata.name, "High Mod");
    assert_eq!(packages[1].overrides, vec!["pic/title.png".to_string()]);

    let vfs = ModVfs::from_packages(&packages, Some(sh2e_dir), data_dir);
    assert_eq!(
        vfs.read_bytes("pic/TITLE.PNG").as_deref(),
        Some(b"ZIP_MOD".as_slice())
    );
    assert_eq!(
        vfs.read_bytes("pic/zip_only.dds").as_deref(),
        Some(b"ZIP_ONLY".as_slice())
    );
    assert_eq!(
        vfs.read_bytes("pic/other.dds").as_deref(),
        Some(b"LOW_OTHER".as_slice())
    );
    assert_eq!(
        vfs.read_bytes("pic/sh2e_only.dds").as_deref(),
        Some(b"SH2E_ONLY".as_slice())
    );
    assert_eq!(
        vfs.read_bytes("pic/vanilla.tex").as_deref(),
        Some(b"VANILLA".as_slice())
    );

    let _ = fs::remove_dir_all(&tmp);
}

fn build_test_stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for &(name, data) in entries {
        let offset = out.len() as u32;
        let name_bytes = name.as_bytes();
        let size = data.len() as u32;
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // ZIP_STORED
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);

        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // ZIP_STORED
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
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
fn vfs_reads_deflated_nexus_zip_with_wrapper_and_sh2e_priority() {
    use flate2::{write::DeflateEncoder, Compression};
    use std::io::Write;

    let deflate = |raw: &[u8]| -> Vec<u8> {
        let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
        enc.write_all(raw).unwrap();
        enc.finish().unwrap()
    };

    let entries: [(&str, &[u8], Vec<u8>); 3] = [
        (
            "Borat Mod/data/chr/jms/hhh_jms.mdl",
            b"BORAT_MDL",
            deflate(b"BORAT_MDL"),
        ),
        (
            "Borat Mod/data/menu/mc/savebg.tbn2",
            b"DATA_SAVEBG",
            deflate(b"DATA_SAVEBG"),
        ),
        (
            "Borat Mod/sh2e/menu/mc/savebg.tbn2",
            b"SH2E_SAVEBG",
            deflate(b"SH2E_SAVEBG"),
        ),
    ];

    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, raw, comp) in &entries {
        let offset = out.len() as u32;
        let name_bytes = name.as_bytes();
        let comp_sz = comp.len() as u32;
        let uncomp_sz = raw.len() as u32;
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&8u16.to_le_bytes()); // DEFLATE
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&comp_sz.to_le_bytes());
        out.extend_from_slice(&uncomp_sz.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(comp);

        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&8u16.to_le_bytes()); // DEFLATE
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

    let tmp = std::env::temp_dir().join(format!(
        "sh2_borat_deflate_test_{}_{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = fs::remove_dir_all(&tmp);
    let mods_dir = tmp.join("mods");
    fs::create_dir_all(&mods_dir).unwrap();
    fs::write(mods_dir.join("borat.zip"), &out).unwrap();

    let pkgs = discover_mods(&mods_dir, &[]);
    assert_eq!(pkgs.len(), 1);
    assert_eq!(pkgs[0].overrides.len(), 3);

    let vfs = ModVfs::from_packages(&pkgs, None, tmp.join("data"));
    assert_eq!(
        vfs.read_mod_bytes("chr/jms/hhh_jms.mdl")
            .map(|(_, b)| b)
            .as_deref(),
        Some(b"BORAT_MDL".as_slice())
    );
    assert_eq!(
        vfs.read_mod_bytes("menu/mc/savebg.tbn2")
            .map(|(_, b)| b)
            .as_deref(),
        Some(b"SH2E_SAVEBG".as_slice())
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn vfs_resolves_dir_sh2e_data_root_priority_and_zip_backslashes() {
    let tmp = std::env::temp_dir().join(format!(
        "sh2_vfs_dir_priority_test_{}_{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = fs::remove_dir_all(&tmp);
    let mods_dir = tmp.join("mods");
    let dir_mod = mods_dir.join("dir_mod");
    fs::create_dir_all(dir_mod.join("sh2e/movie")).unwrap();
    fs::create_dir_all(dir_mod.join("data/movie")).unwrap();
    fs::create_dir_all(dir_mod.join("movie")).unwrap();
    fs::write(dir_mod.join("sh2e/movie/intro.mp4"), b"SH2E_MP4").unwrap();
    fs::write(dir_mod.join("data/movie/intro.mp4"), b"DATA_MP4").unwrap();
    fs::write(dir_mod.join("movie/intro.mp4"), b"ROOT_MP4").unwrap();
    fs::write(dir_mod.join("data/movie/ending.mp4"), b"DATA_ONLY_MP4").unwrap();

    let backslash_zip =
        build_test_stored_zip(&[(r"Borat Mod\sh2e\menu\mc\savebg.tbn2", b"BS_SAVEBG")]);
    fs::write(mods_dir.join("bs_mod.zip"), backslash_zip).unwrap();

    let pkgs = discover_mods(&mods_dir, &[]);
    let vfs = ModVfs::from_packages(&pkgs, None, tmp.join("data"));

    let resolved_intro = vfs.resolve_mod_file("movie/intro.mp4").unwrap();
    assert!(resolved_intro.ends_with("sh2e/movie/intro.mp4"));
    let disk_ending = vfs.resolve_disk_path("movie/ending.mp4").unwrap();
    assert!(disk_ending.ends_with("data/movie/ending.mp4"));
    assert_eq!(
        vfs.read_mod_bytes("menu/mc/savebg.tbn2")
            .map(|(_, b)| b)
            .as_deref(),
        Some(b"BS_SAVEBG".as_slice())
    );

    let _ = fs::remove_dir_all(&tmp);
}

fn build_minimal_valid_mdl(bone_count: u32) -> Vec<u8> {
    let mut buf = vec![0u8; 0x40 + 0x98 + (bone_count as usize) * 65];
    buf[0x10..0x14].copy_from_slice(&0x40u32.to_le_bytes()); // mdl_ofs = 0x40
    buf[0x40..0x44].copy_from_slice(&[0x03, 0x00, 0xFF, 0xFF]); // MDL_MAGIC
    buf[0x48..0x4C].copy_from_slice(&0x98u32.to_le_bytes()); // init_ofs
    buf[0x4C..0x50].copy_from_slice(&bone_count.to_le_bytes());
    buf[0x50..0x54].copy_from_slice(&(0x98 + bone_count * 64).to_le_bytes()); // skel_ofs
    buf
}

#[test]
fn texture_loader_load_model_with_hd_overrides_uses_mod_vfs_and_falls_back_on_corrupt() {
    let tmp = std::env::temp_dir().join(format!(
        "sh2_mdl_vfs_test_{}_{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = fs::remove_dir_all(&tmp);
    let mods_dir = tmp.join("mods");
    let data_dir = tmp.join("data");
    fs::create_dir_all(mods_dir.join("valid_mod/chr/jms")).unwrap();
    fs::create_dir_all(data_dir.join("chr/jms")).unwrap();

    let vanilla_mdl = build_minimal_valid_mdl(0);
    let mod_mdl = build_minimal_valid_mdl(1);
    fs::write(data_dir.join("chr/jms/hhh_jms.mdl"), &vanilla_mdl).unwrap();
    fs::write(mods_dir.join("valid_mod/chr/jms/hhh_jms.mdl"), &mod_mdl).unwrap();

    let pkgs = discover_mods(&mods_dir, &[]);
    let vfs = Arc::new(ModVfs::from_packages(&pkgs, None, data_dir.clone()));
    let loader = crate::formats::texture::TextureLoader::new(&data_dir, None::<&Path>)
        .with_mod_vfs(Arc::clone(&vfs));

    let (van, hd) = loader
        .load_model_with_hd_overrides("chr/jms/hhh_jms.mdl")
        .expect("valid mod .mdl should load");
    assert_eq!(van.bone_count, 1, "mod override should load bone_count = 1");
    assert!(hd.is_some());

    // Overwrite mod .mdl with corrupt bytes -> must fall back cleanly to vanilla .mdl
    fs::write(mods_dir.join("valid_mod/chr/jms/hhh_jms.mdl"), b"CORRUPT").unwrap();
    let (van_fb, hd_fb) = loader
        .load_model_with_hd_overrides("chr/jms/hhh_jms.mdl")
        .expect("corrupt mod .mdl must fall back to vanilla");
    assert_eq!(
        van_fb.bone_count, 0,
        "fallback should load vanilla bone_count = 0"
    );
    assert!(hd_fb.is_none());

    let _ = fs::remove_dir_all(&tmp);
}

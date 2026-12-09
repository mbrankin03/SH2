//! Unit tests for Adreno custom Vulkan driver `.zip` parsing, zip-slip protection, and extraction (`SH2-299`).

use std::fs;
use std::io::Write;
use std::path::PathBuf;

use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};

use super::package::{
    install_driver_zip_bytes, list_installed_drivers, DriverPackageError, VULKAN_DRIVERS_SUBDIR,
};
use super::zip_reader::{
    ZIP_CD_SIG, ZIP_EOCD_SIG, ZIP_LFH_SIG, ZIP_METHOD_DEFLATE, ZIP_METHOD_STORE,
};

fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sh2_299_pkg_{}_{}", tag, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_zip(entries: &[(&str, &[u8], bool)]) -> Vec<u8> {
    let mut archive = Vec::new();
    let mut cd = Vec::new();
    for &(name, raw_data, deflate) in entries {
        let mut crc = Crc::new();
        crc.update(raw_data);
        let crc32 = crc.sum();

        let (method, payload) = if deflate {
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
            enc.write_all(raw_data).expect("deflate write");
            (ZIP_METHOD_DEFLATE, enc.finish().expect("deflate finish"))
        } else {
            (ZIP_METHOD_STORE, raw_data.to_vec())
        };

        let local_offset = archive.len() as u32;
        let name_bytes = name.as_bytes();
        let name_len = name_bytes.len() as u16;
        let comp_len = payload.len() as u32;
        let uncomp_len = raw_data.len() as u32;

        // Local File Header
        archive.extend_from_slice(&ZIP_LFH_SIG.to_le_bytes());
        archive.extend_from_slice(&20u16.to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive.extend_from_slice(&method.to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive.extend_from_slice(&crc32.to_le_bytes());
        archive.extend_from_slice(&comp_len.to_le_bytes());
        archive.extend_from_slice(&uncomp_len.to_le_bytes());
        archive.extend_from_slice(&name_len.to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive.extend_from_slice(name_bytes);
        archive.extend_from_slice(&payload);

        // Central Directory Header
        cd.extend_from_slice(&ZIP_CD_SIG.to_le_bytes());
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&method.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&crc32.to_le_bytes());
        cd.extend_from_slice(&comp_len.to_le_bytes());
        cd.extend_from_slice(&uncomp_len.to_le_bytes());
        cd.extend_from_slice(&name_len.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u32.to_le_bytes());
        cd.extend_from_slice(&local_offset.to_le_bytes());
        cd.extend_from_slice(name_bytes);
    }

    let cd_offset = archive.len() as u32;
    let cd_size = cd.len() as u32;
    let count = entries.len() as u16;
    archive.extend_from_slice(&cd);

    // End of Central Directory
    archive.extend_from_slice(&ZIP_EOCD_SIG.to_le_bytes());
    archive.extend_from_slice(&0u16.to_le_bytes());
    archive.extend_from_slice(&0u16.to_le_bytes());
    archive.extend_from_slice(&count.to_le_bytes());
    archive.extend_from_slice(&count.to_le_bytes());
    archive.extend_from_slice(&cd_size.to_le_bytes());
    archive.extend_from_slice(&cd_offset.to_le_bytes());
    archive.extend_from_slice(&0u16.to_le_bytes());
    archive
}

#[test]
fn extracts_valid_turnip_driver_zip_and_lists_installed() {
    let root = temp_test_dir("extract_valid");
    let meta_json = br#"{
        "name": "Mesa Turnip Driver",
        "description": "Adreno 7xx Vulkan 1.3 ICD",
        "author": "K11MCH1",
        "driverVersion": "24.3.0-R5",
        "libraryName": "vulkan.ad07xx.so",
        "minApi": 30
    }"#;
    let fake_elf = b"\x7fELFfake-turnip-icd-binary";
    let zip_bytes = build_zip(&[
        ("meta.json", meta_json, true),
        ("vulkan.ad07xx.so", fake_elf, true),
        ("README.txt", b"ignored non-so file", false),
    ]);

    let installed =
        install_driver_zip_bytes(&root, &zip_bytes).expect("valid driver zip should install");
    assert_eq!(installed.slug, "mesa-turnip-driver-24-3-0-r5");
    assert_eq!(installed.meta.name, "Mesa Turnip Driver");
    assert_eq!(installed.meta.min_api, 30);
    assert!(installed.library_path.is_file());
    assert_eq!(
        fs::read(&installed.library_path).expect("read extracted so"),
        fake_elf
    );
    assert!(!installed.install_dir.join("README.txt").exists());

    let listed = list_installed_drivers(&root).expect("list installed drivers");
    assert_eq!(listed, vec![installed]);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rejects_zip_slip_traversal_entries_without_writing_files() {
    let root = temp_test_dir("zip_slip");
    let meta_json = br#"{
        "name": "Malicious Driver",
        "driverVersion": "1.0",
        "libraryName": "vulkan.evil.so"
    }"#;
    for bad_path in [
        "../escape.so",
        "nested/../../escape.so",
        "/etc/evil.so",
        "sub\\..\\escape.so",
        "C:escape.so",
    ] {
        let zip_bytes = build_zip(&[
            ("meta.json", meta_json, false),
            ("vulkan.evil.so", b"\x7fELF", false),
            (bad_path, b"pwned", false),
        ]);
        let err = install_driver_zip_bytes(&root, &zip_bytes)
            .expect_err("zip-slip path must be rejected");
        assert!(
            matches!(err, DriverPackageError::ZipSlipPath(_)),
            "expected ZipSlipPath for `{bad_path}`, got {err:?}"
        );
    }
    assert!(
        !root.join(VULKAN_DRIVERS_SUBDIR).exists(),
        "no driver files should be created when zip-slip is detected"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rejects_invalid_or_missing_meta_json_and_missing_library() {
    let root = temp_test_dir("invalid_meta");

    let no_meta = build_zip(&[("vulkan.ad07xx.so", b"\x7fELF", false)]);
    assert!(matches!(
        install_driver_zip_bytes(&root, &no_meta),
        Err(DriverPackageError::MissingMetaJson)
    ));

    let bad_lib_name = build_zip(&[
        (
            "meta.json",
            br#"{"name":"X","driverVersion":"1","libraryName":"../vulkan.so"}"#,
            false,
        ),
        ("vulkan.so", b"\x7fELF", false),
    ]);
    assert!(matches!(
        install_driver_zip_bytes(&root, &bad_lib_name),
        Err(DriverPackageError::InvalidMetadata(_))
    ));

    let missing_so = build_zip(&[(
        "meta.json",
        br#"{"name":"Turnip","driverVersion":"24.3","libraryName":"vulkan.ad07xx.so"}"#,
        false,
    )]);
    assert!(matches!(
        install_driver_zip_bytes(&root, &missing_so),
        Err(DriverPackageError::MissingLibrary { .. })
    ));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn flattens_nested_so_so_list_installed_drivers_roundtrips() {
    let root = temp_test_dir("nested_so_roundtrip");
    let meta_json = br#"{
        "name": "Apex Adreno",
        "driverVersion": "v800.11",
        "libraryName": "vulkan.ad07xx.so",
        "minApi": 31
    }"#;
    let fake_elf = b"\x7fELFnested-apex-icd";
    let zip_bytes = build_zip(&[
        ("meta.json", meta_json, false),
        ("lib/arm64-v8a/vulkan.ad07xx.so", fake_elf, true),
    ]);

    let installed = install_driver_zip_bytes(&root, &zip_bytes)
        .expect("nested .so driver zip should install and flatten");
    assert_eq!(
        installed.library_path,
        installed.install_dir.join("vulkan.ad07xx.so")
    );
    assert_eq!(
        fs::read(&installed.library_path).expect("read flattened so"),
        fake_elf
    );

    let listed = list_installed_drivers(&root).expect("list installed drivers");
    assert_eq!(listed, vec![installed]);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rejects_crc32_mismatch_and_store_size_mismatch() {
    let root = temp_test_dir("zip_integrity");
    let meta_json = br#"{"name":"Turnip","driverVersion":"24.3","libraryName":"vulkan.ad07xx.so"}"#;

    // 1. Corrupt a byte inside the stored `.so` payload so IEEE CRC-32 fails.
    let mut bad_crc = build_zip(&[
        ("meta.json", meta_json, false),
        ("vulkan.ad07xx.so", b"\x7fELFgood-bytes", false),
    ]);
    let marker = b"good-bytes";
    let pos = bad_crc
        .windows(marker.len())
        .position(|w| w == marker)
        .expect("find payload marker");
    bad_crc[pos] ^= 0xff;
    assert!(matches!(
        install_driver_zip_bytes(&root, &bad_crc),
        Err(DriverPackageError::CrcMismatch { .. })
    ));

    // 2. Spoof `uncompressed_size = 0` in the Central Directory for a non-empty Store entry.
    let mut bad_store_size = build_zip(&[
        ("meta.json", meta_json, false),
        ("vulkan.ad07xx.so", b"\x7fELFstore-payload", false),
    ]);
    let cd_sig = ZIP_CD_SIG.to_le_bytes();
    let cd_pos = bad_store_size
        .windows(4)
        .position(|w| w == cd_sig)
        .expect("find first CD header");
    bad_store_size[cd_pos + 24..cd_pos + 28].copy_from_slice(&0u32.to_le_bytes());
    assert!(matches!(
        install_driver_zip_bytes(&root, &bad_store_size),
        Err(DriverPackageError::InvalidZip(_))
    ));

    let _ = fs::remove_dir_all(&root);
}

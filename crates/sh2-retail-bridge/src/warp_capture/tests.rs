//! Unit tests for `sh2-retail-bridge::warp_capture` (`SH2-403`).

use std::path::PathBuf;

use image::{Rgb, RgbImage};

use super::{
    compare_png_pair, compare_retail_against_sweep_dir, load_plan_from_json,
    plan_from_sweep_report_json,
};

fn unique_temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "sh2_warp_capture_{tag}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn loads_warp_capture_plan_and_derives_from_sweep_report() {
    let dir = unique_temp_dir("plan");
    let plan_path = dir.join("plan.json");
    std::fs::write(
        &plan_path,
        r#"{
            "settle_ms": 1500,
            "targets": [
                { "target_id": "er01", "stage_id": 2, "pos_mm": [-1200.0, 0.0, 2400.0], "yaw_rad": 1.5 }
            ]
        }"#,
    )
    .unwrap();
    let plan = load_plan_from_json(&plan_path).expect("load plan");
    assert_eq!(plan.settle_ms, 1500);
    assert_eq!(plan.targets.len(), 1);
    assert_eq!(plan.targets[0].target_id, "er01");

    let sweep_report = dir.join("report.json");
    std::fs::write(
        &sweep_report,
        r#"{
            "entries": [
                { "target_id": "er01", "stage_id": 2, "mode": "VanillaPs2" },
                { "target_id": "er01", "stage_id": 2, "mode": "Enhanced" },
                { "target_id": "ob01", "stage_id": 3, "mode": "VanillaPs2" },
                { "target_id": "wp01", "stage_id": 4, "mode": "VanillaPs2" }
            ]
        }"#,
    )
    .unwrap();
    let derived = plan_from_sweep_report_json(&sweep_report, &["ob01".into(), "er01".into()], None)
        .expect("derive plan");
    assert_eq!(derived.targets.len(), 2);
    assert_eq!(derived.targets[0].target_id, "er01");
    assert_eq!(derived.targets[1].target_id, "ob01");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn compares_identical_and_shifted_png_pairs_and_sweep_directory() {
    let dir = unique_temp_dir("cmp");
    let retail_dir = dir.join("retail");
    let sweep_dir = dir.join("sweep");
    std::fs::create_dir_all(&retail_dir).unwrap();
    std::fs::create_dir_all(&sweep_dir).unwrap();

    let img_a = RgbImage::from_pixel(32, 32, Rgb([100, 100, 100]));
    let img_b = RgbImage::from_pixel(32, 32, Rgb([120, 120, 120]));

    let r_er01 = retail_dir.join("er01_retail.png");
    let s_er01 = sweep_dir.join("er01_vanilla.png");
    img_a.save(&r_er01).unwrap();
    img_a.save(&s_er01).unwrap();

    let identical = compare_png_pair(&r_er01, &s_er01).expect("identical pair");
    assert!(identical.luma_mae < 1e-4);
    assert_eq!(identical.psnr_db, 99.0);
    assert!(identical.max_tile_luma_delta < 1e-4);

    let r_ob01 = retail_dir.join("ob01_retail.png");
    let s_ob01 = sweep_dir.join("ob01_vanilla.png");
    img_a.save(&r_ob01).unwrap();
    img_b.save(&s_ob01).unwrap();

    let shifted = compare_png_pair(&r_ob01, &s_ob01).expect("shifted pair");
    assert!((shifted.luma_mae - 20.0).abs() < 0.05);
    assert!((shifted.max_tile_luma_delta - 20.0).abs() < 0.05);
    assert!(shifted.psnr_db > 20.0 && shifted.psnr_db < 25.0);

    let report =
        compare_retail_against_sweep_dir(&retail_dir, &sweep_dir).expect("directory comparison");
    assert_eq!(report.entries.len(), 2);
    assert_eq!(report.entries[0].target_id, "er01");
    assert_eq!(report.entries[1].target_id, "ob01");
    assert!((report.mean_luma_mae - 10.0).abs() < 0.05);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rejects_unsafe_target_ids_and_quotes_shell_paths() {
    use super::{posix_shell_quote, validate_target_id};

    assert!(validate_target_id("er01_restroom-1").is_ok());
    assert!(validate_target_id("").is_err());
    assert!(validate_target_id("../evil").is_err());
    assert!(validate_target_id("er01;rm -rf /").is_err());
    assert_eq!(
        posix_shell_quote("/tmp/a b/it's.png"),
        "'/tmp/a b/it'\\''s.png'"
    );
}

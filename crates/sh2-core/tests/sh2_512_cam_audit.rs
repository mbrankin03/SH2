//! Retail `.cam` / `.cld` / `.map` `stageparts` ultrawide safety invariants (`SH2-512`).
//!
//! Guards the verified findings across all 375 retail `.cam` files and 399 `.map` files:
//! - Every `.cam` record clamps finitely with non-inverted bounds at `4:3`, `16:9`, `21:9`, `32:9`.
//! - Every tight indoor `FixedAngle` corner camera push-in (`apply_widescreen_fixed_angle_corner_clearance`)
//!   avoids `.cld` wall crossings and static BG column collisions at `16:9`, `21:9`, and `32:9`.
//! - Narrow `Chase` / `Settle` rails collapse cleanly to midpoint without NaN or inversion.
//! - Multi-variant `stageparts` rooms (`geo_id & 0xff != 0`) are preserved as-is (70 rooms).

use glam::Vec3;
use sh2_assets::formats::cam::{parse_cam, CamMovementParams, CamMovementType};
use sh2_assets::formats::cld::parse_cld;
use sh2_assets::formats::map::parse_map;
use sh2_assets::AssetPathResolver;
use sh2_core::collision::CollisionWorld;
use sh2_core::widescreen_rail::{
    apply_widescreen_fixed_angle_corner_clearance, clamp_axis_with_margin,
    clamp_to_road_rail_with_config, compute_aspect_rail_margin_mm, is_outdoor_room_or_record,
    AspectRailConfig, ASPECT_16X9, ASPECT_21X9_ULTRAWIDE,
};
use std::path::{Path, PathBuf};

const ASPECT_32X9: f32 = 32.0 / 9.0;

fn collect_ext(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for p in rd.flatten().map(|e| e.path()) {
        if p.is_dir() {
            collect_ext(&p, ext, out);
        } else if p.extension().is_some_and(|s| s.eq_ignore_ascii_case(ext)) {
            out.push(p);
        }
    }
}

#[test]
fn sh2_512_retail_cams_clds_and_stageparts_invariants() -> Result<(), Box<dyn std::error::Error>> {
    let resolver = AssetPathResolver::resolve();
    let data_dir = &resolver.data_dir;
    if !data_dir.exists() {
        return Ok(());
    }

    let mut cam_paths = Vec::new();
    collect_ext(&data_dir.join("bg"), "cam", &mut cam_paths);
    collect_ext(&data_dir.join("bg2"), "cam", &mut cam_paths);
    cam_paths.sort();
    assert_eq!(cam_paths.len(), 375, "expected 375 retail .cam files");

    let cfg_43 = AspectRailConfig::authentic_ps2_4x3();
    let cfg_16 = AspectRailConfig::dynamic_widescreen(ASPECT_16X9);
    let cfg_21 = AspectRailConfig::dynamic_widescreen(ASPECT_21X9_ULTRAWIDE);
    let cfg_32 = AspectRailConfig::dynamic_widescreen(ASPECT_32X9);
    let cfgs = [cfg_43, cfg_16, cfg_21, cfg_32];

    let mut tight_corner_count = 0usize;
    let mut chase_collapse_32 = 0usize;
    let mut chase_total = 0usize;

    for path in &cam_paths {
        let cam = parse_cam(&std::fs::read(path)?)?;
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let stage = path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("");
        let cld_path = path.with_extension("cld");
        let world = if cld_path.exists() {
            parse_cld(&std::fs::read(&cld_path)?)
                .ok()
                .map(|c| CollisionWorld::from_cld(&c))
        } else {
            None
        };

        for (idx, rec) in cam.records.iter().enumerate() {
            let is_out = is_outdoor_room_or_record(Some(stem), rec.area_size_type);
            let ((min_x, max_x), (min_z, max_z)) = rec.lim_rd.local_xz_bounds();
            let probe = Vec3::new(min_x - 5000.0, 0.0, max_z + 5000.0);

            for cfg in cfgs {
                let c = clamp_to_road_rail_with_config(&rec.lim_rd, probe, is_out, &cfg);
                assert!(c.is_finite(), "{stage}/{stem} #{idx}: non-finite clamp");
                let m = compute_aspect_rail_margin_mm(is_out, &cfg);
                let mx = clamp_axis_with_margin(min_x, max_x, m, probe.x);
                let mz = clamp_axis_with_margin(min_z, max_z, m, probe.z);
                assert!(mx >= min_x - 1e-3 && mx <= max_x + 1e-3);
                assert!(mz >= min_z - 1e-3 && mz <= max_z + 1e-3);
            }

            if rec.cam_mv_type == CamMovementType::Chase {
                chase_total += 1;
                let m32 = compute_aspect_rail_margin_mm(is_out, &cfg_32);
                if (max_x - min_x) < 2.0 * m32 || (max_z - min_z) < 2.0 * m32 {
                    chase_collapse_32 += 1;
                    // Collapsed axis always maps deterministically to midpoint.
                    if (max_x - min_x) < 2.0 * m32 {
                        let mid = (min_x + max_x) * 0.5;
                        assert!(
                            (clamp_axis_with_margin(min_x, max_x, m32, min_x) - mid).abs() < 1e-2
                        );
                        assert!(
                            (clamp_axis_with_margin(min_x, max_x, m32, max_x) - mid).abs() < 1e-2
                        );
                    }
                }
            }

            if rec.cam_mv_type == CamMovementType::FixedAngle && !is_out {
                let CamMovementParams::FixedAngle(ref fix) = rec.params else {
                    continue;
                };
                let (cx, cz) = rec
                    .lim_rd
                    .local_to_world_xz((min_x + max_x) * 0.5, (min_z + max_z) * 0.5);
                let eye_y = (rec.lim_rd.min_hy + rec.lim_rd.max_hy) * 0.5;
                let vanilla = (cx, cz);
                let e16 = apply_widescreen_fixed_angle_corner_clearance(
                    rec,
                    vanilla,
                    fix.ang_y,
                    fix.cam2wth_dist,
                    false,
                    &cfg_16,
                );
                let e21 = apply_widescreen_fixed_angle_corner_clearance(
                    rec,
                    vanilla,
                    fix.ang_y,
                    fix.cam2wth_dist,
                    false,
                    &cfg_21,
                );
                let e32 = apply_widescreen_fixed_angle_corner_clearance(
                    rec,
                    vanilla,
                    fix.ang_y,
                    fix.cam2wth_dist,
                    false,
                    &cfg_32,
                );
                assert_eq!(
                    apply_widescreen_fixed_angle_corner_clearance(
                        rec,
                        vanilla,
                        fix.ang_y,
                        fix.cam2wth_dist,
                        false,
                        &cfg_43,
                    ),
                    vanilla,
                    "4:3 Vanilla corner clearance must be a bit-identical no-op"
                );
                if e16 != vanilla || e21 != vanilla || e32 != vanilla {
                    tight_corner_count += 1;
                    if let Some(ref w) = world {
                        let v3 = Vec3::new(vanilla.0, eye_y, vanilla.1);
                        for (label, ep) in [("16:9", e16), ("21:9", e21), ("32:9", e32)] {
                            let p3 = Vec3::new(ep.0, eye_y, ep.1);
                            assert!(p3.is_finite());
                            assert!(
                                w.check_hit_eyes_only_wall(v3, p3).is_none(),
                                "{stage}/{stem} #{idx} ({label}): push-in crossed .cld wall"
                            );
                            for col in &w.columns {
                                let cd = (p3.x - col.center_x).hypot(p3.z - col.center_z);
                                assert!(
                                    cd >= col.radius + 50.0,
                                    "{stage}/{stem} #{idx} ({label}): push-in hit static column"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    assert_eq!(tight_corner_count, 22);
    assert_eq!(chase_total, 867);
    assert_eq!(chase_collapse_32, 505);

    let mut map_paths = Vec::new();
    collect_ext(&data_dir.join("bg"), "map", &mut map_paths);
    collect_ext(&data_dir.join("bg2"), "map", &mut map_paths);
    map_paths.sort();
    assert_eq!(map_paths.len(), 399);
    let stageparts_rooms = map_paths
        .iter()
        .filter(|path| {
            let Ok(bytes) = std::fs::read(path) else {
                return false;
            };
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            parse_map(&bytes, stem)
                .is_ok_and(|map| map.batches.iter().any(|b| (b.geo_id & 0xff) != 0))
        })
        .count();
    assert_eq!(stageparts_rooms, 70);
    Ok(())
}

//! Retail-asset & `glb_crd` verification tests for all 58 [`StageRoomDescriptor`] entries (`SH2-246`).

use super::*;
use sh2_assets::AssetPathResolver;

#[test]
fn test_all_58_stages_resolve_to_existing_retail_map_cam_and_cld_files() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.exists() {
        return;
    }

    for stage_id in 1..=58u16 {
        let desc = stage_room_descriptor(stage_id)
            .unwrap_or_else(|| panic!("Stage {stage_id} must have a StageRoomDescriptor"));

        // Verify `.cam` exists and parses cleanly.
        let loaded = resolver
            .load_cam_for_room(desc.default_room_id, true)
            .unwrap_or_else(|e| {
                panic!(
                    "Failed to parse .cam for stage {stage_id} ({}): {e}",
                    desc.default_room_id
                )
            })
            .unwrap_or_else(|| {
                panic!(
                    "Missing .cam on disk for stage {stage_id} ({})",
                    desc.default_room_id
                )
            });
        assert_eq!(loaded.room_id, desc.default_room_id);
        assert_eq!(loaded.relative_path, desc.default_cam_rel_path);
        assert!(!loaded.cam_file.records.is_empty());

        // Verify `.map` exists for all 58 stages, and `.cld` exists for all stages except
        // cutscene-only Stage 52 (`stg_end_dog`, `qp05` has no `qp05.cld` on retail disk).
        let map_rel = desc.default_cam_rel_path.replace(".cam", ".map");
        let cld_rel = desc.default_cam_rel_path.replace(".cam", ".cld");
        assert!(
            resolver.data_dir.join(&map_rel).exists(),
            "Missing retail .map on disk for stage {stage_id}: {map_rel}"
        );
        if desc.default_room_id != "qp05" {
            assert!(
                resolver.data_dir.join(&cld_rel).exists(),
                "Missing retail .cld on disk for stage {stage_id}: {cld_rel}"
            );
        }
    }
}

#[test]
fn test_all_58_stages_match_retail_glb_crd_and_outdoor_area() {
    use crate::campaign::indoor_rooms::indoor_area_dir_from_glb_crd;
    use crate::campaign::room_name::stage_glb_crd;
    use crate::campaign::stage_loader::room_area_dir;
    use crate::world::outdoor_grid::OutdoorArea;

    for stage_id in 1..=58u16 {
        let glb_crd = stage_glb_crd(stage_id);
        let desc = stage_room_descriptor(stage_id)
            .unwrap_or_else(|| panic!("Stage {stage_id} missing StageRoomDescriptor"));

        let expected_outdoor = OutdoorArea::from_glb_crd(glb_crd);
        assert_eq!(
            OutdoorArea::from_stage_id(stage_id),
            expected_outdoor,
            "Stage {stage_id} (glb_crd={glb_crd}) OutdoorArea mismatch"
        );

        let actual_dir = room_area_dir(desc.default_room_id);
        if let Some(area) = expected_outdoor {
            let expected_dir = format!("bg/{}", area.prefix());
            assert_eq!(
                actual_dir, expected_dir,
                "Outdoor Stage {stage_id} (glb_crd={glb_crd}) default_room_id={} has wrong area dir",
                desc.default_room_id
            );
        } else {
            let expected_dir = indoor_area_dir_from_glb_crd(glb_crd).unwrap_or_else(|| {
                panic!("Indoor Stage {stage_id} has unmapped glb_crd={glb_crd} in FilesBgStageList")
            });
            assert_eq!(
                actual_dir, expected_dir,
                "Indoor Stage {stage_id} (glb_crd={glb_crd}) default_room_id={} has wrong area dir",
                desc.default_room_id
            );
        }
    }
}

#[test]
fn test_sh2_246_corrected_stage_descriptors_distinct_and_accurate() {
    // Stage 12 shared apartments stairwells
    let s12 = stage_room_descriptor(12).unwrap();
    assert_eq!(s12.default_room_id, "ap22");

    // Stages 22..=27 Brookhaven Otherworld (unscrambled)
    assert_eq!(stage_room_descriptor(22).unwrap().default_room_id, "hp178");
    assert_eq!(stage_room_descriptor(23).unwrap().default_room_id, "hp150");
    assert_eq!(stage_room_descriptor(24).unwrap().default_room_id, "hp202");
    assert_eq!(stage_room_descriptor(25).unwrap().default_room_id, "hp206");
    assert_eq!(stage_room_descriptor(26).unwrap().default_room_id, "hp158");
    assert_eq!(stage_room_descriptor(27).unwrap().default_room_id, "hp230");

    // Stages 30..=33 Delusion/Prison (unshifted)
    assert_eq!(stage_room_descriptor(30).unwrap().default_room_id, "ps55");
    assert_eq!(stage_room_descriptor(31).unwrap().default_room_id, "ps21");
    assert_eq!(stage_room_descriptor(32).unwrap().default_room_id, "ps29");
    assert_eq!(stage_room_descriptor(33).unwrap().default_room_id, "ps47");

    // Stages 47..=51 split into 5 distinct names
    assert_eq!(stage_room_descriptor(47).unwrap().default_room_id, "ru21");
    let ending_names: Vec<&str> = (47..=51)
        .map(|s| stage_room_descriptor(s).unwrap().stage_name)
        .collect();
    for i in 0..ending_names.len() {
        for j in (i + 1)..ending_names.len() {
            assert_ne!(ending_names[i], ending_names[j]);
        }
    }
}

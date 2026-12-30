use glam::Vec3;
use sh2_assets::formats::cld::{CldFile, FloorTriangle, WallSegment};
use sh2_core::camera::CHARA_FALLBACK_HEAD_HEIGHT_MM;
use sh2_core::collision::raycast::{clamp_camera_ray, is_cld_material_thru, RaycastFilter};

use super::{
    derive_safe_spawn_from_cld, derive_safe_spawn_from_cld_with_cam, parse_cam, parse_cld,
    AssetPathResolver, SWEEP_EYE_HEIGHT_MM,
};

#[test]
fn sweep_eye_height_matches_ps2_chara_fallback_head_height() {
    assert_eq!(SWEEP_EYE_HEIGHT_MM, CHARA_FALLBACK_HEAD_HEIGHT_MM);
    assert_eq!(SWEEP_EYE_HEIGHT_MM, 950.0);
}

#[test]
fn sh2_486_spawn_avoids_sub_250mm_thru_wall_and_grazing_side_wall() {
    // Construct a 3000 x 3000 mm enclosed box (`X in [0, 3000]`, `Z in [0, 3000]`) with:
    // - Candidate A near `(1500, 500)`: sits 100 mm behind a `.cld` `Thru` chain-link bar at
    //   `Z = 600` (so `clamp_camera_ray` sees a long 2500 mm sightline to `Z = 3000`, which would
    //   have won on `score` without `FWD_CONE_CLEARANCE_MM`).
    // - Candidate B near `(1500, 1400)`: clear of all solid & `Thru` walls (`>= 250 mm` in
    //   its forward ±45° cone), with a slightly shorter 1600 mm sightline to `Z = 3000`.
    let make_tri = |cx: f32, cz: f32| {
        FloorTriangle::new(
            [
                [cx - 10.0, 0.0, cz - 10.0],
                [cx + 10.0, 0.0, cz - 10.0],
                [cx, 0.0, cz + 20.0],
            ],
            0,
        )
    };
    let make_wall = |start: [f32; 2], end: [f32; 2], material: u32| WallSegment {
        start,
        end,
        y_top: -2_000.0,
        y_bottom: 100.0,
        group: 1,
        material,
    };

    let cld = CldFile {
        floors: vec![make_tri(1500.0, 500.0), make_tri(1500.0, 1400.0)],
        walls: vec![
            make_wall([0.0, 0.0], [3000.0, 0.0], 0),
            make_wall([3000.0, 0.0], [3000.0, 3000.0], 0),
            make_wall([3000.0, 3000.0], [0.0, 3000.0], 0),
            make_wall([0.0, 3000.0], [0.0, 0.0], 0),
            // Chain-link `Thru` barrier (material `9`, `SLUS_202.28` `clCheckHitEyeVectorWall`
            // `0x00139b90`) 100 mm in front of Candidate A (`Z = 600`).
            make_wall([0.0, 600.0], [3000.0, 600.0], 9),
        ],
        ..CldFile::default()
    };

    assert!(is_cld_material_thru(9), "material 9 is PS2 chainlink Thru");
    let (spawn_pos, _yaw) =
        derive_safe_spawn_from_cld(&cld).expect("safe spawn must be derived from synthetic .cld");
    assert!(
        (spawn_pos[2] - 1400.0).abs() < 20.0,
        "spawn must choose clear interior candidate (Z≈1400) over <250mm Thru-bar candidate (Z≈500), got {spawn_pos:?}"
    );
}

#[test]
fn retail_ap76_and_ap80_spawns_sit_below_1250mm_ceiling_and_see_walls() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.is_dir() {
        return;
    }
    let filter = RaycastFilter::default();
    for stem in ["bg/ap/ap76", "bg/ap/ap80"] {
        let Ok(bytes) = std::fs::read(resolver.data_dir.join(format!("{stem}.cld"))) else {
            continue;
        };
        let cld = parse_cld(&bytes).expect("retail apartment .cld must parse");
        let cam = std::fs::read(resolver.data_dir.join(format!("{stem}.cam")))
            .ok()
            .and_then(|b| parse_cam(&b).ok());
        let (spawn_pos, yaw) = derive_safe_spawn_from_cld_with_cam(&cld, cam.as_ref())
            .expect("safe spawn must be derived");
        let eye = Vec3::new(
            spawn_pos[0],
            spawn_pos[1] - SWEEP_EYE_HEIGHT_MM,
            spawn_pos[2],
        );
        // Eye must sit strictly below the 1250 mm single-story ceiling (PS2 -Y is up).
        assert!(
            eye.y > -1_250.0 && eye.y < 0.0,
            "{stem}: eye.y={} must be inside [-1250, 0]",
            eye.y
        );
        // Forward sightline must intersect the room enclosure (proving we spawned inside
        // the room and below the `.cld` wall top rather than in an unwalled exterior strip).
        let fwd = Vec3::new(yaw.sin(), 0.0, yaw.cos());
        let clamped = clamp_camera_ray(eye, eye + fwd * 10_000.0, cld.walls.iter(), &filter);
        assert!(
            (clamped - eye).length() < 10_000.0,
            "{stem}: forward sightline from {eye:?} yaw={yaw} missed all .cld walls"
        );
    }
}

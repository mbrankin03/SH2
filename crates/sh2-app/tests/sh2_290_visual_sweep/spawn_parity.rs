use sh2_app::stage_sweep::SWEEP_FRAME_COUNT;
use sh2_assets::AssetPathResolver;

#[test]
fn retail_ma85_sweep_spawn_avoids_camera_inside_wall() {
    use sh2_app::stage_sweep::{
        MICRO_PAN_DEG_PER_TICK, MICRO_WALK_MM_PER_TICK, SWEEP_MIN_WALL_CLEARANCE_MM,
        SWEEP_NEAR_WALL_PROBE_MM,
    };
    let require_retail = std::env::var("SH2_REQUIRE_RETAIL").as_deref() == Ok("1");
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.is_dir() {
        if require_retail {
            panic!(
                "SH2_REQUIRE_RETAIL=1 but retail assets missing under {}",
                resolver.data_dir.display()
            );
        }
        return;
    }
    let cld = sh2_assets::parse_cld(
        &std::fs::read(resolver.data_dir.join("bg2/ma/ma85.cld")).expect("read bg2/ma/ma85.cld"),
    )
    .expect("parse bg2/ma/ma85.cld");
    let cam = sh2_assets::formats::cam::parse_cam(
        &std::fs::read(resolver.data_dir.join("bg2/ma/ma85.cam")).expect("read bg2/ma/ma85.cam"),
    )
    .expect("parse bg2/ma/ma85.cam");

    let (pos, yaw) =
        sh2_app::stage_sweep::catalog::derive_safe_spawn_from_cld_with_cam(&cld, Some(&cam))
            .expect("ma85 must resolve a safe spawn");
    let filter = sh2_core::collision::raycast::RaycastFilter::default();
    let base_fwd = glam::Vec3::new(yaw.sin(), 0.0, yaw.cos());
    let eye_h = sh2_app::stage_sweep::catalog::SWEEP_EYE_HEIGHT_MM;
    for t in 0..SWEEP_FRAME_COUNT {
        let frame_yaw = yaw + (t as f32) * MICRO_PAN_DEG_PER_TICK.to_radians();
        let walk_mm = (t as f32) * MICRO_WALK_MM_PER_TICK;
        let eye = glam::Vec3::new(
            pos[0] + base_fwd.x * walk_mm,
            pos[1] - eye_h,
            pos[2] + base_fwd.z * walk_mm,
        );
        let fwd = glam::Vec3::new(frame_yaw.sin(), 0.0, frame_yaw.cos());
        let clamped = sh2_core::collision::raycast::clamp_camera_ray(
            eye,
            eye + fwd * SWEEP_NEAR_WALL_PROBE_MM,
            cld.walls.iter(),
            &filter,
        );
        let clearance = (clamped - eye).length();
        assert!(
            clearance >= SWEEP_MIN_WALL_CLEARANCE_MM,
            "ma85 sweep frame {t} hit wall (clearance={clearance:.1} mm, pos={pos:?}, yaw={frame_yaw:.3})"
        );
    }

    // Verify canonical Stage 57 entry lands inside `bg2/ma/ma65.cam` with >=150 mm clearance.
    let (entry_pos, entry_yaw) = sh2_core::campaign::resolve_canonical_stage_entry_pose(57);
    let ma65_cam = sh2_assets::formats::cam::parse_cam(
        &std::fs::read(resolver.data_dir.join("bg2/ma/ma65.cam")).expect("read ma65.cam"),
    )
    .expect("parse ma65.cam");
    let ma65_cld = sh2_assets::parse_cld(
        &std::fs::read(resolver.data_dir.join("bg2/ma/ma65.cld")).expect("read ma65.cld"),
    )
    .expect("parse ma65.cld");
    assert!(
        ma65_cam.records.iter().any(|r| r
            .lim_sw
            .xz_sum_dist_from_lim_area(entry_pos[0], entry_pos[2], false)
            .0
            <= 0.0),
        "Stage 57 canonical entry pose {entry_pos:?} must fall inside bg2/ma/ma65.cam"
    );
    let entry_eye = glam::Vec3::new(entry_pos[0], entry_pos[1] - eye_h, entry_pos[2]);
    let entry_fwd = glam::Vec3::new(entry_yaw.sin(), 0.0, entry_yaw.cos());
    let entry_clamped = sh2_core::collision::raycast::clamp_camera_ray(
        entry_eye,
        entry_eye + entry_fwd * SWEEP_NEAR_WALL_PROBE_MM,
        ma65_cld.walls.iter(),
        &filter,
    );
    assert!((entry_clamped - entry_eye).length() >= SWEEP_MIN_WALL_CLEARANCE_MM);

    // Verify the live `STAGE_WISH_BF` door transition into `ma85` (`event_list[11]`: Move,
    // `dest_ev_pos_offset = 0xb4`, `dest_shape = DoorLineNegX`) via `event_result_move_position`.
    let ev = &sh2_core::events::stages_act2::STAGE_WISH_BF.event_list[11];
    let dest_off = ev.dest_ev_pos_offset();
    let dest_shape = ev.dest_shape_kind().expect("ev[11] dest shape");
    assert_eq!(dest_off, 0xb4);
    assert_eq!(
        dest_shape,
        sh2_core::types::EventDestShapeKind::DoorLineNegX
    );
    let (ma85_door_pos, ma85_door_yaw) = sh2_core::events::triggers::event_result_move_position(
        sh2_core::events::stages_act2::STAGE_WISH_BF.pos_list,
        dest_off,
        dest_shape,
        0.0,
    )
    .expect("decode STAGE_WISH_BF ev[11] move destination");
    assert!(
        cam.records.iter().any(|r| r
            .lim_sw
            .xz_sum_dist_from_lim_area(ma85_door_pos[0], ma85_door_pos[2], false)
            .0
            <= 0.0),
        "ma85 door destination {ma85_door_pos:?} must fall inside bg2/ma/ma85.cam"
    );
    assert!(cld.floors.iter().any(|tri| tri
        .sample_height(ma85_door_pos[0], ma85_door_pos[2])
        .is_some()));
    let door_eye = glam::Vec3::new(ma85_door_pos[0], ma85_door_pos[1] - eye_h, ma85_door_pos[2]);
    let door_fwd = glam::Vec3::new(ma85_door_yaw.sin(), 0.0, ma85_door_yaw.cos());
    let door_clamped = sh2_core::collision::raycast::clamp_camera_ray(
        door_eye,
        door_eye + door_fwd * SWEEP_NEAR_WALL_PROBE_MM,
        cld.walls.iter(),
        &filter,
    );
    assert!(
        (door_clamped - door_eye).length() >= SWEEP_MIN_WALL_CLEARANCE_MM,
        "ma85 door destination {ma85_door_pos:?} yaw={ma85_door_yaw:.3} must have >= {SWEEP_MIN_WALL_CLEARANCE_MM} mm forward clearance"
    );
}

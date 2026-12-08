//! Golden-vector and retail-asset 1:1 parity tests for Observation Deck (`ob01`) PS2 rail camera
//! and `Stage_Data::glb_crd` (`_stage + 0x24`) wiring (`SH2-271`).
//!
//! Ground truth:
//! - `SLUS_202.28` `vcAdjTgtMvVecYByCurNearRoad` (`0x0019b990`, `view/vc_main.c:3025-3132`)
//! - `sh2pc.exe` `FUN_0051b9e0` (`0x0051b9e0`, `sh2pc_00510000.c:8520-8696`)
//! - `SLUS_202.28` `FilesBgStageList` (`0x003401e0`) & `RoomName` (`0x001af0f0`)

use super::rect_area;
use crate::camera::chase::vc_adj_tgt_mv_vec_y_by_cur_near_road;
use crate::camera::Ps2CameraController;
use crate::campaign::room_name::{room_id_glb_crd, stage_glb_crd};
use crate::scenario::ScenarioKind;
use crate::simulation::SimulationCore;
use glam::Vec3;
use sh2_assets::formats::cam::{
    AreaSizeType, CamMovementParams, CamMovementType, ChaseCamParam, FixAngCamParam, RoadRecord,
};
use sh2_assets::AssetPathResolver;

fn ob01_record1_synthetic() -> RoadRecord {
    RoadRecord {
        lim_sw: rect_area(3_500.0, 28_500.0, -15_500.0, 0.0, 0.0, -4_000.0),
        lim_rd: rect_area(3_500.0, 28_500.0, -16_856.0, -16_248.0, -804.0, -4_570.0),
        flags: 0,
        mv_y_type: 2,
        area_size_type: AreaSizeType::Outdoor,
        rd_dir_type: 1,
        cam_mv_type: CamMovementType::FixedAngle,
        params: CamMovementParams::FixedAngle(FixAngCamParam {
            ang_x: -0.168,
            ang_y: 0.0,
            ofs_hy: 0.0,
            cam2wth_dist: 2_000.0,
        }),
        ..RoadRecord::default()
    }
}

#[test]
fn test_vc_adj_tgt_mv_vec_y_wide_ramp_for_glb_crd_2_and_5_vs_default() {
    let rec = ob01_record1_synthetic();
    let chara_pos = Vec3::new(20_766.102, -24.062, -15_325.021);
    let cam_tgt_pos = Vec3::new(20_766.102, -24.062, -16_552.0);
    let dist_xz = (chara_pos.x - cam_tgt_pos.x).hypot(chara_pos.z - cam_tgt_pos.z);

    // Wide ramp `(500.0, 15500.0)` for `glb_crd == 5` (`ob01`) and `glb_crd == 2` (`cb*`).
    let expected_wide_ratio = (15_500.0 - dist_xz) / (15_500.0 - 500.0);
    let expected_wide_y = -804.0 * expected_wide_ratio + -4_570.0 * (1.0 - expected_wide_ratio);

    for glb_crd in [2, 5] {
        let mut mv = Vec3::ZERO;
        vc_adj_tgt_mv_vec_y_by_cur_near_road(
            &mut mv,
            &rec,
            cam_tgt_pos,
            chara_pos,
            -961.562,
            -1_411.562,
            false,
            glb_crd,
        );
        let final_y = cam_tgt_pos.y + mv.y;
        assert!(
            (final_y - expected_wide_y).abs() < 0.1,
            "glb_crd={glb_crd}: expected cam_y≈{expected_wide_y:.2}, got {final_y:.2}"
        );
        assert!(
            (final_y - (-986.8)).abs() < 1.5,
            "glb_crd={glb_crd}: expected cam_y near -986.8 mm, got {final_y:.2}"
        );
    }

    // Standard ramp `(600.0, 3500.0)` for other stages (`glb_crd = 0, 6, 9`).
    let expected_std_ratio = (3_500.0 - dist_xz) / (3_500.0 - 600.0);
    let expected_std_y = -804.0 * expected_std_ratio + -4_570.0 * (1.0 - expected_std_ratio);
    for glb_crd in [0, 6, 9] {
        let mut mv = Vec3::ZERO;
        vc_adj_tgt_mv_vec_y_by_cur_near_road(
            &mut mv,
            &rec,
            cam_tgt_pos,
            chara_pos,
            -961.562,
            -1_411.562,
            false,
            glb_crd,
        );
        let final_y = cam_tgt_pos.y + mv.y;
        assert!(
            (final_y - expected_std_y).abs() < 0.1,
            "glb_crd={glb_crd}: expected std cam_y≈{expected_std_y:.2}, got {final_y:.2}"
        );
    }
}

#[test]
fn test_vc_adj_tgt_mv_vec_y_case0_stage1_and_case4_chase_ofs_hy() {
    // Case 0: `glb_crd == 1 && chara_pos.x >= -20000.0` shifts clamp center to `chara_top_y - 750.0`
    // (`SLUS_202.28` `0x0019b990`, `vc_main.c:3075-3082`; `sh2pc.exe` `0x0051b9e0`, `sh2pc_00510000.c:8595-8607`).
    let mut rec0 = ob01_record1_synthetic();
    rec0.mv_y_type = 0;
    let chara_top_y = -937.5;
    let cam_tgt = Vec3::new(0.0, -500.0, -150.0); // dist_xz = 150 -> band = 0

    let mut mv_stage1_east = Vec3::ZERO;
    vc_adj_tgt_mv_vec_y_by_cur_near_road(
        &mut mv_stage1_east,
        &rec0,
        cam_tgt,
        Vec3::new(0.0, 0.0, 0.0),
        chara_top_y,
        -1_387.5,
        true,
        1,
    );
    assert!(
        ((cam_tgt.y + mv_stage1_east.y) - (chara_top_y - 750.0)).abs() < 1e-3,
        "glb_crd=1 x>= -20000 must clamp to chara_top_y - 750.0"
    );

    let mut mv_stage1_west = Vec3::ZERO;
    let cam_tgt_west = Vec3::new(-25_000.0, -500.0, -150.0);
    vc_adj_tgt_mv_vec_y_by_cur_near_road(
        &mut mv_stage1_west,
        &rec0,
        cam_tgt_west,
        Vec3::new(-25_000.0, 0.0, 0.0),
        chara_top_y,
        -1_387.5,
        true,
        1,
    );
    assert!(
        ((cam_tgt_west.y + mv_stage1_west.y) - (chara_top_y - 250.0)).abs() < 1e-3,
        "glb_crd=1 x < -20000 must clamp to chara_top_y - 250.0"
    );

    // Case 4 with `cam_mv_type == Chase` adds `chs.ofs_hy` (`sh2pc.exe` `0x0051b9e0`, `sh2pc_00510000.c:8639-8642`)
    // and treats `glb_crd == 5` as outdoor (`-250.0`).
    let mut rec4 = ob01_record1_synthetic();
    rec4.mv_y_type = 4;
    rec4.cam_mv_type = CamMovementType::Chase;
    rec4.params = CamMovementParams::Chase(ChaseCamParam {
        ofs_hy: -100.0,
        ..ChaseCamParam::default()
    });
    // Place chara at `z = 0.0` with camera at `z = -1000.0` (`dir_ang = 0`, `(max_z - lz)/span = 0.0`)
    // and at `z = -15500.0` with camera at `z = -16500.0` (`dir_ang = 0`, `(max_z - lz)/span = 1.0`).
    let cam4_a = Vec3::new(10_000.0, -1_000.0, -1_000.0);
    let chr4_a = Vec3::new(10_000.0, 0.0, 0.0);
    let ratio_a =
        crate::camera::chase::vc_ret_near_ratio_switch_area_in_xz_pos(&rec4, chr4_a, cam4_a)
            .clamp(0.0, 1.0);
    let mut mv4_a = Vec3::ZERO;
    vc_adj_tgt_mv_vec_y_by_cur_near_road(
        &mut mv4_a,
        &rec4,
        cam4_a,
        chr4_a,
        chara_top_y,
        -1_387.5,
        false,
        5,
    );
    let expected4_a = (-1_387.5 + (-100.0)) * ratio_a
        + (1.0 - ratio_a) * (-250.0 + (-100.0) + rec4.lim_rd.min_hy + chr4_a.y);
    assert!(
        ((cam4_a.y + mv4_a.y) - expected4_a).abs() < 1e-2,
        "case 4 (a, ratio={ratio_a:.2}) glb_crd=5 Chase expected {expected4_a:.2}, got {:.2}",
        cam4_a.y + mv4_a.y
    );

    let cam4_b = Vec3::new(10_000.0, -1_000.0, -16_500.0);
    let chr4_b = Vec3::new(10_000.0, 0.0, -15_500.0);
    let ratio_b =
        crate::camera::chase::vc_ret_near_ratio_switch_area_in_xz_pos(&rec4, chr4_b, cam4_b)
            .clamp(0.0, 1.0);
    assert!(
        (ratio_a - ratio_b).abs() > 0.9,
        "expected opposite switch-area ends, got ratio_a={ratio_a}, ratio_b={ratio_b}"
    );
    let mut mv4_b = Vec3::ZERO;
    vc_adj_tgt_mv_vec_y_by_cur_near_road(
        &mut mv4_b,
        &rec4,
        cam4_b,
        chr4_b,
        chara_top_y,
        -1_387.5,
        false,
        5,
    );
    let expected4_b = (-1_387.5 + (-100.0)) * ratio_b
        + (1.0 - ratio_b) * (-250.0 + (-100.0) + rec4.lim_rd.min_hy + chr4_b.y);
    assert!(
        ((cam4_b.y + mv4_b.y) - expected4_b).abs() < 1e-2,
        "case 4 (b, ratio={ratio_b:.2}) glb_crd=5 Chase expected {expected4_b:.2}, got {:.2}",
        cam4_b.y + mv4_b.y
    );
}

#[test]
fn test_loading_ob01_sets_stage_glb_crd_5_and_room_id_glb_crd_all_prefixes() {
    assert_eq!(stage_glb_crd(3), 5);
    assert_eq!(room_id_glb_crd("ob01"), Some(5));
    assert_eq!(room_id_glb_crd("bg/ob/ob01.cam"), Some(5));
    assert_eq!(room_id_glb_crd("CA11"), Some(1));
    assert_eq!(room_id_glb_crd("cb54"), Some(2));
    assert_eq!(room_id_glb_crd("cc50"), Some(3));
    assert_eq!(room_id_glb_crd("cd01"), Some(4));
    assert_eq!(room_id_glb_crd("er01"), Some(6));
    assert_eq!(room_id_glb_crd("bw01"), Some(7));
    assert_eq!(room_id_glb_crd("th01"), Some(8));
    assert_eq!(room_id_glb_crd("ap06"), Some(9));
    assert_eq!(room_id_glb_crd("hp01"), Some(10));
    assert_eq!(room_id_glb_crd("ps09"), Some(11));
    assert_eq!(room_id_glb_crd("rr21"), Some(12));
    assert_eq!(room_id_glb_crd("ru21"), Some(13));
    assert_eq!(room_id_glb_crd("qp01"), Some(14));
    assert_eq!(room_id_glb_crd("qt01"), Some(15));
    assert_eq!(room_id_glb_crd("bg2/ma/ma01.cam"), Some(16));
    assert_eq!(room_id_glb_crd("unknown_room"), None);

    // SimulationCore::transition_to_room("ob01", ...) (test rooms / checkpoints)
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    assert_eq!(sim.camera.stage_glb_crd(), 6); // starts in Stage 2 `er01`
    let _ = sim.transition_to_room(
        "ob01",
        Vec3::new(20_766.102, -24.062, -15_325.021),
        0.0,
        true,
    );
    assert_eq!(sim.camera.stage_glb_crd(), 5);

    // SimulationCore::transition_stage_with_camera(3, ...) (Campaign Stage 3 Observation Deck)
    let mut sim_stage = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let _ = sim_stage.transition_stage_with_camera(
        3,
        "Observation Deck",
        Some("ob01"),
        Vec3::new(20_766.102, -24.062, -15_325.021),
        -179.225_f32.to_radians(),
        true,
    );
    assert_eq!(sim_stage.camera.stage_glb_crd(), 5);
}

#[test]
fn test_retail_ob01_cam_record1_frames_james_at_parking_lot_and_railing() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ob/ob01.cam").exists() {
        return;
    }

    let pos_parking = Vec3::new(20_766.102, -24.062, -15_325.021);
    let yaw_parking = -179.225_f32.to_radians();
    let pos_railing = Vec3::new(11_063.0, -29.0, -3_313.0);

    for prefer_sh2ee in [false, true] {
        let mut ctrl = Ps2CameraController::new();
        assert!(
            ctrl.load_room_cam_with_resolver(&resolver, "ob01", prefer_sh2ee),
            "ob01.cam must load (prefer_sh2ee={prefer_sh2ee})"
        );
        assert_eq!(
            ctrl.stage_glb_crd(),
            5,
            "loading ob01.cam must set stage_glb_crd to 5"
        );

        // 1. Parking lot wall position `(20766.102, -24.062, -15325.021)`
        ctrl.reset_to_player(pos_parking, yaw_parking);
        for _ in 0..120 {
            ctrl.tick(pos_parking, yaw_parking, 0.0, 0.0);
        }
        assert_eq!(
            ctrl.active_road_index,
            Some(1),
            "parking lot position must select ob01.cam record [1] (prefer_sh2ee={prefer_sh2ee})"
        );
        let eye_parking = ctrl.curr_snapshot.eye;
        assert!(
            (eye_parking.y - (-986.8)).abs() < 25.0,
            "ob01 parking lot cam_y must be ≈ -986.8 mm (framing James, not shooting over his head at -1622 mm); got {:.2} (prefer_sh2ee={prefer_sh2ee})",
            eye_parking.y
        );
        // Camera X must track James along the `lim_rd` rail `[3500, 28500]`.
        assert!(
            (eye_parking.x - pos_parking.x).abs() < 250.0,
            "ob01 parking lot cam_x must track James X ({:.1}), got {:.1}",
            pos_parking.x,
            eye_parking.x
        );

        // 2. Observation Deck railing position `(11063.0, -29.0, -3313.0)`
        ctrl.reset_to_player(pos_railing, 0.0);
        for _ in 0..120 {
            ctrl.tick(pos_railing, 0.0, 0.0, 0.0);
        }
        assert_eq!(
            ctrl.active_road_index,
            Some(1),
            "railing position must select ob01.cam record [1] (prefer_sh2ee={prefer_sh2ee})"
        );
        let eye_railing = ctrl.curr_snapshot.eye;
        // With the wide 15.5m ramp (`glb_crd == 5`), at `dist_xz ≈ 13239 mm` cam_y ≈ -4002 mm
        // (well below the -4570 mm ceiling where the broken 3.5m ramp clamped immediately).
        assert!(
            eye_railing.y > -4_200.0 && eye_railing.y < -3_800.0,
            "ob01 railing cam_y must smoothly crane up to ≈ -4002 mm (not clamp to -4570 mm); got {:.2} (prefer_sh2ee={prefer_sh2ee})",
            eye_railing.y
        );
    }
}

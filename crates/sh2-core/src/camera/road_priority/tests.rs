use super::*;
use sh2_assets::formats::cam::{
    AreaSizeType, CamMovementParams, CamMovementType, ChaseCamParam, RoadArea,
};

fn make_record(
    min_x: f32,
    max_x: f32,
    rd_type: RoadType,
    area_size_type: AreaSizeType,
    flags: u16,
) -> RoadRecord {
    RoadRecord {
        lim_sw: RoadArea {
            x0: min_x,
            z0: -1000.0,
            x1: min_x,
            z1: 1000.0,
            x2: max_x,
            z2: 1000.0,
            min_hy: -2000.0,
            max_hy: 2000.0,
        },
        lim_rd: RoadArea::default(),
        kind_id: 0,
        flags,
        area_size_type,
        rd_type,
        mv_y_type: 0,
        ofs_watch_hy: -300.0,
        trace_btm_hy: 0.0,
        rd_dir_type: 0,
        projection: 448.0,
        proj_volume: 0.0,
        proj_sec: 0.0,
        cam_mv_type: CamMovementType::Chase,
        params: CamMovementParams::Chase(ChaseCamParam::default()),
    }
}

#[test]
fn test_ret_prio_stg_evnt_cb_ap_cc_and_retail_stages() {
    let mut flags = [0u32; 24];
    // cb block 0x12 checks game_flag[1] bit 15
    let ctx_cb = StageEventPriorityContext {
        stage_id: 2,
        block_number: 0x12,
        room_id: 0,
        player_pos: Vec3::ZERO,
        flag_words: &flags,
    };
    assert!(!ret_prio_stg_evnt(&ctx_cb));
    assert_eq!(
        ret_road_use_priority(RoadType::Event, false, Some(&ctx_cb)),
        6
    );

    flags[1] |= 1 << 0x0f;
    let ctx_cb_set = StageEventPriorityContext {
        stage_id: 2,
        block_number: 0x12,
        room_id: 0,
        player_pos: Vec3::ZERO,
        flag_words: &flags,
    };
    assert!(ret_prio_stg_evnt(&ctx_cb_set));
    assert_eq!(
        ret_road_use_priority(RoadType::Event, false, Some(&ctx_cb_set)),
        0
    );

    // cc block 0x29 checks game_flag[5] bit 8
    flags[5] |= 1 << 8;
    let ctx_cc = StageEventPriorityContext {
        stage_id: 3,
        block_number: 0x29,
        room_id: 0,
        player_pos: Vec3::ZERO,
        flag_words: &flags,
    };
    assert!(ret_prio_stg_evnt(&ctx_cc));

    // ap room 0x15 checks game_flag[2] bit 31
    flags[2] |= 1 << 31;
    let ctx_ap = StageEventPriorityContext {
        stage_id: 9,
        block_number: 0,
        room_id: 0x15,
        player_pos: Vec3::ZERO,
        flag_words: &flags,
    };
    assert!(ret_prio_stg_evnt(&ctx_ap));
}

#[test]
fn test_find_nearest_item_data_radius_and_inhibit() {
    let items = [
        CameraItemCandidate {
            id: 1,
            pos: Vec3::new(5001.0, 0.0, 0.0),
            center_y: -500.0,
        },
        CameraItemCandidate {
            id: 2,
            pos: Vec3::new(1200.0, 0.0, 1600.0),
            center_y: -400.0,
        },
        CameraItemCandidate {
            id: 3,
            pos: Vec3::new(300.0, 0.0, 400.0),
            center_y: -300.0,
        },
    ];
    let found = find_nearest_item_data(Vec3::ZERO, 0, &items);
    assert_eq!(found.item_id, Some(3));
    assert!((found.dist_mm - 500.0).abs() < 1e-3);
    assert_eq!(found.center_y, Some(-300.0));

    let inhibited = find_nearest_item_data(Vec3::ZERO, PLAYER_FLAG_INHIBIT_ITEM_CAM, &items);
    assert_eq!(inhibited.item_id, None);
    assert_eq!(inhibited.dist_mm, NEAREST_ITEM_MAX_DIST_MM);
}

#[test]
fn test_vc_set_cur_near_road_hysteresis_rules() {
    let old_ev = make_record(-1000.0, 0.0, RoadType::Event, AreaSizeType::Wide, 0);
    let new_rd = make_record(
        0.0,
        1000.0,
        RoadType::Road,
        AreaSizeType::Wide,
        VC_RD_WARP_IN_F,
    );

    // 1. Advantage for Event is 50 mm -> 2.0 * adv = 100 mm; at old_dist = 80 mm (<100), keep old Event!
    let hold_prio = resolve_cur_near_road_hysteresis(
        Some(RoadSelectionCandidate {
            index: 0,
            record: &old_ev,
            priority: 6,
            signed_dist_mm: 80.0,
        }),
        RoadSelectionCandidate {
            index: 1,
            record: &new_rd,
            priority: 2,
            signed_dist_mm: -50.0,
        },
        0.0,
    );
    assert!(!hold_prio.switched);

    // 2. Travel-angle guard: equal priority, still inside old (-20 mm) while new is deeper (-300 mm),
    //    traveling parallel to road (ang = 0.1 rad < 20 deg) -> keep old!
    let old_rd = make_record(-1000.0, 0.0, RoadType::Road, AreaSizeType::Tiny, 0);
    let hold_ang = resolve_cur_near_road_hysteresis(
        Some(RoadSelectionCandidate {
            index: 0,
            record: &old_rd,
            priority: 2,
            signed_dist_mm: -20.0,
        }),
        RoadSelectionCandidate {
            index: 1,
            record: &new_rd,
            priority: 2,
            signed_dist_mm: -300.0,
        },
        0.1,
    );
    assert!(!hold_ang.switched);

    // 3. Same geometry, but traveling >= 20 deg (0.5 rad) -> switches and triggers warp_cut!
    let switch_ang = resolve_cur_near_road_hysteresis(
        Some(RoadSelectionCandidate {
            index: 0,
            record: &old_rd,
            priority: 2,
            signed_dist_mm: -20.0,
        }),
        RoadSelectionCandidate {
            index: 1,
            record: &new_rd,
            priority: 2,
            signed_dist_mm: -300.0,
        },
        0.5,
    );
    assert!(switch_ang.switched);
    assert!(switch_ang.warp_cut);

    // 4. VC_RD_NO_EXTRA_AREA_F removes extra boundary advantage (adv == 0.0)
    let no_extra = make_record(
        -1000.0,
        0.0,
        RoadType::Road,
        AreaSizeType::Outdoor,
        VC_RD_NO_EXTRA_AREA_F,
    );
    assert_eq!(advantage_dist_of_old_cur_road(&no_extra), 0.0);

    // 5. `vcGetXZSumDistFromLimArea` (`0x0019d980`) returns L1 sum `dx + dz` outside corners
    // `new_rd` has `lim_sw` X=[0, 1000], Z=[-1000, 1000]: at (1300, 0, 1400), dx=300, dz=400 -> 700 (not hypot 500)
    let corner_dist = signed_xz_dist_from_lim_sw(&new_rd, Vec3::new(1300.0, 0.0, 1400.0));
    assert!((corner_dist - 700.0).abs() < 1e-4);
}

//! Deterministic golden-vector tests for `stageparts` switches across Act 1, Act 2, and BFW.

use super::*;
use crate::events::stageparts::{stageparts_tick, StagePartsContext, StagePartsState};
use crate::events::EventFlags;

fn ctx<'a>(stage_id: u16, room_id: u16, flags: &'a EventFlags) -> StagePartsContext<'a> {
    StagePartsContext {
        stage_id,
        room_id,
        player_y_mm: 0.0,
        player_pos_xz: [0.0, 0.0],
        cutscene_id: 0,
        cutscene_frame: 0.0,
        dt_secs: 0.0,
        flags,
        has_blue_gem: false,
        enable_sh2ee_fixes: false,
    }
}

#[test]
fn test_fix_town_gate_events_matches_sh2ee_unconditional_patch_and_flag_95() {
    let mut flags = EventFlags::new();
    let mut state = StagePartsState::default();

    let mut c = ctx(5, 0x2e, &flags);
    c.dt_secs = 1.0 / 60.0;
    let out_vanilla = stageparts_tick(&mut state, &c);
    assert!(out_vanilla.visibility.is_batch_visible(0x2e, 0, 2));
    assert!(!out_vanilla.visibility.is_batch_visible(0x2e, 0, 1));

    flags.set(FLAG_WOODSIDE_GATE_UNLOCKED, true);
    let mut c_open = ctx(5, 0x2e, &flags);
    c_open.dt_secs = 1.0 / 60.0;
    c_open.enable_sh2ee_fixes = true;
    let out_open = stageparts_tick(&mut state, &c_open);
    assert!(out_open.visibility.is_batch_visible(0x2e, 0, 1));
    assert!(!out_open.visibility.is_batch_visible(0x2e, 0, 2));
    assert!(out_open.visibility.is_batch_visible(0x2e, 0, 3));
}

#[test]
fn test_prison_room2d_and_town_west_room12_match_pc_disassembly() {
    let mut flags = EventFlags::new();
    let mut state = StagePartsState::default();

    let mut c = ctx(33, R_PRISON_SOUTH_CELLS, &flags);
    c.enable_sh2ee_fixes = true;
    let out_unset = stageparts_tick(&mut state, &c);
    assert!(out_unset.visibility.is_batch_visible(0x2d, 0, 2));
    assert!(!out_unset.visibility.is_batch_visible(0x2d, 0, 1));

    flags.set(FLAG_PRISON_ROOM2D_SWITCH, true);
    let mut c_set = ctx(33, R_PRISON_SOUTH_CELLS, &flags);
    c_set.enable_sh2ee_fixes = true;
    let out_set = stageparts_tick(&mut state, &c_set);
    assert!(out_set.visibility.is_batch_visible(0x2d, 0, 1));
    assert!(!out_set.visibility.is_batch_visible(0x2d, 0, 2));

    flags.set(FLAG_TOWN_WEST_ROOM12_MAIN, true);
    let mut c_tw = ctx(14, 0x12, &flags);
    c_tw.enable_sh2ee_fixes = true;
    let out_tw = stageparts_tick(&mut state, &c_tw);
    assert!(out_tw.visibility.is_batch_visible(0x12, 0, 1));
    assert!(out_tw.visibility.is_batch_visible(0x12, 0, 2));
}

#[test]
fn test_sh2ee_map_mesh_toggle_all_seven_stages() {
    let mut flags = EventFlags::new();
    let mut state = StagePartsState::default();

    let mut c = ctx(2, R_MOTORHOME, &flags);
    c.enable_sh2ee_fixes = true;
    assert!(stageparts_tick(&mut state, &c)
        .visibility
        .is_batch_visible(0x05, 0, 1));

    flags.set(FLAG_PLACED_COPPER_RING, true);
    flags.set(FLAG_PLACED_LEAD_RING, true);
    let mut c25 = ctx(25, 0xd6, &flags);
    c25.enable_sh2ee_fixes = true;
    let out25 = stageparts_tick(&mut state, &c25);
    assert!(out25.visibility.is_batch_visible(0xd6, 0, 1));
    assert!(out25.visibility.is_batch_visible(0xd6, 0, 2));

    flags.set(FLAG_USED_BLUE_GEM_SECOND, true);
    let mut c42 = ctx(42, 0x5b, &flags);
    c42.has_blue_gem = true;
    c42.enable_sh2ee_fixes = true;
    let out42 = stageparts_tick(&mut state, &c42);
    assert!(out42.visibility.is_batch_visible(0x5b, 0, 1));
    assert_eq!(out42.hotel_room_312_memo_flag, 0x2d6);

    let mut c10 = ctx(10, 0x5c, &flags);
    c10.enable_sh2ee_fixes = true;
    assert!(stageparts_tick(&mut state, &c10)
        .visibility
        .is_batch_visible(0x5c, 0, 1));
    flags.set(FLAG_MET_EDDIE, true);
    let mut c10_after = ctx(10, 0x5c, &flags);
    c10_after.enable_sh2ee_fixes = true;
    assert!(stageparts_tick(&mut state, &c10_after)
        .visibility
        .is_batch_visible(0x5c, 0, 2));

    let mut c22 = ctx(22, 0xaa, &flags);
    c22.has_blue_gem = true;
    c22.enable_sh2ee_fixes = true;
    assert!(stageparts_tick(&mut state, &c22)
        .visibility
        .is_batch_visible(0xaa, 0, 1));

    let mut c23 = ctx(23, R_HSP_ALT_LOBBY, &flags);
    c23.cutscene_id = CS_HSP_ALT_RPT_CHASE_3;
    c23.enable_sh2ee_fixes = true;
    assert!(stageparts_tick(&mut state, &c23)
        .visibility
        .is_batch_visible(0x97, 0, 2));

    flags.set(FLAG_USED_BLUE_GEM_FIRST, true);
    let mut c38 = ctx(38, 0x01, &flags);
    c38.cutscene_id = CS_END_REBIRTH_EPILOGUE;
    c38.has_blue_gem = true;
    c38.enable_sh2ee_fixes = true;
    let out38 = stageparts_tick(&mut state, &c38);
    assert!(out38.visibility.is_batch_visible(0x01, 0, 1));
    assert!(out38.visibility.is_batch_visible(0x0b, 0, 4));
}

#[test]
fn test_stg_end_recovery_ru73_ru74_player_y_visibility_matches_sh2pc_00440968() {
    let flags = EventFlags::new();
    let mut state = StagePartsState::default();

    let mut c_cat = ctx(48, 0x49, &flags);
    c_cat.player_y_mm = -2500.0;
    let catwalk = stageparts_tick(&mut state, &c_cat);
    assert!(!catwalk.visibility.is_batch_visible(0x49, 0, 1));
    assert!(catwalk.visibility.is_batch_visible(0x49, 0, 2));
    assert!(catwalk.visibility.is_batch_visible(0x49, 0, 3));
    assert!(catwalk.visibility.is_batch_visible(0x49, 0, 4));
    assert!(!catwalk.visibility.is_batch_visible(0x49, 0, 5));
    assert!(!catwalk.visibility.is_batch_visible(0x4c, 0, 1));

    let mut c_roof = ctx(48, 0x49, &flags);
    c_roof.player_y_mm = -14_500.0;
    let rooftop = stageparts_tick(&mut state, &c_roof);
    assert!(rooftop.visibility.is_batch_visible(0x49, 0, 1));
    assert!(!rooftop.visibility.is_batch_visible(0x49, 0, 2));
    assert!(!rooftop.visibility.is_batch_visible(0x49, 0, 3));
    assert!(!rooftop.visibility.is_batch_visible(0x49, 0, 4));
    assert!(rooftop.visibility.is_batch_visible(0x49, 0, 5));
    assert!(rooftop.visibility.is_batch_visible(0x4c, 0, 1));
}

#[test]
fn test_sh2_396_act1_stages_9_22_vanilla_26() {
    let mut flags = EventFlags::new();
    let mut state = StagePartsState::default();

    // Stage 9 (`0x00599415`): room 0x13, flag 91
    assert_eq!(
        stageparts_tick(&mut state, &ctx(9, 0x13, &flags))
            .visibility
            .room_mask(0x13),
        Some(0)
    );
    flags.set(91, true);
    assert_eq!(
        stageparts_tick(&mut state, &ctx(9, 0x13, &flags))
            .visibility
            .room_mask(0x13),
        Some(1 << 0)
    );

    // Stage 22 vanilla (`0x0058be80`): room 0x30 -> 0x27 (flag 213), room 0x49 -> 0xab (flag 214)
    assert_eq!(
        stageparts_tick(&mut state, &ctx(22, 0x30, &flags))
            .visibility
            .room_mask(0x27),
        Some(1 << 0)
    );
    flags.set(213, true);
    assert_eq!(
        stageparts_tick(&mut state, &ctx(22, 0x30, &flags))
            .visibility
            .room_mask(0x27),
        Some(0)
    );
    assert_eq!(
        stageparts_tick(&mut state, &ctx(22, 0x49, &flags))
            .visibility
            .room_mask(0xab),
        Some(0)
    );
    flags.set(214, true);
    assert_eq!(
        stageparts_tick(&mut state, &ctx(22, 0x49, &flags))
            .visibility
            .room_mask(0xab),
        Some(1 << 0)
    );

    // Stage 26 (`0x00588bee`): room 0x46 -> 0x9e, flags 21/22/23 -> bits (5|4|3) vs (2|1|0)
    assert_eq!(
        stageparts_tick(&mut state, &ctx(26, 0x46, &flags))
            .visibility
            .room_mask(0x9e),
        Some(0b00_0111)
    );
    flags.set(21, true);
    flags.set(22, true);
    flags.set(23, true);
    assert_eq!(
        stageparts_tick(&mut state, &ctx(26, 0x46, &flags))
            .visibility
            .room_mask(0x9e),
        Some(0b11_1000)
    );
}

#[test]
fn test_sh2_396_act2_society_prison_labyrinth_stages_30_32_34_35_36() {
    let mut flags = EventFlags::new();
    let mut state = StagePartsState::default();

    // Stage 30: 0x62 -> 0x37 (flag 268), 0x64 -> 0x35 (flag 271)
    assert_eq!(
        stageparts_tick(&mut state, &ctx(30, 0x62, &flags))
            .visibility
            .room_mask(0x37),
        Some(1 << 1)
    );
    flags.set(268, true);
    assert_eq!(
        stageparts_tick(&mut state, &ctx(30, 0x62, &flags))
            .visibility
            .room_mask(0x37),
        Some(1 << 0)
    );
    assert_eq!(
        stageparts_tick(&mut state, &ctx(30, 0x64, &flags))
            .visibility
            .room_mask(0x35),
        Some(1 << 1)
    );
    flags.set(271, true);
    assert_eq!(
        stageparts_tick(&mut state, &ctx(30, 0x64, &flags))
            .visibility
            .room_mask(0x35),
        Some(1 << 0)
    );

    // Stage 32: 0x68 -> 0x1d (item 0x070d present while !flag 285)
    assert_eq!(
        stageparts_tick(&mut state, &ctx(32, 0x68, &flags))
            .visibility
            .room_mask(0x1d),
        Some(1 << 0)
    );
    flags.set(285, true);
    assert_eq!(
        stageparts_tick(&mut state, &ctx(32, 0x68, &flags))
            .visibility
            .room_mask(0x1d),
        Some(0)
    );

    // Stage 34: 0x89 -> 0x56(1), 0x84 -> 0x7d(flag 330), 0x87 -> 0x79/0x7a/0x7b (flags 325, 327)
    assert_eq!(
        stageparts_tick(&mut state, &ctx(34, 0x89, &flags))
            .visibility
            .room_mask(0x56),
        Some(1 << 1)
    );
    assert_eq!(
        stageparts_tick(&mut state, &ctx(34, 0x84, &flags))
            .visibility
            .room_mask(0x7d),
        Some(1 << 1)
    );
    flags.set(330, true);
    assert_eq!(
        stageparts_tick(&mut state, &ctx(34, 0x84, &flags))
            .visibility
            .room_mask(0x7d),
        Some(1 << 0)
    );
    let out34 = stageparts_tick(&mut state, &ctx(34, 0x87, &flags));
    assert_eq!(out34.visibility.room_mask(0x79), Some(1 << 0));
    assert_eq!(out34.visibility.room_mask(0x7b), Some(1 << 1));
    assert_eq!(out34.visibility.room_mask(0x7a), Some(1 << 1));
    flags.set(325, true);
    flags.set(327, true);
    let out34_after = stageparts_tick(&mut state, &ctx(34, 0x87, &flags));
    assert_eq!(out34_after.visibility.room_mask(0x79), Some(0));
    assert_eq!(out34_after.visibility.room_mask(0x7b), Some(1 << 0));
    assert_eq!(out34_after.visibility.room_mask(0x7a), Some(1 << 0));

    // Stage 35: 0x8a -> 0x63/0x64 (cutscene 0x43 or 0x44 in [951..=1651])
    assert_eq!(
        stageparts_tick(&mut state, &ctx(35, 0x8a, &flags))
            .visibility
            .room_mask(0x63),
        Some(0)
    );
    let mut c35 = ctx(35, 0x8a, &flags);
    c35.cutscene_id = 0x44;
    c35.cutscene_frame = 1200.0;
    let out35 = stageparts_tick(&mut state, &c35);
    assert_eq!(out35.visibility.room_mask(0x63), Some(0b11));
    assert_eq!(out35.visibility.room_mask(0x64), Some(0b11_1111));

    // Stage 36: 0x8b Hangman (flags 343..=348 -> 0x6d), 0x86 (flag 367 -> 0x6a), 0x89 (0x55/0x56)
    assert_eq!(
        stageparts_tick(&mut state, &ctx(36, 0x8b, &flags))
            .visibility
            .room_mask(0x6d),
        Some(0)
    );
    for f in 343..=348 {
        flags.set(f, true);
    }
    assert_eq!(
        stageparts_tick(&mut state, &ctx(36, 0x8b, &flags))
            .visibility
            .room_mask(0x6d),
        Some(0b11_1111)
    );
    assert_eq!(
        stageparts_tick(&mut state, &ctx(36, 0x86, &flags))
            .visibility
            .room_mask(0x6a),
        Some(1 << 1)
    );
    flags.set(367, true);
    assert_eq!(
        stageparts_tick(&mut state, &ctx(36, 0x86, &flags))
            .visibility
            .room_mask(0x6a),
        Some(1 << 0)
    );
    let mut c36_89 = ctx(36, 0x89, &flags);
    c36_89.cutscene_id = 1;
    c36_89.cutscene_frame = 830.0;
    let out36_89 = stageparts_tick(&mut state, &c36_89);
    assert_eq!(out36_89.visibility.room_mask(0x55), Some(1 << 0));
    assert_eq!(out36_89.visibility.room_mask(0x56), Some(1 << 0));
}

#[test]
fn test_sh2_396_act2_hotel_stages_39_40_41_42_vanilla_43_45() {
    let mut flags = EventFlags::new();
    let mut state = StagePartsState::default();

    // Stage 39: 0xa5 -> 0x04 (flag 386), 0xa6 -> 0x07 (flag 385)
    assert_eq!(
        stageparts_tick(&mut state, &ctx(39, 0xa5, &flags))
            .visibility
            .room_mask(0x04),
        Some(0b0110)
    );
    flags.set(386, true);
    assert_eq!(
        stageparts_tick(&mut state, &ctx(39, 0xa5, &flags))
            .visibility
            .room_mask(0x04),
        Some(0b1001)
    );
    assert_eq!(
        stageparts_tick(&mut state, &ctx(39, 0xa6, &flags))
            .visibility
            .room_mask(0x07),
        Some(1 << 0)
    );
    flags.set(385, true);
    assert_eq!(
        stageparts_tick(&mut state, &ctx(39, 0xa6, &flags))
            .visibility
            .room_mask(0x07),
        Some(1 << 1)
    );

    // Stage 40: 0x98 -> 0x2c (flag 383), 0x9a -> 0x23 (flag 31), 0x99 -> 0x20 (flag 30)
    assert_eq!(
        stageparts_tick(&mut state, &ctx(40, 0x98, &flags))
            .visibility
            .room_mask(0x2c),
        Some(1 << 1)
    );
    flags.set(383, true);
    assert_eq!(
        stageparts_tick(&mut state, &ctx(40, 0x98, &flags))
            .visibility
            .room_mask(0x2c),
        Some(1 << 0)
    );
    assert_eq!(
        stageparts_tick(&mut state, &ctx(40, 0x9a, &flags))
            .visibility
            .room_mask(0x23),
        Some(1 << 0)
    );
    flags.set(31, true);
    assert_eq!(
        stageparts_tick(&mut state, &ctx(40, 0x9a, &flags))
            .visibility
            .room_mask(0x23),
        Some(0)
    );
    assert_eq!(
        stageparts_tick(&mut state, &ctx(40, 0x99, &flags))
            .visibility
            .room_mask(0x20),
        Some(1 << 0)
    );
    flags.set(30, true);
    assert_eq!(
        stageparts_tick(&mut state, &ctx(40, 0x99, &flags))
            .visibility
            .room_mask(0x20),
        Some(0)
    );

    // Stage 41: 0x9d -> 0x4b/0x4c/0x4e (flag 402), 0x9e -> 0x55/0x56 (flags 413, 412)
    let out41 = stageparts_tick(&mut state, &ctx(41, 0x9d, &flags));
    assert_eq!(out41.visibility.room_mask(0x4b), Some(1 << 0));
    assert_eq!(out41.visibility.room_mask(0x4c), Some(1 << 0));
    assert_eq!(out41.visibility.room_mask(0x4e), Some(0));
    flags.set(402, true);
    let out41_after = stageparts_tick(&mut state, &ctx(41, 0x9d, &flags));
    assert_eq!(out41_after.visibility.room_mask(0x4b), Some(0));
    assert_eq!(out41_after.visibility.room_mask(0x4c), Some(0));
    assert_eq!(out41_after.visibility.room_mask(0x4e), Some(1 << 0));
    flags.set(413, true);
    flags.set(412, true);
    let out41_9e = stageparts_tick(&mut state, &ctx(41, 0x9e, &flags));
    assert_eq!(out41_9e.visibility.room_mask(0x55), Some(1 << 1));
    assert_eq!(out41_9e.visibility.room_mask(0x56), Some(1 << 0));

    // Stage 42 vanilla: 0xa2 -> 0x5c/0x5d (flag 475), 0xa3 -> 0x5a (flag 473)
    let out42 = stageparts_tick(&mut state, &ctx(42, 0xa2, &flags));
    assert_eq!(out42.visibility.room_mask(0x5c), Some(1 << 0));
    assert_eq!(out42.visibility.room_mask(0x5d), Some(1 << 0));
    flags.set(FLAG_USED_VIDEO_TAPE, true);
    let out42_after = stageparts_tick(&mut state, &ctx(42, 0xa2, &flags));
    assert_eq!(out42_after.visibility.room_mask(0x5c), Some(0));
    assert_eq!(out42_after.visibility.room_mask(0x5d), Some(1 << 1));
    assert_eq!(
        stageparts_tick(&mut state, &ctx(42, 0xa3, &flags))
            .visibility
            .room_mask(0x5a),
        Some(1 << 0)
    );
    flags.set(473, true);
    assert_eq!(
        stageparts_tick(&mut state, &ctx(42, 0xa3, &flags))
            .visibility
            .room_mask(0x5a),
        Some(1 << 1)
    );

    // Stage 43: 0xb6 -> 0x04(0), 0xb7 -> 0x07(1)
    assert_eq!(
        stageparts_tick(&mut state, &ctx(43, 0xb6, &flags))
            .visibility
            .room_mask(0x04),
        Some(1 << 0)
    );
    assert_eq!(
        stageparts_tick(&mut state, &ctx(43, 0xb7, &flags))
            .visibility
            .room_mask(0x07),
        Some(1 << 1)
    );

    // Stage 45: cutscene 0x56 -> 0x37(0) else -1
    assert_eq!(
        stageparts_tick(&mut state, &ctx(45, 0x00, &flags))
            .visibility
            .room_mask(0x37),
        Some(0)
    );
    let mut c45 = ctx(45, 0x00, &flags);
    c45.cutscene_id = 0x56;
    assert_eq!(
        stageparts_tick(&mut state, &c45).visibility.room_mask(0x37),
        Some(1 << 0)
    );
}

#[test]
fn test_sh2_396_bfw_stages_53_54_55_56_58() {
    let mut flags = EventFlags::new();
    let mut state = StagePartsState::default();

    // Stage 53: 0x0d -> 0x01 (flag 669)
    assert_eq!(
        stageparts_tick(&mut state, &ctx(53, 0x0d, &flags))
            .visibility
            .room_mask(0x01),
        Some(1 << 0)
    );
    flags.set(669, true);
    assert_eq!(
        stageparts_tick(&mut state, &ctx(53, 0x0d, &flags))
            .visibility
            .room_mask(0x01),
        Some(1 << 1)
    );

    // Stage 54: BFW Town (`x > -20000 && z > -20000` -> 0x0b(1), 0x0c(0))
    let mut c54 = ctx(54, 0x00, &flags);
    c54.player_pos_xz = [5000.0, 5000.0];
    let out54 = stageparts_tick(&mut state, &c54);
    assert_eq!(out54.visibility.room_mask(0x0b), Some(1 << 1));
    assert_eq!(out54.visibility.room_mask(0x0c), Some(1 << 0));

    // Stage 55: 0xc6 (flag 722 + cutscene 0x68), 0xc1 (flags 672, 670)
    let out55 = stageparts_tick(&mut state, &ctx(55, 0xc6, &flags));
    assert_eq!(out55.visibility.room_mask(0x01), Some(1 << 1));
    assert_eq!(out55.visibility.room_mask(0x02), Some((1 << 3) | (1 << 0)));
    assert_eq!(out55.visibility.room_mask(0x03), Some(1 << 1));
    assert_eq!(out55.visibility.room_mask(0x04), Some(1 << 0));
    flags.set(722, true);
    let mut c55_cs = ctx(55, 0xc6, &flags);
    c55_cs.cutscene_id = 0x68;
    let out55_cs = stageparts_tick(&mut state, &c55_cs);
    assert_eq!(out55_cs.visibility.room_mask(0x01), Some(1 << 0));
    assert_eq!(
        out55_cs.visibility.room_mask(0x02),
        Some((1 << 1) | (1 << 2))
    );
    assert_eq!(
        out55_cs.visibility.room_mask(0x03),
        Some((1 << 0) | (1 << 2))
    );
    assert_eq!(out55_cs.visibility.room_mask(0x04), Some(1 << 1));

    let out55_c1 = stageparts_tick(&mut state, &ctx(55, 0xc1, &flags));
    assert_eq!(
        out55_c1.visibility.room_mask(0x2b),
        Some((1 << 1) | (1 << 2))
    );
    flags.set(672, true);
    flags.set(670, true);
    assert_eq!(
        stageparts_tick(&mut state, &ctx(55, 0xc1, &flags))
            .visibility
            .room_mask(0x2b),
        Some(1 << 0)
    );

    // Stage 56: 0xc7 -> 0x48 (flag 709)
    assert_eq!(
        stageparts_tick(&mut state, &ctx(56, 0xc7, &flags))
            .visibility
            .room_mask(0x48),
        Some(1 << 1)
    );
    flags.set(709, true);
    assert_eq!(
        stageparts_tick(&mut state, &ctx(56, 0xc7, &flags))
            .visibility
            .room_mask(0x48),
        Some(1 << 0)
    );

    // Stage 58: 0x22 -> 0x4e(1), 0x27 -> 0x43(1), 0x20 -> 0x6e (flag 26)
    assert_eq!(
        stageparts_tick(&mut state, &ctx(58, 0x22, &flags))
            .visibility
            .room_mask(0x4e),
        Some(1 << 1)
    );
    assert_eq!(
        stageparts_tick(&mut state, &ctx(58, 0x27, &flags))
            .visibility
            .room_mask(0x43),
        Some(1 << 1)
    );
    assert_eq!(
        stageparts_tick(&mut state, &ctx(58, 0x20, &flags))
            .visibility
            .room_mask(0x6e),
        Some(1 << 0)
    );
    flags.set(26, true);
    assert_eq!(
        stageparts_tick(&mut state, &ctx(58, 0x20, &flags))
            .visibility
            .room_mask(0x6e),
        Some(0)
    );
}

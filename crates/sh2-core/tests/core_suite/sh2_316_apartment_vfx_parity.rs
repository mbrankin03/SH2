//! Layer 3 deterministic parity tests for `SH2-316`:
//! - Bug 1: Retail PC `sh2pc.exe` `FUN_004c7c10` (`0x004c7c10`) + `HH_Class_Plural_Phenomenon_01`
//!   (`0x004ebe46..0x004ec0b2`) raise-dust room whitelist, `0xab` Y-threshold, `0xb8` flag `502`,
//!   and `DustSystem::clear()` on room transitions.
//! - Bug 2: Retail PC `sh2pc.exe` `EvRoomInit` (`0x0059b9d0..0x0059ba76`) + `enSetInsect`
//!   (`0x004ab8c0`) + `enKillAllInsect` (`0x004ab650`) Butterfly Room (`ap34`, `0x16`) moths.

use glam::Vec3;
use sh2_core::ai::creatures::insects::{
    InsectState, APART_E2F_INSECT_COUNT, APART_E2F_INSECT_HOME_POS_MM, EN_SET_INSECT_SCATTER_MM,
    ROOM_APART_E2F_BUTTERFLY_ID, STAGE_APART_E2F_ID,
};
use sh2_core::ai::sensory::DifficultyLevel;
use sh2_core::ai::spawn::EnemySpawnConditionContext;
use sh2_core::ai::{ActiveEnemy, AiSubsystem};
use sh2_core::campaign::room_name::room_name_for_stage_pos;
use sh2_core::events::EventFlags;
use sh2_core::lighting::{
    should_emit_raise_dust, should_emit_raise_dust_points, DustSystem,
    PLURAL_PHENOMENON_RAISE_DUST_VEL, RAISE_DUST_ROOM_0XAB_MAX_Y_MM, RAISE_DUST_ROOM_0XB8_FLAG,
    RAISE_DUST_ROOM_IDS,
};

#[test]
fn sh2_316_raise_dust_whitelist_and_retail_pc_drift_gates() {
    // 1. All 9 unconditional retail PC raise-dust rooms return true regardless of Y or flag 502.
    for room_id in [0x7au16, 0x7c, 0x7e, 0x80, 0x82, 0x85, 0xb6, 0xb7, 0xb9] {
        assert!(
            RAISE_DUST_ROOM_IDS.contains(&room_id),
            "0x{room_id:02x} must be in RAISE_DUST_ROOM_IDS"
        );
        assert!(should_emit_raise_dust(room_id, -500.0, false));
        assert!(should_emit_raise_dust(room_id, 0.0, false));
    }

    // 2. Room 0xab (`sh2pc.exe` `0x004c7c10` lines 2564-2567): early return ONLY when BOTH
    //    `param_1[1] <= -10.0 && param_2[1] <= -10.0`; emits raise dust if either point > -10.0.
    assert!(!should_emit_raise_dust(
        0xab,
        RAISE_DUST_ROOM_0XAB_MAX_Y_MM,
        false
    ));
    assert!(!should_emit_raise_dust(0xab, -10.01, true));
    assert!(!should_emit_raise_dust(0xab, -500.0, true));
    assert!(should_emit_raise_dust(0xab, -9.99, false));
    assert!(should_emit_raise_dust(0xab, 0.0, false));
    assert!(!should_emit_raise_dust_points(0xab, -10.0, -10.0, false));
    assert!(!should_emit_raise_dust_points(0xab, -15.0, -10.0, true));
    assert!(should_emit_raise_dust_points(0xab, -10.0, -9.99, false));
    assert!(should_emit_raise_dust_points(0xab, -9.99, -10.0, false));
    assert!(should_emit_raise_dust_points(0xab, 0.0, -50.0, false));

    // 3. Room 0xb8 (`sh2pc.exe` `0x004c7c10` lines 2569-2572): requires DAT_01f7aa1c & 0x400000 (flag 502).
    assert_eq!(RAISE_DUST_ROOM_0XB8_FLAG, 502);
    assert!(!should_emit_raise_dust(0xb8, 0.0, false));
    assert!(should_emit_raise_dust(0xb8, 0.0, true));

    // 4. Non-whitelisted rooms must NEVER emit raise dust:
    //    - `ap30` (0x17) and `ap34` (0x16) from the Wood Side Apartments 2F playtest
    //    - `0x21`, `0x25`, `0x26`, `0x62`, `0x63` (99), `0x6a`: ripple/splash rooms in 0x004c7c10
    //      that explicitly clear `bVar2 = false` (or hit default) in 0x004ebe46
    //    - `0xbb`: present in SLUS_202.28 prototype, removed in retail PC sh2pc.exe
    for excluded in [
        0x00u16, 0x0f, 0x10, 0x16, 0x17, 0x18, 0x21, 0x25, 0x26, 0x62, 0x63, 0x6a, 0xbb,
    ] {
        assert!(
            !should_emit_raise_dust(excluded, 0.0, true),
            "room 0x{excluded:02x} must NOT emit raise dust"
        );
    }

    // 5. Verify exact playtest report location in `ap30` (Stage 7, XYZ(-20708, 0, 21890)).
    let ap30_room = room_name_for_stage_pos(STAGE_APART_E2F_ID, [-20_708.0, 0.0, 21_890.0]);
    assert_eq!(ap30_room, 0x17);
    assert!(!should_emit_raise_dust(ap30_room, 0.0, true));
}

#[test]
fn sh2_316_dust_system_clear_resets_motes_on_room_transition() {
    let mut dust = DustSystem::new();
    dust.spawn_raise_dust(
        Vec3::new(0.0, -50.0, 0.0),
        Vec3::from_array(PLURAL_PHENOMENON_RAISE_DUST_VEL),
        0.0,
    );
    assert_eq!(dust.motes.len(), 3);
    dust.clear();
    assert!(dust.motes.is_empty());
}

#[test]
fn sh2_316_ap34_ev_room_init_spawns_and_cleans_up_butterfly_room_moths() {
    // Verify `RoomNameJms()` resolves both the playtest position and the enSetInsect home position
    // in Stage 7 (`ApartE2f`) to room `0x16` (`ap34`, Room 202).
    assert_eq!(
        room_name_for_stage_pos(STAGE_APART_E2F_ID, [-21_719.0, -5.0, 59_050.0]),
        ROOM_APART_E2F_BUTTERFLY_ID
    );
    assert_eq!(
        room_name_for_stage_pos(STAGE_APART_E2F_ID, APART_E2F_INSECT_HOME_POS_MM),
        ROOM_APART_E2F_BUTTERFLY_ID
    );

    let flags = EventFlags::new();
    let mut ai = AiSubsystem::default();

    // Entering `ap34` (Stage 7, room `0x16`) via `spawn_from_manifest_with_context` spawns
    // 5 `RoomInsect` controllers (`enSetInsect([-22800, -700, 59200], 5)` -> 10 billboards).
    let ctx_ap34 = EnemySpawnConditionContext::from_flags(DifficultyLevel::Normal, &flags)
        .with_room_name(ROOM_APART_E2F_BUTTERFLY_ID);
    ai.spawn_from_manifest_with_context(&[], STAGE_APART_E2F_ID, &ctx_ap34);

    let home = Vec3::from_array(APART_E2F_INSECT_HOME_POS_MM);
    let insects: Vec<_> = ai
        .enemies
        .iter()
        .filter_map(|e| match &e.controller {
            ActiveEnemy::RoomInsect(ctrl) => Some(ctrl),
            _ => None,
        })
        .collect();
    assert_eq!(insects.len(), APART_E2F_INSECT_COUNT);
    for ctrl in &insects {
        assert_eq!(ctrl.state, InsectState::Stay);
        assert_eq!(ctrl.home_pos, home);
        let delta = (ctrl.position - home).abs();
        assert!(
            delta.x <= EN_SET_INSECT_SCATTER_MM + 1e-3
                && delta.y <= EN_SET_INSECT_SCATTER_MM + 1e-3
                && delta.z <= EN_SET_INSECT_SCATTER_MM + 1e-3,
            "moth position {:?} exceeds ±{EN_SET_INSECT_SCATTER_MM} mm scatter around {home:?}",
            ctrl.position
        );
    }

    // Re-running `apply_room_init_insects` for `ap34` must not duplicate the swarm.
    ai.apply_room_init_insects(STAGE_APART_E2F_ID, ROOM_APART_E2F_BUTTERFLY_ID);
    assert_eq!(ai.enemies.len(), APART_E2F_INSECT_COUNT);

    // Leaving `ap34` for `ap30` (`0x17`) invokes `enKillAllInsect()` (`sh2pc.exe` `0x0059ba1a`).
    ai.apply_room_init_insects(STAGE_APART_E2F_ID, 0x17);
    assert!(ai.enemies.is_empty());

    // Non-Stage-7 room with ID `0x16` must NOT spawn Wood Side 2F moths.
    ai.apply_room_init_insects(6, ROOM_APART_E2F_BUTTERFLY_ID);
    assert!(ai.enemies.is_empty());

    // Verify Stage 7 dev-console warp / noclip position transitions into and out of `ap34`.
    let ap30_pos = [-20_708.0, 0.0, 21_890.0];
    let ap34_pos = [-21_719.0, -5.0, 59_050.0];
    let r_ap30 = room_name_for_stage_pos(STAGE_APART_E2F_ID, ap30_pos);
    let r_ap34 = room_name_for_stage_pos(STAGE_APART_E2F_ID, ap34_pos);
    assert_ne!(r_ap30, r_ap34);
    ai.apply_room_init_insects(STAGE_APART_E2F_ID, r_ap34);
    assert_eq!(ai.enemies.len(), APART_E2F_INSECT_COUNT);
    ai.apply_room_init_insects(STAGE_APART_E2F_ID, r_ap30);
    assert!(ai.enemies.is_empty());
}

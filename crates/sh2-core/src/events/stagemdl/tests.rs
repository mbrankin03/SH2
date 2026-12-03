use super::*;
use crate::events::EventFlags;

#[test]
fn test_old_man_coin_fix_requires_flag_0x5f() {
    let mut mgr = StageModelManager::new();
    let mut flags = EventFlags::new();

    let out_before = mgr.tick(&StageModelTickInput {
        stage_id: 13,
        dt_secs: 1.0 / 60.0,
        flags: &flags,
        enable_sh2ee_fixes: true,
        sixty_fps_mode: true,
    });
    assert_eq!(out_before.instances.len(), 1);
    assert!(!out_before.instances[0].visible);

    flags.set(FLAG_CANNED_JUICE_USED, true);
    let out_after = mgr.tick(&StageModelTickInput {
        stage_id: 13,
        dt_secs: 1.0 / 60.0,
        flags: &flags,
        enable_sh2ee_fixes: true,
        sixty_fps_mode: true,
    });
    assert!(out_after.instances[0].visible);
}

#[test]
fn test_hotel_music_box_rotates_cylinder_and_three_figurines() {
    let mut mgr = StageModelManager::new();
    let flags = EventFlags::new();
    mgr.start_music_box(10.0);

    let out = mgr.tick(&StageModelTickInput {
        stage_id: 40,
        dt_secs: 1.0,
        flags: &flags,
        enable_sh2ee_fixes: true,
        sixty_fps_mode: true,
    });
    assert_eq!(out.instances.len(), 1);
    let inst = &out.instances[0];
    assert_eq!(inst.model_kind_id, MODEL_KIND_HOTEL_MUSIC_BOX);
    assert_eq!(inst.bone_overrides.len(), 5);
    assert_eq!(inst.bone_overrides[0].bone_index, 0);
    assert!(inst.bone_overrides[0].rotation_rad[0] > 0.0);
    assert_eq!(inst.bone_overrides[1].bone_index, 2);
    assert_eq!(inst.bone_overrides[2].bone_index, 6);
    assert!(inst.bone_overrides[2].rotation_rad[1] > 0.0);
    assert_eq!(inst.bone_overrides[3].bone_index, 7);
    assert_eq!(inst.bone_overrides[4].bone_index, 8);
}

#[test]
fn test_labyrinth_cube_alignment_table_matches_pc_0x8d14d4() {
    let mut mgr = StageModelManager::new();
    mgr.set_labyrinth_cube_orientation(0, 0);
    assert!(mgr.labyrinth_cube.doorway_flag_20);
    assert!(mgr.labyrinth_cube.doorway_flag_40);

    mgr.set_labyrinth_cube_orientation(0, 1);
    assert!(mgr.labyrinth_cube.doorway_flag_20);
    assert!(!mgr.labyrinth_cube.doorway_flag_40);

    mgr.set_labyrinth_cube_orientation(0, 3);
    assert!(!mgr.labyrinth_cube.doorway_flag_20);
    assert!(!mgr.labyrinth_cube.doorway_flag_40);
}

#[test]
fn test_maria_resting_room_s3_flag_186() {
    let mut mgr = StageModelManager::new();
    let mut flags = EventFlags::new();
    flags.set(FLAG_MARIA_RESTING_ROOM_S3, true);

    let out = mgr.tick(&StageModelTickInput {
        stage_id: 20,
        dt_secs: 1.0 / 60.0,
        flags: &flags,
        enable_sh2ee_fixes: true,
        sixty_fps_mode: true,
    });
    assert_eq!(out.instances.len(), 1);
    assert!(out.instances[0].visible);
    assert_eq!(out.instances[0].model_kind_id, MODEL_KIND_MARIA_RESTING);
    assert_eq!(out.instances[0].anim_id, Some(MARIA_ROOM_S3_ANIM_ID));
    assert_eq!(out.instances[0].position_mm, MARIA_ROOM_S3_POS_MM);
}

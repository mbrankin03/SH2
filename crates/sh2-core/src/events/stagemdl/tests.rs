use std::f32::consts::PI;

use super::*;
use crate::campaign::{evaluate_stage_model_props, npc_anim_clip_for_id, CampaignNpcKind};
use crate::events::stageparts::FLAG_CANNED_JUICE_USED;
use crate::events::EventFlags;

fn tick_input(stage_id: u16, dt_secs: f32, flags: &EventFlags) -> StageModelTickInput<'_> {
    StageModelTickInput {
        stage_id,
        dt_secs,
        flags,
        enable_sh2ee_fixes: true,
        sixty_fps_mode: true,
        room_id: None,
        camera_pos_mm: None,
        player_pos_mm: None,
        retract_doorway_piston: false,
    }
}

#[test]
fn test_old_man_coin_fix_requires_flag_0x5f_and_hides_on_pickup_flag_118() {
    let mut mgr = StageModelManager::new();
    let mut flags = EventFlags::new();

    let out_before = mgr.tick(&tick_input(13, 1.0 / 60.0, &flags));
    assert_eq!(out_before.instances.len(), 1);
    assert!(!out_before.instances[0].visible);
    assert!((out_before.instances[0].rotation_rad[0] - OLD_MAN_COIN_YAW_RAD).abs() < 1e-5);
    assert_eq!(out_before.instances[0].rotation_rad[1], 0.0);

    flags.set(FLAG_CANNED_JUICE_USED, true);
    let out_after = mgr.tick(&tick_input(13, 1.0 / 60.0, &flags));
    assert!(out_after.instances[0].visible);

    // Once picked up (`flag(118)` set, `sh2pc.exe` `0x008de900` `flag_0 = 118`), coin hides.
    flags.set(FLAG_OLD_MAN_COIN_TAKEN, true);
    let out_taken = mgr.tick(&tick_input(13, 1.0 / 60.0, &flags));
    assert!(!out_taken.instances[0].visible);
}

#[test]
fn test_maria_resting_room_s3_flag_186_and_anm_clip_0x0d49() {
    let mut mgr = StageModelManager::new();
    let mut flags = EventFlags::new();
    flags.set(FLAG_MARIA_RESTING_ROOM_S3, true);

    let out = mgr.tick(&tick_input(20, 1.0 / 60.0, &flags));
    assert_eq!(out.instances.len(), 1);
    let inst = &out.instances[0];
    assert!(inst.visible);
    assert_eq!(inst.model_kind_id, MODEL_KIND_MARIA_RESTING);
    assert_eq!(inst.asset_rel_path, "chr/mar/hhh_mar.mdl");
    assert_eq!(inst.anm_rel_path, Some("demo/mar_hagureru/hhh_mar.anm"));
    assert_eq!(inst.anim_id, Some(MARIA_ROOM_S3_ANIM_ID));
    assert_eq!(inst.position_mm, MARIA_ROOM_S3_POS_MM);

    // Verify `p_hhh_mar_anim[1]` (`sh2pc.exe` `0x006e754c`): 0..=71, 15.0 fps, looping.
    let clip = npc_anim_clip_for_id(CampaignNpcKind::Maria, MARIA_ROOM_S3_ANIM_ID);
    assert_eq!(clip.start_frame, 0);
    assert_eq!(clip.end_frame, 71);
    assert!((clip.fps - 15.0).abs() < 1e-5);
    assert!(clip.looping);
}

#[test]
fn test_stage34_labyrinth_w_hosts_cube_elevator_gate_and_fan_with_retail_paths() {
    let mut mgr = StageModelManager::new();
    let flags = EventFlags::new();
    mgr.set_labyrinth_cube_orientation(1, 2);
    let _ = mgr.set_labyrinth_gate_open(true, true);

    let out = mgr.tick(&tick_input(34, 0.5, &flags));
    assert_eq!(out.instances.len(), 3);

    let gate = out
        .instances
        .iter()
        .find(|m| m.kind == StageModelKind::LabyrinthElevatorGate)
        .expect("Stage 34 must emit LabyrinthElevatorGate");
    assert_eq!(gate.model_kind_id, 0x0530);
    assert_eq!(gate.asset_rel_path, "chr/item/b_ell.mdl");
    assert_eq!(gate.bone_overrides.len(), 2);
    assert_eq!(gate.bone_overrides[0].bone_index, 0);
    assert_eq!(gate.bone_overrides[1].bone_index, 1);
    assert!((gate.bone_overrides[0].translation_mm[2] - (-450.0)).abs() < 1e-3);
    assert!((gate.bone_overrides[1].translation_mm[2] - 450.0).abs() < 1e-3);

    let cube = out
        .instances
        .iter()
        .find(|m| m.kind == StageModelKind::LabyrinthRotatingCube)
        .expect("Stage 34 must emit LabyrinthRotatingCube");
    assert_eq!(cube.model_kind_id, 0x0522);
    assert_eq!(cube.asset_rel_path, "chr/item/cub.mdl");
    assert_eq!(cube.rotation_rad[0], 0.0);
    assert!((cube.rotation_rad[1] - 2.0 * LABYRINTH_CUBE_STEP_RAD).abs() < 1e-5);
    assert_eq!(cube.bone_overrides.len(), 1);
    assert_eq!(cube.bone_overrides[0].bone_index, 1);
    assert!((cube.bone_overrides[0].rotation_rad[0] - LABYRINTH_CUBE_STEP_RAD).abs() < 1e-5);
    assert_eq!(cube.bone_overrides[0].rotation_rad[1], 0.0);

    let fan = out
        .instances
        .iter()
        .find(|m| m.kind == StageModelKind::LabyrinthFan)
        .expect("Stage 34 must emit LabyrinthFan");
    assert_eq!(fan.model_kind_id, 0x0523);
    assert_eq!(fan.asset_rel_path, "chr/item/fan.mdl");
    assert!((fan.rotation_rad[1] - (1e-6 + 0.5 * PI)).abs() < 1e-4);

    // Verify Stages 35 and 36 no longer host cube (`0x0522`) or elevator gate (`0x0530`).
    let out35 = mgr.tick(&tick_input(35, 1.0 / 60.0, &flags));
    assert_eq!(out35.instances.len(), 1);
    assert_eq!(
        out35.instances[0].kind,
        StageModelKind::AbstractDaddyPistons
    );
}

#[test]
fn test_stage36_labyrinth_n_ropes_and_cage_flag_offsets() {
    let mut mgr = StageModelManager::new();
    let mut flags = EventFlags::new();
    flags.set(FLAG_LABYRINTH_ROPE_BASE + 2, true); // Flag 357 -> rope #2 pulled
    flags.set(FLAG_LABYRINTH_CAGE_RAISED, true); // Flag 367 -> cage raised -1000 mm

    let out = mgr.tick(&tick_input(36, 1.0 / 60.0, &flags));
    assert_eq!(out.instances.len(), 7); // 6 ropes + 1 cage

    let ropes: Vec<_> = out
        .instances
        .iter()
        .filter(|m| m.kind == StageModelKind::LabyrinthRope)
        .collect();
    assert_eq!(ropes.len(), 6);
    for (i, rope) in ropes.iter().enumerate() {
        assert_eq!(rope.instance_id, i as u8);
        assert_eq!(rope.asset_rel_path, "chr/item/b_rop.mdl");
        let expected_y = if i == 2 { 155.5 } else { 0.0 };
        assert!((rope.position_mm[1] - expected_y).abs() < 1e-4);
    }

    let cage = out
        .instances
        .iter()
        .find(|m| m.kind == StageModelKind::LabyrinthCage)
        .expect("Stage 36 must emit LabyrinthCage");
    assert_eq!(cage.model_kind_id, 0x043a);
    assert_eq!(cage.asset_rel_path, "chr/item/b_ori.mdl");
    assert!((cage.position_mm[1] - (-1_000.0)).abs() < 1e-4);
}

#[test]
fn test_hotel_music_box_and_key3f_orbit_match_sh2pc_0x57b3f0() {
    let mut mgr = StageModelManager::new();
    let mut flags = EventFlags::new();
    mgr.start_music_box(15.0);

    // At t = 5.0 s (inside 1.5..13.5 orbit window), key3f (`0x0747`) has bone 0 orbit override.
    let out = mgr.tick(&tick_input(40, 5.0, &flags));
    assert_eq!(out.instances.len(), 2);
    let mbox = &out.instances[0];
    assert_eq!(mbox.model_kind_id, MODEL_KIND_HOTEL_MUSIC_BOX);
    assert_eq!(mbox.bone_overrides.len(), 5);

    let key = &out.instances[1];
    assert_eq!(key.kind, StageModelKind::HotelKey3F);
    assert_eq!(key.model_kind_id, 0x0747);
    assert!(key.visible);
    assert_eq!(key.bone_overrides.len(), 1);
    assert_eq!(key.bone_overrides[0].bone_index, 0);
    assert!(key.bone_overrides[0].rotation_rad[2] > 0.0);

    // Verify bone 0/2 write `rot.y` and bone 8 spins opposite to bones 6 & 7 (`FUN_0057b3f0`).
    let mut mgr_open = StageModelManager::new();
    mgr_open.start_music_box(10.0);
    let out_open = mgr_open.tick(&tick_input(40, 0.5, &EventFlags::new()));
    let mbox_open = &out_open.instances[0];
    assert_eq!(mbox_open.bone_overrides[0].rotation_rad[0], 0.0);
    assert!(mbox_open.bone_overrides[0].rotation_rad[1] > 0.0);
    assert_eq!(mbox_open.bone_overrides[1].rotation_rad[0], 0.0);
    assert!(
        (mbox_open.bone_overrides[2].rotation_rad[1]
            - (std::f32::consts::TAU - mbox_open.bone_overrides[4].rotation_rad[1]))
            .abs()
            < 1e-4,
        "Bone 8 must spin opposite to Bone 6"
    );

    // After Flag 398 (key picked up) + Flag 472 (solved): key hidden at post-solve position.
    flags.set(FLAG_HOTEL_MUSIC_BOX_SOLVED, true);
    flags.set(FLAG_HOTEL_KEY_3F_TAKEN, true);
    let out_taken = mgr.tick(&tick_input(40, 1.0 / 60.0, &flags));
    assert!(!out_taken.instances[1].visible);
    assert_eq!(out_taken.instances[1].position_mm, HOTEL_KEY_3F_POST_POS_MM);
}

#[test]
fn test_stage41_evj_and_stage43_evk_elevator_door_motion() {
    let mut mgr = StageModelManager::new();
    let flags = EventFlags::new();

    // Stage 41 (`evj.mdl`): starts open at 300.0 mm when !flag(447); bone 0 +300, bone 1 -300.
    let out41_open = mgr.tick(&tick_input(41, 0.0, &flags));
    assert_eq!(out41_open.instances.len(), 1);
    assert_eq!(out41_open.instances[0].asset_rel_path, "chr/item/evj.mdl");
    assert!((out41_open.instances[0].bone_overrides[0].translation_mm[2] - 300.0).abs() < 1e-4);
    assert!((out41_open.instances[0].bone_overrides[1].translation_mm[2] - (-300.0)).abs() < 1e-4);

    // Close for 0.5 s at 300 mm/s -> 150.0 mm.
    mgr.set_hotel_employee_elevator_open(false);
    let out41_mid = mgr.tick(&tick_input(41, 0.5, &flags));
    assert!((out41_mid.instances[0].bone_overrides[0].translation_mm[2] - 150.0).abs() < 1e-4);

    // Stage 43 (`evk.mdl`): starts open at 250.0 mm when !flag(479); bone 0 -250, bone 1 +250.
    let out43_open = mgr.tick(&tick_input(43, 0.0, &flags));
    assert_eq!(out43_open.instances.len(), 1);
    assert_eq!(out43_open.instances[0].asset_rel_path, "chr/item/evk.mdl");
    assert!((out43_open.instances[0].bone_overrides[0].translation_mm[2] - (-250.0)).abs() < 1e-4);
    assert!((out43_open.instances[0].bone_overrides[1].translation_mm[2] - 250.0).abs() < 1e-4);

    // Close for 0.5 s at 200 mm/s -> 150.0 mm.
    mgr.set_hotel_otherworld_elevator_open(false);
    let out43_mid = mgr.tick(&tick_input(43, 0.5, &flags));
    assert!((out43_mid.instances[0].bone_overrides[0].translation_mm[2] - (-150.0)).abs() < 1e-4);
}

#[test]
fn test_stages48_51_rooftop_lsi_drop_and_stage55_bfw_statue_swap() {
    let mut mgr = StageModelManager::new();
    let mut flags = EventFlags::new();
    flags.set(FLAG_ROOFTOP_BED_DROP_PHASE1, true);
    flags.set(FLAG_ROOFTOP_BED_DROP_PHASE2, true);

    // t = 0.5 s -> dy = 0.5 * 0.5 * 1000.0 = 250.0 mm across all 8 bones.
    let out48 = mgr.tick(&tick_input(48, 0.5, &flags));
    assert_eq!(out48.instances.len(), 1);
    assert_eq!(out48.instances[0].model_kind_id, 0x0517);
    assert_eq!(out48.instances[0].asset_rel_path, "chr/item/lsi.mdl");
    assert_eq!(out48.instances[0].bone_overrides.len(), 8);
    for ov in &out48.instances[0].bone_overrides {
        assert!((ov.translation_mm[1] - 250.0).abs() < 1e-4);
    }

    // Stage 55 BFW: before Flag 722 -> s0x visible, s1x hidden; after Flag 722 -> s0x hidden, s1x visible.
    let out55_pre = mgr.tick(&tick_input(55, 1.0 / 60.0, &flags));
    assert_eq!(out55_pre.instances.len(), 3);
    assert!(out55_pre.instances[0].visible); // 0x0572 b_d2x.mdl
    assert!(out55_pre.instances[1].visible); // 0x0566 s0x.mdl
    assert!(!out55_pre.instances[2].visible); // 0x0567 s1x.mdl

    flags.set(FLAG_BFW_STATUE_SWAPPED, true);
    let out55_post = mgr.tick(&tick_input(55, 1.0 / 60.0, &flags));
    assert!(!out55_post.instances[1].visible);
    assert!(out55_post.instances[2].visible);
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
fn test_sh2_413_labyrinth_elevator_gate_flag_machine_fun_00582d60() {
    let mut mgr = StageModelManager::new();
    let mut flags = EventFlags::new();

    // Default (!flag 312 && !flag 314): gate is WIDE OPEN at 450.0 mm (`0x00582fd0`).
    let out_default = mgr.tick(&tick_input(34, 1.0 / 60.0, &flags));
    let gate = out_default
        .instances
        .iter()
        .find(|m| m.kind == StageModelKind::LabyrinthElevatorGate)
        .unwrap();
    assert!((gate.bone_overrides[0].translation_mm[2] - (-450.0)).abs() < 1e-3);
    assert!((gate.bone_overrides[1].translation_mm[2] - 450.0).abs() < 1e-3);
    assert_eq!(mgr.labyrinth_elevator.gate_offset_mm, 450.0);

    // Flag 653 pauses updates completely (`0x00582d60`).
    flags.set(FLAG_LABYRINTH_ELEVATOR_CLOSE, true);
    flags.set(FLAG_LABYRINTH_ELEVATOR_PAUSE, true);
    let out_paused = mgr.tick(&tick_input(34, 0.5, &flags));
    assert_eq!(mgr.labyrinth_elevator.gate_offset_mm, 450.0);
    assert!(out_paused.audio_cues.is_empty());

    // Unpause with flag 312 set: emits 0x4653 (1.0) & 0x4654 (0.0) + initial fade update 0.0,
    // and closes with vel=(vel+800*dt).min(1000).
    flags.set(FLAG_LABYRINTH_ELEVATOR_PAUSE, false);
    let out_c0 = mgr.tick(&tick_input(34, 0.5, &flags));
    assert!(out_c0
        .audio_cues
        .iter()
        .any(|c| c.sound_id == SE_LABYRINTH_GATE_CLOSE && c.sound_id == 0x4653 && c.volume == 1.0));
    assert!(out_c0
        .audio_cues
        .iter()
        .any(|c| c.sound_id == SE_LABYRINTH_ELEVATOR_LOOP
            && c.sound_id == 0x4654
            && c.volume == 0.0));
    assert!(out_c0
        .audio_volume_updates
        .iter()
        .any(|&(id, vol)| id == SE_LABYRINTH_ELEVATOR_LOOP && vol == 0.0));
    assert!((mgr.labyrinth_elevator.gate_velocity_mm_per_sec - 400.0).abs() < 1e-3);
    assert!((mgr.labyrinth_elevator.gate_offset_mm - 250.0).abs() < 1e-3);

    // Continue closing past 0.0 -> waits 2.0 s -> emits flag(313).
    let out_c1 = mgr.tick(&tick_input(34, 0.5, &flags));
    assert_eq!(mgr.labyrinth_elevator.gate_offset_mm, 0.0);
    assert!(out_c1.set_flags.is_empty());
    let _ = mgr.tick(&tick_input(34, 1.0, &flags));
    assert!((mgr.labyrinth_elevator.close_wait_secs - 1.5).abs() < 1e-3);
    let out_c2 = mgr.tick(&tick_input(34, 0.6, &flags));
    assert!(out_c2
        .set_flags
        .contains(&FLAG_LABYRINTH_ELEVATOR_CLOSED_READY));

    // Apply `flag(313)` emitted in `out_c2` (matching `tick_stage_runtime`) and verify descent
    // starts automatically without requiring any separate `start_labyrinth_elevator_descent()` call.
    for bit in out_c2.set_flags {
        flags.set(bit, true);
    }
    let mut vanilla_in = tick_input(34, 1.0 / 60.0, &flags);
    vanilla_in.enable_sh2ee_fixes = false;
    let out_desc_0 = mgr.tick(&vanilla_in);
    let vol0 = out_desc_0
        .audio_volume_updates
        .iter()
        .find(|&&(id, _)| id == SE_LABYRINTH_ELEVATOR_LOOP)
        .expect("f_close must emit 0x4654 fade update")
        .1;
    assert_eq!(vol0, 0.0);
    // `b_ell.mdl` stays fixed at `Y = 0` (`0x00582fe2`), while `ps67..=ps69` scroll vertically
    // (`FUN_0047d260(0xb0043..=0xb0045)` at `0x0058341e..0x0058344a`).
    let gate_desc = out_desc_0
        .instances
        .iter()
        .find(|m| m.kind == StageModelKind::LabyrinthElevatorGate)
        .unwrap();
    assert_eq!(gate_desc.position_mm[1], 0.0);
    assert_eq!(out_desc_0.room_translations.len(), 3);
    assert_eq!(out_desc_0.room_translations[0].room_id, 67);
    assert_eq!(out_desc_0.room_translations[1].room_id, 68);
    assert_eq!(out_desc_0.room_translations[2].room_id, 69);
    assert!(out_desc_0.room_translations[0].offset_mm[1] < 0.0);
    assert_eq!(out_desc_0.set_can_quicksave, Some(false));

    let out_desc_ee = mgr.tick(&tick_input(34, 1.0 / 60.0, &flags));
    let ee_vol = out_desc_ee
        .audio_volume_updates
        .iter()
        .find(|&&(id, _)| id == SE_LABYRINTH_ELEVATOR_LOOP)
        .expect("SH2:EE f_close must emit 0x4654 fade update")
        .1;
    assert!((ee_vol - (6.0 / 500.0)).abs() < 1e-5);
    let out_desc_van = mgr.tick(&vanilla_in);
    let van_vol = out_desc_van
        .audio_volume_updates
        .iter()
        .find(|&&(id, _)| id == SE_LABYRINTH_ELEVATOR_LOOP)
        .expect("vanilla f_close must emit 0x4654 fade update")
        .1;
    assert!((van_vol - (12.0 / 500.0) * 0.8).abs() < 1e-5);

    // Step at authentic 60 Hz until crossing `-45600.0 mm` (`0x00583153..0x005831ba`): sets
    // `flag(314)`, clamps shaft offset to `-45600.0 mm`, stops `0x4654`, and restores quicksave.
    flags.set(FLAG_LABYRINTH_ELEVATOR_ARRIVAL_COND, true);
    let mut out_arrive = StageModelTickOutput::default();
    for _ in 0..6_000 {
        out_arrive = mgr.tick(&tick_input(34, 1.0 / 60.0, &flags));
        if out_arrive
            .stop_sound_ids
            .contains(&SE_LABYRINTH_ELEVATOR_LOOP)
        {
            break;
        }
    }
    assert!(out_arrive
        .stop_sound_ids
        .contains(&SE_LABYRINTH_ELEVATOR_LOOP));
    assert!(out_arrive.set_flags.contains(&FLAG_LABYRINTH_ELEVATOR_OPEN));
    assert!(out_arrive
        .set_flags
        .contains(&FLAG_LABYRINTH_ELEVATOR_ARRIVAL_DONE));
    assert_eq!(out_arrive.set_can_quicksave, Some(true));
    assert_eq!(mgr.labyrinth_elevator.cabin_y_mm, -45_600.0);
    assert_eq!(
        out_arrive.room_translations[0].offset_mm,
        [0.0, -45_600.0, 0.0]
    );

    // Set flag 314: emits 0x4656, waits 2.0 s, emits 0x4655, opens past 292.5 -> sets flag(315).
    flags.set(FLAG_LABYRINTH_ELEVATOR_OPEN, true);
    let out_o0 = mgr.tick(&tick_input(34, 1.0, &flags));
    assert!(out_o0
        .audio_cues
        .iter()
        .any(|c| c.sound_id == SE_LABYRINTH_ELEVATOR_STOP && c.sound_id == 0x4656));
    assert_eq!(mgr.labyrinth_elevator.gate_offset_mm, 0.0);
    let out_o1 = mgr.tick(&tick_input(34, 1.1, &flags));
    assert!(out_o1
        .audio_cues
        .iter()
        .any(|c| c.sound_id == SE_LABYRINTH_GATE_OPEN && c.sound_id == 0x4655));
    assert_eq!(mgr.labyrinth_elevator.gate_offset_mm, 450.0);
    assert!(out_o1.set_flags.contains(&FLAG_LABYRINTH_ELEVATOR_OPENED));
}

#[test]
fn test_sh2_474_stage35_doorway_piston_matches_sh2pc_and_piston_room_cpp() {
    use crate::cutscene::{DOORWAY_PISTON_INDEX, PISTON_DOORWAY_PROP_OFFSET};
    let flags = EventFlags::new();
    let dt = 0.25_f32;
    let delta0 = dt * ABSTRACT_DADDY_PISTON_SPEEDS[0] * ABSTRACT_DADDY_PISTON_SPEED_SCALE;
    let delta1 = dt * ABSTRACT_DADDY_PISTON_SPEEDS[1] * ABSTRACT_DADDY_PISTON_SPEED_SCALE;

    // 1. Vanilla (`enable_sh2ee_fixes = false`) preserves exact `sh2pc.exe` `0x005814a3..0x0058156b`
    // sinusoidal motion even if `retract_doorway_piston = true`.
    let mut mgr_vanilla = StageModelManager::new();
    mgr_vanilla.abstract_daddy_piston_phases[DOORWAY_PISTON_INDEX] = 0.75;
    let out_vanilla = mgr_vanilla.tick(&StageModelTickInput {
        stage_id: 35,
        dt_secs: dt,
        flags: &flags,
        enable_sh2ee_fixes: false,
        sixty_fps_mode: true,
        room_id: Some(0x8a),
        camera_pos_mm: None,
        player_pos_mm: None,
        retract_doorway_piston: true,
    });
    let exp_van_phase1 = (0.75_f32 + delta1).rem_euclid(std::f32::consts::TAU);
    let exp_van_disp1 = (exp_van_phase1.sin() + 1.0) * ABSTRACT_DADDY_PISTON_AMPLITUDE_MM;
    assert!(
        (mgr_vanilla.abstract_daddy_piston_phases[DOORWAY_PISTON_INDEX] - exp_van_phase1).abs()
            < 1e-6
    );
    assert!(
        (out_vanilla.instances[0].bone_overrides[DOORWAY_PISTON_INDEX].translation_mm[0]
            - exp_van_disp1)
            .abs()
            < 1e-3
    );

    // 2. SH2:EE enabled but `retract_doorway_piston = false` also preserves exact `sh2pc.exe` motion.
    let mut mgr_ee_idle = StageModelManager::new();
    mgr_ee_idle.abstract_daddy_piston_phases[DOORWAY_PISTON_INDEX] = 0.75;
    let _ = mgr_ee_idle.tick(&StageModelTickInput {
        stage_id: 35,
        dt_secs: dt,
        flags: &flags,
        enable_sh2ee_fixes: true,
        sixty_fps_mode: true,
        room_id: Some(0x8a),
        camera_pos_mm: None,
        player_pos_mm: None,
        retract_doorway_piston: false,
    });
    assert!(
        (mgr_ee_idle.abstract_daddy_piston_phases[DOORWAY_PISTON_INDEX] - exp_van_phase1).abs()
            < 1e-6
    );

    // 3. SH2:EE `PistonRoom.cpp:50..56` (`0x005814d9`): replaces `phase[1]` addend with `2.50f`
    // while leaving bones `0` and `2..24` on exact `sh2pc.exe` sinusoidal motion.
    let mut mgr_ee_retract = StageModelManager::new();
    mgr_ee_retract.abstract_daddy_piston_phases[DOORWAY_PISTON_INDEX] = 0.75;
    let out_ee = mgr_ee_retract.tick(&StageModelTickInput {
        stage_id: 35,
        dt_secs: dt,
        flags: &flags,
        enable_sh2ee_fixes: true,
        sixty_fps_mode: true,
        room_id: Some(0x8a),
        camera_pos_mm: None,
        player_pos_mm: None,
        retract_doorway_piston: true,
    });
    let exp_ee_phase1 = (PISTON_DOORWAY_PROP_OFFSET + delta1).rem_euclid(std::f32::consts::TAU);
    let exp_ee_disp1 = (exp_ee_phase1.sin() + 1.0) * ABSTRACT_DADDY_PISTON_AMPLITUDE_MM;
    assert!(
        (mgr_ee_retract.abstract_daddy_piston_phases[DOORWAY_PISTON_INDEX] - exp_ee_phase1).abs()
            < 1e-6
    );
    assert!(
        (out_ee.instances[0].bone_overrides[DOORWAY_PISTON_INDEX].translation_mm[0] - exp_ee_disp1)
            .abs()
            < 1e-3
    );
    assert!((mgr_ee_retract.abstract_daddy_piston_phases[0] - delta0).abs() < 1e-6);

    // 4. Frozen `DramaDemo` tick (`dt == 0.0`): latches bone `1` cleanly at `phase = 2.50f`.
    let out_frozen = mgr_ee_retract.tick(&StageModelTickInput {
        stage_id: 35,
        dt_secs: 0.0,
        flags: &flags,
        enable_sh2ee_fixes: true,
        sixty_fps_mode: true,
        room_id: Some(0x8a),
        camera_pos_mm: None,
        player_pos_mm: None,
        retract_doorway_piston: true,
    });
    assert!(
        (mgr_ee_retract.abstract_daddy_piston_phases[DOORWAY_PISTON_INDEX]
            - PISTON_DOORWAY_PROP_OFFSET)
            .abs()
            < 1e-6
    );
    let exp_frozen_disp =
        (PISTON_DOORWAY_PROP_OFFSET.sin() + 1.0) * ABSTRACT_DADDY_PISTON_AMPLITUDE_MM;
    assert!(
        (out_frozen.instances[0].bone_overrides[DOORWAY_PISTON_INDEX].translation_mm[0]
            - exp_frozen_disp)
            .abs()
            < 1e-3
    );
}

#[test]
fn test_static_stage_props_excludes_all_dynamic_stagemdl_kinds_no_double_render() {
    let flags = EventFlags::new();
    for (stage_id, excluded) in [
        (13u16, &[0x071fu16][..]),
        (34, &[0x0522, 0x0523, 0x0530]),
        (35, &[0x051f]),
        (36, &[0x041c, 0x043a]),
        (37, &[0x0421]),
        (40, &[0x0524, 0x0747]),
        (41, &[0x0556]),
        (43, &[0x0519]),
        (55, &[0x0572, 0x0566, 0x0567]),
    ] {
        let props = evaluate_stage_model_props(stage_id, &flags);
        for &kind in excluded {
            assert!(
                props.iter().all(|p| p.kind != kind),
                "Stage {stage_id} static stage_props must exclude StageModelManager kind {kind:#06x}"
            );
        }
    }
}

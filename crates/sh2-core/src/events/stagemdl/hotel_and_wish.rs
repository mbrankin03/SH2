//! Lakeview Hotel, Rooftop Endings, and *Born From a Wish* animated stage models
//! (Stages `40`, `41`, `43`, `48..=51`, `55`).
//!
//! Verified 1:1 against retail `sh2pc.exe`:
//! - **Stage 40 (`hotel_1f_f`)**: Music Box (`0x0524`, `org.mdl`, `0x0057b3f0..0x0057b79a`) and
//!   3F Corridor Key (`0x0747`, `x_key3f.mdl`, `0x0057b96a..0x0057ba50`).
//! - **Stage 41 (`hotel_2f_f`)**: Employee Elevator (`0x0556`, `evj.mdl`, `0x0057a2a2..0x0057a4f1`,
//!   `0x0057a83b..0x0057a9fe`, bones `0` `+offset` and `1` `-offset` along Z).
//! - **Stage 43 (`hotel_bf_b`)**: Otherworld Elevator (`0x0519`, `evk.mdl`, `0x0057743c..0x005775ed`,
//!   `0x00577995..0x00577b0a`, bones `0` `-offset` and `1` `+offset` along Z).
//! - **Stages 48..=51 (Rooftop Endings)**: Bed/Frame (`0x0517`, `lsi.mdl`, `0x0043f460..0x0043f6b5`,
//!   Flag `503` bones `0x12,0x13,0x32,0x33` & Flag `504` bones `0x1e,0x1f,0x3e,0x3f`, `dy = t^2 * 1000.0`).
//! - **Stage 55 (`wish_1f`, Baldwin Mansion 1F)**: Door (`0x0572`, `b_d2x.mdl`, `0x005729da`) and
//!   Statue swap (`0x0566` `s0x.mdl` <-> `0x0567` `s1x.mdl` on Flag `722`, `0x00572b2b..0x00572b88`).

use std::f32::consts::{PI, TAU};

use super::types::*;
use super::StageModelManager;

/// Advances Stage 40 (`hotel_1f_f`) Hotel Lobby Music Box (`0x0524`) and 3F Corridor Key (`0x0747`).
pub(super) fn tick_stage40_hotel_lobby(
    mgr: &mut StageModelManager,
    input: &StageModelTickInput<'_>,
    dt: f32,
    out: &mut StageModelTickOutput,
) {
    let mut key_bone_override: Option<BoneTransformOverride> = None;

    if mgr.music_box.playing {
        let dur = mgr.music_box.duration_secs.max(0.1);
        mgr.music_box.elapsed_secs += dt;
        let t = mgr.music_box.elapsed_secs;
        let t_open_end = dur * MUSIC_BOX_PHASE_OPEN_END;
        let t_close_start = dur * MUSIC_BOX_PHASE_CLOSE_START;

        let base_omega = MUSIC_BOX_ROTATION_SPAN_RAD / dur;
        let lid_omega = MUSIC_BOX_LID_SPAN_RAD / dur;

        // Bone 0 (`sh2pc.exe` `0x0057b435..0x0057b4cf`): `-5*PI*dt/dur` on [0, 0.1*dur],
        // `+5*PI*dt/dur` on [0.9*dur, dur], resets to 0.0 at `t >= dur`.
        if t <= t_open_end {
            mgr.music_box.cylinder_angle_rad =
                (mgr.music_box.cylinder_angle_rad - base_omega * dt).rem_euclid(TAU);
        } else if t >= t_close_start && t <= dur {
            mgr.music_box.cylinder_angle_rad =
                (mgr.music_box.cylinder_angle_rad + base_omega * dt).rem_euclid(TAU);
        }

        // Bone 2 (`sh2pc.exe` `0x0057b4f3..0x0057b58f`): `+3.75*PI*dt/dur` on (0.1*dur, 0.9*dur],
        // clamped to `PI` (`0x40490fdb`) at `t >= 0.9*dur`.
        if t > t_open_end && t <= t_close_start {
            mgr.music_box.lid_angle_rad =
                (mgr.music_box.lid_angle_rad + lid_omega * dt).rem_euclid(TAU);
        } else if t >= t_close_start {
            mgr.music_box.lid_angle_rad = PI;
        }

        // Bones 6, 7 (`sh2pc.exe` `0x0057b5a6..0x0057b6c2`): `+5*PI*dt/dur` on [0, 0.1*dur],
        // `-5*PI*dt/dur` on (0.9*dur, dur); Bone 8 (`0x0057b78f`, `sh2pc_00570000.c:1788-1805`)
        // spins opposite (`-5*PI*dt/dur` on [0, 0.1*dur], `+5*PI*dt/dur` on (0.9*dur, dur)).
        if t <= t_open_end {
            mgr.music_box.figurine_angles_rad[0] =
                (mgr.music_box.figurine_angles_rad[0] + base_omega * dt).rem_euclid(TAU);
            mgr.music_box.figurine_angles_rad[1] =
                (mgr.music_box.figurine_angles_rad[1] + base_omega * dt).rem_euclid(TAU);
            mgr.music_box.figurine_angles_rad[2] =
                (mgr.music_box.figurine_angles_rad[2] - base_omega * dt).rem_euclid(TAU);
        } else if t >= t_close_start && t <= dur {
            mgr.music_box.figurine_angles_rad[0] =
                (mgr.music_box.figurine_angles_rad[0] - base_omega * dt).rem_euclid(TAU);
            mgr.music_box.figurine_angles_rad[1] =
                (mgr.music_box.figurine_angles_rad[1] - base_omega * dt).rem_euclid(TAU);
            mgr.music_box.figurine_angles_rad[2] =
                (mgr.music_box.figurine_angles_rad[2] + base_omega * dt).rem_euclid(TAU);
        }

        // 3F Corridor Key (`0x0747`, `sh2pc.exe` `FUN_0057b3f0` `0x0057b96a..0x0057ba50`):
        // Orbits from `t = 1.5s` to `13.5s`, then settles at angle `0x410a3ae6` (`8.6393795` rad).
        let key_spin_step = dt * HOTEL_KEY_3F_ORBIT_INV_DUR * MUSIC_BOX_LID_SPAN_RAD;
        if t > HOTEL_KEY_3F_ORBIT_START_SECS && t < HOTEL_KEY_3F_ORBIT_END_SECS {
            mgr.music_box.key_3f_angle_rad =
                (mgr.music_box.key_3f_angle_rad + key_spin_step).rem_euclid(TAU);
            let theta = (t - HOTEL_KEY_3F_ORBIT_START_SECS)
                * HOTEL_KEY_3F_ORBIT_INV_DUR
                * MUSIC_BOX_LID_SPAN_RAD
                - HOTEL_KEY_3F_ORBIT_PHASE_OFFSET_RAD;
            let (s, c) = theta.sin_cos();
            key_bone_override = Some(BoneTransformOverride {
                bone_index: 0,
                translation_mm: [
                    s * -HOTEL_KEY_3F_ORBIT_RADIUS_MM - HOTEL_KEY_3F_ORBIT_OFFSET_MM,
                    c * HOTEL_KEY_3F_ORBIT_RADIUS_MM - HOTEL_KEY_3F_ORBIT_OFFSET_MM,
                    0.0,
                ],
                rotation_rad: [0.0, 0.0, mgr.music_box.key_3f_angle_rad],
            });
        } else if t >= HOTEL_KEY_3F_ORBIT_END_SECS {
            mgr.music_box.key_3f_angle_rad = (PI + key_spin_step).rem_euclid(TAU);
            let (s, c) = HOTEL_KEY_3F_SETTLED_ANGLE_RAD.sin_cos();
            key_bone_override = Some(BoneTransformOverride {
                bone_index: 0,
                translation_mm: [
                    s * -HOTEL_KEY_3F_ORBIT_RADIUS_MM - HOTEL_KEY_3F_ORBIT_OFFSET_MM,
                    c * HOTEL_KEY_3F_ORBIT_RADIUS_MM - HOTEL_KEY_3F_ORBIT_OFFSET_MM,
                    0.0,
                ],
                rotation_rad: [0.0, 0.0, mgr.music_box.key_3f_angle_rad],
            });
        }

        if t >= dur {
            mgr.music_box.playing = false;
            mgr.music_box.cylinder_angle_rad = 0.0;
            mgr.music_box.figurine_angles_rad = [0.0; 3];
        }
    }

    out.instances.push(StageModelInstance {
        kind: StageModelKind::HotelMusicBox,
        instance_id: 0,
        model_kind_id: MODEL_KIND_HOTEL_MUSIC_BOX,
        asset_rel_path: StageModelKind::HotelMusicBox.asset_rel_path(),
        anm_rel_path: None,
        visible: true,
        position_mm: HOTEL_MUSIC_BOX_POS_MM,
        rotation_rad: [0.0, 0.0, 0.0],
        anim_id: None,
        anim_start_frame_offset: 0,
        bone_overrides: vec![
            // Cylinder/base bone 0 (`sh2pc.exe` `0x0057b4d9`) & lid/crank bone 2 (`0x0057b588`)
            // (`FUN_0057b3f0` `sh2pc_00570000.c:1728,1746` writes `local_1c` = `rot.y`).
            BoneTransformOverride {
                bone_index: 0,
                translation_mm: [0.0, 0.0, 0.0],
                rotation_rad: [0.0, mgr.music_box.cylinder_angle_rad, 0.0],
            },
            BoneTransformOverride {
                bone_index: 2,
                translation_mm: [0.0, 0.0, 0.0],
                rotation_rad: [0.0, mgr.music_box.lid_angle_rad, 0.0],
            },
            // 3 Princess figurines: bones 6, 7, 8 (`sh2pc.exe` `0x0057b646`, `0x0057b658`, `0x0057b713`)
            BoneTransformOverride {
                bone_index: 6,
                translation_mm: [0.0, 0.0, 0.0],
                rotation_rad: [0.0, mgr.music_box.figurine_angles_rad[0], 0.0],
            },
            BoneTransformOverride {
                bone_index: 7,
                translation_mm: [0.0, 0.0, 0.0],
                rotation_rad: [0.0, mgr.music_box.figurine_angles_rad[1], 0.0],
            },
            BoneTransformOverride {
                bone_index: 8,
                translation_mm: [0.0, 0.0, 0.0],
                rotation_rad: [0.0, mgr.music_box.figurine_angles_rad[2], 0.0],
            },
        ],
    });

    // 3F Corridor Key (`0x0747`, `x_key3f.mdl`, `ACT2_HOTEL_1F_F_MODEL_LIST` `0x008cb970`):
    // Visible until picked up (`!flag(398)`). Position switches when `flag(472)` (music box solved).
    let solved = input.flags.get(FLAG_HOTEL_MUSIC_BOX_SOLVED);
    let key_visible = !input.flags.get(FLAG_HOTEL_KEY_3F_TAKEN);
    let (key_pos, key_rot) = if solved {
        (HOTEL_KEY_3F_POST_POS_MM, HOTEL_KEY_3F_POST_ROT_RAD)
    } else {
        (HOTEL_KEY_3F_PRE_POS_MM, HOTEL_KEY_3F_PRE_ROT_RAD)
    };
    out.instances.push(StageModelInstance {
        kind: StageModelKind::HotelKey3F,
        instance_id: 0,
        model_kind_id: MODEL_KIND_HOTEL_KEY_3F,
        asset_rel_path: StageModelKind::HotelKey3F.asset_rel_path(),
        anm_rel_path: None,
        visible: key_visible,
        position_mm: key_pos,
        rotation_rad: key_rot,
        anim_id: None,
        anim_start_frame_offset: 0,
        bone_overrides: key_bone_override.into_iter().collect(),
    });
}

/// Advances Stage 41 (`hotel_2f_f`) Employee Elevator (`0x0556`, `evj.mdl`,
/// `sh2pc.exe` `0x0057a2a2..0x0057a4f1`, `0x0057a83b..0x0057a9fe`).
pub(super) fn tick_stage41_hotel_employee_elevator(
    mgr: &mut StageModelManager,
    input: &StageModelTickInput<'_>,
    dt: f32,
    out: &mut StageModelTickOutput,
) {
    if !mgr.hotel_employee_elevator.initialized {
        mgr.hotel_employee_elevator.initialized = true;
        let closed = input.flags.get(FLAG_HOTEL_EMPLOYEE_ELEVATOR_CLOSED);
        mgr.hotel_employee_elevator.target_open = !closed;
        mgr.hotel_employee_elevator.open_offset_mm = if closed {
            0.0
        } else {
            HOTEL_EMPLOYEE_ELEVATOR_MAX_OPEN_MM
        };
    }

    let step = dt * HOTEL_EMPLOYEE_ELEVATOR_SPEED_MM_PER_SEC;
    if mgr.hotel_employee_elevator.target_open {
        mgr.hotel_employee_elevator.open_offset_mm = (mgr.hotel_employee_elevator.open_offset_mm
            + step)
            .min(HOTEL_EMPLOYEE_ELEVATOR_MAX_OPEN_MM);
    } else {
        mgr.hotel_employee_elevator.open_offset_mm =
            (mgr.hotel_employee_elevator.open_offset_mm - step).max(0.0);
    }

    let offset_z = mgr.hotel_employee_elevator.open_offset_mm;
    out.instances.push(StageModelInstance {
        kind: StageModelKind::HotelEmployeeElevator,
        instance_id: 0,
        model_kind_id: MODEL_KIND_HOTEL_EMPLOYEE_ELEVATOR,
        asset_rel_path: StageModelKind::HotelEmployeeElevator.asset_rel_path(),
        anm_rel_path: None,
        visible: true,
        position_mm: HOTEL_EMPLOYEE_ELEVATOR_POS_MM,
        rotation_rad: [0.0, 0.0, 0.0],
        anim_id: None,
        anim_start_frame_offset: 0,
        bone_overrides: vec![
            // `sh2pc.exe` `0x0057a49f..0x0057a4ba`: bone 0 `pos.z += offset`
            BoneTransformOverride {
                bone_index: 0,
                translation_mm: [0.0, 0.0, offset_z],
                rotation_rad: [0.0, 0.0, 0.0],
            },
            // `sh2pc.exe` `0x0057a4d1..0x0057a4ec`: bone 1 `pos.z -= offset`
            BoneTransformOverride {
                bone_index: 1,
                translation_mm: [0.0, 0.0, -offset_z],
                rotation_rad: [0.0, 0.0, 0.0],
            },
        ],
    });
}

/// Advances Stage 43 (`hotel_bf_b`) Otherworld Hotel Elevator (`0x0519`, `evk.mdl`,
/// `sh2pc.exe` `0x0057743c..0x005775ed`, `0x00577995..0x00577b0a`).
pub(super) fn tick_stage43_hotel_otherworld_elevator(
    mgr: &mut StageModelManager,
    input: &StageModelTickInput<'_>,
    dt: f32,
    out: &mut StageModelTickOutput,
) {
    let flag_closed = input.flags.get(FLAG_HOTEL_OTHERWORLD_ELEVATOR_CLOSED);
    if !mgr.hotel_otherworld_elevator.initialized {
        mgr.hotel_otherworld_elevator.initialized = true;
        mgr.hotel_otherworld_elevator.target_open = !flag_closed;
        mgr.hotel_otherworld_elevator.open_offset_mm = if flag_closed {
            0.0
        } else {
            HOTEL_OTHERWORLD_ELEVATOR_MAX_OPEN_MM
        };
    }

    if flag_closed {
        mgr.hotel_otherworld_elevator.open_offset_mm = 0.0;
    } else {
        let step = dt * HOTEL_OTHERWORLD_ELEVATOR_SPEED_MM_PER_SEC;
        if mgr.hotel_otherworld_elevator.target_open {
            mgr.hotel_otherworld_elevator.open_offset_mm =
                (mgr.hotel_otherworld_elevator.open_offset_mm + step)
                    .min(HOTEL_OTHERWORLD_ELEVATOR_MAX_OPEN_MM);
        } else {
            mgr.hotel_otherworld_elevator.open_offset_mm =
                (mgr.hotel_otherworld_elevator.open_offset_mm - step).max(0.0);
        }
    }

    let offset_z = mgr.hotel_otherworld_elevator.open_offset_mm;
    let bone_overrides = if flag_closed {
        Vec::new()
    } else {
        vec![
            // `sh2pc.exe` `0x0057759b..0x005775b6`: bone 0 `pos.z -= offset`
            BoneTransformOverride {
                bone_index: 0,
                translation_mm: [0.0, 0.0, -offset_z],
                rotation_rad: [0.0, 0.0, 0.0],
            },
            // `sh2pc.exe` `0x005775cd..0x005775e8`: bone 1 `pos.z += offset`
            BoneTransformOverride {
                bone_index: 1,
                translation_mm: [0.0, 0.0, offset_z],
                rotation_rad: [0.0, 0.0, 0.0],
            },
        ]
    };

    out.instances.push(StageModelInstance {
        kind: StageModelKind::HotelOtherworldElevator,
        instance_id: 0,
        model_kind_id: MODEL_KIND_HOTEL_OTHERWORLD_ELEVATOR,
        asset_rel_path: StageModelKind::HotelOtherworldElevator.asset_rel_path(),
        anm_rel_path: None,
        visible: true,
        position_mm: HOTEL_OTHERWORLD_ELEVATOR_POS_MM,
        rotation_rad: [0.0, 0.0, 0.0],
        anim_id: None,
        anim_start_frame_offset: 0,
        bone_overrides,
    });
}

/// Rooftop Final Boss stairwell collapse Phase 1 Y threshold (`sh2pc.exe` `.rdata` `0x006388c4`,
/// compared at `0x0043f6be..0x0043f6cc`: `james.y < -11200.0` sets Flag `503`).
const ROOFTOP_BED_DROP_PHASE1_Y_MM: f32 = -11_200.0;
/// Rooftop Final Boss stairwell collapse Phase 2 Y threshold (`sh2pc.exe` `.rdata` `0x006388c0`,
/// compared at `0x0043f6d8..0x0043f6e6`: `james.y < -16000.0`).
const ROOFTOP_BED_DROP_PHASE2_Y_MM: f32 = -16_000.0;
/// Stair-top landing safe box min X (`sh2pc.exe` `.rdata` `0x006388bc`, `0x0043f6e8..0x0043f6f6`).
const ROOFTOP_STAIR_LANDING_MIN_X_MM: f32 = 61_400.0;
/// Stair-top landing safe box max X (`sh2pc.exe` `.rdata` `0x006388b8`, `0x0043f6f8..0x0043f706`).
const ROOFTOP_STAIR_LANDING_MAX_X_MM: f32 = 62_700.0;
/// Stair-top landing safe box min Z (`sh2pc.exe` `.rdata` `0x006388b0`, `0x0043f718..0x0043f726`).
const ROOFTOP_STAIR_LANDING_MIN_Z_MM: f32 = 55_000.0;
/// Stair-top landing safe box max Z (`sh2pc.exe` `.rdata` `0x006388b4`, `0x0043f708..0x0043f716`).
const ROOFTOP_STAIR_LANDING_MAX_Z_MM: f32 = 56_250.0;

/// Advances Stages `48..=51` Final Boss Rooftop Bed/Frame (`0x0517`, `lsi.mdl`,
/// `sh2pc.exe` `0x0043f460..0x0043f756`).
pub(super) fn tick_stages48_51_rooftop_bed_frame(
    mgr: &mut StageModelManager,
    input: &StageModelTickInput<'_>,
    dt: f32,
    out: &mut StageModelTickOutput,
) {
    let mut overrides = Vec::with_capacity(8);
    let mut phase1_active = input.flags.get(FLAG_ROOFTOP_BED_DROP_PHASE1);
    let phase2_active = input.flags.get(FLAG_ROOFTOP_BED_DROP_PHASE2);

    // Phase 1 (`Flag 503`, `flag_work[15] & 0x00800000`, `sh2pc.exe` `0x0043f47d..0x0043f599`):
    if phase1_active {
        mgr.rooftop_bed_frame.phase1_secs += dt;
        let t1 = mgr.rooftop_bed_frame.phase1_secs;
        let dy1 = t1 * t1 * ROOFTOP_BED_DROP_ACCEL_MM_PER_SEC2;
        for &bone_index in &ROOFTOP_BED_PHASE1_BONES {
            overrides.push(BoneTransformOverride {
                bone_index,
                translation_mm: [0.0, dy1, 0.0],
                rotation_rad: [0.0, 0.0, 0.0],
            });
        }
    }

    // Phase 2 (`Flag 504`, `flag_work[15] & 0x01000000`, `sh2pc.exe` `0x0043f59c..0x0043f6b5`):
    if phase2_active {
        mgr.rooftop_bed_frame.phase2_secs += dt;
        let t2 = mgr.rooftop_bed_frame.phase2_secs;
        let dy2 = t2 * t2 * ROOFTOP_BED_DROP_ACCEL_MM_PER_SEC2;
        for &bone_index in &ROOFTOP_BED_PHASE2_BONES {
            overrides.push(BoneTransformOverride {
                bone_index,
                translation_mm: [0.0, dy2, 0.0],
                rotation_rad: [0.0, 0.0, 0.0],
            });
        }
    }

    // Rooftop stairwell collapse triggers (`sh2pc.exe` `0x0043f6b8..0x0043f732`):
    // - `Flag 503` when `james.y < -11200.0` (strict `<`).
    // - `Flag 504` when `james.y < -16000.0` AND outside landing box `[61400, 62700] x [55000, 56250]`.
    if let Some(p) = input.player_pos_mm {
        if p[1] < ROOFTOP_BED_DROP_PHASE1_Y_MM {
            if !phase1_active {
                out.set_flags.push(FLAG_ROOFTOP_BED_DROP_PHASE1);
            }
            phase1_active = true;
        }
        let outside_landing = p[0] < ROOFTOP_STAIR_LANDING_MIN_X_MM
            || p[0] > ROOFTOP_STAIR_LANDING_MAX_X_MM
            || p[2] > ROOFTOP_STAIR_LANDING_MAX_Z_MM
            || p[2] < ROOFTOP_STAIR_LANDING_MIN_Z_MM;
        if p[1] < ROOFTOP_BED_DROP_PHASE2_Y_MM && outside_landing && !phase2_active {
            out.set_flags.push(FLAG_ROOFTOP_BED_DROP_PHASE2);
        }
    }

    // `sh2pc.exe` `0x0043f732..0x0043f752`: reset both timers (`DAT_00932910`, `DAT_0093295c`)
    // whenever `Flag 503` is still unset after the trigger check.
    if !phase1_active {
        mgr.rooftop_bed_frame.phase1_secs = 0.0;
        mgr.rooftop_bed_frame.phase2_secs = 0.0;
    }

    out.instances.push(StageModelInstance {
        kind: StageModelKind::RooftopBedFrame,
        instance_id: 0,
        model_kind_id: MODEL_KIND_ROOFTOP_BED_FRAME,
        asset_rel_path: StageModelKind::RooftopBedFrame.asset_rel_path(),
        anm_rel_path: None,
        visible: true,
        position_mm: ROOFTOP_BED_FRAME_POS_MM,
        rotation_rad: [0.0, 0.0, 0.0],
        anim_id: None,
        anim_start_frame_offset: 0,
        bone_overrides: overrides,
    });
}

/// Advances Stage 55 (*Born From a Wish* Baldwin Mansion 1F) animated/swapped props:
/// Door (`0x0572`, `b_d2x.mdl`) and Statue swap (`0x0566` `s0x.mdl` <-> `0x0567` `s1x.mdl`
/// on Flag `722`, `sh2pc.exe` `0x005729da`, `0x00572b2b..0x00572b88`).
pub(super) fn tick_stage55_bfw_mansion(
    input: &StageModelTickInput<'_>,
    out: &mut StageModelTickOutput,
) {
    let statue_swapped = input.flags.get(FLAG_BFW_STATUE_SWAPPED);

    out.instances.push(StageModelInstance {
        kind: StageModelKind::BfwMansionDoor,
        instance_id: 0,
        model_kind_id: MODEL_KIND_BFW_MANSION_DOOR,
        asset_rel_path: StageModelKind::BfwMansionDoor.asset_rel_path(),
        anm_rel_path: None,
        visible: true,
        position_mm: BFW_MANSION_DOOR_POS_MM,
        rotation_rad: BFW_MANSION_DOOR_ROT_RAD,
        anim_id: None,
        anim_start_frame_offset: 0,
        bone_overrides: Vec::new(),
    });

    out.instances.push(StageModelInstance {
        kind: StageModelKind::BfwStatueIntact,
        instance_id: 0,
        model_kind_id: MODEL_KIND_BFW_STATUE_INTACT,
        asset_rel_path: StageModelKind::BfwStatueIntact.asset_rel_path(),
        anm_rel_path: None,
        visible: !statue_swapped,
        position_mm: BFW_STATUE_POS_MM,
        rotation_rad: [0.0, 0.0, 0.0],
        anim_id: None,
        anim_start_frame_offset: 0,
        bone_overrides: Vec::new(),
    });

    out.instances.push(StageModelInstance {
        kind: StageModelKind::BfwStatueMoved,
        instance_id: 0,
        model_kind_id: MODEL_KIND_BFW_STATUE_MOVED,
        asset_rel_path: StageModelKind::BfwStatueMoved.asset_rel_path(),
        anm_rel_path: None,
        visible: statue_swapped,
        position_mm: BFW_STATUE_POS_MM,
        rotation_rad: [0.0, 0.0, 0.0],
        anim_id: None,
        anim_start_frame_offset: 0,
        bone_overrides: Vec::new(),
    });
}

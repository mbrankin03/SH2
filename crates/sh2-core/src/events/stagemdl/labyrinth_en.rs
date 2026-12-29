//! Labyrinth East (`Stage 35`) and North (`Stage 36`) animated stage models (`stagemdl.c`).
//!
//! Verified 1:1 against retail `sh2pc.exe`:
//! - **Stage 35 (`stg_labyrinth_e`, `ps97`)**:
//!   - Abstract Daddy 24-bone wall pistons (`0x051f`, `cda.mdl`): `0x005814a3..0x0058156b`, with
//!     optional SH2:EE `Patches/PistonRoom.cpp:35..64` (`0x005814d9`) `+2.50f` bone `1` override.
//! - **Stage 36 (`stg_labyrinth_n`)**:
//!   - 6 Hanging Noose Ropes (`0x041c`, `b_rop.mdl`): `0x005801f0..0x00580244`
//!     (`pos.y = 155.5 mm` when `flag(355 + i)` set, else `0.0`).
//!   - Prisoner Cage (`0x043a`, `b_ori.mdl`): `0x00580347..0x00580374`
//!     (`pos.y -= 1000.0 mm` when `flag(367)` set).

use std::f32::consts::TAU;

use super::types::*;
use super::StageModelManager;

/// Advances Stage 35 (`labyrinth_e`, `ps97`) Abstract Daddy 24-bone wall pistons (`0x051f`, `cda.mdl`,
/// `sh2pc.exe` `0x005814a3..0x0058156b`), optionally applying the SH2:EE `Patches/PistonRoom.cpp`
/// (`0x005814d9`) `+2.50f` phase replacement on bone `1` (`PistonList[1]`, `0x01d83574`) when
/// `input.enable_sh2ee_fixes && input.retract_doorway_piston`.
pub(super) fn tick_stage35_labyrinth_e(
    mgr: &mut StageModelManager,
    input: &StageModelTickInput<'_>,
    dt: f32,
    out: &mut StageModelTickOutput,
) {
    let mut overrides = Vec::with_capacity(ABSTRACT_DADDY_PISTON_COUNT);
    for (i, phase) in mgr.abstract_daddy_piston_phases.iter_mut().enumerate() {
        let delta = dt * ABSTRACT_DADDY_PISTON_SPEEDS[i] * ABSTRACT_DADDY_PISTON_SPEED_SCALE;
        if input.enable_sh2ee_fixes
            && input.retract_doorway_piston
            && i == crate::cutscene::DOORWAY_PISTON_INDEX
        {
            // SH2:EE `Patches/PistonRoom.cpp:50..56` hooks `0x005814d9`
            // (`fadd dword ptr [esi*4 + 0x01d83570]`) and replaces the previous phase addend
            // with `0x40200000` (`+2.50f`) on `PistonList[1]` (`0x01d83574`, bone `1`), yielding
            // `phase[1] = wrap(2.50 + dt * speed[1] * 3.0)` before `fsin(phase) + 1.0`.
            // (In `PistonRoom.cpp:42..59`, `ConditionVal` is cleared on `esi != 1`; latching via
            // `PistonRoomFixState::doorway_piston_culled` keeps bone `1` retracted post-trigger.)
            *phase = (crate::cutscene::PISTON_DOORWAY_PROP_OFFSET + delta).rem_euclid(TAU);
        } else {
            *phase = (*phase + delta).rem_euclid(TAU);
        }
        let disp = (phase.sin() + 1.0) * ABSTRACT_DADDY_PISTON_AMPLITUDE_MM;
        let translation_mm = match ABSTRACT_DADDY_PISTON_DIRS[i] {
            0 => [disp, 0.0, 0.0],
            1 => [-disp, 0.0, 0.0],
            2 => [0.0, 0.0, disp],
            _ => [0.0, 0.0, -disp],
        };
        overrides.push(BoneTransformOverride {
            bone_index: i as u8,
            translation_mm,
            rotation_rad: [0.0, 0.0, 0.0],
        });
    }
    out.instances.push(StageModelInstance {
        kind: StageModelKind::AbstractDaddyPistons,
        instance_id: 0,
        model_kind_id: MODEL_KIND_ABSTRACT_DADDY_PISTONS,
        asset_rel_path: StageModelKind::AbstractDaddyPistons.asset_rel_path(),
        anm_rel_path: None,
        visible: true,
        position_mm: ABSTRACT_DADDY_PISTONS_POS_MM,
        rotation_rad: [0.0, 0.0, 0.0],
        anim_id: None,
        anim_start_frame_offset: 0,
        bone_overrides: overrides,
    });
}

/// Advances Stage 36 (`labyrinth_n`) animated stage models: 6 Hanging Noose Ropes (`0x041c`,
/// `b_rop.mdl`) and Prisoner Cage (`0x043a`, `b_ori.mdl`).
pub(super) fn tick_stage36_labyrinth_n(
    input: &StageModelTickInput<'_>,
    out: &mut StageModelTickOutput,
) {
    // 6 hanging noose ropes (`0x041c`, `sh2pc.exe` `0x005801f0..0x00580244`):
    // `pos.y = 155.5` (`0x431b8000`) when `flag(355 + i)` is set, else `0.0`.
    for (i, &(base_pos, rot)) in LABYRINTH_ROPE_PLACEMENTS.iter().enumerate() {
        let pulled = input.flags.get(FLAG_LABYRINTH_ROPE_BASE + i);
        let y_mm = if pulled {
            LABYRINTH_ROPE_PULLED_Y_MM
        } else {
            0.0
        };
        out.instances.push(StageModelInstance {
            kind: StageModelKind::LabyrinthRope,
            instance_id: i as u8,
            model_kind_id: MODEL_KIND_LABYRINTH_ROPE,
            asset_rel_path: StageModelKind::LabyrinthRope.asset_rel_path(),
            anm_rel_path: None,
            visible: true,
            position_mm: [base_pos[0], y_mm, base_pos[2]],
            rotation_rad: rot,
            anim_id: None,
            anim_start_frame_offset: 0,
            bone_overrides: Vec::new(),
        });
    }

    // Prisoner cage (`0x043a`, `sh2pc.exe` `0x00580347..0x00580374`):
    // When `flag(367)` (`flag_work[11] & 0x8000`) is set, `pos.y -= 1000.0 mm`.
    let cage_y = if input.flags.get(FLAG_LABYRINTH_CAGE_RAISED) {
        LABYRINTH_CAGE_POS_MM[1] - LABYRINTH_CAGE_RAISE_MM
    } else {
        LABYRINTH_CAGE_POS_MM[1]
    };
    out.instances.push(StageModelInstance {
        kind: StageModelKind::LabyrinthCage,
        instance_id: 0,
        model_kind_id: MODEL_KIND_LABYRINTH_CAGE,
        asset_rel_path: StageModelKind::LabyrinthCage.asset_rel_path(),
        anm_rel_path: None,
        visible: true,
        position_mm: [LABYRINTH_CAGE_POS_MM[0], cage_y, LABYRINTH_CAGE_POS_MM[2]],
        rotation_rad: [0.0, 0.0, 0.0],
        anim_id: None,
        anim_start_frame_offset: 0,
        bone_overrides: Vec::new(),
    });
}

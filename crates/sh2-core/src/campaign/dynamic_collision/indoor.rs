//! Indoor dynamic `clChangeActWall` (`0x00522c90`) & `clChangeActFloor` (`0x00522cc0`)
//! blockers for Stages `21, 26, 30, 34, 35, 36, 42, 43, 48..=51`.
//!
//! Every `_CL_HITPOLY_PLANE` coordinate and material ID is extracted 1:1 from `sh2pc.exe`.

#![allow(clippy::excessive_precision)]

use crate::collision::CollisionWorld;
use crate::events::EventFlags;

use super::{push_floor_quad, push_wall_slice, WallQuad};

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008d78f0` (3 quads).
const W_STG21_2B_ON: &[WallQuad] = &[
    (16850.0, -21450.0, 18400.0, -21450.0, -150.0, 0.0, 12),
    (16850.0, -21300.0, 18400.0, -21475.0, -1250.0, -1050.0, 12),
    (18400.0, -21300.0, 16850.0, -21300.0, -1050.0, -150.0, 12),
];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008d7760` (3 quads).
const W_STG21_2B_OFF: &[WallQuad] = &[
    (16850.0, -21450.0, 18400.0, -21450.0, -150.0, 0.0, 9),
    (16850.0, -21300.0, 18400.0, -21475.0, -1250.0, -1050.0, 9),
    (18400.0, -21300.0, 16850.0, -21300.0, -1050.0, -150.0, 9),
];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008d5260` (3 quads).
const W_STG26_59_ON: &[WallQuad] = &[
    (19985.0, -220520.0, 19985.0, -220690.0, -915.0, 0.0, 8),
    (19985.0, -220690.0, 20545.0, -220690.0, -915.0, 0.0, 8),
    (20545.0, -220690.0, 20545.0, -220520.0, -915.0, 0.0, 8),
];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008d5120` (3 quads).
const W_STG26_59_OFF: &[WallQuad] = &[
    (19520.0, -220520.0, 19520.0, -220690.0, -915.0, 0.0, 8),
    (19520.0, -220690.0, 20080.0, -220690.0, -915.0, 0.0, 8),
    (20080.0, -220690.0, 20080.0, -220520.0, -915.0, 0.0, 8),
];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008d3cf8` (9 quads).
const W_STG30_62_ON: &[WallQuad] = &[
    (
        -49708.9,
        -29199.44921875,
        -49688.8515625,
        -29051.3,
        -205.39450073242188,
        5.39475,
        0,
    ),
    (
        -49017.8515625,
        -30000.0,
        -49201.3,
        -29745.8,
        -205.39450073242188,
        5.39475,
        0,
    ),
    (
        -49655.5,
        -29505.5,
        -49708.9,
        -29199.44921875,
        -205.39450073242188,
        5.39475,
        0,
    ),
    (
        -50341.0,
        -29299.44921875,
        -50394.5,
        -29605.5,
        -205.39450073242188,
        5.39475,
        0,
    ),
    (
        -49201.3,
        -29745.8,
        -49499.44921875,
        -29758.9,
        -205.39450073242188,
        5.39475,
        0,
    ),
    (
        -50311.0,
        -29051.3,
        -50341.0,
        -29299.44921875,
        -205.39450073242188,
        5.39475,
        0,
    ),
    (
        -50394.5,
        -29605.5,
        -50800.5,
        -29558.9,
        -205.39450073242188,
        5.39475,
        0,
    ),
    (
        -49499.44921875,
        -29758.9,
        -49655.5,
        -29505.5,
        -205.39450073242188,
        5.39475,
        0,
    ),
    (
        -50800.5,
        -29558.9,
        -50948.5,
        -29745.8,
        -205.39450073242188,
        5.39475,
        0,
    ),
];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008d3c08` (2 quads).
const W_STG30_62_OFF: &[WallQuad] = &[
    (
        -50000.0,
        -29017.849609375,
        -50311.0,
        -29051.3,
        -2455.39501953125,
        5.39475,
        0,
    ),
    (
        -49688.8515625,
        -29051.3,
        -50000.0,
        -29017.849609375,
        -2455.39501953125,
        5.39475,
        0,
    ),
];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008d3b68` (1 quads).
const W_STG30_64_ON: &[WallQuad] = &[(-59575.0, -9750.0, -59575.0, -10250.0, -200.0, 0.0, 0)];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008d1118` (1 quads).
const W_STG34_84: &[WallQuad] = &[(63950.0, 100026.5, 63950.0, 99572.5, -1018.14, 0.089455, 12)];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008d0c68` (2 quads).
const W_STG34_78: &[WallQuad] = &[
    (-19125.0, -99525.0, -19125.0, -100450.0, -1200.0, 0.0, 11),
    (-19000.0, -100450.0, -19000.0, -99525.0, -1200.0, 0.0, 11),
];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008d0d58` (1 quads).
const W_STG34_87_A: &[WallQuad] = &[(19795.0, -21950.0, 20205.0, -21950.0, -1000.0, 0.0, 0)];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008d0df8` (1 quads).
const W_STG34_87_B: &[WallQuad] = &[(19795.0, -18250.0, 20205.0, -18250.0, -1000.0, 0.0, 12)];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008cfd10` (3 quads).
const W_STG35_8A_OFF_A: &[WallQuad] = &[
    (20625.0, 60575.0, 20625.0, 60325.0, -375.0, 0.0, 3),
    (20625.0, 60325.0, 21025.0, 60325.0, -375.0, 0.0, 3),
    (21025.0, 60625.0, 20625.0, 60575.0, -375.0, 0.0, 3),
];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008cfe50` (1 quads).
const W_STG35_8A_OFF_B: &[WallQuad] = &[(20625.0, 60875.0, 20625.0, 60555.0, -300.0, 0.0, 12)];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008cfef0` (2 quads).
const W_STG35_8A_ON: &[WallQuad] = &[
    (19697.5, 61465.0, 19516.349609375, 61246.0, -200.0, 0.0, 7),
    (
        19292.650390625,
        61428.0,
        19516.349609375,
        61246.0,
        -200.0,
        0.0,
        7,
    ),
];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008cde20` (4 quads).
const W_STG36_8B_346: &[WallQuad] = &[
    (139250.0, -19300.0, 139250.0, -19500.0, -965.5, 0.0, 3),
    (139250.0, -19500.0, 139550.0, -19500.0, -965.5, 0.0, 3),
    (139550.0, -19500.0, 139550.0, -19300.0, -965.5, 0.0, 3),
    (139550.0, -19300.0, 139250.0, -19300.0, -965.5, 0.0, 3),
];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008cdfb0` (4 quads).
const W_STG36_8B_347: &[WallQuad] = &[
    (139850.0, -19300.0, 139850.0, -19500.0, -965.5, 0.0, 3),
    (139850.0, -19500.0, 140150.0, -19500.0, -965.5, 0.0, 3),
    (140150.0, -19500.0, 140150.0, -19300.0, -965.5, 0.0, 3),
    (140150.0, -19300.0, 139850.0, -19300.0, -965.5, 0.0, 3),
];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008ce140` (4 quads).
const W_STG36_8B_348: &[WallQuad] = &[
    (140450.0, -19300.0, 140450.0, -19500.0, -965.5, 0.0, 3),
    (140450.0, -19500.0, 140750.0, -19500.0, -965.5, 0.0, 3),
    (140750.0, -19500.0, 140750.0, -19300.0, -965.5, 0.0, 3),
    (140750.0, -19300.0, 140450.0, -19300.0, -965.5, 0.0, 3),
];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008ce2d0` (4 quads).
const W_STG36_8B_343: &[WallQuad] = &[
    (140450.0, -20500.0, 140450.0, -20700.0, -965.5, 0.0, 3),
    (140450.0, -20700.0, 140750.0, -20700.0, -965.5, 0.0, 3),
    (140750.0, -20700.0, 140750.0, -20500.0, -965.5, 0.0, 3),
    (140750.0, -20500.0, 140450.0, -20500.0, -965.5, 0.0, 3),
];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008ce460` (4 quads).
const W_STG36_8B_344: &[WallQuad] = &[
    (139850.0, -20500.0, 139850.0, -20700.0, -965.5, 0.0, 3),
    (139850.0, -20700.0, 140150.0, -20700.0, -965.5, 0.0, 3),
    (140150.0, -20700.0, 140150.0, -20500.0, -965.5, 0.0, 3),
    (140150.0, -20500.0, 139850.0, -20500.0, -965.5, 0.0, 3),
];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008ce5f0` (4 quads).
const W_STG36_8B_345: &[WallQuad] = &[
    (139250.0, -20500.0, 139250.0, -20700.0, -965.5, 0.0, 3),
    (139250.0, -20700.0, 139550.0, -20700.0, -965.5, 0.0, 3),
    (139550.0, -20700.0, 139550.0, -20500.0, -965.5, 0.0, 3),
    (139550.0, -20500.0, 139250.0, -20500.0, -965.5, 0.0, 3),
];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008ce910` (4 quads).
const W_STG36_8B_346_347: &[WallQuad] = &[
    (139545.0, -19300.0, 139545.0, -19500.0, -965.5, 0.0, 12),
    (139545.0, -19500.0, 139855.0, -19500.0, -965.5, 0.0, 12),
    (139855.0, -19500.0, 139855.0, -19300.0, -965.5, 0.0, 12),
    (139855.0, -19300.0, 139545.0, -19300.0, -965.5, 0.0, 12),
];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008cec30` (4 quads).
const W_STG36_8B_347_348: &[WallQuad] = &[
    (140145.0, -19300.0, 140145.0, -19500.0, -965.5, 0.0, 12),
    (140145.0, -19500.0, 140455.0, -19500.0, -965.5, 0.0, 12),
    (140455.0, -19500.0, 140455.0, -19300.0, -965.5, 0.0, 12),
    (140455.0, -19300.0, 140145.0, -19300.0, -965.5, 0.0, 12),
];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008ceaa0` (4 quads).
const W_STG36_8B_343_344: &[WallQuad] = &[
    (140145.0, -20500.0, 140145.0, -20700.0, -965.5, 0.0, 12),
    (140145.0, -20700.0, 140455.0, -20700.0, -965.5, 0.0, 12),
    (140455.0, -20700.0, 140455.0, -20500.0, -965.5, 0.0, 12),
    (140455.0, -20500.0, 140145.0, -20500.0, -965.5, 0.0, 12),
];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008ce780` (4 quads).
const W_STG36_8B_344_345: &[WallQuad] = &[
    (139545.0, -20500.0, 139545.0, -20700.0, -965.5, 0.0, 12),
    (139545.0, -20700.0, 139855.0, -20700.0, -965.5, 0.0, 12),
    (139855.0, -20700.0, 139855.0, -20500.0, -965.5, 0.0, 12),
    (139855.0, -20500.0, 139545.0, -20500.0, -965.5, 0.0, 12),
];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008cdd80` (1 quads).
const W_STG36_86: &[WallQuad] = &[(56610.0, -61665.0, 56610.0, -62325.0, -1625.0, 0.0, 11)];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008cedc0` (1 quads).
const W_STG36_85: &[WallQuad] = &[(
    100172.5,
    20867.5,
    100647.5,
    20867.5,
    -1050.64,
    1.8582350015640259,
    11,
)];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008c9060` (1 quads).
const W_STG42_A3: &[WallQuad] = &[(15948.0, 20116.0, 16851.0, 20116.0, -1386.4, 113.6, 11)];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x008c8ad0` (1 quads).
const W_STG43_B8: &[WallQuad] = &[(
    -15475.4501953125,
    -56373.0,
    -15475.4501953125,
    -56825.5,
    -1000.0,
    0.0,
    6,
)];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x007b1130` (3 quads).
const W_END_F507: &[WallQuad] = &[
    (57526.0, 58449.5, 56395.0, 58450.0, -16300.0, -16000.0, 12),
    (56395.0, 57226.0, 57591.0, 57292.5, -16300.0, -16000.0, 12),
    (57591.0, 57292.5, 57526.0, 58449.5, -16300.0, -16000.0, 12),
];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x007b0d70` (1 quads).
const W_END_F503: &[WallQuad] = &[(60800.0, 62250.0, 60800.0, 62850.0, -10150.0, -8750.0, 12)];

/// `sh2pc.exe` `_CL_HITPOLY_PLANE` wall table at `0x007b1090` (1 quads).
const W_END_F504: &[WallQuad] = &[(61700.0, 55120.0, 61701.0, 56080.0, -16502.6, -16000.0, 12)];

/// Stage 34 (`LabyrinthW`, Room `0x87`) Rotating Cube dynamic floor quads
/// (`sh2pc.exe` `0x005839f8..0x00583a3d`, material `5`).
const F_STG34_87_SOUTH: [[f32; 3]; 4] = [
    [20_285.0, 0.0, -19_210.0],
    [19_715.0, 0.0, -19_210.0],
    [19_715.0, 0.0, -18_125.0],
    [20_285.0, 0.0, -18_125.0],
]; // `0x008d1078`
const F_STG34_87_EAST: [[f32; 3]; 4] = [
    [20_790.0, 0.0, -20_285.0],
    [20_790.0, 0.0, -19_715.0],
    [21_975.0, 0.0, -19_715.0],
    [21_975.0, 0.0, -20_285.0],
]; // `0x008d0f38`
const F_STG34_87_NORTH: [[f32; 3]; 4] = [
    [19_715.0, 0.0, -20_790.0],
    [20_285.0, 0.0, -20_790.0],
    [20_285.0, 0.0, -21_825.0],
    [19_715.0, 0.0, -21_825.0],
]; // `0x008d0fd8`
const F_STG34_87_WEST: [[f32; 3]; 4] = [
    [19_210.0, 0.0, -19_715.0],
    [19_210.0, 0.0, -20_285.0],
    [18_075.0, 0.0, -20_285.0],
    [18_075.0, 0.0, -19_715.0],
]; // `0x008d0e98`

/// Stage 21 (`Hospital3F`, Room `0x2b`) horizontal shelf quad (`0x008d78f0[3]` / `0x008d7760[3]`).
const F_STG21_2B_LEDGE: [[f32; 3]; 4] = [
    [18_400.0, -150.0, -21_300.0],
    [18_400.0, -150.0, -21_450.0],
    [16_850.0, -150.0, -21_450.0],
    [16_850.0, -150.0, -21_300.0],
];

/// Evaluates indoor `clChangeActWall` & `clChangeActFloor` blockers for Stages
/// `21, 26, 30, 34, 35, 36, 42, 43, 48..=51`.
pub(super) fn apply_indoor_dynamic_collision(
    stage_id: u16,
    room_id: u16,
    flags: &EventFlags,
    world: &mut CollisionWorld,
) {
    match stage_id {
        // Stage 21: Brookhaven 3F (`sh2pc.exe` `0x0058d1b3..0x0058d1ce`, Room `0x2b`, Flag 203)
        21 if room_id == 0x2b => {
            if flags.get(203) {
                push_wall_slice(world, W_STG21_2B_ON);
                push_floor_quad(world, F_STG21_2B_LEDGE, 12);
            } else {
                push_wall_slice(world, W_STG21_2B_OFF);
                push_floor_quad(world, F_STG21_2B_LEDGE, 9);
            }
        }

        // Stage 26: Otherworld Hospital (`sh2pc.exe` `0x00588baa..0x00588bd8`, Room `0x59`, Flag 223)
        26 if room_id == 0x59 => {
            push_wall_slice(
                world,
                if flags.get(223) {
                    W_STG26_59_ON
                } else {
                    W_STG26_59_OFF
                },
            );
        }

        // Stage 30: Historical Society (`sh2pc.exe` `0x005875b0..0x00587689`)
        30 => match room_id {
            0x62 => push_wall_slice(
                world,
                if flags.get(268) {
                    W_STG30_62_ON
                } else {
                    W_STG30_62_OFF
                },
            ),
            0x64 if flags.get(271) => push_wall_slice(world, W_STG30_64_ON),
            _ => {}
        },

        // Stage 34: Labyrinth West (`sh2pc.exe` `0x00583790..0x00583a45`)
        34 => match room_id {
            0x84 if !flags.get(330) => push_wall_slice(world, W_STG34_84),
            0x78 if !flags.get(315) && flags.get(312) => push_wall_slice(world, W_STG34_78),
            0x87 => {
                if !flags.get(325) {
                    push_wall_slice(world, W_STG34_87_A);
                }
                if !flags.get(326) {
                    push_wall_slice(world, W_STG34_87_B);
                }
                // Rotating Cube dynamic floors (`0x005839be..0x00583a45`):
                let esi = u8::from(flags.get(317)) | (u8::from(flags.get(318)) << 1);
                let edi = u8::from(flags.get(319)) | (u8::from(flags.get(320)) << 1);
                if esi == 0 || (esi == 2 && edi == 1) {
                    push_floor_quad(world, F_STG34_87_SOUTH, 5);
                }
                if !(esi == 2 && edi == 1) {
                    push_floor_quad(world, F_STG34_87_EAST, 5);
                }
                if !(esi == 2 && edi == 2) {
                    push_floor_quad(world, F_STG34_87_NORTH, 5);
                }
                if !(esi == 2 && edi == 1) {
                    push_floor_quad(world, F_STG34_87_WEST, 5);
                }
            }
            _ => {}
        },

        // Stage 35: Labyrinth East (`sh2pc.exe` `0x00581571..0x0058159f`, Room `0x8a`, Flag 335)
        35 if room_id == 0x8a => {
            if !flags.get(335) {
                push_wall_slice(world, W_STG35_8A_OFF_A);
                push_wall_slice(world, W_STG35_8A_OFF_B);
            } else {
                push_wall_slice(world, W_STG35_8A_ON);
            }
        }

        // Stage 36: Labyrinth North (`sh2pc.exe` `0x005803a0..0x005805cd`)
        36 => match room_id {
            0x8b => {
                let (f343, f344, f345) = (flags.get(343), flags.get(344), flags.get(345));
                let (f346, f347, f348) = (flags.get(346), flags.get(347), flags.get(348));
                if !f346 {
                    push_wall_slice(world, W_STG36_8B_346);
                }
                if !f347 {
                    push_wall_slice(world, W_STG36_8B_347);
                }
                if !f348 {
                    push_wall_slice(world, W_STG36_8B_348);
                }
                if !f343 {
                    push_wall_slice(world, W_STG36_8B_343);
                }
                if !f344 {
                    push_wall_slice(world, W_STG36_8B_344);
                }
                if !f345 {
                    push_wall_slice(world, W_STG36_8B_345);
                }
                if !f346 && !f347 {
                    push_wall_slice(world, W_STG36_8B_346_347);
                }
                if !f347 && !f348 {
                    push_wall_slice(world, W_STG36_8B_347_348);
                }
                if !f343 && !f344 {
                    push_wall_slice(world, W_STG36_8B_343_344);
                }
                if !f344 && !f345 {
                    push_wall_slice(world, W_STG36_8B_344_345);
                }
            }
            0x86 if !flags.get(367) => push_wall_slice(world, W_STG36_86),
            0x85 if !flags.get(368) => push_wall_slice(world, W_STG36_85),
            _ => {}
        },

        // Stage 42: Hotel Employee Section (`sh2pc.exe` `0x0057884e`, Room `0xa3`, !Flag 473)
        42 if room_id == 0xa3 && !flags.get(473) => push_wall_slice(world, W_STG42_A3),

        // Stage 43: Otherworld Hotel 1F (`sh2pc.exe` `0x00577527..0x00577569`, Room `0xb8`, !Flag 478)
        43 if room_id == 0xb8 && !flags.get(478) => push_wall_slice(world, W_STG43_B8),

        // Stages 48..=51: Final Boss (`sh2pc.exe` `0x00440913..0x00440960`, `0x00441903..`, `0x0043fac3..`, `0x00575283..`)
        // All four ending stages share identical `_CL_HITPOLY_PLANE` wall geometries for Flags 507, 503, 504.
        48..=51 => {
            if flags.get(507) {
                push_wall_slice(world, W_END_F507);
            }
            if flags.get(503) {
                push_wall_slice(world, W_END_F503);
            }
            if flags.get(504) {
                push_wall_slice(world, W_END_F504);
            }
        }

        _ => {}
    }
}

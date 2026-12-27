//! Indoor dynamic `clChangeActWall` (`0x00522c90`) & `clChangeActFloor` (`0x00522cc0`)
//! blockers for Stages `21, 26, 30, 34, 35, 36, 42, 43, 48..=51`.
//!
//! Every `_CL_HITPOLY_PLANE` coordinate, winding, material ID, and `wall_id` is extracted 1:1 from
//! `sh2pc.exe`.

pub(super) mod tables_act1;
pub(super) mod tables_act2;

use crate::collision::CollisionWorld;
use crate::events::EventFlags;

use super::{push_floor_quad, push_wall_slice};
use tables_act1::*;
use tables_act2::*;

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

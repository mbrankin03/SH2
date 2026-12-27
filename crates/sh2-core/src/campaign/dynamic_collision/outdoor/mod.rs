//! Outdoor dynamic `clChangeActWall` (`0x00522c90`) blockers for Stages `4, 5, 14, 54`.
//!
//! Every `_CL_HITPOLY_PLANE` quad coordinate, winding, material ID, and `wall_id` is extracted
//! 1:1 from `sh2pc.exe`.

pub(super) mod tables_east;
pub(super) mod tables_west_bfw;

use crate::collision::CollisionWorld;
use crate::events::EventFlags;

use super::push_wall_slice;
use tables_east::*;
use tables_west_bfw::*;

/// Outdoor tile coordinate scale `1.0 / 20000.0` (`sh2pc.exe` `.rdata` `0x006ac094`).
const OUTDOOR_TILE_SCALE: f32 = 5.0e-5;
/// Outdoor tile grid origin offset (`sh2pc.exe` `.rdata` `0x006315f8`).
const OUTDOOR_TILE_OFFSET: f32 = 16.0;

/// Evaluates outdoor `clChangeActWall` blockers for Stages `4, 5, 14, 54`.
pub(super) fn apply_outdoor_dynamic_walls(
    stage_id: u16,
    player_pos_xz: [f32; 2],
    flags: &EventFlags,
    world: &mut CollisionWorld,
) {
    let gx = (player_pos_xz[0] * OUTDOOR_TILE_SCALE + OUTDOOR_TILE_OFFSET).floor() as i32;
    let gz = (player_pos_xz[1] * OUTDOOR_TILE_SCALE + OUTDOOR_TILE_OFFSET).floor() as i32;

    match stage_id {
        // Stage 4: Forest / Graveyard (`sh2pc.exe` `0x0059fd09..0x0059fd22`, Flag 12)
        4 => {
            if flags.get(12) {
                push_wall_slice(world, W_STG4_A);
                push_wall_slice(world, W_STG4_B);
            }
        }

        // Stage 5: Town East (`sh2pc.exe` `0x0059ed40..0x0059f06a`, 3x3 tile neighborhood)
        5 => {
            let f43 = flags.get(43);
            let f251 = flags.get(251);
            for dx in -1..=1 {
                for dz in -1..=1 {
                    match (gx + dx, gz + dz) {
                        (14, 14) if f251 => push_wall_slice(world, W_STG5_14_14),
                        (14, 15) if f251 => push_wall_slice(world, W_STG5_14_15),
                        (14, 16) if f251 => push_wall_slice(world, W_STG5_14_16),
                        (14, 17) if f43 => push_wall_slice(world, W_STG5_14_17),
                        (15, 15) if !f43 => push_wall_slice(world, W_STG5_15_15),
                        (15, 16) if !f43 => push_wall_slice(world, W_STG5_15_16),
                        (17, 14) if f251 => push_wall_slice(world, W_STG5_17_14),
                        (17, 17) => {
                            if f251 {
                                push_wall_slice(world, W_STG5_17_17_ON);
                            } else {
                                push_wall_slice(world, W_STG5_17_17_OFF);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        // Stage 14: Town West (`sh2pc.exe` `0x00594c40..0x00594ea3`, 3x3 tile neighborhood)
        14 => {
            let f11 = flags.get(11);
            for dx in -1..=1 {
                for dz in -1..=1 {
                    match (gx + dx, gz + dz) {
                        (14, 18) if f11 => push_wall_slice(world, W_STG14_14_18),
                        (15, 14) => {
                            push_wall_slice(world, W_STG14_15_14_A);
                            push_wall_slice(world, W_STG14_15_14_B);
                        }
                        (15, 15) => {
                            push_wall_slice(world, W_STG14_15_15_A);
                            push_wall_slice(world, W_STG14_15_15_B);
                            push_wall_slice(world, W_STG14_15_15_C);
                        }
                        (16, 14) => {
                            push_wall_slice(world, W_STG14_16_14_A);
                            push_wall_slice(world, W_STG14_16_14_B);
                        }
                        (16, 15) => {
                            push_wall_slice(world, W_STG14_16_15_A);
                            push_wall_slice(world, W_STG14_16_15_B);
                            push_wall_slice(world, W_STG14_16_15_C);
                        }
                        _ => {}
                    }
                }
            }
        }

        // Stage 54: Born From a Wish Town (`sh2pc.exe` `0x00573d80..0x00573e4e`, 3x3 tile neighborhood)
        54 => {
            for dx in -1..=1 {
                for dz in -1..=1 {
                    match (gx + dx, gz + dz) {
                        (15, 18) => {
                            push_wall_slice(world, W_STG54_15_18_A);
                            push_wall_slice(world, W_STG54_15_18_B);
                        }
                        (16, 18) => {
                            push_wall_slice(world, W_STG54_16_18_A);
                            push_wall_slice(world, W_STG54_16_18_B);
                        }
                        _ => {}
                    }
                }
            }
        }

        _ => {}
    }
}

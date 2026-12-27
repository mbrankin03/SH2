//! Dynamic `.cld` collision wall (`clChangeActWall` `0x00522c90`) and floor (`clChangeActFloor`
//! `0x00522cc0`) evaluators across all retail `sh2pc.exe` stages.
//!
//! Pure domain logic in `sh2-core` (`AGENTS.md` §1). Every `_CL_HITPOLY_PLANE` table coordinate,
//! vertex winding, material ID, and `wall_id` is verified 1:1 against retail `sh2pc.exe`.

pub(super) mod indoor;
pub(super) mod outdoor;
pub(super) mod tables_cmd;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_sh2_413;

use crate::collision::{CollisionWorld, DynamicFloor, DynamicWall};
use crate::events::horror_triggers::CollisionWallCommand;
use crate::events::EventFlags;
use tables_cmd::*;

/// Exact `_CL_HITPOLY_PLANE` wall quad record `(p[0..4], material, wall_id)` in PS2 mm.
pub(super) type Ps2WallQuad = ([[f32; 4]; 4], u32, u16);

/// Pushes a slice of static `Ps2WallQuad` records into `world.dynamic_walls`, preserving exact
/// PS2/PC vertex winding, 3D slant, `material`, and `wall_id`.
pub(super) fn push_wall_slice(world: &mut CollisionWorld, quads: &[Ps2WallQuad]) {
    for &(p, material, wall_id) in quads {
        world.add_dynamic_wall(DynamicWall::from_ps2_quad(p, material, wall_id));
    }
}

/// Pushes a horizontal 4-vertex floor quad as two [`DynamicFloor`] triangles.
pub(super) fn push_floor_quad(world: &mut CollisionWorld, v: [[f32; 3]; 4], material: u32) {
    world.add_dynamic_floor(DynamicFloor::new([v[0], v[1], v[2]], material));
    world.add_dynamic_floor(DynamicFloor::new([v[0], v[2], v[3]], material));
}

/// Translates retail `clChangeActWall` (`0x00522c90`) and `clChangeActFloor` (`0x00522cc0`)
/// commands emitted by `StageEventDispatcher` into [`CollisionWorld::dynamic_walls`] and
/// [`CollisionWorld::dynamic_floors`].
///
/// Every polygon coordinate, vertex winding, material ID, and `wall_id` is verified 1:1 from
/// `sh2pc.exe` `_CL_HITPOLY_PLANE` tables (`0x008d32b8`, `0x008d1b28`, `0x008e23b8`, `0x008e2818`,
/// `0x008e2598`, `0x008e2958`, `0x008e2728`, `0x008e29f8`, `0x008e2098`, `0x008e2228`, `0x008e36d0`,
/// `0x008df078`).
pub fn apply_collision_wall_commands(
    commands: &[CollisionWallCommand],
    world: &mut CollisionWorld,
) {
    world.dynamic_walls.clear();
    world.dynamic_floors.clear();

    for &cmd in commands {
        match cmd {
            // `sh2pc.exe` `0x008d32b8` (`clActWallList_ps45`, Prison North Room `0x66`)
            CollisionWallCommand::PrisonNPs45Wall => push_wall_slice(world, W_PRISON_N_PS45),
            // `sh2pc.exe` `0x008d1b28` (`clActWallList_ps57`, Prison Basement Room `0x77`)
            CollisionWallCommand::PrisonBfPs57Wall => push_wall_slice(world, W_PRISON_BF_PS57),
            // `sh2pc.exe` `0x008e23b8` (`corpse_present`) / `0x008e2598` + `0x008e2728` (`!corpse_present`)
            CollisionWallCommand::ApartE2fAp42Wall { corpse_present } => {
                if corpse_present {
                    push_wall_slice(world, W_APART_E2F_AP42_ON);
                } else {
                    push_wall_slice(world, W_APART_E2F_AP42_OFF_A);
                    push_wall_slice(world, W_APART_E2F_AP42_OFF_B);
                }
            }
            // `sh2pc.exe` `0x008e2818` (`corpse_present`) / `0x008e2958` + `0x008e29f8` (`!corpse_present`)
            CollisionWallCommand::ApartE2fAp42Floor { corpse_present } => {
                if corpse_present {
                    world.add_dynamic_floor(DynamicFloor::new(
                        [
                            [-58_274.0, -528.7, 19_554.6],
                            [-58_778.0, -528.7, 18_850.6],
                            [-58_778.0, -528.7, 19_295.1],
                        ],
                        8,
                    ));
                    push_floor_quad(
                        world,
                        [
                            [-58_778.0, -528.7, 18_850.6],
                            [-58_274.0, -528.7, 19_554.6],
                            [-57_703.0, -528.7, 19_554.6],
                            [-57_703.0, -528.7, 18_850.6],
                        ],
                        8,
                    );
                    push_floor_quad(
                        world,
                        [
                            [-58_778.0, -528.7, 19_295.1],
                            [-58_979.5, -528.7, 19_496.8],
                            [-58_594.5, -528.7, 19_870.9],
                            [-58_274.0, -528.7, 19_554.6],
                        ],
                        8,
                    );
                } else {
                    push_floor_quad(
                        world,
                        [
                            [-59_059.5, -534.6, 20_554.3],
                            [-58_598.0, -534.6, 19_710.0],
                            [-59_078.0, -534.6, 19_592.2],
                            [-59_500.5, -534.6, 20_020.9],
                        ],
                        8,
                    );
                    push_floor_quad(
                        world,
                        [
                            [-58_072.0, -497.2, 19_396.6],
                            [-57_680.0, -497.2, 19_396.6],
                            [-57_680.5, -497.2, 18_850.4],
                            [-58_670.5, -497.2, 18_850.4],
                        ],
                        7,
                    );
                }
            }
            // `sh2pc.exe` `0x008e2098` (`clock_pushed`) / `0x008e2228` (`!clock_pushed`)
            CollisionWallCommand::ApartE2fAp52Wall { clock_pushed } => {
                if clock_pushed {
                    push_wall_slice(world, W_APART_E2F_AP52_ON);
                } else {
                    push_wall_slice(world, W_APART_E2F_AP52_OFF);
                }
            }
            // `sh2pc.exe` `0x008e36d0` (`clActWallList_e1f_1e`, Apartments E 1F Room `0x1e`)
            CollisionWallCommand::ApartE1fRoom1eWall => push_wall_slice(world, W_APART_E1F_1E),
            // `sh2pc.exe` `0x008df078` (`clActWallList_stair_water`, PH Stairwell Room `0x21`)
            CollisionWallCommand::ApartStairWaterWall => {
                push_wall_slice(world, W_APART_STAIR_WATER);
            }
        }
    }
}

/// Appends per-stage `clChangeActWall` (`0x00522c90`) & `clChangeActFloor` (`0x00522cc0`)
/// dynamic blockers for Stages `4, 5, 14, 21, 26, 30, 34, 35, 36, 42, 43, 48..=51, 54`.
///
/// Called immediately after [`apply_collision_wall_commands`] each frame in `tick_stage_runtime`.
pub fn apply_stage_dynamic_collision(
    stage_id: u16,
    room_id: u16,
    player_pos_xz: [f32; 2],
    flags: &EventFlags,
    world: &mut CollisionWorld,
) {
    outdoor::apply_outdoor_dynamic_walls(stage_id, player_pos_xz, flags, world);
    indoor::apply_indoor_dynamic_collision(stage_id, room_id, flags, world);
}

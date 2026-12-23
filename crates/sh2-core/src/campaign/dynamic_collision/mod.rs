//! Dynamic `.cld` collision wall (`clChangeActWall` `0x00522c90`) and floor (`clChangeActFloor`
//! `0x00522cc0`) evaluators across all retail `sh2pc.exe` stages.
//!
//! Pure domain logic in `sh2-core` (`AGENTS.md` §1). Every `_CL_HITPOLY_PLANE` table coordinate
//! and material ID is verified 1:1 against retail `sh2pc.exe`.

mod indoor;
mod outdoor;

#[cfg(test)]
mod tests;

use crate::collision::{CollisionWorld, DynamicFloor, DynamicWall};
use crate::events::horror_triggers::CollisionWallCommand;
use crate::events::EventFlags;

/// Compact vertical wall quad tuple `(x0, z0, x1, z1, y_top, y_bottom, material)` in PS2 mm.
pub(super) type WallQuad = (f32, f32, f32, f32, f32, f32, u32);

/// Pushes a single vertical wall quad defined by two XZ endpoints and Y bounds.
#[allow(clippy::too_many_arguments)]
pub(super) fn push_wall(
    world: &mut CollisionWorld,
    x0: f32,
    z0: f32,
    x1: f32,
    z1: f32,
    y_top: f32,
    y_bottom: f32,
    material: u32,
) {
    world.add_dynamic_wall(DynamicWall::new(x0, z0, x1, z1, y_top, y_bottom, material));
}

/// Pushes a slice of static `WallQuad` records into `world.dynamic_walls`.
pub(super) fn push_wall_slice(world: &mut CollisionWorld, quads: &[WallQuad]) {
    for &(x0, z0, x1, z1, y_top, y_bottom, material) in quads {
        push_wall(world, x0, z0, x1, z1, y_top, y_bottom, material);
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
/// Every polygon coordinate and material ID is verified 1:1 from `sh2pc.exe` `_CL_HITPOLY_PLANE`
/// tables (`0x008d32b8`, `0x008d1b28`, `0x008e23b8`, `0x008e2818`, `0x008e2598`, `0x008e2958`,
/// `0x008e2728`, `0x008e29f8`, `0x008e2098`, `0x008e2228`, `0x008e36d0`, `0x008df078`).
pub fn apply_collision_wall_commands(
    commands: &[CollisionWallCommand],
    world: &mut CollisionWorld,
) {
    world.dynamic_walls.clear();
    world.dynamic_floors.clear();

    for &cmd in commands {
        match cmd {
            // `sh2pc.exe` `0x008d32b8` (`clActWallList_ps45`, Prison North Room `0x66`)
            CollisionWallCommand::PrisonNPs45Wall => {
                push_wall(
                    world, -103_150.0, 89_600.0, -103_150.0, 88_400.0, -200.0, 0.0, 0,
                );
            }
            // `sh2pc.exe` `0x008d1b28` (`clActWallList_ps57`, Prison Basement Room `0x77`)
            CollisionWallCommand::PrisonBfPs57Wall => {
                push_wall(
                    world, -20_200.0, -49_925.0, -19_800.0, -49_925.0, -2_450.0, 0.0, 0,
                );
            }
            // `sh2pc.exe` `0x008e23b8` (`corpse_present`) / `0x008e2598` + `0x008e2728` (`!corpse_present`)
            CollisionWallCommand::ApartE2fAp42Wall { corpse_present } => {
                if corpse_present {
                    push_wall(
                        world, -58_778.0, 19_295.1, -58_778.0, 18_850.6, -528.7, 0.0, 9,
                    );
                    push_wall(
                        world, -58_594.5, 19_870.9, -58_979.5, 19_496.8, -528.7, 0.0, 9,
                    );
                    push_wall(
                        world, -58_274.0, 19_554.6, -58_594.5, 19_870.9, -528.7, 0.0, 9,
                    );
                    push_wall(
                        world, -58_778.0, 19_295.1, -58_979.5, 19_496.8, -528.7, 0.0, 9,
                    );
                    push_wall(
                        world, -58_274.0, 19_554.6, -57_703.0, 19_554.6, -528.7, 0.0, 9,
                    );
                } else {
                    push_wall(
                        world, -59_059.5, 20_554.3, -59_500.5, 20_020.9, -534.6, -0.7, 9,
                    );
                    push_wall(
                        world, -59_500.5, 20_020.9, -59_078.0, 19_592.2, -534.6, -0.7, 9,
                    );
                    push_wall(
                        world, -59_078.0, 19_592.2, -58_598.0, 19_710.0, -534.6, -0.7, 9,
                    );
                    push_wall(
                        world, -58_598.0, 19_710.0, -59_059.5, 20_554.3, -534.6, -0.7, 9,
                    );
                    push_wall(
                        world, -58_072.0, 19_396.6, -58_670.5, 18_850.4, -497.2, 3.5, 8,
                    );
                    push_wall(
                        world, -57_680.0, 19_396.6, -58_072.0, 19_396.6, -497.2, 3.5, 8,
                    );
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
                let (x0, x1, z0, z1) = if clock_pushed {
                    (-59_245.0, -58_795.0, 22_837.5, 23_162.5)
                } else {
                    (-58_945.0, -58_495.0, 22_825.0, 23_150.0)
                };
                push_wall(world, x0, z1, x0, z0, -1_250.0, 0.0, 8);
                push_wall(world, x0, z0, x1, z0, -1_250.0, 0.0, 8);
                push_wall(world, x1, z0, x1, z1, -1_250.0, 0.0, 8);
                push_wall(world, x1, z1, x0, z1, -1_250.0, 0.0, 8);
            }
            // `sh2pc.exe` `0x008e36d0` (`clActWallList_e1f_1e`, Apartments E 1F Room `0x1e`)
            CollisionWallCommand::ApartE1fRoom1eWall => {
                push_wall(
                    world, 19_528.0, 101_820.0, 19_528.0, 101_445.0, -1_200.0, 0.0, 12,
                );
                push_wall(
                    world, 19_528.0, 101_820.0, 19_651.0, 101_820.0, -1_200.0, 0.0, 12,
                );
                push_wall(
                    world, 19_528.0, 101_445.0, 19_650.0, 101_445.0, -1_200.0, 0.0, 12,
                );
            }
            // `sh2pc.exe` `0x008df078` (`clActWallList_stair_water`, PH Stairwell Room `0x21`)
            CollisionWallCommand::ApartStairWaterWall => {
                push_wall(
                    world, 99_850.0, -99_415.0, 99_850.0, -98_579.5, -2_605.2, -1_322.0, 12,
                );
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

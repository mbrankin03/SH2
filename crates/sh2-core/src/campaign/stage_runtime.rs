//! Unified per-frame stage runtime hooks (`stageparts.c`, `stagemdl.c`, `horror_triggers`,
//! `clChangeActWall`/`clChangeActFloor`, and dynamic `DrawEnvData` BG fake spotlights).
//!
//! Pure domain logic in `sh2-core` (`AGENTS.md` §1) — zero `wgpu`/`winit`/`kira` dependencies.
//! Every coordinate, flag index, and symbol offset is verified 1:1 against `SLUS_202.28` and
//! `sh2pc.exe` (`AGENTS.md` §3).

use crate::collision::{CollisionWorld, DynamicFloor, DynamicWall};
use crate::events::horror_triggers::{CollisionWallCommand, ModelStateCommand};
use crate::events::stagemdl::{StageModelManager, StageModelTickInput};
use crate::events::stageparts::{
    stageparts_tick, DisplayControlList, MapPartVisibilityFilter, StagePartsContext,
    StagePartsState,
};
use crate::events::stages_act1::{
    act1_eval_alltime_and_room_with_demo, Act1StageId, Act1VanillaFixesConfig,
};
use crate::lighting::{lookup_draw_env, DrawEnvBgSpotlight};
use crate::simulation::SimulationCore;

use super::io::{CampaignEffects, StagePositionalSound};

/// Retail `ITEM_CATALOG` ID for the Blue Gem (`crates/sh2-core/src/inventory/catalog.rs:954`,
/// `InventoryItemPointer()[0x07] & 0x40`).
const ITEM_ID_BLUE_GEM: u8 = 78;

/// Retail Stage 7 (`ApartE2f`, Wood Side Apartments 2F) numeric ID.
const STAGE_APART_E2F: u16 = 7;

/// Retail Room `0x17` (`ap30`, Wood Side Room 205) numeric room ID (`sh2pc.exe` `0x0059bae1`).
const ROOM_APART_E2F_ROOM205: u16 = 0x17;

/// Evaluates whether a `DrawEnvData` background / fake spotlight is active on the current frame
/// (`SLUS_202.28` `sh2gde_CheckSpot_JmsOrBG` `0x00175700`, `sh2gde_SetSpot_JmsOrBG` `0x00175eb0`,
/// `sh2gde_ResetSpot_Jms` `0x00175f00`; `sh2pc.exe` `0x0059bae0..0x0059bafd` & `FUN_0047c910`).
///
/// - **Wood Side Apartments Room 205 (`ap30`, Stage `7`, Room `0x17`):**
///   While `!has_flashlight` (`!(0x01f7a7e0 & 0x40000)`), `stg_apart_e2f` `EvAllTimeFunc`
///   (`0x0059bae0`) calls `0x0047c8f0(0)` (`sh2gde_SetSpot_JmsOrBG(0)`), illuminating Mary's dress
///   with `AP_DrawEnvData[3]` (`0x003641d0 + 3 * 0x1f0`) at `[-20000, -720, 20000]` mm. Once the
///   flashlight (`item 18`) is picked up, `0x0047c910` resets `DrawEnvData + 0x08 = 0xff` and
///   extinguishes the fake spotlight.
/// - **Permanent BG Spotlights (`sh2pc.exe` `FUN_0047c910` `0x0047c910`):**
///   Lakeview Hotel Otherworld `ru05` (`0xd0005`, `RU_DrawEnvData[0]`) and `ru09` (`0xd0009`,
///   `RU_DrawEnvData[1]`) preserve their BG spotlights permanently.
#[must_use]
pub fn evaluate_room_fake_spot(
    stage_id: u16,
    room_code: &str,
    numeric_room: u16,
    has_flashlight: bool,
) -> Option<DrawEnvBgSpotlight> {
    // Room 205 (`ap30`): `sh2pc.exe` `0x0059bae0..0x0059bafd`
    let is_room_205 = (stage_id == STAGE_APART_E2F && numeric_room == ROOM_APART_E2F_ROOM205)
        || room_code.eq_ignore_ascii_case("ap30");
    if is_room_205 {
        if has_flashlight {
            return None;
        }
        return lookup_draw_env("AP", 30).and_then(|env| env.bg_spotlight);
    }

    // Permanent BG spotlights exempt from `FUN_0047c910` (`0xd0005` = `ru05`, `0xd0009` = `ru09`,
    // and all Born From a Wish `0x10xxxx` `ma*` rooms: `sh2pc_00470000.c:9577`).
    if room_code.eq_ignore_ascii_case("ru05") {
        return lookup_draw_env("RU", 5).and_then(|env| env.bg_spotlight);
    }
    if room_code.eq_ignore_ascii_case("ru09") {
        return lookup_draw_env("RU", 9).and_then(|env| env.bg_spotlight);
    }
    if let Some((prefix, ma_room_no)) = crate::lighting::parse_room_code_for_draw_env(room_code) {
        if prefix.eq_ignore_ascii_case("ma") {
            return lookup_draw_env("MA", ma_room_no).and_then(|env| env.bg_spotlight);
        }
    }

    None
}

/// Helper to push a vertical wall quad defined by two XZ endpoints and Y bounds.
#[allow(clippy::too_many_arguments)]
fn push_wall(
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

/// Helper to push a horizontal 4-vertex floor quad as two [`DynamicFloor`] triangles.
fn push_floor_quad(world: &mut CollisionWorld, v: [[f32; 3]; 4], material: u32) {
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
                    // `0x008e2598` (armchair displaced)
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
                    // `0x008e2728` (corpse on floor)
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

/// Evaluates the unified `.map` `geo_id` display-control visibility filter (`stageparts_tick` +
/// Act 1 `EvAllTimeFunc` `door_overrides` + `horror_triggers` `ModelStateCommand` entries)
/// matching `sh2pc.exe` `EvDispControlModelExec` (`0x004a2f60`) -> `SetDispOnOffMask`
/// (`0x005b4760`).
///
/// Called both during `ActiveGameplay` (via [`tick_stage_runtime`]) and during resident
/// non-gameplay phases such as `DramaDemo` (`stage_assets.rs`, `SH2-362`) so mutually-exclusive
/// coplanar `geo_id` variants (e.g. `ap42` TV-off/TV-on walls during `kao.dds`) stay filtered.
#[allow(clippy::too_many_arguments)]
pub fn evaluate_map_visibility_filter(
    sim: &SimulationCore,
    stage_parts: &mut StagePartsState,
    stage_id: u16,
    numeric_room: u16,
    cutscene_id: u16,
    dt_sec: f32,
    enable_sh2ee_fixes: bool,
    horror_model_states: &[ModelStateCommand],
) -> Option<MapPartVisibilityFilter> {
    let has_blue_gem = sim.scenario.inventory_mgr.has_item(ITEM_ID_BLUE_GEM);
    let sp_out = stageparts_tick(
        stage_parts,
        &StagePartsContext {
            stage_id,
            room_id: numeric_room,
            player_y_mm: sim.scenario.player_position.y,
            cutscene_id,
            dt_secs: dt_sec,
            flags: &sim.scenario.flags,
            has_blue_gem,
            enable_sh2ee_fixes,
        },
    );

    let mut list = DisplayControlList::new();
    for entry in sp_out.display_list.entries() {
        for bit in 0..16 {
            if (entry.bitmask & (1u16 << bit)) != 0 {
                list.entry(entry.stage_id, entry.room_id, bit);
            }
        }
        if entry.bitmask == 0 {
            list.entry(entry.stage_id, entry.room_id, -1);
        }
    }

    if let Some(act1) = Act1StageId::from_raw(stage_id as u8) {
        let mut flags_snapshot = sim.scenario.flags.clone();
        let snap = act1_eval_alltime_and_room_with_demo(
            act1,
            numeric_room as u8,
            sim.scenario.player_position.to_array(),
            0,
            sim.scenario.flashlight_on,
            sim.scenario.has_flashlight(),
            Act1VanillaFixesConfig::default(),
            &mut flags_snapshot,
            &sim.scenario.puzzle_state,
            cutscene_id != 0,
        );
        for &(geo_id, state) in &snap.door_overrides {
            list.entry(stage_id, u16::from(geo_id), i32::from(state));
        }
    }

    for &cmd in horror_model_states {
        list.entry(stage_id, u16::from(cmd.model_id), i32::from(cmd.state));
    }

    let filter: MapPartVisibilityFilter = list.exec();
    if filter.masks().is_empty() {
        None
    } else {
        Some(filter)
    }
}

/// Evaluates unified per-frame stage runtime hooks (`stageparts_tick`, `act1` `door_overrides`,
/// `horror_triggers` `model_states` + `collision_commands`, `StageModelManager::tick`, and
/// `DrawEnvData` Room 205 / `ru05` / `ru09` BG fake spotlights).
#[allow(clippy::too_many_arguments)]
pub fn tick_stage_runtime(
    sim: &mut SimulationCore,
    stage_parts: &mut StagePartsState,
    stage_models: &mut StageModelManager,
    stage_id: u16,
    numeric_room: u16,
    dt_sec: f32,
    enable_sh2ee_fixes: bool,
    horror_model_states: &[ModelStateCommand],
    horror_collision_commands: &[CollisionWallCommand],
    effects: &mut CampaignEffects,
) {
    // 1. Apply dynamic collision wall/floor commands (`clChangeActWall` / `clChangeActFloor`).
    apply_collision_wall_commands(horror_collision_commands, &mut sim.collision);

    // 2. Build unified `MapPartVisibilityFilter`:
    //    a) `stageparts_tick` (all stages: Town traffic lights + story/puzzle switches),
    //    b) Act 1 `EvAllTimeFunc` `door_overrides` (non-mutating snapshot),
    //    c) `horror_triggers` `ModelStateCommand` entries (`EvDispControlModelEntry` `0x004a2f10`).
    effects.map_visibility_filter = evaluate_map_visibility_filter(
        sim,
        stage_parts,
        stage_id,
        numeric_room,
        0,
        dt_sec,
        enable_sh2ee_fixes,
        horror_model_states,
    );

    // 3. Tick animated stage-placed `.mdl` props (`stagemdl.c`).
    let mdl_out = stage_models.tick(&StageModelTickInput {
        stage_id,
        dt_secs: dt_sec,
        flags: &sim.scenario.flags,
        enable_sh2ee_fixes,
        sixty_fps_mode: true,
    });
    effects.active_stage_models = mdl_out.instances;
    for cue in mdl_out.audio_cues {
        effects.stage_positional_sounds.push(StagePositionalSound {
            se_id: u32::from(cue.sound_id),
            pos: None,
            volume: cue.volume,
            flags: 0,
        });
    }

    // 4. Evaluate dynamic `DrawEnvData` BG fake spotlight (Room 205 `ap30` glowing dress beam
    //    `0x0059bae0` + permanent `ru05`/`ru09` spotlights `0x0047c910`).
    effects.room_fake_spot = evaluate_room_fake_spot(
        stage_id,
        &sim.scenario.current_room,
        numeric_room,
        sim.scenario.has_flashlight(),
    );
}

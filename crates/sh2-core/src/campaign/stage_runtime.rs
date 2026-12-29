//! Unified per-frame stage runtime hooks (`stageparts.c`, `stagemdl.c`, `horror_triggers`,
//! `clChangeActWall`/`clChangeActFloor`, and dynamic `DrawEnvData` BG fake spotlights).
//!
//! Pure domain logic in `sh2-core` (`AGENTS.md` §1) — zero `wgpu`/`winit`/`kira` dependencies.
//! Every coordinate, flag index, and symbol offset is verified 1:1 against `SLUS_202.28` and
//! `sh2pc.exe` (`AGENTS.md` §3).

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

pub use super::dynamic_collision::{apply_collision_wall_commands, apply_stage_dynamic_collision};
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
    cutscene_frame: f32,
    dt_sec: f32,
    enable_sh2ee_fixes: bool,
    horror_model_states: &[ModelStateCommand],
) -> Option<MapPartVisibilityFilter> {
    let has_blue_gem = sim.scenario.inventory_mgr.has_item(ITEM_ID_BLUE_GEM);
    let pos = sim.scenario.player_position;
    let sp_out = stageparts_tick(
        stage_parts,
        &StagePartsContext {
            stage_id,
            room_id: numeric_room,
            player_y_mm: pos.y,
            player_pos_xz: [pos.x, pos.z],
            cutscene_id,
            cutscene_frame,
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
/// `horror_triggers` `model_states` + `collision_commands`, `apply_stage_dynamic_collision`,
/// `StageModelManager::tick`, and `DrawEnvData` Room 205 / `ru05` / `ru09` BG fake spotlights).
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
    let pos = sim.scenario.player_position;
    apply_stage_dynamic_collision(
        stage_id,
        numeric_room,
        [pos.x, pos.z],
        &sim.scenario.flags,
        &mut sim.collision,
    );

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
        0.0,
        dt_sec,
        enable_sh2ee_fixes,
        horror_model_states,
    );

    // 3. Tick animated stage-placed `.mdl` props (`stagemdl.c`).
    let camera_eye_mm = sim.active_camera_snapshot(1.0).eye.to_array();
    let mdl_out = stage_models.tick(&StageModelTickInput {
        stage_id,
        dt_secs: dt_sec,
        flags: &sim.scenario.flags,
        enable_sh2ee_fixes,
        sixty_fps_mode: true,
        room_id: Some(numeric_room),
        camera_pos_mm: Some(camera_eye_mm),
        player_pos_mm: Some(pos.to_array()),
        retract_doorway_piston: false,
    });
    effects.active_stage_models = mdl_out.instances;
    effects.room_translations = mdl_out.room_translations;
    for flag_bit in mdl_out.set_flags {
        sim.scenario.flags.set(flag_bit, true);
    }
    if let Some(allow) = mdl_out.set_can_quicksave {
        // Retail PC `DAT_0079b830` (`can_quicksave`), e.g. `FUN_00582d60` (`0x00583159`/`0x005831ba`).
        sim.scenario.can_quicksave = allow;
    }
    if let Some(shake_mode) = mdl_out.set_camera_shake_mode {
        // Retail PC `DAT_01f81210` (`FUN_0051d020`), e.g. `FUN_00582d60` (`0x0058328e`, `0x00582da9`, `0x00582dd6`).
        sim.camera_quake.set_mode(shake_mode);
    }
    sim.camera_quake.tick(dt_sec);
    if let Some(haptic) = mdl_out.haptic_rumble {
        // Retail PC `FUN_004f4dc0`, e.g. `FUN_00582d60` (`0x00582fd6`, `0x00583286`, `0x0058319b`).
        sim.input.trigger_haptics(haptic);
    }
    for cue in mdl_out.audio_cues {
        if cue.sound_id == crate::events::stagemdl::SE_LABYRINTH_ELEVATOR_LOOP {
            // `sh2pc.exe` `FUN_00582d60` (`0x00582f40`): `FUN_00515580(0x4654, 0, 0)` spawns
            // DirectSound 2D `0x4654` (`DAT_008a1ed8[356]`, `flags = 0`), reusing
            // `adxt_looping_se_starts` to bypass `Se2dManager` duck-fade & slew limiting.
            effects
                .adxt_looping_se_starts
                .push((u32::from(cue.sound_id), cue.volume));
        } else {
            effects.stage_positional_sounds.push(StagePositionalSound {
                se_id: u32::from(cue.sound_id),
                pos: None,
                volume: cue.volume,
                flags: 0,
            });
        }
    }
    for (se_id, volume) in mdl_out.audio_volume_updates {
        if se_id == crate::events::stagemdl::SE_LABYRINTH_ELEVATOR_LOOP {
            // `sh2pc.exe` `FUN_00582d60` (`0x00582f67` `push 0x4654` / `0x00582f6c` `call FUN_005169f0`):
            // modulates DirectSound 2D `0x4654` (`DAT_008a1ed8[356]`, `flags = 0`), reusing
            // `adxt_looping_se_volumes` to bypass `Se2dManager`.
            effects
                .adxt_looping_se_volumes
                .push((u32::from(se_id), volume));
        } else {
            effects.looping_se_volumes.push((u32::from(se_id), volume));
        }
    }
    for se_id in mdl_out.stop_sound_ids {
        effects.stop_sound_effects.push(u32::from(se_id));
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::stagemdl::{FLAG_LABYRINTH_ELEVATOR_CLOSE, SE_LABYRINTH_ELEVATOR_LOOP};

    #[test]
    fn sh2_452_labyrinth_elevator_loop_routes_directly_via_adxt_bypassing_se2d_manager() {
        let mut sim = SimulationCore::default();
        sim.scenario.flags.set(FLAG_LABYRINTH_ELEVATOR_CLOSE, true);
        let mut parts = StagePartsState::default();
        let mut models = StageModelManager::new();
        let mut effects = CampaignEffects::default();

        tick_stage_runtime(
            &mut sim,
            &mut parts,
            &mut models,
            34,
            66,
            1.0 / 60.0,
            false,
            &[],
            &[],
            &mut effects,
        );

        let loop_id = u32::from(SE_LABYRINTH_ELEVATOR_LOOP);
        assert_eq!(effects.adxt_looping_se_starts, vec![(loop_id, 0.0)]);
        assert!(
            effects
                .adxt_looping_se_volumes
                .iter()
                .any(|&(id, _)| id == loop_id),
            "0x4654 volume fade must route through adxt_looping_se_volumes"
        );
        assert!(
            !effects
                .stage_positional_sounds
                .iter()
                .any(|ps| ps.se_id == loop_id),
            "0x4654 must not route through Se2dManager stage_positional_sounds"
        );
        assert!(
            !effects
                .looping_se_volumes
                .iter()
                .any(|&(id, _)| id == loop_id),
            "0x4654 must not route through Se2dManager looping_se_volumes"
        );
    }
}

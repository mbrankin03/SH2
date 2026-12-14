//! Paper Map (`ChizuMain` `0x001c6b90` / `sh2pc.exe` `FUN_0049e2e0` `0x0049e2e0` & `FUN_0049e060`)
//! open, room-darkness gating, and close-phase restoration helpers.

use crate::menu_events::emit_menu_sound;
use crate::state::AppState;
use sh2_ui::map::{
    chizu_can_read_map, chizu_current_position_check, chizu_possession_check, chizu_select,
    stage_to_default_room_id, MapReadCheck, CHIZU_PAPER_SE_ID,
};
use sh2_ui::menu::MenuSoundCue;

use super::assets::ensure_map_sheet_loaded;

/// Emits `SeCall(1.0, 0x2b17)` paper rustle SFX (`ChizuMain` `0x001c6e8c` / `sh2pc.exe` `0x0049e560`).
pub(super) fn play_map_paper_sfx(state: &mut AppState) {
    if let (Some(ref mut eng), Some(ref bank)) = (&mut state.audio_engine, &state.audio_bank) {
        let _ = bank.play_se_id(eng, CHIZU_PAPER_SE_ID, 1.0);
    }
}

/// Resolves the live retail `RoomName` ID (`sh2pc.exe` `FUN_00494d70`) from `(stage_id, player_pos)`,
/// falling back to `stage_to_default_room_id` only when the spatial lookup returns `0` (`SH2-258`).
#[must_use]
pub(crate) fn resolve_live_map_room_id(stage_id: u16, pos: [f32; 3], active_maria: bool) -> usize {
    let live = sh2_core::campaign::room_name::room_name_for_stage_pos(stage_id, pos);
    if live != 0 {
        usize::from(live)
    } else {
        stage_to_default_room_id(stage_id, active_maria)
    }
}

/// Returns `true` when the player's current room is too dark to read the map (`SLUS_202.28`
/// `EventMain` `0x001a7810:272-274` & `sh2pc.exe` `cur_step` `0x00473fc0` `sh2pc_00470000.c:3516-3534`).
pub(crate) fn is_map_too_dark_at_player(state: &AppState) -> bool {
    if state.active_maria {
        return false;
    }
    let pos = state.sim_core.scenario.player_position;
    let room_id = resolve_live_map_room_id(
        state.sim_core.scenario.current_stage,
        [pos.x, pos.y, pos.z],
        state.active_maria,
    );
    let (_, is_dark_room) = sh2_core::lighting::resolve_room_night_or_day(
        state.sim_core.scenario.current_stage,
        &state.sim_core.scenario.current_room,
        state.sim_core.scenario.is_current_stage_dark(),
    );
    let flashlight_active = state.sim_core.scenario.is_flashlight_active();
    let chara_bright = sh2_core::lighting::is_position_lit_by_room_lights(
        &state.sim_core.scenario.current_room,
        state.sim_core.scenario.is_current_stage_dark(),
        pos,
        state.sim_core.scenario.has_flashlight(),
    );
    let has_light_for_map = flashlight_active || chara_bright || room_id == 0xaa;
    is_dark_room && !has_light_for_map
}

/// Resolves localized `data/etc/message/common_msg_<lang>.mes[msg_id]` text for map errors
/// (`msg_id = 2` TooDark, `msg_id = 3` NoMapOwned), falling back to `fallback`.
fn resolve_common_map_message(state: &AppState, msg_id: usize, fallback: &str) -> String {
    let prefer_sh2ee = state
        .menu_ctrl
        .options_menu
        .draft_config
        .video
        .texture_quality
        != sh2_core::config::WorldTextureQuality::OriginalPs2;
    let language = state.menu_ctrl.committed_config().game.language;
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let fallback_root =
        std::path::PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    let roots = [resolver.game_root.as_path(), fallback_root.as_path()];
    sh2_assets::formats::mes::load_localized_mes_table(
        &roots,
        "etc/message/common_msg_e.mes",
        language.code(),
        prefer_sh2ee,
    )
    .and_then(|table| table.get_text(msg_id).map(|s| s.trim().to_owned()))
    .filter(|s| !s.is_empty())
    .unwrap_or_else(|| fallback.to_owned())
}

/// Opens the Fullscreen Paper Map directly (`M` / gamepad `Triangle`) using `ChizuSelect`
/// (`0x001c7040` / `sh2pc.exe` `0x0049ac70`) if owned and lit.
pub(crate) fn open_map_direct(state: &mut AppState, from_inventory: bool) {
    let pos = state.sim_core.scenario.player_position;
    let room_id = resolve_live_map_room_id(
        state.sim_core.scenario.current_stage,
        [pos.x, pos.y, pos.z],
        state.active_maria,
    );
    let selected_map_id = chizu_select(
        room_id,
        [pos.x, pos.y, pos.z],
        &state.sim_core.scenario.flags,
    );
    let too_dark = is_map_too_dark_at_player(state);
    let is_dark_room = too_dark;
    let has_light_for_map = !too_dark;

    let owns_area_map = selected_map_id != 0
        && chizu_possession_check(selected_map_id, &state.sim_core.scenario.flags);
    let town_fallback_id = if state.sim_core.scenario.flags.get(24) {
        // `sh2pc.exe` `FUN_0049e2e0` (`0x0049e2e0`, `sh2pc_00490000.c:8641`):
        // `DAT_0094d92c = (uint)(DAT_01dbc00c == 1) * 2 + 1` (Map 1 James / Map 3 Maria).
        Some(if state.active_maria { 3 } else { 1 })
    } else {
        None
    };
    let target_map_id = if owns_area_map {
        selected_map_id
    } else if let Some(fb) = town_fallback_id {
        fb
    } else if selected_map_id != 0 {
        selected_map_id
    } else if state.active_maria {
        36
    } else {
        1
    };

    let in_campaign = matches!(
        state.active_launch_target,
        sh2_ui::menu::LaunchTarget::Campaign { .. }
    );
    match chizu_can_read_map(
        target_map_id,
        &state.sim_core.scenario.flags,
        is_dark_room,
        has_light_for_map,
    ) {
        MapReadCheck::Allowed if owns_area_map || !in_campaign => open_map_sheet(
            state,
            target_map_id,
            selected_map_id,
            room_id,
            from_inventory,
        ),
        MapReadCheck::Allowed => {
            // `SLUS_202.28` `ChizuMain` `case 3..4 -> case 5` (`0x001c6b90:66-90`) &
            // `sh2pc.exe` `FUN_0049e2e0` (`0x0049e2e0:8622-8645`): when area map is unowned but
            // Town Overall (flag 24) is owned, display `common_msg_<lang>.mes[3]` first and open
            // Town Overall (`1` James / `3` Maria) upon dismiss.
            let msg = resolve_common_map_message(state, 3, "I don't have a map of this area.");
            state.clear_held_gameplay_keys();
            state.ingame_menus.held_map_pan = [false; 4];
            if from_inventory {
                state.ingame_menus.inventory.close();
            }
            state
                .ingame_menus
                .map_viewer
                .open_no_map_message_with_fallback(
                    msg,
                    from_inventory,
                    town_fallback_id,
                    selected_map_id,
                    state.active_maria,
                );
        }
        MapReadCheck::TooDark => {
            if from_inventory {
                // Retail PC `sh2pc.exe` `cur_step` `case 4` (`0x00473fc0`,
                // `sh2pc_00470000.c:3516-3534`) + `font_print` (`0x00472a20`,
                // `sh2pc_00470000.c:2242-2246`): emit Cancel SFX `0x2713` and show
                // `common_msg_<lang>.mes[2]` (`"It's too dark to read the map."`) at
                // `(0x2d = 45, 0x154 = 340)` in white `kage_font` while cursor stays on `Map`.
                emit_menu_sound(state, MenuSoundCue::Cancel, "Map");
                let msg = resolve_common_map_message(state, 2, "It's too dark to read the map.");
                state.ingame_menus.inventory.show_map_too_dark_message(msg);
            } else {
                // `SLUS_202.28` `EventExecChizuFail` (`0x001aae40`, `Event/event.c:1702-1725`) /
                // `sh2pc.exe` `FUN_0048c420` (`0x0048c420`): displays `common_msg_e.mes` index 2
                // (`"It's too dark to read the map."`), locks James until dismissed, and emits
                // NO Cancel SFX.
                let prefer_sh2ee = state
                    .menu_ctrl
                    .options_menu
                    .draft_config
                    .video
                    .texture_quality
                    != sh2_core::config::WorldTextureQuality::OriginalPs2;
                let language = state.menu_ctrl.committed_config().game.language;
                state.clear_held_gameplay_keys();
                state.campaign_messages.show_common_message(
                    state.sim_core.scenario.current_stage,
                    prefer_sh2ee,
                    language,
                    2,
                    "It's too dark to read the map.",
                );
                if let Some(ref mut orch) = state.campaign_orchestrator {
                    restore_gameplay_phase_on_map_reject(orch);
                }
            }
            tracing::info!("Map blocked (EventExecChizuFail): too dark without flashlight.");
        }
        MapReadCheck::NoMapOwned => {
            if !matches!(
                state.active_launch_target,
                sh2_ui::menu::LaunchTarget::Campaign { .. }
            ) {
                open_map_sheet(
                    state,
                    target_map_id,
                    selected_map_id,
                    room_id,
                    from_inventory,
                );
            } else {
                // `SLUS_202.28` `ChizuMain` `case 3..4` (`0x001c6b90`, `Event/chizu.c:66-94`) &
                // `sh2pc.exe` `FUN_0049e2e0` (`0x0049e2e0`, `sh2pc_00490000.c:8617-8645`):
                // solid black screen with centered `common_msg_<lang>.mes[3]`
                // (`"I don't have a map of this area."`) until Confirm/Cancel, then return to
                // Inventory (if `from_inventory`) or Gameplay. No Cancel SFX on entry.
                let msg = resolve_common_map_message(state, 3, "I don't have a map of this area.");
                state.clear_held_gameplay_keys();
                state.ingame_menus.held_map_pan = [false; 4];
                if from_inventory {
                    state.ingame_menus.inventory.close();
                }
                state
                    .ingame_menus
                    .map_viewer
                    .open_no_map_message(msg, from_inventory);
            }
        }
    }
}

/// Opens a specific Area Map sheet requested by a stage program (`sh2pc.exe` `FUN_0049c580`
/// `0x0049c580` + `FUN_0049e060` `0x0049e060`, e.g., Stage 2 `ev_prog[4]` `0x005a1830` opening
/// South Vale East `map_id = 2` for Neely's Bar POI marking).
pub(crate) fn open_map_by_id(state: &mut AppState, map_id: u8, play_sfx: bool) {
    let pos = state.sim_core.scenario.player_position;
    let room_id = resolve_live_map_room_id(
        state.sim_core.scenario.current_stage,
        [pos.x, pos.y, pos.z],
        state.active_maria,
    );
    open_map_sheet_with_sfx(state, map_id, map_id, room_id, false, play_sfx);
}

fn open_map_sheet(
    state: &mut AppState,
    map_id: u8,
    selected_map_id: u8,
    room_id: usize,
    from_inventory: bool,
) {
    open_map_sheet_with_sfx(
        state,
        map_id,
        selected_map_id,
        room_id,
        from_inventory,
        true,
    );
}

fn open_map_sheet_with_sfx(
    state: &mut AppState,
    map_id: u8,
    selected_map_id: u8,
    room_id: usize,
    from_inventory: bool,
    play_sfx: bool,
) {
    state.clear_held_gameplay_keys();
    state.ingame_menus.held_map_pan = [false; 4];
    state.ingame_menus.inventory.close();
    let pos = state.sim_core.scenario.player_position;
    let player_ps2 = chizu_current_position_check(
        room_id,
        map_id,
        [pos.x, pos.y, pos.z],
        &state.sim_core.scenario.flags,
    );
    state.ingame_menus.map_viewer.open_at_player(
        map_id,
        selected_map_id,
        Some(player_ps2),
        state.active_maria,
        from_inventory,
    );
    state.ingame_menus.map_viewer.start_fade_in();
    ensure_map_sheet_loaded(state, map_id);
    if play_sfx {
        play_map_paper_sfx(state);
    }
}

/// Restores [`CampaignPhase::ActiveGameplay`] when a direct Paper Map open request is rejected
/// (`MapReadCheck::TooDark` / `MapReadCheck::NoMapOwned`), without starting a fade since no map
/// overlay was actually opened (`SLUS_202.28` `ChizuMain` `0x001c6b90` / `EventExecChizuFail`).
pub(crate) fn restore_gameplay_phase_on_map_reject(
    orch: &mut sh2_core::campaign::CampaignOrchestrator,
) {
    if matches!(
        orch.phase,
        sh2_core::campaign::CampaignPhase::OverlayMenu(sh2_core::campaign::OverlayMenuKind::Map)
    ) {
        orch.active_program_map_id = None;
        orch.phase = sh2_core::campaign::CampaignPhase::ActiveGameplay;
    }
}

/// Restores [`CampaignPhase::ActiveGameplay`] and starts the return-to-gameplay fade-in when
/// closing the Paper Map directly back to gameplay (not returning to Inventory), matching
/// `SLUS_202.28` `ChizuMain` `case 9` (`0x001c6b90`, `Event/chizu.c:150-161`) and retail
/// `sh2pc.exe` `FUN_0049e2e0` `case 10` (`0x0049e2e0`).
pub(crate) fn restore_gameplay_phase_on_map_close(
    orch: &mut sh2_core::campaign::CampaignOrchestrator,
) {
    if matches!(
        orch.phase,
        sh2_core::campaign::CampaignPhase::OverlayMenu(sh2_core::campaign::OverlayMenuKind::Map)
    ) {
        orch.active_program_map_id = None;
        orch.phase = sh2_core::campaign::CampaignPhase::ActiveGameplay;
    }
    // `gamemain.c:448` (`ScreenEffectFadeStart(0x3f99999a, 4)`): fade gameplay back in
    orch.fade.start_fade_in(
        sh2_core::campaign::PS2_DEFAULT_FADE_SPEED,
        orch.delayed_fade_in_fix,
    );
}

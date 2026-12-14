//! Thin runtime wiring for the 1:1 PS2 / SH2:EE Single-Screen In-Game Menus (`SH2-116`, `SH2-138`):
//! - Status & Inventory Screen (`sh2_ui::inventory`, `Item/otn_itemmain.c`)
//! - Fullscreen Paper Map (`sh2_ui::map`, `Event/chizu.c`)
//! - Collected Memo Reader (`sh2_ui::memo`, `Event/memo.c`)
//! - Inventory -> Options sub-menu transition
//!
//! Opening any of these overlays freezes 60 Hz world simulation while **preserving** ambient
//! room BGM playback (`PatchInventoryBGM.cpp` @ `0x005166e8`).

mod actions;
mod assets;
mod input;
mod render;
mod save_load;
#[cfg(test)]
mod tests;

pub(crate) use actions::{apply_inventory_action, build_player_snapshot};
pub(crate) use assets::{
    ensure_gameover_tex_loaded, ensure_item_atlas_loaded, ensure_red_cross_tex_loaded,
};
use assets::{ensure_map_sheet_loaded, ensure_memo_assets_loaded};
use input::key_to_nav;
pub(crate) use input::{
    handle_key_input, handle_mouse_click, handle_mouse_move, handle_mouse_right_click,
    handle_mouse_wheel,
};
pub(crate) use render::{render_overlay, render_save_load_overlay};
pub(crate) use save_load::{build_save_load_screen, open_save_load};

use crate::menu_events::emit_menu_sound;
use crate::state::AppState;
use sh2_assets::formats::mes::MessageTable;
use sh2_ui::inventory::{InventoryAction, InventoryPlayerSnapshot, InventoryScreen};
use sh2_ui::map::{
    chizu_can_read_map, chizu_current_position_check, chizu_possession_check, chizu_select,
    stage_to_default_room_id, MapReadCheck, PaperMapViewer, CHIZU_PAPER_SE_ID,
};
use sh2_ui::memo::{MemoReader, DEFAULT_MEMO_BACKDROP_TEX};
use sh2_ui::menu::MenuSoundCue;

/// Runtime state & lazy retail asset caches for single-screen Inventory, Paper Map & Memo Reader.
#[derive(Default)]
pub(crate) struct InGameMenuState {
    /// Status & Inventory screen (`otn_itemmain.c`).
    pub inventory: InventoryScreen,
    /// Fullscreen Paper Map viewer (`chizu.c`).
    pub map_viewer: PaperMapViewer,
    /// Collected Memo list & multi-page reader (`memo.c`).
    pub memo_reader: MemoReader,
    /// True when the Memo Reader was opened via the Inventory `MEMO` button (so closing it
    /// returns to Inventory rather than directly to [`CampaignPhase::ActiveGameplay`]).
    pub memo_opened_from_inventory: bool,
    /// Held directional keys `[Up, Down, Left, Right]` for continuous `307.2/384.0` px/s map panning.
    pub held_map_pan: [bool; 4],
    /// True when Options was opened via the Inventory `OPTION` corner button.
    pub options_from_inventory: bool,
    /// Options subscreen fade-in / fade-out scrim alpha (`1.0` = solid black, `0.0` = visible;
    /// `SLUS_202.28` `otn_option.c:2038, 2056` `ScreenEffectFadeStart(0x3f800000, 4/1)` = `1.0` s).
    pub options_fade_alpha: f32,
    /// True while Options opened from Inventory is fading to black before returning to Inventory.
    pub options_closing_to_inventory: bool,
    /// Language for which `memo_msg_<lang>.mes` was last attempted to load (`SH2-262`).
    pub(crate) memo_mes_lang: Option<sh2_core::config::GameLanguage>,
    /// Cached parsed `memo_msg_<lang>.mes` / `memo_x_msg_<lang>.mes` message table.
    pub(crate) memo_messages: Option<MessageTable>,
    /// Language for which `item_x_msg_<lang>.mes` was last attempted to load (`SH2-263`).
    pub(crate) item_mes_lang: Option<sh2_core::config::GameLanguage>,
    /// Cached parsed `item_x_msg_<lang>.mes` / `item_msg_<lang>.mes` message table (`SH2-263`).
    pub(crate) item_messages: Option<std::sync::Arc<MessageTable>>,
    /// Cached decoded map sheet `(map_id, width, height, rgba)`.
    pub(crate) cached_map_sheet: Option<(u8, usize, usize, Vec<u8>)>,
    /// Cached decoded map marker atlas `(map_id, width, height, rgba)`.
    pub(crate) cached_map_marks: Option<(u8, usize, usize, Vec<u8>)>,
    /// Cached decoded `pic/etc/carsol.tex` (`256x128` connect arrows + player heading arrow).
    pub(crate) cached_map_cursor: Option<(usize, usize, Vec<u8>)>,
    /// Cached decoded memo backdrop `(rel_path, width, height, rgba)`.
    pub(crate) cached_memo_backdrop: Option<(&'static str, usize, usize, Vec<u8>)>,
    /// GPU-cached memo backdrop `(rel_path, bind_group, uniform_buffer)` so `MemoSelect` scrolling,
    /// `MemoDisplay` dimming (`0x80 -> 0x40`), and `screen_fade_alpha` run at full GPU frame rate
    /// without per-frame CPU 4K resampling (`SH2-308`).
    pub(crate) cached_memo_backdrop_gpu:
        Option<(&'static str, std::sync::Arc<wgpu::BindGroup>, wgpu::Buffer)>,
    /// Cached decoded memo puzzle overlay layer `(rel_path, width, height, rgba)`.
    pub(crate) cached_memo_layer: Option<(&'static str, usize, usize, Vec<u8>)>,
    /// Whether `pic/etc/itemmenu2.tex` has been attempted to load from disk.
    pub(crate) item_atlas_loaded: bool,
    /// Cached decoded `itemmenu2.tex` (`4096x4096` SH2:EE HD or `1024x1024` PS2/PC) `(width, height, rgba)`.
    pub(crate) cached_item_atlas: Option<(usize, usize, Vec<u8>)>,
    /// Cached decoded close-up examine `.tex` `(item_id, coin_side, width, height, rgba)`.
    pub(crate) cached_examine_tex: Option<(u8, u8, usize, usize, Vec<u8>)>,
    /// Game Over screen state (`GameoverMain` `0x001c4c70`).
    pub gameover: sh2_ui::GameOverScreen,
    /// Low-Health Red Cross Icon state (`sh2pc.exe` `0x00476280`).
    pub red_cross: sh2_ui::RedCrossIconState,
    /// Save/Load screen state (`MC/mc_menu.c`).
    pub save_load: Option<sh2_ui::SaveLoadScreen>,
    pub(crate) gameover_tex_loaded: bool,
    pub(crate) cached_gameover_tex: Option<(usize, usize, Vec<u8>)>,
    pub(crate) red_cross_tex_loaded: bool,
    pub(crate) cached_red_cross_tex: Option<(usize, usize, Vec<u8>)>,
    pub(crate) savebg_tex_loaded: Option<sh2_core::scenario::ScenarioKind>,
    pub(crate) cached_savebg_tex: Option<(usize, usize, Vec<u8>)>,
    /// Cached parsed `etc/message/m_card_x_msg_<lang>.mes` strings keyed by
    /// `(enable_sh2ee_world_fixes, language)` (`SH2-262`).
    pub(crate) cached_mc_messages: Option<(bool, sh2_core::config::GameLanguage, Vec<String>)>,
    /// When `true`, `frame/present.rs` captures and downscales the unobstructed 3D gameplay frame
    /// into [`Self::cached_save_thumbnail`] for `enable_save_thumbnails` (`SH2-288`).
    pub(crate) pending_save_thumbnail_capture: bool,
    /// Latest downscaled `(width, height, rgba)` unobstructed gameplay thumbnail for save slots.
    pub(crate) cached_save_thumbnail: Option<(u16, u16, Vec<u8>)>,
}

impl InGameMenuState {
    /// Invalidates cached localized `.mes` tables (`memo` + `item` + `m_card`) so UI text reloads live
    /// when `GameOptions::language` changes in Options (`SH2-262`, `SH2-263`).
    pub(crate) fn invalidate_localized_messages(&mut self) {
        self.memo_mes_lang = None;
        self.memo_messages = None;
        self.item_mes_lang = None;
        self.item_messages = None;
        self.inventory.localized_messages = None;
        self.cached_mc_messages = None;
    }
    /// Returns `true` if Inventory, Paper Map, Memo Reader, Save/Load, or Inventory->Options is open.
    pub fn is_any_open(&self) -> bool {
        self.inventory.is_open
            || self.map_viewer.is_open
            || self.memo_reader.is_open
            || self.options_from_inventory
            || self.save_load.is_some()
    }

    /// Releases all cached decoded menu textures (including the 64 MiB SH2:EE `itemmenu2.tex`
    /// atlas and low-health red cross) so VRAM/RAM is reclaimed on room exit and live texture
    /// quality changes reload at the new tier (`SH2-294`).
    pub fn invalidate_texture_caches(&mut self) {
        self.cached_item_atlas = None;
        self.item_atlas_loaded = false;
        self.cached_red_cross_tex = None;
        self.red_cross_tex_loaded = false;
        self.cached_examine_tex = None;
        self.cached_gameover_tex = None;
        self.gameover_tex_loaded = false;
        self.cached_savebg_tex = None;
        self.savebg_tex_loaded = None;
        self.cached_map_sheet = None;
        self.cached_map_marks = None;
        self.cached_map_cursor = None;
        self.cached_memo_backdrop = None;
        self.cached_memo_backdrop_gpu = None;
        self.cached_memo_layer = None;
    }

    /// Closes all single-screen in-game menus cleanly (e.g. when returning to Main Menu)
    /// and releases transient decoded texture caches (`SH2-175`, `SH2-294`).
    pub fn close_all(&mut self) {
        self.inventory.close();
        self.map_viewer.close();
        self.memo_reader.close();
        self.memo_opened_from_inventory = false;
        self.held_map_pan = [false; 4];
        self.options_from_inventory = false;
        self.options_closing_to_inventory = false;
        self.options_fade_alpha = 0.0;
        self.save_load = None;
        self.invalidate_texture_caches();
    }

    /// Advances active menu animations (Health ECG sweep/pulse, carousel rotation, map zoom/pan/transcription, memo dim, save/load blink).
    ///
    /// Returns any deferred [`InventoryAction`] triggered when an Inventory fade-to-black transition
    /// finishes (`otn_itemmain.c` `item_fade_out` `0x001db0e0`).
    pub fn tick(
        &mut self,
        dt: f32,
        snapshot: &InventoryPlayerSnapshot,
    ) -> (Option<InventoryAction>, bool) {
        let deferred_action = if self.inventory.is_open {
            self.inventory.tick(dt, snapshot)
        } else {
            None
        };
        if self.map_viewer.is_open {
            let axis_x = (self.held_map_pan[3] as i32 - self.held_map_pan[2] as i32) as f32;
            let axis_y = (self.held_map_pan[1] as i32 - self.held_map_pan[0] as i32) as f32;
            if axis_x != 0.0 || axis_y != 0.0 {
                self.map_viewer.pan_continuous(axis_x, axis_y, dt);
            }
            self.map_viewer.tick(dt);
        }
        if self.memo_reader.is_open {
            self.memo_reader.tick(dt);
        }
        let mut return_to_inventory = false;
        if self.options_from_inventory {
            let dt_clamped = dt.clamp(0.0, 0.1);
            if self.options_closing_to_inventory {
                // `otn_option.c:2056` (`fade_out`): `1.0` s fade to black before returning to Inventory
                self.options_fade_alpha = (self.options_fade_alpha + dt_clamped).min(1.0);
                if self.options_fade_alpha >= 1.0 {
                    self.options_closing_to_inventory = false;
                    self.options_from_inventory = false;
                    return_to_inventory = true;
                }
            } else if self.options_fade_alpha > 0.0 {
                // `otn_option.c:2038` (`fade_in`): `1.0` s fade in from black
                self.options_fade_alpha = (self.options_fade_alpha - dt_clamped).max(0.0);
            }
        }
        if let Some(ref mut sl) = self.save_load {
            sl.tick(dt);
        }
        (deferred_action, return_to_inventory)
    }
}

/// Emits `SeCall(1.0, 0x2b17)` paper rustle SFX (`ChizuMain` `0x001c6e8c` / `sh2pc.exe` `0x0049e560`).
fn play_map_paper_sfx(state: &mut AppState) {
    if let (Some(ref mut eng), Some(ref bank)) = (&mut state.audio_engine, &state.audio_bank) {
        let _ = bank.play_se_id(eng, CHIZU_PAPER_SE_ID, 1.0);
    }
}

/// Opens the Status / Inventory screen (`Tab` / `I` / gamepad `Select`), freezing world simulation
/// while keeping room BGM active (`PatchInventoryBGM.cpp`).
pub(crate) fn open_inventory(state: &mut AppState) {
    state.clear_held_gameplay_keys();
    ensure_item_atlas_loaded(state);
    reopen_inventory(state);
    emit_menu_sound(state, MenuSoundCue::Confirm, "Inventory");
}

/// Re-opens the Inventory screen (on initial open or when returning from Map / Memo / Options)
/// and immediately synchronizes `inventory.map_too_dark` so an immediate `Map` confirm before the
/// first `render_overlay` frame never triggers a spurious fade-to-black (`SH2-308`).
pub(crate) fn reopen_inventory(state: &mut AppState) {
    state.ingame_menus.inventory.map_too_dark = is_map_too_dark_at_player(state);
    state
        .ingame_menus
        .inventory
        .open(&state.sim_core.scenario.inventory_mgr);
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

/// Restores [`CampaignPhase::ActiveGameplay`] and starts the return-to-gameplay fade-in when
/// closing a directly-opened Memo Reader (not returning to Inventory), mirroring
/// [`restore_gameplay_phase_on_map_close`] (`SLUS_202.28` `Event/memo.c` / `gamemain.c:448`).
pub(crate) fn restore_gameplay_phase_on_memo_close(
    orch: &mut sh2_core::campaign::CampaignOrchestrator,
) {
    if matches!(
        orch.phase,
        sh2_core::campaign::CampaignPhase::OverlayMenu(sh2_core::campaign::OverlayMenuKind::Memo)
    ) {
        orch.phase = sh2_core::campaign::CampaignPhase::ActiveGameplay;
    }
    // `gamemain.c:448` (`ScreenEffectFadeStart(0x3f99999a, 4)`): fade gameplay back in
    orch.fade.start_fade_in(
        sh2_core::campaign::PS2_DEFAULT_FADE_SPEED,
        orch.delayed_fade_in_fix,
    );
}

pub(crate) fn open_memo_reader(state: &mut AppState, from_inventory: bool) {
    state.ingame_menus.inventory.close();
    state.ingame_menus.memo_opened_from_inventory = from_inventory;
    ensure_memo_assets_loaded(state, DEFAULT_MEMO_BACKDROP_TEX, None);
    state
        .ingame_menus
        .memo_reader
        .open(&state.sim_core.scenario.flags);
    state.ingame_menus.memo_reader.start_fade_in();
    emit_menu_sound(state, MenuSoundCue::Confirm, "Memo");
}

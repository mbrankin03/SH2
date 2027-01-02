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
mod map_open;
mod render;
mod render_examine;
mod render_inventory;
mod render_map;
mod render_memo;
mod render_save_load;
mod save_load;
#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) use actions::inventory_action_secondary_sound;
#[cfg(feature = "dev-tools")]
pub(crate) use actions::trace_inventory_nav_sfx_dispatch;
pub(crate) use actions::{apply_inventory_action, build_player_snapshot};
use assets::ensure_memo_assets_loaded;
pub(crate) use assets::{
    ensure_carsol_tex_loaded, ensure_gameover_tex_loaded, ensure_item_atlas_loaded,
    ensure_red_cross_tex_loaded,
};
use input::key_to_nav;
pub(crate) use input::{
    handle_key_input, handle_key_input_with_repeat, handle_mouse_click, handle_mouse_move,
    handle_mouse_right_click, handle_mouse_wheel,
};
use map_open::play_map_paper_sfx;
#[cfg(test)]
pub(crate) use map_open::restore_gameplay_phase_on_map_reject;
pub(crate) use map_open::{
    is_map_too_dark_at_player, open_map_by_id, open_map_direct, resolve_live_map_room_id,
    restore_gameplay_phase_on_map_close,
};
pub(crate) use render::render_overlay;
pub(crate) use render_save_load::render_save_load_overlay;
pub(crate) use save_load::{build_save_load_screen, open_save_load};

use crate::menu_events::emit_menu_sound;
use crate::state::AppState;
use sh2_assets::formats::mes::MessageTable;
use sh2_ui::inventory::{InventoryAction, InventoryPlayerSnapshot, InventoryScreen};
use sh2_ui::map::PaperMapViewer;
use sh2_ui::memo::{MemoReader, DEFAULT_MEMO_BACKDROP_TEX};
use sh2_ui::menu::MenuSoundCue;

/// Pre-rasterized GPU strip tiles (`<= 4096` px tall each) for `MaryLetterScroll` /
/// `ScrollingStaffRoll` (`SH2-543`).
pub(crate) struct CreditsGpuStripCache {
    /// Cache identity `(phase_tag, entries_ptr_or_0, width, height, is_vector_font)`.
    pub key: (u8, usize, usize, usize, bool),
    /// Per-tile `(y_offset_px, height_px)` in strip pixel space.
    pub tile_bounds: Vec<(usize, usize)>,
    /// Uploaded GPU textures matching `tile_bounds`.
    pub tiles: Vec<sh2_renderer::Ui2dTexture>,
}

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
    /// GPU-cached map sheet texture keyed by `map_id` (`SH2-543`).
    pub(crate) cached_map_sheet_gpu: Option<(u8, sh2_renderer::Ui2dTexture)>,
    /// Cached decoded map marker atlas `(map_id, width, height, rgba)`.
    pub(crate) cached_map_marks: Option<(u8, usize, usize, Vec<u8>)>,
    /// GPU-cached map marker atlas texture keyed by `map_id` (`SH2-543`).
    pub(crate) cached_map_marks_gpu: Option<(u8, sh2_renderer::Ui2dTexture)>,
    /// Cached decoded `pic/etc/carsol.tex` (`256x128` connect arrows + player heading arrow).
    pub(crate) cached_map_cursor: Option<(usize, usize, Vec<u8>)>,
    /// GPU-cached `pic/etc/carsol.tex` texture (`SH2-543`).
    pub(crate) cached_map_cursor_gpu: Option<sh2_renderer::Ui2dTexture>,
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
    /// GPU-cached fullscreen examine backdrop `(item_id, coin_side, width, height, bind_group,
    /// uniform_buffer)` (`SH2-410`, `examine_main` `0x001d3a00`) so `p_letterm.tex` dimming
    /// (`128 -> 69`) and fade transitions run at full GPU frame rate without 4K CPU resampling.
    pub(crate) cached_examine_backdrop_gpu: Option<(
        u8,
        u8,
        usize,
        usize,
        std::sync::Arc<wgpu::BindGroup>,
        wgpu::Buffer,
    )>,
    /// Game Over screen state (`GameoverMain` `0x001c4c70`).
    pub gameover: sh2_ui::GameOverScreen,
    /// Low-Health Red Cross Icon state (`sh2pc.exe` `0x00476280`).
    pub red_cross: sh2_ui::RedCrossIconState,
    /// Save/Load screen state (`MC/mc_menu.c`).
    pub save_load: Option<sh2_ui::SaveLoadScreen>,
    pub(crate) gameover_tex_loaded: bool,
    pub(crate) cached_gameover_tex: Option<(usize, usize, Vec<u8>)>,
    /// GPU-cached `gameover1.tex` texture (`GameoverMain` `0x001c4c70`, `SH2-543`).
    pub(crate) cached_gameover_gpu: Option<sh2_renderer::Ui2dTexture>,
    /// GPU-cached active UFO ending `.tex` slide keyed by relative path (`SH2-543`).
    pub(crate) cached_credits_ufo_gpu: Option<(String, sh2_renderer::Ui2dTexture)>,
    /// GPU-cached pre-rasterized `MaryLetterScroll` / `ScrollingStaffRoll` strip tiles (`SH2-543`).
    pub(crate) cached_credits_strip_gpu: Option<CreditsGpuStripCache>,
    pub(crate) red_cross_tex_loaded: bool,
    pub(crate) cached_red_cross_tex: Option<(usize, usize, Vec<u8>)>,
    pub(crate) savebg_tex_loaded: Option<sh2_core::scenario::ScenarioKind>,
    pub(crate) cached_savebg_tex: Option<(usize, usize, Vec<u8>)>,
    /// GPU-cached `savebg.tbn2` / `savebg2.tbn2` backdrop `(scenario, bind_group, uniform_buffer)`
    /// (`SH2-368`, `mcDrawBG` `0x00247310` / `sh2pc.exe` `FUN_0044b490`) so 4K Save/Load browsing
    /// runs at full swapchain FPS without per-frame 8.3M-pixel CPU background resampling.
    pub(crate) cached_savebg_gpu: Option<(
        sh2_core::scenario::ScenarioKind,
        std::sync::Arc<wgpu::BindGroup>,
        wgpu::Buffer,
    )>,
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

    /// Releases GPU backdrop bind groups created against [`crate::state::AppState::blitter`] so
    /// recreating `SurfaceBlitter` (e.g. HDR swapchain toggle or Android surface resume) cleanly
    /// re-uploads backdrops against the new bind group layout (`SH2-410`).
    pub(crate) fn invalidate_gpu_backdrops(&mut self) {
        self.cached_memo_backdrop_gpu = None;
        self.cached_savebg_gpu = None;
        self.cached_examine_backdrop_gpu = None;
        self.cached_map_sheet_gpu = None;
        self.cached_map_marks_gpu = None;
        self.cached_map_cursor_gpu = None;
        self.cached_gameover_gpu = None;
        self.cached_credits_ufo_gpu = None;
        self.cached_credits_strip_gpu = None;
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
        self.cached_memo_layer = None;
        self.invalidate_gpu_backdrops();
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
        sh2_ui::options::clear_hdr_wizard_caches();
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
                    sh2_ui::options::clear_hdr_wizard_caches();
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
    // `SLUS_202.28` `Item/otn_itemmain.c:529-533` + `Event/memo.c` `MemoInit` (`0x002305f0`):
    // Inventory already emitted the single Confirm cue when `from_inventory == true`; only emit
    // a Confirm cue here when opened directly outside Inventory (`SH2-372`).
    if from_inventory {
        if let Some(cue) =
            actions::inventory_action_secondary_sound(&sh2_ui::inventory::InventoryAction::OpenMemo)
        {
            emit_menu_sound(state, cue, "Memo");
        }
    } else {
        emit_menu_sound(state, sh2_ui::menu::MenuSoundCue::Confirm, "Memo");
    }
}

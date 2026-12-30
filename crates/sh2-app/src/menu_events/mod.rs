//! Menu navigation and pause screen input routing (config application lives in [`config_apply`]).

mod config_apply;
mod sync;

use winit::keyboard::KeyCode;

use crate::state::AppState;
use sh2_audio::{play_menu_sound, SoundCueKind};
use sh2_ui::menu::{MenuNavAction, MenuSoundCue, TitlePhase};
use sh2_ui::pause::PauseAction;

pub(crate) use config_apply::{
    apply_pending_audio_preview, apply_pending_engine_config, desired_frame_latency,
    select_present_mode, sync_audio_config,
};

/// Emits a menu navigation sound effect through the active `AudioEngine`.
pub(crate) fn emit_menu_sound(state: &mut AppState, sound: MenuSoundCue, log_prefix: &str) {
    if sound == MenuSoundCue::None {
        return;
    }
    tracing::info!("{} sound emitted: {:?}", log_prefix, sound);
    if let Some(ref mut engine) = state.audio_engine {
        let cue_kind = match sound {
            MenuSoundCue::CursorMove => Some(SoundCueKind::CursorMove),
            MenuSoundCue::Confirm => Some(SoundCueKind::Confirm),
            MenuSoundCue::Cancel => Some(SoundCueKind::Cancel),
            MenuSoundCue::GameStartTransition => Some(SoundCueKind::GameStartTransition),
            MenuSoundCue::None => None,
        };
        if let Some(kind) = cue_kind {
            let _ = play_menu_sound(engine, state.audio_bank.as_ref(), kind);
        }
    }
}

/// Handles keyboard input when the Title Screen / Main Menu is active (`!state.menu_ctrl.in_game_active`).
pub(crate) fn handle_title_menu_key_input(state: &mut AppState, key_code: KeyCode, pressed: bool) {
    let options_open = state.menu_ctrl.title_sm.phase == TitlePhase::OptionsMenu
        && state.menu_ctrl.options_menu.sub_screen == sh2_ui::OptionsSubScreen::None;
    if let Some(cue) = state.menu_ctrl.handle_options_extra_chord_key(
        key_code == KeyCode::KeyQ,
        key_code == KeyCode::KeyE,
        pressed,
        options_open,
    ) {
        emit_menu_sound(state, cue, "ExtraOptions");
        return;
    }

    if !pressed {
        return;
    }

    // Any key press cancels Title Screen attract-mode `open.bik` (`MoviePlayOPMovie` `0x00287910`)
    if state.menu_ctrl.title_sm.attract_movie_requested && state.fmv_session.is_some() {
        crate::rooms::fmv_player::stop_active_fmv_session(state);
        state.menu_ctrl.title_sm.attract_movie_requested = false;
        state.menu_ctrl.title_sm.phase = TitlePhase::TitleLogo;
        state.menu_ctrl.title_sm.start_fade_in();
        return;
    }

    // Confirm / Cancel smoothly fades out the currently playing FMV in Main Menu `CREDITS` (`SH2-256`)
    if state.menu_ctrl.title_sm.phase == TitlePhase::Credits
        && matches!(
            key_code,
            KeyCode::Escape | KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space
        )
        && matches!(
            state.menu_ctrl.title_sm.credits_sub_view,
            sh2_ui::menu::CreditsSubView::PlayingMovie { .. }
        )
    {
        if !state.menu_ctrl.title_sm.is_fading_out {
            crate::rooms::fmv_player::fade_out_fmv_audio(
                state,
                std::time::Duration::from_millis(450),
            );
            state.menu_ctrl.title_sm.pending_credits_movie = None;
            state.menu_ctrl.title_sm.start_fade_out_duration(0.45);
        }
        return;
    }

    // Intercept Confirm button if loading screen is active
    if state.menu_ctrl.title_sm.phase == TitlePhase::TransitionToGame
        && matches!(
            key_code,
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space
        )
    {
        if let Some(ref mut ls) = state.loading_screen {
            if ls.handle_confirm() {
                tracing::info!("Loading Screen: Player pressed continue.");
                if let Some(ref mut engine) = state.audio_engine {
                    let _ =
                        play_menu_sound(engine, state.audio_bank.as_ref(), SoundCueKind::Confirm);
                }
            }
            return;
        }
    }

    let sound = match key_code {
        KeyCode::KeyW | KeyCode::ArrowUp => state.menu_ctrl.handle_nav(MenuNavAction::Up),
        KeyCode::KeyS | KeyCode::ArrowDown => state.menu_ctrl.handle_nav(MenuNavAction::Down),
        KeyCode::KeyA | KeyCode::ArrowLeft => state.menu_ctrl.handle_nav(MenuNavAction::Left),
        KeyCode::KeyD | KeyCode::ArrowRight => state.menu_ctrl.handle_nav(MenuNavAction::Right),
        KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
            state.menu_ctrl.handle_nav(MenuNavAction::Confirm)
        }
        KeyCode::Escape | KeyCode::Backspace => state.menu_ctrl.handle_nav(MenuNavAction::Cancel),
        KeyCode::KeyQ => state.menu_ctrl.switch_options_tab(false),
        KeyCode::KeyE => state.menu_ctrl.switch_options_tab(true),
        KeyCode::PageUp | KeyCode::BracketLeft
            if state.menu_ctrl.title_sm.phase == TitlePhase::OptionsMenu
                && state.menu_ctrl.options_menu.active_tab == sh2_ui::OptionsTab::Mods =>
        {
            if state.menu_ctrl.options_menu.move_selected_mod(-1)
                == sh2_ui::OptionsSoundCue::ValueChange
            {
                MenuSoundCue::CursorMove
            } else {
                MenuSoundCue::None
            }
        }
        KeyCode::PageDown | KeyCode::BracketRight
            if state.menu_ctrl.title_sm.phase == TitlePhase::OptionsMenu
                && state.menu_ctrl.options_menu.active_tab == sh2_ui::OptionsTab::Mods =>
        {
            if state.menu_ctrl.options_menu.move_selected_mod(1)
                == sh2_ui::OptionsSoundCue::ValueChange
            {
                MenuSoundCue::CursorMove
            } else {
                MenuSoundCue::None
            }
        }
        _ => match state.menu_ctrl.title_sm.phase {
            TitlePhase::SplashIntro | TitlePhase::TitleLogo => {
                state.menu_ctrl.handle_nav(MenuNavAction::Confirm)
            }
            _ => MenuSoundCue::None,
        },
    };

    apply_pending_audio_preview(state);
    if let Some(cfg) = state.menu_ctrl.config_applied_pending.clone() {
        sync_audio_config(state, &cfg);
    }
    emit_menu_sound(state, sound, "Menu");
}

/// Handles keyboard input when the in-game Pause Menu is open (`state.menu_ctrl.pause_menu.is_open`).
pub(crate) fn handle_pause_menu_key_input(state: &mut AppState, key_code: KeyCode, pressed: bool) {
    let options_open = state.menu_ctrl.pause_menu.sub_phase == sh2_ui::PauseSubPhase::InOptionsMenu
        && state.menu_ctrl.options_menu.sub_screen == sh2_ui::OptionsSubScreen::None;
    if let Some(cue) = state.menu_ctrl.handle_options_extra_chord_key(
        key_code == KeyCode::KeyQ,
        key_code == KeyCode::KeyE,
        pressed,
        options_open,
    ) {
        emit_menu_sound(state, cue, "ExtraOptions");
        return;
    }

    if !pressed {
        return;
    }

    let (sound, action) = match key_code {
        KeyCode::KeyW | KeyCode::ArrowUp => state.menu_ctrl.handle_pause_nav(MenuNavAction::Up),
        KeyCode::KeyS | KeyCode::ArrowDown => state.menu_ctrl.handle_pause_nav(MenuNavAction::Down),
        KeyCode::KeyA | KeyCode::ArrowLeft => state.menu_ctrl.handle_pause_nav(MenuNavAction::Left),
        KeyCode::KeyD | KeyCode::ArrowRight => {
            state.menu_ctrl.handle_pause_nav(MenuNavAction::Right)
        }
        KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
            state.menu_ctrl.handle_pause_nav(MenuNavAction::Confirm)
        }
        KeyCode::Escape | KeyCode::Backspace => {
            state.menu_ctrl.handle_pause_nav(MenuNavAction::Cancel)
        }
        KeyCode::PageUp | KeyCode::BracketLeft
            if state.menu_ctrl.pause_menu.sub_phase == sh2_ui::PauseSubPhase::InOptionsMenu
                && state.menu_ctrl.options_menu.active_tab == sh2_ui::OptionsTab::Mods =>
        {
            let cue = if state.menu_ctrl.options_menu.move_selected_mod(-1)
                == sh2_ui::OptionsSoundCue::ValueChange
            {
                MenuSoundCue::CursorMove
            } else {
                MenuSoundCue::None
            };
            (cue, PauseAction::None)
        }
        KeyCode::PageDown | KeyCode::BracketRight
            if state.menu_ctrl.pause_menu.sub_phase == sh2_ui::PauseSubPhase::InOptionsMenu
                && state.menu_ctrl.options_menu.active_tab == sh2_ui::OptionsTab::Mods =>
        {
            let cue = if state.menu_ctrl.options_menu.move_selected_mod(1)
                == sh2_ui::OptionsSoundCue::ValueChange
            {
                MenuSoundCue::CursorMove
            } else {
                MenuSoundCue::None
            };
            (cue, PauseAction::None)
        }
        _ => (MenuSoundCue::None, PauseAction::None),
    };

    apply_pause_action(state, sound, action);
}

/// Handles left mouse click when the in-game Pause Menu (including Pause -> Options) is open.
pub(crate) fn handle_pause_menu_mouse_click(state: &mut AppState, mouse_x: f32, mouse_y: f32) {
    let vw = state.surface_config.width.max(1) as f32;
    let vh = state.surface_config.height.max(1) as f32;
    let (sound, action) = state
        .menu_ctrl
        .handle_pause_mouse_click(mouse_x, mouse_y, vw, vh);
    apply_pause_action(state, sound, action);
}

/// Handles right mouse click (Cancel / Back) when the in-game Pause Menu is open.
pub(crate) fn handle_pause_menu_right_click(state: &mut AppState) {
    let (sound, action) = state.menu_ctrl.handle_pause_nav(MenuNavAction::Cancel);
    apply_pause_action(state, sound, action);
}

fn apply_pause_action(state: &mut AppState, sound: MenuSoundCue, action: PauseAction) {
    apply_pending_audio_preview(state);
    if let Some(cfg) = state.menu_ctrl.config_applied_pending.clone() {
        sync_audio_config(state, &cfg);
    }
    emit_menu_sound(state, sound, "Pause menu");

    match action {
        PauseAction::Resume => {
            tracing::info!("Pause Menu: Resumed active gameplay.");
        }
        PauseAction::Save => {
            state.menu_ctrl.pause_menu.close();
            crate::ingame_menus::open_save_load(state, sh2_ui::SaveLoadMode::Save);
            state.menu_ctrl.revision = state.menu_ctrl.revision.wrapping_add(1);
            tracing::info!("Pause Menu: Opened multi-slot SaveLoadScreen (Save mode).");
        }
        PauseAction::Load => {
            state.menu_ctrl.pause_menu.close();
            crate::ingame_menus::open_save_load(state, sh2_ui::SaveLoadMode::Load);
            state.menu_ctrl.revision = state.menu_ctrl.revision.wrapping_add(1);
            tracing::info!("Pause Menu: Opened multi-slot SaveLoadScreen (Load mode).");
        }
        PauseAction::QuitToTitle => {
            state.exit_room_to_menu(TitlePhase::MainMenu);
            tracing::info!("Pause Menu: Exited to Main Menu.");
        }
        PauseAction::None | PauseAction::OpenOptions => {}
    }
}

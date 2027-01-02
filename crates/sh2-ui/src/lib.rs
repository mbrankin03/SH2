//! sh2-ui: Dual-screen companion UI, dynamic map (Maps 1-36), quick-slots, touch dev console.

pub mod atlas_font;
pub mod bug_reporter;
pub mod button_atlas;
pub mod credits;
pub mod credits_attribution;
pub mod dev_console;
pub mod ending_tracker;
pub mod fingerprint;
pub mod font;
pub mod gameover;
pub mod gpu_primitives;
pub mod inventory;
pub mod layout;
pub mod loading;
pub mod map;
pub mod memo;
pub mod menu;
pub mod mes;
pub mod options;
pub mod pause;
pub mod photo_mode;
pub mod playtest_overlay;
pub mod puzzle_hud;
pub mod quickslots;
pub mod results;
pub mod save_load;
pub mod subtitle;

pub use atlas_font::{AtlasFont, Sh2TextColor};
pub use bug_reporter::{
    draw_bug_reporter_modal, draw_bug_reporter_modal_with_thumbnail, draw_bug_reporter_toast,
    hit_test_bug_reporter_modal, modal_viewport_rect, window_to_modal_coords, BugReporterHitTarget,
    BUG_REPORTER_HEIGHT, BUG_REPORTER_WIDTH, BUG_TOAST_HEIGHT, BUG_TOAST_WIDTH,
};
pub use button_atlas::{AuthenticButtonSprite, ButtonSpriteSheet};
pub use credits::{
    CreditsSequencePhase, EndingCreditsSequence, CREDITS_BIK_DURATION_SECS, END_BIK_DURATION_SECS,
    END_DOG_BIK_DURATION_SECS, END_WISH_BIK_DURATION_SECS, IN_WATER_BEDSIDE_DURATION_SECS,
    IN_WATER_CLOSING_SCROLL_DURATION_SECS, WATER_BIK_DURATION_SECS,
};
pub use credits_attribution::{
    draw_attribution_credits_screen, ATTRIBUTION_CREDITS_SECTIONS, SH2EE_CREDITS_BIK_DURATION_SECS,
};
pub use dev_console::{
    dev_console_viewport_rect, draw_dev_console_gui, draw_dev_console_gui_with_qa,
    hit_test_dev_console, window_to_dev_console_coords, DevConsoleHitTarget, DEV_CONSOLE_HEIGHT,
    DEV_CONSOLE_QA_VISIBLE_ROWS, DEV_CONSOLE_VISIBLE_ROWS, DEV_CONSOLE_WIDTH,
};
pub use ending_tracker::{
    draw_ending_tracker, draw_ending_tracker_at, measure_ending_tracker, EndingTrackerRect,
    ENDING_TRACKER_MARGIN_PX,
};
pub use fingerprint::UiFingerprintHasher;
pub use font::TextRasterizer;
pub use gameover::{
    draw_gameover_screen, gameover_gpu_quads, GameOverPhase, GameOverScreen, GAMEOVER_TEX_PATH,
};
pub use gpu_primitives::{ui2d_line_segment_tris, Ui2dQuad, Ui2dTri};
pub use inventory::{
    draw_fullscreen_examine_foreground, draw_inventory_screen, draw_inventory_screen_with_fade,
    draw_inventory_screen_with_options, fullscreen_examine_backdrop_srgb_brightness,
    fullscreen_examine_backdrop_viewport, fullscreen_examine_fade_scrim_alpha,
    fullscreen_examine_foreground_fingerprint, inventory_dynamic_gpu_primitives,
    inventory_render_fingerprint, inventory_render_fingerprint_with_fade,
    inventory_render_fingerprint_with_options, CornerButton, HealthEcgState, HealthStatus,
    InventoryAction, InventoryFocus, InventoryGpuPrimitives, InventoryPlayerSnapshot,
    InventoryScreen, ItemCommand, RedCrossIconState, RED_CROSS_ICON_PATH,
};
pub use layout::{UiAnchor, UiAspectLayoutMode, UiViewport};
pub use loading::{
    resolve_loading_screen_presentation, FootstepPrint, FootstepSprite, FootstepSpriteTier,
    LoadingPathPattern, LoadingScreen, LoadingScreenMode,
};
pub use map::{
    active_markers_for_map, build_paper_map_gpu_draw_list, chizu_can_read_map, chizu_connect_check,
    chizu_connect_neighbor, chizu_current_position_check, chizu_marker_layers,
    chizu_possession_check, chizu_select, chizu_world_to_sheet_norm, draw_no_map_message,
    draw_paper_map, map_spec, paper_map_render_fingerprint, stage_to_default_room_id,
    ChizuDecodedMarker, ChizuPackedMarker, MapCanvasClipper, MapDescriptor, MapDirection,
    MapPlayerMarker, MapReadCheck, MapSheetSpec, MapTranscriptionPhase, MapZoomStep,
    PaperMapAction, PaperMapGpuDrawList, PaperMapPlayerState, PaperMapTextures, PaperMapViewer,
    CHIZU_CURSOR_TEX_PATH, CHIZU_PAPER_SE_ID,
};
pub use memo::{
    collected_memos, draw_memo_reader, draw_memo_reader_foreground, memo_command_check,
    memo_foreground_render_fingerprint, memo_render_fingerprint, resolve_memo_textures, MemoAction,
    MemoDisplayMode, MemoEntry, MemoPhase, MemoReader, MemoRenderContext, MemoRenderTextures,
};
pub use menu::{
    draw_difficulty_selection, draw_scenario_selection, draw_test_rooms_screen, draw_title_screen,
    resolve_effective_riddle, BootLogoKind, BootLogoStage, BootProfile, BootSequenceState,
    LaunchTarget, MainMenuOption, MenuNavAction, MenuSoundCue, SaveAvailability, TitlePhase,
    TitleStateMachine,
};
pub use mes::{
    font_set_color, yes_no_bar_alpha_gs, MesAlign, MesDrawCmd, MesFontType, MesInterpreter,
    MesLayoutResult, MesWaitMode, FONT_COLOR_PALETTE_PS2, YES_NO_BAR_RGB, YES_NO_NO_CENTER_X,
    YES_NO_YES_CENTER_X,
};
pub use options::{
    draw_options_screen, draw_options_screen_with_options, draw_options_screen_without_arrows,
    options_pulsing_arrows, options_render_fingerprint, options_static_render_fingerprint,
    ModUiEntry, OptionsMenu, OptionsPulsingArrow, OptionsRenderOptions, OptionsSoundCue,
    OptionsSubScreen, OptionsTab,
};
pub use pause::{
    draw_pause_screen, pause_render_fingerprint, PauseAction, PauseMenu, PauseMenuOption,
    PauseSubPhase,
};
pub use photo_mode::{draw_photo_mode_overlay, draw_safe_frame_guides};
pub use playtest_overlay::{
    draw_playtest_overlay, draw_playtest_overlay_at, measure_playtest_overlay, PlaytestOverlayRect,
    PLAYTEST_OVERLAY_MARGIN_PX,
};
pub use puzzle_hud::{
    draw_elevator_panel_hud, draw_puzzle_hud, gs_tint_to_rgba, CutawayCursorRect, CARSOL_TEX_PATH,
};
pub use results::{draw_results_screen, results_render_fingerprint, ResultsRowData, ResultsScreen};
pub use save_load::{
    draw_save_load_screen, SaveAddInfoMode, SaveLoadAction, SaveLoadConfig, SaveLoadMode,
    SaveLoadScreen, SaveLoadStep, YesNoChoice, SAVEBG2_TBN2_PATH, SAVEBG_TBN2_PATH,
};
pub use subtitle::{
    compute_ps2_subtitle_layout, draw_subtitle, draw_subtitle_ps2, ps2_subtitle_top_y_480,
    Ps2SubtitleLayout, PS2_SUBTITLE_COLOR_WHITE,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActivePanel {
    #[default]
    Map,
    Memos,
    QuickSlots,
    DevConsole,
}

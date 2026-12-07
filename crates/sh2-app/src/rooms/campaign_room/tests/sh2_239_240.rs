//! Tests for `SH2-239` & `SH2-240` campaign UI/app integration:
//! - `EventExecChizuFail` (`SLUS_202.28` `0x001aae40` / `sh2pc.exe` `0x0048c420`) on-screen
//!   message via `CampaignMessageState` and dismiss lifecycle
//! - Map readability in lit `ap22` vs dark `ap30` without flashlight
//! - `AppMenuController` difficulty sync from `AppConfig`

use glam::Vec3;
use sh2_core::config::{ActionDifficulty, AppConfig, GameLanguage, RiddleDifficulty};
use sh2_core::events::EventFlags;
use sh2_core::lighting::{
    is_position_lit_by_room_lights, lookup_draw_env, resolve_room_night_or_day,
};
use sh2_ui::{chizu_can_read_map, MapReadCheck};

use crate::rooms::campaign_room::messages::{
    CampaignMessageSource, CampaignMessageState, MessageInputOutcome,
};
use sh2_app::AppMenuController;

#[test]
fn event_exec_chizu_fail_displays_common_msg_2_and_dismisses_cleanly() {
    let mut msgs = CampaignMessageState::default();
    assert!(!msgs.has_standalone_active());

    msgs.show_common_message(
        12,
        false,
        GameLanguage::English,
        2,
        "It's too dark to read the map.",
    );
    assert!(msgs.has_standalone_active());
    let active = msgs.active().expect("active EventExecChizuFail message");
    assert_eq!(active.source, CampaignMessageSource::Common);
    assert_eq!(active.msg_id, 2);
    assert!(!active.driven_by_program);

    let text = msgs.active_page_text().expect("visible message text");
    assert!(
        text.contains("too dark to read the map"),
        "expected retail common_msg_e.mes[2] text, got: {text:?}"
    );

    assert_eq!(msgs.handle_dismiss_input(), MessageInputOutcome::Dismissed);
    assert!(!msgs.has_standalone_active());
    assert!(msgs.active_page_text().is_none());

    // Live language cache invalidation + non-English standalone common message (`SH2-262`).
    msgs.invalidate_language_caches();
    msgs.show_common_message(
        12,
        false,
        GameLanguage::French,
        2,
        "It's too dark to read the map.",
    );
    let fr_text = msgs.active_page_text().expect("visible FR message text");
    if sh2_assets::AssetPathResolver::resolve()
        .data_dir
        .join("etc/message/common_msg_f.mes")
        .is_file()
    {
        assert!(
            !fr_text.contains("too dark to read the map"),
            "expected French common_msg_f.mes[2] after invalidate_language_caches(), got: {fr_text:?}"
        );
    } else {
        assert_eq!(fr_text, "It's too dark to read the map.");
    }
}

#[test]
fn map_readability_allows_lit_ap22_and_blocks_dark_ap30_without_flashlight() {
    let mut flags = EventFlags::new();
    flags.set(25, true); // Own Wood Side Apartments Map (map_ids 4..=6)

    // `ap22` (lit 1F lobby): bright without flashlight -> MapReadCheck::Allowed.
    let ap22 = lookup_draw_env("AP", 22).expect("AP_DrawEnvData[1]");
    let lobby_pos = Vec3::from_array(ap22.point_lights[0].position);
    let (_, ap22_dark) = resolve_room_night_or_day(12, "ap22", true);
    let ap22_bright = is_position_lit_by_room_lights("ap22", true, lobby_pos, false);
    assert!(ap22_dark);
    assert!(ap22_bright);
    assert_eq!(
        chizu_can_read_map(4, &flags, ap22_dark, ap22_bright),
        MapReadCheck::Allowed
    );

    // `ap30` (dark Room 205 outside mannequin beam): dark without flashlight -> TooDark.
    let dark_pos = Vec3::new(-20_000.0, -720.0, 18_500.0);
    let (_, ap30_dark) = resolve_room_night_or_day(7, "ap30", true);
    let ap30_bright = is_position_lit_by_room_lights("ap30", true, dark_pos, false);
    assert!(ap30_dark);
    assert!(!ap30_bright);
    assert_eq!(
        chizu_can_read_map(4, &flags, ap30_dark, ap30_bright),
        MapReadCheck::TooDark
    );
    // Turning flashlight ON makes `ap30` readable.
    assert_eq!(
        chizu_can_read_map(4, &flags, ap30_dark, true),
        MapReadCheck::Allowed
    );
}

#[test]
fn app_menu_controller_syncs_initial_difficulty_from_config() {
    let tmp = std::env::temp_dir().join(format!("sh2_240_diff_sync_{}.json", std::process::id()));
    let mut cfg = AppConfig::default();
    cfg.game.action_difficulty = ActionDifficulty::Beginner;
    cfg.game.riddle_difficulty = RiddleDifficulty::Hard;
    cfg.save_to_file(&tmp).expect("save temp config");

    let ctrl = AppMenuController::new(&tmp);
    assert_eq!(ctrl.title_sm.action_difficulty, ActionDifficulty::Beginner);
    assert_eq!(ctrl.title_sm.riddle_difficulty, RiddleDifficulty::Hard);
    assert_eq!(
        ctrl.options_menu.draft_config.game.action_difficulty,
        ActionDifficulty::Beginner
    );
    assert_eq!(
        ctrl.options_menu.draft_config.game.riddle_difficulty,
        RiddleDifficulty::Hard
    );

    let _ = std::fs::remove_file(&tmp);
}

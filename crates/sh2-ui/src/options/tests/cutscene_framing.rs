use super::*;
use sh2_assets::formats::demo::{CutsceneBorderMode, CutsceneWidescreenMode};

#[test]
fn video_tab_cutscene_framing_and_letterbox_defaults_and_toggling() {
    let mut menu = OptionsMenu::new(AppConfig::default());
    menu.navigate_vertical(1); // Advanced Options
    assert!(menu.enter_submenu());
    assert_eq!(menu.active_tab, OptionsTab::Video);

    // Defaults strictly to 4:3 Vanilla PS2.
    assert_eq!(
        menu.draft_config.video.cutscene_widescreen_mode,
        CutsceneWidescreenMode::Pillarbox4x3
    );
    assert_eq!(
        menu.draft_config.video.cutscene_border_mode,
        CutsceneBorderMode::Enabled
    );

    // Index 35: Cutscene Framing (with SH2:EE installed, cycles Pillarbox4x3 -> Sh2eeZoom16x9 -> UltrawideHorPlusSmartCull).
    menu.sh2ee_installed = true;
    menu.selected_index = 35;
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.cutscene_widescreen_mode,
        CutsceneWidescreenMode::Sh2eeZoom16x9
    );
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.cutscene_widescreen_mode,
        CutsceneWidescreenMode::UltrawideHorPlusSmartCull
    );
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.cutscene_widescreen_mode,
        CutsceneWidescreenMode::Pillarbox4x3
    );

    // Without SH2:EE installed, skips Sh2eeZoom16x9 cleanly.
    menu.sh2ee_installed = false;
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.cutscene_widescreen_mode,
        CutsceneWidescreenMode::UltrawideHorPlusSmartCull
    );

    // Index 36: Cutscene Letterbox cycles Enabled -> Auto -> Disabled -> Enabled.
    menu.selected_index = 36;
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.cutscene_border_mode,
        CutsceneBorderMode::Auto
    );
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.cutscene_border_mode,
        CutsceneBorderMode::Disabled
    );
    menu.adjust_value(1);
    assert_eq!(
        menu.draft_config.video.cutscene_border_mode,
        CutsceneBorderMode::Enabled
    );
}

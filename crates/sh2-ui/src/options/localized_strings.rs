//! Localized 1:1 Options UI strings decoded from retail `option_msg_<lang>.mes`
//! (`SLUS_202.28` `Item/otn_option.c` `0x00210d50`, retail PC `data/etc/message/option_msg_e.mes`) (`SH2-263`).

use std::borrow::Cow;

use sh2_assets::formats::mes::MessageTable;

use super::OptionsTab;

#[inline]
fn opt_msg(table: Option<&MessageTable>, id: usize) -> Option<&str> {
    let text = table?.get(id)?.pages.first()?.trim();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

/// Translates a canonical Options row label using `option_msg_<lang>.mes`, falling back to
/// `raw_label` for modern `native-upgrade` rows that have no PS2/PC retail string.
#[must_use]
pub(crate) fn localize_label<'a>(table: Option<&'a MessageTable>, raw_label: &'a str) -> &'a str {
    let msg_id = match raw_label {
        "Game Options" => 0xBD,
        "Advanced Options" => 0xA6,
        "Control Options" => 0x06,
        "Control Type" => 0x54,
        "Vibration" => 0x1C,
        "Language" => 0x4C,
        "Subtitles" => 0x4A,
        "BGM Volume" => 0x28,
        "SFX Volume" => 0x2A,
        "Resolution" => 0xA8,
        "Fog Quality" => 0xB2,
        "Film Grain / Noise" => 0x61,
        "Lens Flare" => 0xC0,
        "Brightness Calibration" => 0x02,
        "Speaker Config" => 0x22,
        "Bullet Multiplier" => 0x41,
        "Auto Load" => 0x20,
        "Blood Color" => 0x30,
        "View Control" => 0x35,
        "Retreat Turn" => 0x37,
        "Walk/Run Control" => 0x39,
        _ => return raw_label,
    };
    opt_msg(table, msg_id).unwrap_or(raw_label)
}

/// Translates a canonical Options row value using `option_msg_<lang>.mes`, preserving any
/// dynamic or modern value strings unchanged.
#[must_use]
pub(crate) fn localize_value<'a>(
    table: Option<&'a MessageTable>,
    raw_label: &str,
    val: Cow<'a, str>,
) -> Cow<'a, str> {
    let msg_id = match (raw_label, val.as_ref()) {
        ("Control Type", "Rotational (3D)") => 0x55,
        ("Control Type", "Directional (2D)") => 0x56,
        ("Vibration", "Soft") => 0x1E,
        ("Vibration", "Normal") => 0x46,
        ("Vibration", "Hard") => 0x1F,
        ("Vibration", "Off") => 0x45,
        ("Language", "Japanese") => 0x4E,
        ("Language", "English") => 0x4F,
        ("Language", "German") => 0x50,
        ("Language", "French") => 0x51,
        ("Language", "Italian") => 0x52,
        ("Language", "Spanish") => 0x53,
        ("Subtitles", "On" | "ON") => 0x44,
        ("Subtitles", "Off" | "OFF") => 0x45,
        ("Auto Load", "ON") => 0x44,
        ("Auto Load", "OFF") => 0x45,
        ("Blood Color", "Normal") => 0x46,
        ("Blood Color", "Green") => 0x32,
        ("Blood Color", "Violet") => 0x33,
        ("Blood Color", "Black") => 0x34,
        ("View Control" | "Retreat Turn", "Normal") => 0x46,
        ("View Control" | "Retreat Turn", "Reverse") => 0x47,
        ("Walk/Run Control", "Normal (Walk)") => 0x66,
        ("Walk/Run Control", "Reverse (Run)") => 0x67,
        ("Walk/Run Control", "Analog") => 0x68,
        ("Speaker Config", "Stereo") => 0x24,
        ("Speaker Config", "Monaural") => 0x27,
        ("Speaker Config", "Headphones") => 0xC8,
        ("Speaker Config", "Surround 5.1") => 0xC5,
        ("Lens Flare", "ON") => 0xB1,
        ("Lens Flare", "OFF") => 0xB0,
        ("Action Difficulty" | "Riddle Difficulty", "Beginner") => 0xFB,
        ("Action Difficulty" | "Riddle Difficulty", "Easy") => 0xFA,
        ("Action Difficulty" | "Riddle Difficulty", "Normal") => 0xF9,
        ("Action Difficulty" | "Riddle Difficulty", "Hard") => 0xF8,
        _ => return val,
    };
    match opt_msg(table, msg_id) {
        Some(loc) => Cow::Borrowed(loc),
        None => val,
    }
}

/// Translates the contextual bottom help description using `option_msg_<lang>.mes`, falling back
/// to `fallback` for modern options without a retail entry.
#[must_use]
pub(crate) fn localize_help<'a>(
    table: Option<&'a MessageTable>,
    tab: OptionsTab,
    raw_label: &str,
    fallback: &'a str,
) -> &'a str {
    let msg_id = match (tab, raw_label) {
        (OptionsTab::Root, "Game Options") => 0xBE,
        (OptionsTab::Root, "Advanced Options") => 0xBF,
        (OptionsTab::Root, "Control Options") => 0x07,
        (OptionsTab::Root, "Control Type") => 0x57,
        (OptionsTab::Root, "Vibration") => 0x1D,
        (OptionsTab::Root, "Language") => 0x4D,
        (OptionsTab::Root, "Subtitles") => 0x4B,
        (OptionsTab::Root | OptionsTab::Audio, "BGM Volume") => 0x29,
        (OptionsTab::Root | OptionsTab::Audio, "SFX Volume") => 0x2B,
        (OptionsTab::Audio, "Speaker Config") => 0x23,
        (OptionsTab::Video, "Resolution") => 0xCA,
        (OptionsTab::Video, "Fog Quality") => 0xCC,
        (OptionsTab::Video, "Film Grain / Noise") => 0x62,
        (OptionsTab::Video, "Lens Flare") => 0xD0,
        (OptionsTab::Video, "Brightness Calibration") => 0x03,
        (OptionsTab::Game, "Subtitles") => 0x4B,
        (OptionsTab::Game, "Bullet Multiplier") => 0x42,
        (OptionsTab::Game, "Auto Load") => 0x21,
        (OptionsTab::Game, "Blood Color") => 0x31,
        (OptionsTab::Game, "View Control") => 0x36,
        (OptionsTab::Game, "Retreat Turn") => 0x38,
        (OptionsTab::Game, "Walk/Run Control") => 0x3A,
        _ => return fallback,
    };
    opt_msg(table, msg_id).unwrap_or(fallback)
}

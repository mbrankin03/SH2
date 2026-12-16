//! Single-source-of-truth and golden-vector parity tests for `CUTSCENE_AUDIO_MAP` (`SH2-346`).

use sh2_audio::bgm_data::{bgm_page_entry, find_bgm_file_by_load_id};
use sh2_audio::bgm_manager::FADE_TIME_SECS;
use sh2_audio::cutscene_bgm::{
    find_cutscene_audio_mapping, master_volume_for_start_id, CutsceneBgmAction, CUTSCENE_AUDIO_MAP,
};
use std::time::Duration;

#[test]
fn test_cutscene_mapping_entries_derive_from_bgm_pages_and_fade_table() {
    assert_eq!(CUTSCENE_AUDIO_MAP.len(), 21);

    // Every entry MUST agree 1:1 with `BGM_PAGES`, `BGM_FILES`, `master_volume_for_start_id`,
    // and `FADE_TIME_SECS` (`SH2-346` single-source-of-truth invariant).
    let normal_fade = Duration::from_millis((FADE_TIME_SECS[1] * 1000.0) as u64);
    assert_eq!(normal_fade, Duration::from_secs(3));
    for entry in CUTSCENE_AUDIO_MAP {
        let page = bgm_page_entry(entry.bgm_page);
        if entry.bgm_page == 0 {
            assert_eq!(entry.start_id, 0, "{} page 0 start_id", entry.id);
            assert_eq!(entry.bgm_file, None, "{} page 0 bgm_file", entry.id);
            assert_eq!(
                entry.retail_master_volume, 1.0,
                "{} page 0 master_vol",
                entry.id
            );
        } else {
            assert_eq!(
                entry.start_id, page.start_id as u32,
                "{} start_id must match BGM_PAGES[{}]",
                entry.id, entry.bgm_page
            );
            let expected_file = find_bgm_file_by_load_id(page.load_id).map(|f| f.path);
            assert_eq!(
                entry.bgm_file, expected_file,
                "{} bgm_file must match BGM_FILES for page {}",
                entry.id, entry.bgm_page
            );
            assert_eq!(
                entry.retail_master_volume,
                master_volume_for_start_id(entry.start_id),
                "{} master volume must match FUN_00516430",
                entry.id
            );
        }
        assert_eq!(entry.fade_out, normal_fade, "{} fade_out", entry.id);
        match entry.bgm_action {
            CutsceneBgmAction::StartNew => {
                assert_eq!(entry.fade_in, normal_fade, "{} StartNew fade_in", entry.id);
            }
            CutsceneBgmAction::KeepActive | CutsceneBgmAction::Silence => {
                assert_eq!(
                    entry.fade_in,
                    Duration::ZERO,
                    "{} non-StartNew fade_in",
                    entry.id
                );
            }
        }
    }
}

#[test]
fn test_cutscene_mapping_golden_vectors_match_sh2pc() {
    let toilet = find_cutscene_audio_mapping("toilet").expect("toilet not found");
    assert_eq!(toilet.stage_id, 2);
    assert_eq!(toilet.bgm_page, 46);
    assert_eq!(toilet.start_id, 50129);
    assert_eq!(toilet.bgm_file, Some("forest/bgm_114_a.adx"));
    assert_eq!(toilet.retail_master_volume, 0.40);
    assert_eq!(toilet.bgm_action, CutsceneBgmAction::StartNew);

    let hakaba = find_cutscene_audio_mapping("hakaba").expect("hakaba not found");
    assert_eq!(hakaba.stage_id, 4);
    assert_eq!(hakaba.bgm_page, 2);
    assert_eq!(hakaba.start_id, 50021);
    assert_eq!(hakaba.bgm_file, Some("forest/bgm_022.adx"));
    assert_eq!(hakaba.retail_master_volume, 0.25);

    let deai = find_cutscene_audio_mapping("deai").expect("deai not found");
    assert_eq!(deai.stage_id, 14);
    assert_eq!(deai.bgm_page, 13);
    assert_eq!(deai.start_id, 50003);
    assert_eq!(deai.bgm_file, Some("town/bgm_004.adx"));
    assert_eq!(deai.retail_master_volume, 0.25);

    let rouya = find_cutscene_audio_mapping("rouya").expect("rouya not found");
    assert_eq!(rouya.stage_id, 34);
    assert_eq!(rouya.bgm_page, 27);
    assert_eq!(rouya.start_id, 50116);
    assert_eq!(rouya.bgm_file, Some("prison/bgm_116.aix"));
    assert_eq!(rouya.retail_master_volume, 0.40);

    let murder = find_cutscene_audio_mapping("murder").expect("murder not found");
    assert_eq!(murder.stage_id, 42);
    assert_eq!(murder.bgm_page, 37);
    assert_eq!(murder.start_id, 50008);
    assert_eq!(murder.default_bik_track, 1);
    assert_eq!(murder.bgm_file, Some("hotel/bgm_009.adx"));

    let water = find_cutscene_audio_mapping("water").expect("water not found");
    assert_eq!(water.stage_id, 50);
    assert_eq!(water.bgm_page, 42);
    assert_eq!(water.start_id, 50001);
    assert_eq!(water.bgm_file, Some("end/bgm_002.adx"));
    assert_eq!(water.retail_master_volume, 0.70);

    let open = find_cutscene_audio_mapping("open.bik").expect("open not found");
    assert_eq!(open.default_bik_track, 1);
    assert_eq!(open.bgm_action, CutsceneBgmAction::Silence);
}

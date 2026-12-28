//! Retail `sddata.bin` / `voice.afs` resolution test for all SH2-418 enemy/player SFX IDs and
//! verification that `SD_VOICE_STOP` (`0x03F4` = `1012`) is NOT an `sddata.bin` entry.

use std::path::PathBuf;

use sh2_audio::{resolve_se_id_to_sddata_index, MenuAudioBank};

fn game_data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data")
}

#[test]
fn sh2_418_all_97_enemy_and_player_sfx_ids_resolve_in_retail_sddata() {
    let sound_dir = game_data_dir().join("sound");
    let sddata_path = sound_dir.join("sddata.bin");
    if !sddata_path.exists() {
        eprintln!(
            "Skipping retail sddata.bin test: missing {}",
            sddata_path.display()
        );
        return;
    }

    let bank = MenuAudioBank::load_from_dirs(&game_data_dir(), None);

    let mut ids = vec![
        0x2b0d, 11027, 11040, 0x4978, 0x4277, 0x30d4, 0x9d23, 0x9d2e, 0x2ef3, 0x2f44, 0x477c,
        0x2fda, 0x2fdb, 0x3e94, 0x3eeb, 0x3ef6, 0x3ef7, 0x3ef1, 0x3eed, 0x4718, 0x471a, 0x49b2,
    ];
    ids.extend(0x30d9..=0x30dc);
    ids.extend(0x2fa8..=0x2faf);
    ids.extend(0x2ee1..=0x2ee8);
    ids.extend(0x2ee9..=0x2eee);
    ids.extend(0x2f47..=0x2f4a);
    ids.extend(0x2f4b..=0x2f50);
    ids.extend(0x4781..=0x4788);
    ids.extend(0x2fe2..=0x2fe5);
    ids.extend(0x3ee4..=0x3ee9);
    ids.extend(0x4848..=0x4849);
    ids.extend(0x484c..=0x484f);
    ids.extend(0x4850..=0x4855);
    ids.extend(0x471b..=0x471f);
    ids.extend(0x49ae..=0x49b1);
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 97);

    let mut missing = Vec::new();
    for se_id in ids {
        let mapped = resolve_se_id_to_sddata_index(se_id);
        let decoded = bank.resolve_prepared_se_id(se_id);
        if mapped.is_none() || decoded.is_none() {
            missing.push((se_id, mapped, decoded.is_some()));
        }
    }
    assert!(
        missing.is_empty(),
        "Unresolved retail SFX IDs: {missing:#x?}"
    );

    // `SD_VOICE_STOP` (`0x03F4` = `1012`) must NOT map into `sddata.bin`; `sh2-app` intercepts it
    // in `audio_dispatch::dispatch_sd_call_se` (`FUN_00514b70 -> ADXT_Stop`).
    assert_eq!(resolve_se_id_to_sddata_index(0x03f4), None);
    assert!(bank.resolve_prepared_se_id(0x03f4).is_none());
}

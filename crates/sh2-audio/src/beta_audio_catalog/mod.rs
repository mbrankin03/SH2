//! Catalog and restoration engine for Silent Hill 2 cut/unused retail audio, SH2:EE restored cues,
//! and PS2 Prototype (`July 13, 2001 SLUS_202.28` & `E3 May 1, 2001 SLPM_123.45`) soundbanks (`SH2-62`).
//!
//! # Ground Truth & Binary References
//! 1. **Unreferenced `sddata.bin` Waveforms (`sh2pc.exe` `0x8A67E0` vs `0x8A1ED8`)**:
//!    - Out of 417 RIFF WAVE entries (`0..=416`) and 699 internal driver IDs (`5000..=5698`),
//!      **5 looping radio static waveforms (`sddata[360..=364]`, internal IDs `5360..=5364`)**
//!      are completely absent from the 666-entry `SE_PAIRS` table (`0x8A1ED8`) and unreachable in retail.
//!    - **27 rare 3D environmental/secret waveforms (`sddata[367..=393]`)** are omitted from standard
//!      `10000..=27999` 2D SE calls and only reachable via `0x9C40..=0x9D59` (`40000+`) 3D positional calls.
//! 2. **Unused Hotel Restaurant Voiceover (`PlayUnusedAudio.cpp` — `voice.afs` Entry `119` / `SCENE_45`)**:
//!    - In retail `data/sound/adx/voice/voice.afs` and `sh2e/sound/adx/voice/voice.afs`, AFS entry `119`
//!      (driver ID `0xEAD7` = `0xEA60 + 119`, `SCENE_45`, `67.63s`) is Mary's full voiceover reading her letter to Laura
//!      during `CS_HTL_LAURA_PIANO` (`0x3B`) in `R_HTL_RESTAURANT` (`0x9E`), which was muted/untriggered in vanilla.
//!    - Sliced into **11 timed segments** (`seqStart[11]` / `seqEnd[11]` in `PlayUnusedAudio.cpp` spanning `0.0s..67.2s`)
//!      synced to the 11 letter text pages once `cutscene_timer >= 1600.0` and `fade_state == 3`.
//!    - By contrast, when James arrives at Lakeview Hotel by rowboat (`CS_LAKE_BOAT_ARRIVE` = `0x4D` in `stage_lake`),
//!      his subtitle in `stage_lake_msg_e.mes[0]` (*"This place hasn't changed at all in three years..."*) is **text-only**:
//!      `voice.afs[134]` (`bort_2`, `0xEAE6`, `64.67s`) contains only water lapping, oar strokes, and dock creaks,
//!      and `data/demo/boat2/hhh_jms.cls` (`96` bytes) has an empty mouth lip-sync track (`10` bytes vs `14,488` bytes in `boat1`).
//! 3. **Cutscene & Gameplay Bonus SFX (`PlayWavSound.cpp`)**:
//!    - `sh2e/sound/extra/sankaku_toujyou_2.wav`: Apartment Closet cutscene (`CS_APT_RPT_CLOSET`) bonus audio (`timer > 1900.0`).
//!    - `sh2e/sound/extra/machi.wav`: Lying Figure street footsteps during `CS_HSP_BOSS_FINISH` in `R_TOWN_EAST`.
//! 4. **PS2 Prototype Sound Architecture (`SLUS_202.28` July 13, 2001 & `SLPM_123.45` E3 2001)**:
//!    - **`.sdb` (`data/sound/snd_data/*.sdb`)**: 64-byte `_SOUND_DATA` spatial BGM mixing tables (`SeSoundDataLoad` at `0x221460`).
//!      - E3 2001 `tgs_trial.sdb` is 4,800 bytes (**75 spatial records**, 7.5x larger than July 13 / retail's 10-record `tgs_trial.sdb`)
//!        and E3 `snd_data.mgf` includes **13 cut 2-letter stage `.sdb` files** (`ap.sdb`, `hp.sdb`, `rr.sdb`, `ru.sdb`, etc.).
//!    - **`.sfc` (`data/sound/s_force/*.sfc`)**: 33 S-Force 3D positional 16-bit PCM banks in `DATA/SOUND.MGF` (`se_file_list$1329` at `0x2b8570`,
//!      loaded by `SeSoundEffect3dLoad` at `0x192fd0`), including developer test bank `iketani.sfc` (index 15, named after Takayuki Iketani)
//!      and `eddie_boss.sfc` (index 27).
//!    - **`IOP/SD0712/SOUND.DAT` & `SOUNDCD.IRX`**: 79 `IECSsreV` / `IECSigaV` SPU2 ADPCM banks (`1,422` VAG samples in July 13 vs `26` banks / `269` VAGs in E3),
//!      `64` cutscene VAG streams (`0x13980`), and `252` BGM VAG stream layers (`0x13b80`).

mod catalog;
mod prototype;
mod restorer;

pub use catalog::{
    CutSfxCatalogEntry, CutSfxCategory, CS_APT_RPT_CLOSET_ID, CS_HSP_BOSS_FINISH_ID,
    CS_HTL_LAURA_PIANO_ID, CUT_AND_RARE_AUDIO_CATALOG, R_HTL_RESTAURANT_ID,
    UNREFERENCED_SDDATA_ENTRIES, VOICE_AFS_BORN_FROM_A_WISH_TSUIKA_INDEX,
    VOICE_AFS_LAURA_LETTER_INDEX, VOICE_AFS_MARIA_DEAI_TSUIKA_INDEX,
    VOICE_AFS_MARY_LETTER_FULL_INDEX, VOICE_AFS_SATSUGAI_INDEX,
};
pub use prototype::{
    Ps2PrototypeSdbSummary, Ps2PrototypeSfcEntry, E3_PROTOTYPE_SDB_CATALOG,
    E3_TGS_TRIAL_SDB_SAMPLE_RECORDS, PS2_PROTOTYPE_SFC_CATALOG,
};
pub use restorer::{
    CutAudioRestoreAction, CutAudioRestorer, LauraLetterVoiceSlice, LAURA_LETTER_VOICEOVER_SLICES,
};

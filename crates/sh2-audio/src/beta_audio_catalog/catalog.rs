//! Curated catalog of unreferenced retail `sddata.bin` waveforms, rare 3D-only cues,
//! unused `voice.afs` streams, and SH2:EE restored extra WAVs (`SH2-62`).

/// AFS entry index (`119`) inside `data/sound/adx/voice/voice.afs` and `sh2e/sound/adx/voice/voice.afs`
/// containing Mary's unused voiceover reading her letter to Laura (`SCENE_45`, driver ID `0xEAD7` = `0xEA60 + 119`).
pub const VOICE_AFS_LAURA_LETTER_INDEX: usize = 119;

/// AFS entry index (`116`) inside `voice.afs` containing the standalone Room 312 VHS videotape
/// audio stream (`satsugai`, driver ID `0xEAD4` = `0xEA60 + 116`).
pub const VOICE_AFS_SATSUGAI_INDEX: usize = 116;

/// AFS entry index (`97`) inside `voice.afs` containing Mary's full ending letter monologue
/// (`mary_let_fix`, driver ID `0xEAC1` = `0xEA60 + 97`).
pub const VOICE_AFS_MARY_LETTER_FULL_INDEX: usize = 97;

/// AFS entry index (`83`) inside `voice.afs` containing the Rosewater Park Maria first meeting
/// additional dialogue stream (`m_deai_tsuika`, driver ID `0xEAB3` = `0xEA60 + 83`).
pub const VOICE_AFS_MARIA_DEAI_TSUIKA_INDEX: usize = 83;

/// AFS entry index (`140`) inside `voice.afs` containing the *Born From A Wish* additional
/// dialogue stream (`bp_mar_tsuika`, driver ID `0xEAEC` = `0xEA60 + 140`).
pub const VOICE_AFS_BORN_FROM_A_WISH_TSUIKA_INDEX: usize = 140;

/// Cutscene ID (`CS_HTL_LAURA_PIANO` = `0x3B` = `59`) for the Lakeview Hotel Restaurant piano/letter cutscene (`PlayUnusedAudio.cpp`).
pub const CS_HTL_LAURA_PIANO_ID: u32 = 0x3B;

/// Room ID (`R_HTL_RESTAURANT` = `0x9E` = `158`) for the Lakeview Hotel Restaurant (`PlayUnusedAudio.cpp`).
pub const R_HTL_RESTAURANT_ID: u32 = 0x9E;

/// Cutscene ID (`CS_APT_RPT_CLOSET` = `0x10` = `16`) for the Wood Side Apartments Room 307 Pyramid Head closet cutscene (`PlayWavSound.cpp`).
pub const CS_APT_RPT_CLOSET_ID: u32 = 0x10;

/// Cutscene ID (`CS_HSP_BOSS_FINISH` = `0x26` = `38`) for the post-Hospital Town East Lying Figure street transition (`PlayWavSound.cpp`).
pub const CS_HSP_BOSS_FINISH_ID: u32 = 0x26;

/// Category of a cataloged cut, unused, or rare retail/SH2:EE sound effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutSfxCategory {
    /// Completely unreachable in retail `sh2pc.exe` (absent from the 666-entry `0x8A1ED8` `SE_PAIRS` table).
    UnreferencedRetailSddata,
    /// Omitted from standard `10000..=27999` 2D SE calls; only reachable via `0x9C40..=0x9D59` (`40000+`) 3D positional calls.
    Hidden3dPositionalOnly,
    /// Unused / alternate cutscene or SFX stream inside `sound/adx/voice/voice.afs`.
    UnusedVoiceAfsStream,
    /// Standalone SH2:EE restored cutscene / gameplay WAV (`sh2e/sound/extra/*.wav`).
    RestoredExtraWav,
}

impl CutSfxCategory {
    /// Human-readable category tag for the Debug Audio Studio HUD.
    pub const fn label(&self) -> &'static str {
        match self {
            Self::UnreferencedRetailSddata => "UNREFERENCED RETAIL SDDATA",
            Self::Hidden3dPositionalOnly => "RARE 3D-ONLY POSITIONAL (40000+)",
            Self::UnusedVoiceAfsStream => "UNUSED VOICE.AFS STREAM",
            Self::RestoredExtraWav => "RESTORED SH2:EE EXTRA WAV",
        }
    }
}

/// Metadata descriptor for an unreferenced, hidden, or restored sound cue in `sddata.bin`, `voice.afs`, or `sh2e/sound/extra/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CutSfxCatalogEntry {
    /// Category of the cut/rare audio asset.
    pub category: CutSfxCategory,
    /// 0-based `sddata.bin` entry index (`0..=416`), if stored in `sddata.bin`.
    pub sddata_index: Option<usize>,
    /// Internal `sh2pc.exe` driver ID (`5000..=5698` at `0x8A67E0`), if applicable.
    pub internal_driver_id: Option<u16>,
    /// Primary game `se_id` (`u16` in `0x8A1ED8` or `0x8A1E58`), or `None` if completely unreferenced in `SE_PAIRS`.
    pub primary_se_id: Option<u16>,
    /// 0-based `voice.afs` archive index (`0..=158`), if stored in `voice.afs`.
    pub voice_afs_index: Option<usize>,
    /// Optional relative path under `sh2e/` or `data/` (e.g. `"sound/extra/sankaku_toujyou_2.wav"`).
    pub extra_rel_path: Option<&'static str>,
    /// Retail `sddata.bin` byte offset (`data/sound/sddata.bin`), if applicable.
    pub retail_byte_offset: u32,
    /// Retail `sddata.bin` payload size in bytes, if applicable.
    pub retail_byte_length: u32,
    /// Whether the waveform loops continuously.
    pub loops: bool,
    /// Concise title and context from `AudioScripts/SFX/SFX-Map.csv` / `Dialog-Map.csv`.
    pub title: &'static str,
}

/// The 5 RIFF WAVE entries in retail `sddata.bin` (`sddata[360..=364]`, internal IDs `5360..=5364`)
/// that have **zero references** in `sh2pc.exe`'s 666-entry `SE_PAIRS` table (`0x8A1ED8`).
pub const UNREFERENCED_SDDATA_ENTRIES: [CutSfxCatalogEntry; 5] = [
    CutSfxCatalogEntry {
        category: CutSfxCategory::UnreferencedRetailSddata,
        sddata_index: Some(360),
        internal_driver_id: Some(5360),
        primary_se_id: None,
        voice_afs_index: None,
        extra_rel_path: None,
        retail_byte_offset: 0x00D6_6E8E,
        retail_byte_length: 64_740,
        loops: true,
        title: "sddata360 (ID 5360): Unused Radio Static Loop Variant 1",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::UnreferencedRetailSddata,
        sddata_index: Some(361),
        internal_driver_id: Some(5361),
        primary_se_id: None,
        voice_afs_index: None,
        extra_rel_path: None,
        retail_byte_offset: 0x00D7_6B74,
        retail_byte_length: 70_824,
        loops: true,
        title: "sddata361 (ID 5361): Unused Radio Static Loop Variant 2",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::UnreferencedRetailSddata,
        sddata_index: Some(362),
        internal_driver_id: Some(5362),
        primary_se_id: None,
        voice_afs_index: None,
        extra_rel_path: None,
        retail_byte_offset: 0x00D8_801E,
        retail_byte_length: 200_788,
        loops: true,
        title: "sddata362 (ID 5362): Unused Radio Static Loop Variant 3",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::UnreferencedRetailSddata,
        sddata_index: Some(363),
        internal_driver_id: Some(5363),
        primary_se_id: None,
        voice_afs_index: None,
        extra_rel_path: None,
        retail_byte_offset: 0x00DB_9074,
        retail_byte_length: 104_402,
        loops: true,
        title: "sddata363 (ID 5363): Unused Radio Static Loop Variant 4",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::UnreferencedRetailSddata,
        sddata_index: Some(364),
        internal_driver_id: Some(5364),
        primary_se_id: None,
        voice_afs_index: None,
        extra_rel_path: None,
        retail_byte_offset: 0x00DD_2848,
        retail_byte_length: 104_402,
        loops: true,
        title: "sddata364 (ID 5364): Unused Radio Static Loop Variant 5",
    },
];

/// Curated catalog of all cut, unreferenced, rare 3D-only (`40000+`), and restored audio cues (`SH2-62`)
/// available for instant auditioning in the Audio Debug Studio.
pub const CUT_AND_RARE_AUDIO_CATALOG: [CutSfxCatalogEntry; 29] = [
    // 1..5: The 5 completely unreferenced retail sddata.bin WAVs (internal IDs 5360..5364)
    UNREFERENCED_SDDATA_ENTRIES[0],
    UNREFERENCED_SDDATA_ENTRIES[1],
    UNREFERENCED_SDDATA_ENTRIES[2],
    UNREFERENCED_SDDATA_ENTRIES[3],
    UNREFERENCED_SDDATA_ENTRIES[4],
    // 6..18: Notable 3D-only (`40000+` / `0x9C40+`) hidden/environmental cues (internal IDs 5367..5393)
    CutSfxCatalogEntry {
        category: CutSfxCategory::Hidden3dPositionalOnly,
        sddata_index: Some(367),
        internal_driver_id: Some(5367),
        primary_se_id: Some(0x9C51), // 40017
        voice_afs_index: None,
        extra_rel_path: None,
        retail_byte_offset: 0x00DF_456A,
        retail_byte_length: 95_728,
        loops: false,
        title: "sddata367 (40017 / 0x9C51): Mystery Rapid Footsteps Burst",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::Hidden3dPositionalOnly,
        sddata_index: Some(368),
        internal_driver_id: Some(5368),
        primary_se_id: Some(0x9CC7), // 40135
        voice_afs_index: None,
        extra_rel_path: None,
        retail_byte_offset: 0x00E0_BB5C,
        retail_byte_length: 62_310,
        loops: false,
        title: "sddata368 (40135 / 0x9CC7): Basement Pig / Creature Snarl",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::Hidden3dPositionalOnly,
        sddata_index: Some(369),
        internal_driver_id: Some(5369),
        primary_se_id: Some(0x9CEF), // 40175
        voice_afs_index: None,
        extra_rel_path: None,
        retail_byte_offset: 0x00E1_AEC4,
        retail_byte_length: 59_558,
        loops: false,
        title: "sddata369 (40175 / 0x9CEF): Hotel Secret Crying Noise A",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::Hidden3dPositionalOnly,
        sddata_index: Some(370),
        internal_driver_id: Some(5370),
        primary_se_id: Some(0x9CF6), // 40182
        voice_afs_index: None,
        extra_rel_path: None,
        retail_byte_offset: 0x00E2_976C,
        retail_byte_length: 112_934,
        loops: false,
        title: "sddata370 (40182 / 0x9CF6): Hotel Secret Crying Noise B",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::Hidden3dPositionalOnly,
        sddata_index: Some(372),
        internal_driver_id: Some(5372),
        primary_se_id: Some(0x9C6C), // 40044
        voice_afs_index: None,
        extra_rel_path: None,
        retail_byte_offset: 0x00E5_7B0E,
        retail_byte_length: 41_900,
        loops: false,
        title: "sddata372 (40044 / 0x9C6C): Apartment Secret Door Knob Rattle",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::Hidden3dPositionalOnly,
        sddata_index: Some(375),
        internal_driver_id: Some(5375),
        primary_se_id: Some(0x9CFE), // 40190
        voice_afs_index: None,
        extra_rel_path: None,
        retail_byte_offset: 0x00EA_713C,
        retail_byte_length: 118_116,
        loops: false,
        title: "sddata375 (40190 / 0x9CFE): Prison Gallows Ritual Chant",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::Hidden3dPositionalOnly,
        sddata_index: Some(378),
        internal_driver_id: Some(5378),
        primary_se_id: Some(0x9C49), // 40009
        voice_afs_index: None,
        extra_rel_path: None,
        retail_byte_offset: 0x00EE_9E38,
        retail_byte_length: 185_862,
        loops: false,
        title: "sddata378 (40009 / 0x9C49): Apartment Man Screaming",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::Hidden3dPositionalOnly,
        sddata_index: Some(382),
        internal_driver_id: Some(5382),
        primary_se_id: Some(0x9CF8), // 40184
        voice_afs_index: None,
        extra_rel_path: None,
        retail_byte_offset: 0x00F6_2F7C,
        retail_byte_length: 30_854,
        loops: false,
        title: "sddata382 (40184 / 0x9CF8): Mary Whispering 'James!'",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::Hidden3dPositionalOnly,
        sddata_index: Some(383),
        internal_driver_id: Some(5383),
        primary_se_id: Some(0x9CF7), // 40183
        voice_afs_index: None,
        extra_rel_path: None,
        retail_byte_offset: 0x00F6_A804,
        retail_byte_length: 110_694,
        loops: false,
        title: "sddata383 (40183 / 0x9CF7): Hotel Dying Breath / Gasp",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::Hidden3dPositionalOnly,
        sddata_index: Some(386),
        internal_driver_id: Some(5386),
        primary_se_id: Some(0x9C42), // 40002
        voice_afs_index: None,
        extra_rel_path: None,
        retail_byte_offset: 0x00FB_5E54,
        retail_byte_length: 61_516,
        loops: false,
        title: "sddata386 (40002 / 0x9C42): Unidentified Distorted Vocal ('WTF')",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::Hidden3dPositionalOnly,
        sddata_index: Some(387),
        internal_driver_id: Some(5387),
        primary_se_id: Some(0x9C70), // 40048
        voice_afs_index: None,
        extra_rel_path: None,
        retail_byte_offset: 0x00FC_4EA2,
        retail_byte_length: 147_546,
        loops: false,
        title: "sddata387 (40048 / 0x9C70): Room 209 Secret Whisper ('See my dead wife...')",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::Hidden3dPositionalOnly,
        sddata_index: Some(388),
        internal_driver_id: Some(5388),
        primary_se_id: Some(0x9C73), // 40051
        voice_afs_index: None,
        extra_rel_path: None,
        retail_byte_offset: 0x00FE_8EFE,
        retail_byte_length: 194_662,
        loops: false,
        title: "sddata388 (40051 / 0x9C73): Historical Society Stairwell Foghorn",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::Hidden3dPositionalOnly,
        sddata_index: Some(390),
        internal_driver_id: Some(5390),
        primary_se_id: Some(0x9C88), // 40072
        voice_afs_index: None,
        extra_rel_path: None,
        retail_byte_offset: 0x0102_AD9E,
        retail_byte_length: 170_438,
        loops: false,
        title: "sddata390 (40072 / 0x9C88): Toluca Lake Monster Groan",
    },
    // 19..23: Unused / Special `voice.afs` Cutscene & Mystery Streams (`Build-Dialog-Files.bat` packing order)
    CutSfxCatalogEntry {
        category: CutSfxCategory::UnusedVoiceAfsStream,
        sddata_index: None,
        internal_driver_id: None,
        primary_se_id: Some(0xEAD7),
        voice_afs_index: Some(VOICE_AFS_LAURA_LETTER_INDEX),
        extra_rel_path: None,
        retail_byte_offset: 0,
        retail_byte_length: 0,
        loops: false,
        title: "voice.afs[119] (SCENE_45 / 0xEAD7): Unused Mary Letter to Laura Voiceover (67.6s)",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::UnusedVoiceAfsStream,
        sddata_index: None,
        internal_driver_id: None,
        primary_se_id: Some(0xEAD2),
        voice_afs_index: Some(114),
        extra_rel_path: None,
        retail_byte_offset: 0,
        retail_byte_length: 0,
        loops: false,
        title: "voice.afs[114] (sankaku_toujyou / 0xEAD2): Apartment Closet Pyramid Head Appear (84.9s)",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::UnusedVoiceAfsStream,
        sddata_index: None,
        internal_driver_id: None,
        primary_se_id: Some(0xEAD1),
        voice_afs_index: Some(113),
        extra_rel_path: None,
        retail_byte_offset: 0,
        retail_byte_length: 0,
        loops: false,
        title: "voice.afs[113] (sankaku_jisatsu / 0xEAD1): Unused/Mystery Pyramid Head Cue (5.5s)",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::UnusedVoiceAfsStream,
        sddata_index: None,
        internal_driver_id: None,
        primary_se_id: Some(0xEA85),
        voice_afs_index: Some(37),
        extra_rel_path: None,
        retail_byte_offset: 0,
        retail_byte_length: 0,
        loops: false,
        title: "voice.afs[37] (splay_at_48 / 0xEA85): Mystery Spray Attack Cue (3.5s)",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::UnusedVoiceAfsStream,
        sddata_index: None,
        internal_driver_id: None,
        primary_se_id: Some(0xEAE6),
        voice_afs_index: Some(134),
        extra_rel_path: None,
        retail_byte_offset: 0,
        retail_byte_length: 0,
        loops: false,
        title: "voice.afs[134] (bort_2 / 0xEAE6): Hotel Boat Arrival Ambient (Text-Only Monologue, 64.7s)",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::UnusedVoiceAfsStream,
        sddata_index: None,
        internal_driver_id: None,
        primary_se_id: Some(0xEAD4),
        voice_afs_index: Some(VOICE_AFS_SATSUGAI_INDEX),
        extra_rel_path: None,
        retail_byte_offset: 0,
        retail_byte_length: 0,
        loops: false,
        title: "voice.afs[116] (satsugai / 0xEAD4): Room 312 Videotape Standalone Audio Stream",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::UnusedVoiceAfsStream,
        sddata_index: None,
        internal_driver_id: None,
        primary_se_id: Some(0xEAC1),
        voice_afs_index: Some(VOICE_AFS_MARY_LETTER_FULL_INDEX),
        extra_rel_path: None,
        retail_byte_offset: 0,
        retail_byte_length: 0,
        loops: false,
        title: "voice.afs[97] (mary_let_fix / 0xEAC1): Mary's Full Ending Letter Monologue",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::UnusedVoiceAfsStream,
        sddata_index: None,
        internal_driver_id: None,
        primary_se_id: Some(0xEAB3),
        voice_afs_index: Some(VOICE_AFS_MARIA_DEAI_TSUIKA_INDEX),
        extra_rel_path: None,
        retail_byte_offset: 0,
        retail_byte_length: 0,
        loops: false,
        title: "voice.afs[83] (m_deai_tsuika / 0xEAB3): Rosewater Park Maria Additional Stream",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::UnusedVoiceAfsStream,
        sddata_index: None,
        internal_driver_id: None,
        primary_se_id: Some(0xEAEC),
        voice_afs_index: Some(VOICE_AFS_BORN_FROM_A_WISH_TSUIKA_INDEX),
        extra_rel_path: None,
        retail_byte_offset: 0,
        retail_byte_length: 0,
        loops: false,
        title: "voice.afs[140] (bp_mar_tsuika / 0xEAEC): Born From A Wish Additional Stream",
    },
    // 28..29: SH2:EE Restored Cutscene Bonus WAVs (`sh2e/sound/extra/`)
    CutSfxCatalogEntry {
        category: CutSfxCategory::RestoredExtraWav,
        sddata_index: None,
        internal_driver_id: None,
        primary_se_id: None,
        voice_afs_index: None,
        extra_rel_path: Some("sound/extra/sankaku_toujyou_2.wav"),
        retail_byte_offset: 0,
        retail_byte_length: 0,
        loops: false,
        title: "sankaku_toujyou_2.wav: Restored Apt Closet Cutscene Bonus Audio",
    },
    CutSfxCatalogEntry {
        category: CutSfxCategory::RestoredExtraWav,
        sddata_index: None,
        internal_driver_id: None,
        primary_se_id: None,
        voice_afs_index: None,
        extra_rel_path: Some("sound/extra/machi.wav"),
        retail_byte_offset: 0,
        retail_byte_length: 0,
        loops: false,
        title: "machi.wav: Restored Lying Figure Street Footsteps (CS_HSP_BOSS_FINISH)",
    },
];

//! Retail Silent Hill 2 FMV cutscene audio & BGM accompaniment mappings (`SH2-346`).
//!
//! All BGM file paths, start IDs, per-file master volumes, and fade durations are derived
//! directly at compile time from the single-source-of-truth retail tables:
//! - [`BGM_FILES`] (`sh2pc.exe` `0x008a70b0`) and [`BGM_PAGES`] (`sh2pc.exe` `0x008a49e8` / NA `0x008a75d0`).
//! - [`master_volume_for_start_id`] (`sh2pc.exe` `FUN_00516430` `0x00516430..0x00516650`).
//! - [`FADE_TIME_SECS`] (`SLUS_202.28` `track_fade_time_1703` `0x002b8860`, `sh2pc.exe` `0x008a4b7c`).
//! - Stage IDs and active BGM pages cross-verified against `sh2pc.exe` `FUN_00494ec0` (`0x00494ec0`),
//!   `SeBgmChange` (`FUN_00515fd0` `0x00515fd0`), direct `SeBgmCall` (`FUN_00515990` `0x00515990`),
//!   and `SLUS_202.28` `MovieSelectSlot` (`0x00287480`) / `MovieMain` (`0x002877b0`).
//!
//! Prototype (`SLUS_202.28`) vs. Retail PC (`sh2pc.exe`) drift notes:
//! - Opening restroom (`toilet`): `SLUS_202.28` `SeBgmChange` (`0x00193c20` case `2`) used Page `1`
//!   (`forest/bgm_114.aix`), whereas retail `sh2pc.exe` (`0x00515fd0` case `2`) splits it into
//!   Page `46` (`forest/bgm_114_a.adx`, before exiting restroom) and Page `47` (`forest/bgm_114_b.aix`).
//! - Endings (`water`, stages `48..=51`): `SLUS_202.28` (`0x00193c20` cases `0x30..=0x33`) called
//!   `SeBgmCall(0x28)` (Page `40`), whereas retail `sh2pc.exe` (`0x00515fd0` cases `0x30..=0x33`)
//!   calls `SeBgmCall(0x2a)` (Page `42`, `end/bgm_002.adx`, `start_id = 50001`).

use crate::bgm_data::{BGM_FILES, BGM_PAGES};
use crate::bgm_manager::FADE_TIME_SECS;
use sh2_core::AudioPackSource;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How an FMV cutscene interacts with the stage BGM stream (`MovieMain` `0x002877b0` / `FUN_0043dd10` `0x0043dd10`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutsceneBgmAction {
    /// Starts or switches to the cutscene's target BGM page (`SeBgmCall` `0x00515990`).
    StartNew,
    /// Keeps the currently active stage BGM running continuously through the FMV.
    KeepActive,
    /// Silences stage BGM (`SeBgmCall(0)`) because the FMV audio track is self-contained.
    Silence,
}

/// Verified audio & BGM accompaniment metadata for a single retail FMV movie.
#[derive(Debug, Clone, PartialEq)]
pub struct CutsceneAudioMapping {
    /// Canonical lowercase movie ID (without `.bik`/`.sfd` extension).
    pub id: &'static str,
    /// Retail PC Bink movie filename under `data/movie/`.
    pub fmv_filename: &'static str,
    /// Default Bink audio track index (`0` for standard FMVs; `1` for voiced `open.bik` and `murder.bik`).
    pub default_bik_track: usize,
    /// Relative BGM `.adx`/`.aix` path derived from `BGM_PAGES[bgm_page]` -> `BGM_FILES`.
    pub bgm_file: Option<&'static str>,
    /// Retail stage ID (`0..=58`, `sh2pc.exe` `FUN_00494ec0` `0x00494ec0`).
    pub stage_id: u32,
    /// Retail BGM page index (`0..=47`, `sh2pc.exe` `BGM_PAGES` `0x008a49e8`).
    pub bgm_page: u32,
    /// Playback start command ID (`50000..=50130`, or `0` for silence), derived from `BGM_PAGES[bgm_page]`.
    pub start_id: u32,
    /// Per-file linear master volume (`0.25..=0.90` from `sh2pc.exe` `FUN_00516430` `0x00516430`, or `1.0` for self-contained FMVs).
    pub retail_master_volume: f32,
    /// Fade-in duration derived from `FADE_TIME_SECS` (`SLUS_202.28` `0x002b8860`, `sh2pc.exe` `0x008a4b7c`).
    pub fade_in: Duration,
    /// Fade-out duration derived from `FADE_TIME_SECS[1]` (`3.0s`, `SeBgmCall` `0x00194220` / `0x00515990`).
    pub fade_out: Duration,
    /// How this FMV interacts with stage BGM.
    pub bgm_action: CutsceneBgmAction,
    /// Human-readable description for the FMV Viewer HUD.
    pub description: &'static str,
}

/// Returns the retail PC per-track linear master volume (`_DAT_008a47cc`) for a BGM `start_id`.
///
/// Extracted 1:1 from `sh2pc.exe` `FUN_00516430` (`0x00516430..0x00516650`, `SeBgmManager`):
/// - `0xc3c3` (`50115`), `0xc3b5` (`50101`), `0xc3ba` (`50106`) -> `0.50` (`0x3f000000`)
/// - `0xc365` (`50021`), `0xc353` (`50003`), `0xc361` (`50017`) -> `0.25` (`0x3e800000`)
/// - `0xc35d` (`50013`) -> `0.30` (`0x3e99999a`)
/// - `0xc3b6` (`50102`), `0xc3b9` (`50105`) -> `0.45` (`0x3ee66666`)
/// - `0xc3cd` (`50125`), `0xc3cc` (`50124`), `0xc360` (`50016`) -> `0.55` (`0x3f0ccccd`)
/// - `0xc354` (`50004`) -> `0.90` (`0x3f666666`)
/// - `0xc351` (`50001`) -> `0.70` (`0x3f333333`)
/// - `0xc3b8` (`50104`) -> `0.35` (`0x3eb33333`)
/// - default -> `0.40` (`0x3ecccccd`)
pub const fn master_volume_for_start_id(start_id: u32) -> f32 {
    match start_id {
        50115 | 50101 | 50106 => 0.50,
        50021 | 50003 | 50017 => 0.25,
        50013 => 0.30,
        50102 | 50105 => 0.45,
        50125 | 50124 | 50016 => 0.55,
        50004 => 0.90,
        50001 => 0.70,
        50104 => 0.35,
        _ => 0.40,
    }
}

/// Const lookup of a BGM relative file path from [`BGM_FILES`] (`sh2pc.exe` `0x008a70b0`) by `load_id`.
const fn bgm_file_path_for_load_id(load_id: i32) -> Option<&'static str> {
    let mut i = 0;
    while i < BGM_FILES.len() {
        if BGM_FILES[i].load_id == load_id {
            return Some(BGM_FILES[i].path);
        }
        i += 1;
    }
    None
}

/// Converts a `track_fade_time` index (`0..=4`) from [`FADE_TIME_SECS`]
/// (`SLUS_202.28` `0x002b8860`, `sh2pc.exe` `0x008a4b7c`) to a [`Duration`].
const fn fade_type_duration(fade_type: usize) -> Duration {
    Duration::from_millis((FADE_TIME_SECS[fade_type] * 1000.0) as u64)
}

/// Constructs a [`CutsceneAudioMapping`] by deriving `bgm_file`, `start_id`, `retail_master_volume`,
/// `fade_in`, and `fade_out` directly from [`BGM_PAGES`], [`BGM_FILES`],
/// [`master_volume_for_start_id`], and [`FADE_TIME_SECS`] so table drift is impossible.
const fn cutscene_entry(
    id: &'static str,
    fmv_filename: &'static str,
    default_bik_track: usize,
    stage_id: u32,
    bgm_page: u32,
    bgm_action: CutsceneBgmAction,
    description: &'static str,
) -> CutsceneAudioMapping {
    let page = BGM_PAGES[bgm_page as usize];
    let start_id = if page.start_id > 0 {
        page.start_id as u32
    } else {
        0
    };
    let bgm_file = if page.load_id > 0 {
        bgm_file_path_for_load_id(page.load_id)
    } else {
        None
    };
    let retail_master_volume = if start_id > 0 {
        master_volume_for_start_id(start_id)
    } else {
        1.0
    };
    // `SeBgmCall` (`SLUS_202.28` `0x00194220` / `sh2pc.exe` `0x00515990`) transitions out using
    // fade type `1` (`FADE_TIME_SECS[1] = 3.0s`). `SITUATION_PRESETS_6_TO_15[9]` (`game_mode == 0x0b`,
    // `sh2pc.exe` `0x008a9eb8`) fades Track 0 in/out using fade type `1` (`3.0s`).
    let fade_in = match bgm_action {
        CutsceneBgmAction::StartNew => fade_type_duration(1),
        CutsceneBgmAction::KeepActive => fade_type_duration(4),
        CutsceneBgmAction::Silence => fade_type_duration(0),
    };
    let fade_out = fade_type_duration(1);

    CutsceneAudioMapping {
        id,
        fmv_filename,
        default_bik_track,
        bgm_file,
        stage_id,
        bgm_page,
        start_id,
        retail_master_volume,
        fade_in,
        fade_out,
        bgm_action,
        description,
    }
}

/// Complete 1:1 retail FMV cutscene audio table derived from [`BGM_PAGES`] (`0x008a49e8`) and
/// verified against `sh2pc.exe` stage scripts (`FUN_00494ec0` `0x00494ec0`, `SeBgmChange` `0x00515fd0`,
/// `SeBgmCall` `0x00515990`) and `SLUS_202.28` `MovieSelectSlot` (`0x00287480`).
pub const CUTSCENE_AUDIO_MAP: &[CutsceneAudioMapping] = &[
    // `sh2pc.exe` `0x005a1530` (Stage 2 `Stg_toilet`, room `0x01`): `SeBgmChange` case 2 -> Page 46 (`forest/bgm_114_a.adx`, `50129`).
    cutscene_entry(
        "toilet",
        "toilet.bik",
        0,
        2,
        46,
        CutsceneBgmAction::StartNew,
        "Restroom mirror monologue / Observation Deck - White Noiz (Opening)",
    ),
    // `SLUS_202.28` `MoviePlayOPMovie` (`0x00287910`) / `sh2pc.exe` `FUN_0043e590` (`0x0043e590`): self-contained Bink audio.
    cutscene_entry(
        "open",
        "open.bik",
        1,
        0,
        0,
        CutsceneBgmAction::Silence,
        "Opening Attract Movie - Theme of Laura (Track 1 Voiced / Track 0 Instrumental)",
    ),
    // `sh2pc.exe` `0x005a0634` (Stage 4 `Stg_forest`): preceded by `SeBgmCall(2)` at `0x005a05bf` -> Page 2 (`forest/bgm_022.adx`, `50021`, vol `0.25`).
    cutscene_entry(
        "hakaba",
        "hakaba.bik",
        0,
        4,
        2,
        CutsceneBgmAction::StartNew,
        "Toluca Graveyard: First meeting with Angela Orosco - Forest / Cemetery Theme",
    ),
    // `sh2pc.exe` `0x0059ca93` (Stage 6 `Stg_apart_e1f`, room `0x1e`): `SeBgmChange` case 6 room `0x1e` -> Page 7 (`apart/bgm_001.adx`, `50000`).
    // Note: `MovieMain` (`0x002877b0`) / `FUN_0043dd10` (`0x0043dd10`) skips `SeBgmManager()` during `gero`.
    cutscene_entry(
        "gero",
        "gero.bik",
        0,
        6,
        7,
        CutsceneBgmAction::StartNew,
        "Wood Side Apartments Rm 101: Meeting Eddie Dombrowski - First Meeting Eddie",
    ),
    // `sh2pc.exe` `0x00594705` (Stage 14 `Stg_town_west`, outdoor `(0,1)`): `SeBgmChange` case 14 -> Page 11 (`town/bgm_117.aix`, `50117`).
    cutscene_entry(
        "hei",
        "hei.bik",
        0,
        14,
        11,
        CutsceneBgmAction::KeepActive,
        "Town West Wall: Laura sitting on the brick wall - Town West ambient BGM continues",
    ),
    // `sh2pc.exe` `0x0059802d` (Stage 10 `Stg_apart_w1f`, room `0x24`): `SeBgmChange` case 10 room `0x24` -> Page 8 (`apart/bgm_014.adx`, `50013`, vol `0.30`).
    cutscene_entry(
        "knife",
        "knife.bik",
        0,
        10,
        8,
        CutsceneBgmAction::StartNew,
        "Blue Creek Rm 109: Angela with suicidal thoughts & knife - Pianissimo Epilogue",
    ),
    // `sh2pc.exe` `0x005927a3` (Stage 14 `Stg_town_west`, outdoor `(1,4)`): preceded by `SeBgmCall(13)` at `0x005926e5` -> Page 13 (`town/bgm_004.adx`, `50003`, vol `0.25`).
    cutscene_entry(
        "deai",
        "deai.bik",
        0,
        14,
        13,
        CutsceneBgmAction::StartNew,
        "Rosewater Park: First meeting with Maria - Promise (Reprise)",
    ),
    // `sh2pc.exe` `0x00592861` (Stage 14 `Stg_town_west`): interleaved inside `deai`, keeps Page 13 (`town/bgm_004.adx`, `50003`, vol `0.25`).
    cutscene_entry(
        "flash",
        "flash.bik",
        0,
        14,
        13,
        CutsceneBgmAction::KeepActive,
        "Flashback memory of Mary in hospital bed - Interleaved inside Maria meeting",
    ),
    // `sh2pc.exe` `0x00588042` (Stage 26 `Stg_hospital_1fe_b`, room `0x59`): `SeBgmChange` case `0x1a` -> Page 20 (`hospital/bgm_105.aix`, `50105`, vol `0.45`).
    cutscene_entry(
        "saikai",
        "saikai.bik",
        0,
        26,
        20,
        CutsceneBgmAction::KeepActive,
        "Brookhaven Hospital Basement: Reunited with Maria behind gate",
    ),
    // `sh2pc.exe` `0x00582607` (Stage 34 `Stg_labyrinth_w`, room `0x89`): `SeBgmChange` case `0x22` -> Page 27 (`prison/bgm_116.aix`, `50116`, vol `0.40`).
    cutscene_entry(
        "rouya",
        "rouya.bik",
        0,
        34,
        27,
        CutsceneBgmAction::KeepActive,
        "Labyrinth cell: Maria behind bars - Labyrinth Cell Ambient",
    ),
    // `sh2pc.exe` `0x00584f09` (Stage 31 `Stg_delusion_3`, room `0x6c`): `SeBgmChange` case `0x1f` -> Page 25 (`prison/bgm_110.aix`, `50110`, vol `0.40`).
    cutscene_entry(
        "korosu_a",
        "korosu_a.bik",
        0,
        31,
        25,
        CutsceneBgmAction::KeepActive,
        "Toluca Prison Cafeteria: Eddie standing over human corpse (Part A)",
    ),
    // `sh2pc.exe` `0x00584fd6` (Stage 31 `Stg_delusion_3`, room `0x6c`): `SeBgmChange` case `0x1f` -> Page 25 (`prison/bgm_110.aix`, `50110`, vol `0.40`).
    cutscene_entry(
        "korosu_b",
        "korosu_b.bik",
        0,
        31,
        25,
        CutsceneBgmAction::KeepActive,
        "Toluca Prison Cafeteria: Eddie brandishing revolver (Part B)",
    ),
    // `sh2pc.exe` `0x00577f1c` (Stage 42 `Stg_hotel_3f_f`, room `0xa2`): `SeBgmChange` case `0x2a` room `0xa2` & `SeBgmCall(37)` at `0x0057800d` -> Page 37 (`hotel/bgm_009.adx`, `50008`).
    cutscene_entry(
        "murder",
        "murder.bik",
        1,
        42,
        37,
        CutsceneBgmAction::StartNew,
        "Lakeview Hotel Rm 312: James watches the videotape - The Truth / Day of Night",
    ),
    // `sh2pc.exe` `0x0043efaa` (Stage 50 `Stg_end_suicide`): `SeBgmChange` cases `0x30..=0x33` -> Page 42 (`end/bgm_002.adx`, `50001`, vol `0.70`).
    cutscene_entry(
        "water",
        "water.bik",
        0,
        50,
        42,
        CutsceneBgmAction::StartNew,
        "In Water Ending: James drives car into Toluca Lake - Angel Thanatos",
    ),
    // Ending Staff Roll (Stage 48 `Stg_end_recovery`): self-contained multi-track Bink audio.
    cutscene_entry(
        "end",
        "end.bik",
        0,
        48,
        0,
        CutsceneBgmAction::Silence,
        "Ending Staff Roll: Track 0 Maria (Promise), Track 1 Rebirth, Track 2 Water, Track 3 Leave",
    ),
    // `sh2pc.exe` `0x005744ec` (Stage 52 `Stg_end_dog`): `SeBgmChange` case 52 -> Page 0 (Silence; self-contained Bink audio).
    cutscene_entry(
        "end_dog",
        "end_dog.bik",
        0,
        52,
        0,
        CutsceneBgmAction::Silence,
        "Dog Ending Credits: Mira the Shiba Inu control room - Comedic polka music",
    ),
    // `sh2pc.exe` `0x00573ae0` (Stage 54 `Stg_maria_town`): `SeBgmCall(0)` at `0x005738f7` -> Page 0 (Silence; self-contained Bink audio).
    cutscene_entry(
        "end_wish",
        "end_wish.bik",
        0,
        54,
        0,
        CutsceneBgmAction::Silence,
        "Born From A Wish Ending: Maria resolves to meet James at Rosewater Park",
    ),
    // Final Credits Roll (Stage 48): self-contained Bink audio.
    cutscene_entry(
        "credits",
        "credits.bik",
        0,
        48,
        0,
        CutsceneBgmAction::Silence,
        "Final Credits Roll: Akira Yamaoka post-game staff crawl",
    ),
    // Exhibition / teaser trailers (`sh2pc.exe` `PTR_s_d__data_movie_sh2e3_bik_007afbac` `0x0043e650`): self-contained Bink audio.
    cutscene_entry(
        "sh2e3",
        "sh2e3.bik",
        0,
        0,
        0,
        CutsceneBgmAction::Silence,
        "Silent Hill 2 Tokyo Game Show & E3 2001 Reveal Exhibition Trailer",
    ),
    cutscene_entry(
        "sh3e3",
        "sh3e3.bik",
        0,
        0,
        0,
        CutsceneBgmAction::Silence,
        "Silent Hill 3 E3 2002 Announcement Trailer - Youre Not Here",
    ),
    cutscene_entry(
        "sh3tgs",
        "sh3tgs.bik",
        0,
        0,
        0,
        CutsceneBgmAction::Silence,
        "Silent Hill 3 Tokyo Game Show 2002 Teaser Trailer",
    ),
];

/// Looks up a [`CutsceneAudioMapping`] by movie ID (`"toilet"`) or filename (`"toilet.bik"` / `"toilet.sfd"`).
pub fn find_cutscene_audio_mapping(id_or_filename: &str) -> Option<&'static CutsceneAudioMapping> {
    let clean = id_or_filename
        .trim()
        .trim_end_matches(".bik")
        .trim_end_matches(".sfd");
    CUTSCENE_AUDIO_MAP.iter().find(|m| {
        m.id.eq_ignore_ascii_case(clean) || m.fmv_filename.eq_ignore_ascii_case(id_or_filename)
    })
}

fn resolve_case_insensitive_in_dir(base_dir: &Path, rel_path: &str) -> Option<PathBuf> {
    let clean = rel_path.trim_start_matches(['/', '\\']).replace('\\', "/");
    let direct = base_dir.join(&clean);
    if direct.exists() {
        return Some(direct);
    }

    // Fallback: case-insensitive directory and filename traversal for Linux filesystems
    let mut current = base_dir.to_path_buf();
    for part in clean.split('/').filter(|s| !s.is_empty()) {
        let next = current.join(part);
        if next.exists() {
            current = next;
            continue;
        }
        let entries = std::fs::read_dir(&current).ok()?;
        let mut matched = None;
        for entry in entries.flatten() {
            let file_name = entry.file_name();
            if file_name.to_string_lossy().eq_ignore_ascii_case(part) {
                matched = Some(entry.path());
                break;
            }
        }
        current = matched?;
    }

    if current.exists() {
        Some(current)
    } else {
        None
    }
}

/// Resolves a BGM `.adx` or `.aix` stream path according to the requested [`AudioPackSource`]
/// (`Auto` / `Sh2eeLossless` prefers `sh2e/sound/adx` at 48 kHz; `Ps2Original` prefers `data/sound/adx`).
pub fn resolve_bgm_stream_path_for_source(
    game_root: impl AsRef<Path>,
    rel_bgm_path: &str,
    source: AudioPackSource,
) -> Option<PathBuf> {
    let root = game_root.as_ref();
    let ee_dir = root.join("sh2e").join("sound").join("adx");
    let data_dir = root.join("data").join("sound").join("adx");
    let direct_dir = root.join("sound").join("adx");

    let search_dirs = match source {
        AudioPackSource::Auto | AudioPackSource::Sh2eeLossless => [ee_dir, data_dir, direct_dir],
        AudioPackSource::Ps2Original => [data_dir, ee_dir, direct_dir],
    };

    for dir in &search_dirs {
        if let Some(found) = resolve_case_insensitive_in_dir(dir, rel_bgm_path) {
            return Some(found);
        }
    }
    None
}

/// Resolves a BGM `.adx` or `.aix` stream path using [`AudioPackSource::EnhancedLossless`] preference.
pub fn resolve_bgm_stream_path(game_root: impl AsRef<Path>, rel_bgm_path: &str) -> Option<PathBuf> {
    resolve_bgm_stream_path_for_source(game_root, rel_bgm_path, AudioPackSource::EnhancedLossless)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bgm_data::{bgm_page_entry, find_bgm_file_by_load_id};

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
}

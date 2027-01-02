//! Retail `.mes` FMV subtitle tables, message parser, and cached cue lookup.

use super::header::BinkHeader;
use super::subtitles_static::active_subtitle_for_frame;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// Retail subtitle table of one movie (see [`RETAIL_FMV_SUBTITLES`]).
#[derive(Debug, Clone, Copy)]
pub struct RetailSubtitleTable {
    /// Movie stem.
    pub movie: &'static str,
    /// Stage message file stem (`stage_<stem>_msg_e.mes`) that the owning stage program has loaded.
    pub message_file: &'static str,
    /// First message number (the third argument of `0x4a2fc0`).
    pub first_message: usize,
    /// `{start, end}` NTSC frames per message (the table the stage passes to `0x43dc20`).
    pub frames: &'static [(u16, u16)],
}

/// Subtitle tables extracted from `sh2pc.exe` (callers of `0x4a2fc0` in the stage programs; the exe
/// addresses are noted per entry). Movies not listed (`toilet`, `water`, `gero`, `flash`, endings,
/// credits, ...) have no retail subtitles.
pub const RETAIL_FMV_SUBTITLES: &[RetailSubtitleTable] = &[
    // table at 0x8d1570
    RetailSubtitleTable {
        movie: "rouya",
        message_file: "prison_n",
        first_message: 13,
        frames: &[
            (63, 174),
            (174, 285),
            (348, 495),
            (570, 657),
            (657, 759),
            (795, 891),
            (891, 960),
            (960, 1104),
            (1104, 1203),
            (1203, 1296),
            (1296, 1386),
            (1386, 1500),
            (1500, 1614),
            (1647, 1770),
            (1770, 1896),
            (1941, 2049),
            (2049, 2130),
            (2130, 2265),
        ],
    },
    // table at 0x8d3580
    RetailSubtitleTable {
        movie: "korosu_a",
        message_file: "prison_n",
        first_message: 13,
        frames: &[(249, 375), (375, 480)],
    },
    // table at 0x8d35b8
    RetailSubtitleTable {
        movie: "korosu_b",
        message_file: "prison_n",
        first_message: 25,
        frames: &[
            (24, 78),
            (78, 237),
            (237, 300),
            (300, 420),
            (420, 519),
            (519, 570),
            (570, 612),
            (660, 744),
        ],
    },
    // table at 0x8d54e8
    RetailSubtitleTable {
        movie: "saikai",
        message_file: "hospital_bf_b",
        first_message: 7,
        frames: &[
            (0, 45),
            (45, 90),
            (90, 255),
            (255, 300),
            (348, 477),
            (501, 528),
            (528, 585),
            (585, 678),
            (678, 744),
            (744, 819),
            (819, 918),
            (918, 1035),
            (1035, 1188),
            (1230, 1284),
            (1284, 1344),
            (1344, 1413),
            (1413, 1572),
            (1572, 1692),
            (1692, 1800),
            (1800, 1896),
        ],
    },
    // table at 0x8ddea4
    RetailSubtitleTable {
        movie: "deai",
        message_file: "town_west",
        first_message: 23,
        frames: &[
            (12, 54),
            (246, 327),
            (327, 405),
            (405, 522),
            (522, 582),
            (582, 708),
            (708, 798),
            (798, 873),
            (873, 966),
        ],
    },
    // table at 0x8dddf4
    RetailSubtitleTable {
        movie: "hei",
        message_file: "town_west",
        first_message: 13,
        frames: &[
            (36, 174),
            (174, 210),
            (210, 306),
            (306, 429),
            (429, 522),
            (522, 606),
            (606, 708),
            (708, 774),
            (774, 804),
            (804, 873),
        ],
    },
    // table at 0x8e06c4
    RetailSubtitleTable {
        movie: "knife",
        message_file: "apart_w1f",
        first_message: 12,
        frames: &[(201, 279)],
    },
    // table at 0x8e75f0
    RetailSubtitleTable {
        movie: "hakaba",
        message_file: "forest",
        first_message: 5,
        frames: &[(564, 624), (630, 720), (720, 831), (831, 921), (987, 1026)],
    },
    // table at 0x8c9288
    RetailSubtitleTable {
        movie: "murder",
        message_file: "hotel_3f_f",
        first_message: 5,
        frames: &[
            (45, 195),
            (258, 375),
            (375, 459),
            (459, 501),
            (501, 636),
            (636, 723),
            (723, 807),
            (807, 948),
        ],
    },
];

/// Parses a retail `data/etc/message/*.mes` file into one string per message (pages joined with
/// `'\n'`, lines separated by `'\n'`), delegating to the 1:1 multi-language [`crate::formats::mes::parse_mes`]
/// decoder (`SLUS_202.28` `fontPrintStrMain` `0x001b4a10` + `dicTransCode` `0x00171d90`).
pub fn parse_mes_messages(d: &[u8]) -> Vec<String> {
    match crate::formats::mes::parse_mes(d) {
        Ok(table) => table
            .messages
            .into_iter()
            .map(|m| m.pages.join("\n"))
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// One retail subtitle cue: NTSC frame window plus the message text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetailSubtitleCue {
    /// Exclusive start frame (retail shows the cue once the frame index is greater than this).
    pub start_ntsc_frame: u32,
    /// Inclusive end frame.
    pub end_ntsc_frame: u32,
    /// Subtitle text (lines separated by `'\n'`).
    pub text: String,
}

/// Locates the game root (the folder holding `data/` and `sh2e/`) from a movie path such as
/// `<root>/data/movie/x.bik` or `<root>/sh2e/movie/x.bik`, or searches candidate roots in the workspace.
pub fn game_root_from_movie_path(movie_path: &Path) -> Option<PathBuf> {
    if let Some(parent_root) = movie_path
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
    {
        if retail_messages_available(parent_root) {
            return Some(parent_root.to_path_buf());
        }
    }
    // Check known candidate paths relative to cwd or repository
    let resolver = crate::resolver::AssetPathResolver::resolve();
    if retail_messages_available(&resolver.game_root) {
        return Some(resolver.game_root);
    }
    None
}

fn read_retail_message_file_for_language(
    root: &Path,
    stem: &str,
    lang_code: char,
    prefer_sh2ee: bool,
) -> Option<Vec<u8>> {
    let en_name = format!("stage_{stem}_msg_e.mes");
    let code = lang_code.to_ascii_lowercase();
    let dirs: &[&str] = if prefer_sh2ee {
        &["sh2e/etc/message", "data/etc/message"]
    } else {
        &["data/etc/message"]
    };
    if code != 'e' {
        let loc_name = crate::formats::mes::localize_mes_path(&en_name, code);
        if let Some(bytes) = dirs
            .iter()
            .find_map(|dir| std::fs::read(root.join(dir).join(&loc_name)).ok())
        {
            return Some(bytes);
        }
    }
    dirs.iter()
        .find_map(|dir| std::fs::read(root.join(dir).join(&en_name)).ok())
}

/// True when the retail message folder exists under `root`.
pub fn retail_messages_available(root: &Path) -> bool {
    root.join("data/etc/message").is_dir() || root.join("sh2e/etc/message").is_dir()
}

/// Builds the retail cues of `movie_id` from the localized `.mes` file for `lang_code`
/// (`'e'`, `'j'`, `'f'`, `'g'`, `'i'`, `'s'`), with explicit `prefer_sh2ee` gating so strict
/// Vanilla mode never loads `sh2e/etc/message` overrides (`SH2-262`, `SH2-544`).
pub fn load_retail_subtitles_for_language_with_sh2ee(
    root: &Path,
    movie_id: &str,
    lang_code: char,
    prefer_sh2ee: bool,
) -> Option<Vec<RetailSubtitleCue>> {
    let table = RETAIL_FMV_SUBTITLES.iter().find(|t| t.movie == movie_id)?;
    let msgs = parse_mes_messages(&read_retail_message_file_for_language(
        root,
        table.message_file,
        lang_code,
        prefer_sh2ee,
    )?);
    let mut en_fallback: Option<Vec<String>> = None;
    let mut cues = Vec::with_capacity(table.frames.len());
    for (i, &(s, e)) in table.frames.iter().enumerate() {
        let idx = table.first_message + i;
        let text = match msgs.get(idx).filter(|t| !t.is_empty()) {
            Some(t) => t.clone(),
            None if !lang_code.eq_ignore_ascii_case(&'e') => {
                let fallback = en_fallback.get_or_insert_with(|| {
                    read_retail_message_file_for_language(
                        root,
                        table.message_file,
                        'e',
                        prefer_sh2ee,
                    )
                    .map(|b| parse_mes_messages(&b))
                    .unwrap_or_default()
                });
                fallback.get(idx)?.clone()
            }
            None => return None,
        };
        cues.push(RetailSubtitleCue {
            start_ntsc_frame: s as u32,
            end_ntsc_frame: e as u32,
            text,
        });
    }
    Some(cues)
}

/// Builds the retail cues of `movie_id` from the localized `.mes` file for `lang_code`
/// (`'e'`, `'j'`, `'f'`, `'g'`, `'i'`, `'s'`), falling back cleanly to English (`_e.mes`) if
/// the localized file or a specific message ID is missing (`SH2-262`).
pub fn load_retail_subtitles_for_language(
    root: &Path,
    movie_id: &str,
    lang_code: char,
) -> Option<Vec<RetailSubtitleCue>> {
    load_retail_subtitles_for_language_with_sh2ee(root, movie_id, lang_code, true)
}

/// Builds the English (`_e.mes`) retail cues of `movie_id` from the retail rip at `root`.
pub fn load_retail_subtitles(root: &Path, movie_id: &str) -> Option<Vec<RetailSubtitleCue>> {
    load_retail_subtitles_for_language(root, movie_id, 'e')
}

type RetailCueCache = Mutex<
    Vec<(
        (PathBuf, String, char, bool),
        Option<Arc<Vec<RetailSubtitleCue>>>,
    )>,
>;
const MAX_RETAIL_CUE_CACHE_ENTRIES: usize = 32;

fn retail_cues_cached(
    root: &Path,
    movie_id: &str,
    lang_code: char,
    prefer_sh2ee: bool,
) -> Option<Arc<Vec<RetailSubtitleCue>>> {
    static CACHE: OnceLock<RetailCueCache> = OnceLock::new();
    let mut entries = CACHE.get_or_init(Default::default).lock().ok()?;
    let code = lang_code.to_ascii_lowercase();
    let key = (root.to_path_buf(), movie_id.to_string(), code, prefer_sh2ee);

    if let Some(pos) = entries.iter().position(|(k, _)| k == &key) {
        let entry = entries.remove(pos);
        let val = entry.1.clone();
        entries.push(entry);
        return val;
    }

    let loaded = load_retail_subtitles_for_language_with_sh2ee(root, movie_id, code, prefer_sh2ee)
        .map(Arc::new);
    if entries.len() >= MAX_RETAIL_CUE_CACHE_ENTRIES {
        entries.remove(0);
    }
    entries.push((key, loaded.clone()));
    loaded
}

/// Localized subtitle text for a movie frame with explicit `prefer_sh2ee` override gating
/// (`SH2-544`), falling back cleanly to English `_e.mes` or built-in static cues if absent.
pub fn active_subtitle_text_for_language_with_sh2ee(
    movie_id: &str,
    header: &BinkHeader,
    video_frame: u32,
    movie_path: Option<&Path>,
    lang_code: char,
    prefer_sh2ee: bool,
) -> Option<String> {
    let ntsc = header.subtitle_ntsc_frame(video_frame);
    if let Some(root) = movie_path.and_then(game_root_from_movie_path) {
        if retail_messages_available(&root) {
            let cues = retail_cues_cached(&root, movie_id, lang_code, prefer_sh2ee)?;
            return cues
                .iter()
                .find(|c| ntsc > c.start_ntsc_frame && ntsc <= c.end_ntsc_frame)
                .map(|c| c.text.clone());
        }
    }
    active_subtitle_for_frame(movie_id, header, video_frame).map(str::to_string)
}

/// Localized subtitle text for a movie frame (`lang_code` in `'e' | 'j' | 'f' | 'g' | 'i' | 's'`),
/// falling back cleanly to English `_e.mes` or built-in static cues if retail messages are absent.
pub fn active_subtitle_text_for_language(
    movie_id: &str,
    header: &BinkHeader,
    video_frame: u32,
    movie_path: Option<&Path>,
    lang_code: char,
) -> Option<String> {
    active_subtitle_text_for_language_with_sh2ee(
        movie_id,
        header,
        video_frame,
        movie_path,
        lang_code,
        true,
    )
}

/// Subtitle text for a movie frame in English (`_e.mes`): the retail table and `.mes` text when
/// the retail rip is found next to `movie_path`, otherwise built-in fallback cues.
pub fn active_subtitle_text(
    movie_id: &str,
    header: &BinkHeader,
    video_frame: u32,
    movie_path: Option<&Path>,
) -> Option<String> {
    active_subtitle_text_for_language(movie_id, header, video_frame, movie_path, 'e')
}

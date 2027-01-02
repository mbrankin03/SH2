//! Cutscene descriptor catalog (`DramaDemoPlayInfo`, `DRAMA_DEMO_CATALOG`), subtitle timing windows
//! (`SubtitleWindow`, `adr_msg_time`), and hybrid sequence step chains (`SH2-63`, `SH2-248`).
//!
//! Decomposed by act/region (`AGENTS.md` §2):
//! - [`act1_intro`]: Prologue, Observation Deck, Graveyard, Town East (`demo_no` `1..=8, 42`).
//! - [`act1_apartments`]: Wood Side & Blue Creek Apartments (`demo_no` `9..=20`).
//! - [`act1_hospital`]: Town West, Rosewater Park & Bowling Alley (`demo_no` `21, 22, 25, 26`).
//! - [`act2`]: Labyrinth, Lakeview Hotel, Endings & *Born from a Wish* (`demo_no` `45..=102`).
//! - [`sequences`]: Hybrid `.dds` + `.bik` FMV sequence chains (`CutsceneSequenceStep`).

mod act1_apartments;
mod act1_hospital;
mod act1_intro;
mod act2;
mod sequences;

pub use act1_apartments::{
    SUBTITLES_GERO_EDI, SUBTITLES_HEI_LAU, SUBTITLES_KAGIKERI, SUBTITLES_KAO, SUBTITLES_KNIFE_AGL,
    SUBTITLES_SANKAKU1,
};
pub use act1_hospital::{
    SUBTITLES_BP_EDI_1, SUBTITLES_BP_EDI_2, SUBTITLES_DEAI, SUBTITLES_DEAI_C,
    SUBTITLES_MAR_DEAI_FULL,
};
pub use act1_intro::{
    SUBTITLES_FIRST_BATTLE, SUBTITLES_FIRST_TOILET, SUBTITLES_HAKA_AGL, SUBTITLES_HAKA_AGL_H,
    SUBTITLES_HAKA_AGL_I, SUBTITLES_TENBOU,
};
pub use act2::{
    SUBTITLES_FIRE_AGL, SUBTITLES_FUKATSU_A, SUBTITLES_GEKIJOU_A, SUBTITLES_KILLER_EDI,
    SUBTITLES_MAR_SAIKAI, SUBTITLES_MRY_YARINAOSHI_A, SUBTITLES_PAPA_AGL, SUBTITLES_PIANO_LAU,
    SUBTITLES_PIANO_LAU_E, SUBTITLES_RADIO_GERO, SUBTITLES_TOMATTA, SUBTITLES_VTR,
};
pub(in crate::cutscene) use sequences::{SEQ_EDI_KOROSU, SEQ_ROUYA};

use serde::{Deserialize, Serialize};

use super::anim_info::demo_fov_scale_for_demo_no;
use super::VOICE_AFS_STREAM_BASE;

/// Subtitle timing window (`adr_msg_time` entry `{ u16 start_frame, u16 end_frame }` in `Event/demoview.c`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtitleWindow {
    /// 0-based offset added to `DramaDemoPlayInfo::msg_start` to select the `.mes` message ID.
    pub msg_offset: u16,
    /// Inclusive start frame (at 30 FPS `msg_frame`).
    pub start_frame: u16,
    /// Exclusive end frame (at 30 FPS `msg_frame`).
    pub end_frame: u16,
}

impl SubtitleWindow {
    /// Creates a new subtitle timing window (`[start_frame, end_frame)` at 30 FPS).
    pub const fn new(msg_offset: u16, start_frame: u16, end_frame: u16) -> Self {
        Self {
            msg_offset,
            start_frame,
            end_frame,
        }
    }

    /// Returns `true` if `msg_frame` falls within `[start_frame, end_frame)`.
    #[inline]
    pub fn is_active_at(self, msg_frame: f32) -> bool {
        msg_frame >= (self.start_frame as f32) && msg_frame < (self.end_frame as f32)
    }
}

/// Hybrid cutscene/movie step in a chained sequence (e.g., `deai` Rosewater Park Maria meeting,
/// `vtr` Room 312 Videotape, `bp_edi` Bowling Alley, or Endings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CutsceneSequenceStep {
    /// Play an in-engine real-time 3D `.dds` cutscene (`demo_no`).
    InEngineDemo { demo_no: u16 },
    /// Play an in-engine real-time 3D `.dds` cutscene disambiguated by short catalog `id` when
    /// multiple retail segments share the same `demo_no` (e.g. `demo_no = 56`:
    /// `edi_korosu_a` -> `korosu_a.bik` -> `edi_korosu_c` -> `korosu_b.bik` -> `edi_korosu_e`,
    /// `sh2pc.exe` `0x00584e9a` / `0x00584f87` / `0x0058504e`, `SH2-541`).
    InEngineDemoById { demo_no: u16, id: &'static str },
    /// Play a pre-rendered Bink `.bik` / `.mp4` FMV movie (`"deai.bik"`, `"murder.bik"`, etc.).
    FmvMovie { movie_id: &'static str },
    /// Play a voice-only `.mes` subtitle sequence without a `.dds` script (`SubtitlesExec`).
    VoiceOnly {
        stream_no: i32,
        mes_path: &'static str,
        msg_start: u16,
    },
}

impl CutsceneSequenceStep {
    /// Returns the `demo_no` if this step is an in-engine `.dds` cutscene (`InEngineDemo` or
    /// `InEngineDemoById`).
    #[inline]
    #[must_use]
    pub const fn in_engine_demo_no(&self) -> Option<u16> {
        match *self {
            Self::InEngineDemo { demo_no } | Self::InEngineDemoById { demo_no, .. } => {
                Some(demo_no)
            }
            Self::FmvMovie { .. } | Self::VoiceOnly { .. } => None,
        }
    }
}

/// Static descriptor for an in-engine real-time 3D cutscene (`DramaDemoPlayInfo` in `Event/demoview.c`).
#[derive(Debug, Clone, Copy)]
pub struct DramaDemoPlayInfo {
    /// Engine cutscene identifier (`demo_no`, `1..=130`).
    pub demo_no: u16,
    /// Short identifier matching the demo folder name (e.g. `"tenbou"`, `"haka_agl"`, `"vtr"`).
    pub id: &'static str,
    /// Human-readable title for HUD & debug inspection.
    pub title: &'static str,
    /// Relative path to the `.dds` cutscene script file.
    pub dds_path: &'static str,
    /// Relative path to the stage `.map` geometry file under `data/` (e.g. `"bg/er/er01.map"`, `"bg/ob/ob01.map"`).
    pub stage_map_path: &'static str,
    /// Stage prefix used for SH2:EE HD `.tex` overrides (e.g. `"er01"`, `"ob01"`, `"ca11"`).
    pub stage_name: &'static str,
    /// Relative path to the stage `.mes` dialogue file (e.g. `"data/etc/message/stage_observation_msg_e.mes"`).
    pub mes_path: &'static str,
    /// Starting message index inside `mes_path` (`msg_start`).
    pub msg_start: u16,
    /// Subtitle timing intervals (`adr_msg_time`).
    pub subtitle_windows: &'static [SubtitleWindow],
    /// Voice stream number (`60000 + afs_index` in `voice.afs` per `sh2pc.exe` `FUN_00514b40`
    /// `0x00514b40` `param_1 - 60000` and `SLUS_202.28` `shSdCallCheck` `0x00290e60`, or `0` if silent).
    pub stream_no: i32,
    /// 30 FPS scene frame at which the voice stream begins playing (`stream_start`, e.g. `246.0f`
    /// at `sh2pc.exe` `0x008e7eec` for `first_toilet`, `570.0f` at `0x008e7b04` for `tenbou`).
    pub stream_start: i16,
    /// Pre-roll seek offset in 30 FPS frames into the `voice.afs` stream when playback starts.
    ///
    /// Non-zero only when retail `ev_prog` starts the `voice.afs` stream via `FUN_004a02c0` before
    /// launching `DramaDemoMain` (specifically `piano_lau_b`, `sh2pc.exe` Stage 40 `ev_prog`
    /// `0x0057bd25..0x0057bd87`, which waits until `FUN_004a0300() > 212.0f` at `0x00715d00`,
    /// `7.067 s` solo piano intro into `voice.afs[105]`, before calling `DramaDemoMain(0x008cbea8)`).
    pub stream_seek_frames: u16,
    /// Starting 30 FPS frame offset inside shared multi-segment `.anm` and `.cls` files
    /// (e.g. `1546` for `mar_deai_e`, `438` for `papa_agl`, `292` for `hei_lau_b`, `1679` for `piano_lau_e`).
    pub anm_frame_offset: u16,
    /// Stage world X coordinate offset applied to camera, lights, and actors (`offset_x`).
    pub offset_x: f32,
    /// Stage world Z coordinate offset applied to camera, lights, and actors (`offset_z`).
    pub offset_z: f32,
    /// Optional hybrid sequence chain when this cutscene transitions directly into/from an FMV or part B.
    pub sequence_chain: &'static [CutsceneSequenceStep],
}

impl DramaDemoPlayInfo {
    /// Returns the 0-based entry index in `data/sound/adx/voice/voice.afs` if `stream_no >= 60000`.
    #[inline]
    pub const fn voice_afs_index(&self) -> Option<usize> {
        if self.stream_no >= VOICE_AFS_STREAM_BASE {
            Some((self.stream_no - VOICE_AFS_STREAM_BASE) as usize)
        } else {
            None
        }
    }

    /// Returns the `voice.afs` pre-roll seek offset in seconds (`stream_seek_frames / 30.0`).
    #[inline]
    pub const fn stream_seek_secs(&self) -> f64 {
        (self.stream_seek_frames as f64) / (super::CUTSCENE_NATIVE_FPS as f64)
    }

    /// Returns the per-demo playback FOV scale multiplier (`1.0`, `1.1`, `0.91`, or `1.5`;
    /// `sh2pc.exe` `FUN_004a13c0`, `.data` `0x0088fa44..0x0088fa4c`).
    #[inline]
    pub const fn fov_scale(&self) -> f32 {
        demo_fov_scale_for_demo_no(self.demo_no)
    }

    /// Returns `true` if subtitles are forced on regardless of user subtitle settings
    /// (`demo_no == 77` `radio_gero` in `DramaDemoMessage` at `0x1b1f80`).
    #[inline]
    pub const fn forces_subtitles(&self) -> bool {
        self.demo_no == 77
    }
}

const TOTAL_DRAMA_DEMOS: usize = act1_intro::DEMOS.len()
    + act1_apartments::DEMOS.len()
    + act1_hospital::DEMOS.len()
    + act2::DEMOS.len();

const fn build_drama_demo_catalog() -> [DramaDemoPlayInfo; TOTAL_DRAMA_DEMOS] {
    let mut out = [act1_intro::DEMOS[0]; TOTAL_DRAMA_DEMOS];
    let mut dst = 0;

    let mut i = 0;
    while i < act1_intro::DEMOS.len() {
        out[dst] = act1_intro::DEMOS[i];
        dst += 1;
        i += 1;
    }
    i = 0;
    while i < act1_apartments::DEMOS.len() {
        out[dst] = act1_apartments::DEMOS[i];
        dst += 1;
        i += 1;
    }
    i = 0;
    while i < act1_hospital::DEMOS.len() {
        out[dst] = act1_hospital::DEMOS[i];
        dst += 1;
        i += 1;
    }
    i = 0;
    while i < act2::DEMOS.len() {
        out[dst] = act2::DEMOS[i];
        dst += 1;
        i += 1;
    }
    out
}

const DRAMA_DEMO_CATALOG_ARRAY: [DramaDemoPlayInfo; TOTAL_DRAMA_DEMOS] = build_drama_demo_catalog();

/// Curated catalog of major in-engine real-time 3D cutscenes (`DramaDemoPlayInfo`) across
/// *Letter from Silent Heaven* (`data/demo/`) and *Born from a Wish* (`data/demo2/`),
/// with exact `sh2pc.exe` `DramaDemo_PlayInfo` voice stream IDs, pre-roll start frames,
/// shared `.anm`/`.cls` sub-clip frame offsets, stage `.map` paths, and subtitle windows.
pub const DRAMA_DEMO_CATALOG: &[DramaDemoPlayInfo] = &DRAMA_DEMO_CATALOG_ARRAY;

/// Finds a cutscene descriptor across all unified cutscene catalogs (`DRAMA_DEMO_CATALOG`,
/// `DRAMA_DEMO_CATALOG_ACT1B`, `ACT2A_DRAMA_DEMO_CATALOG`, `ACT2B_DRAMA_DEMO_CATALOG`,
/// `BFW_DRAMA_DEMO_CATALOG`) by `demo_no`.
pub fn find_drama_demo_by_no(demo_no: u16) -> Option<&'static DramaDemoPlayInfo> {
    DRAMA_DEMO_CATALOG
        .iter()
        .chain(super::catalog_act1b::DRAMA_DEMO_CATALOG_ACT1B.iter())
        .chain(super::catalog_act2a::ACT2A_DRAMA_DEMO_CATALOG.iter())
        .chain(super::catalog_act2b::ACT2B_DRAMA_DEMO_CATALOG.iter())
        .chain(super::catalog_bfw::BFW_DRAMA_DEMO_CATALOG.iter())
        .find(|d| d.demo_no == demo_no)
}

/// Stage-aware cutscene lookup resolving cross-act `demo_no` reuse (e.g. `demo_no == 42`:
/// Stage 5 `machi.dds` vs. Stage 22 `go_to_ura_a.dds`), falling back to [`find_drama_demo_by_no`].
#[must_use]
pub fn find_drama_demo_for_stage(stage: u16, demo_no: u16) -> Option<&'static DramaDemoPlayInfo> {
    super::catalog_act1b::find_act1b_drama_demo_for_stage(stage, demo_no)
        .or_else(|| find_drama_demo_by_no(demo_no))
}

/// Finds a cutscene descriptor across all act catalogs by short ID (e.g. `"tenbou"`,
/// `"haka_agl"`, `"sankaku1"` / `"wp_closet"`, `"papa_agl"` / `"ug_angela"`, `"go_to_ura_a"`,
/// `"geki"`, `"henjee"`, `"what_amy"`, `"inai"`, `"nageru"`).
pub fn find_drama_demo_by_id(id: &str) -> Option<&'static DramaDemoPlayInfo> {
    let normalized = match id.trim() {
        s if s.eq_ignore_ascii_case("wp_closet") => "sankaku1",
        s if s.eq_ignore_ascii_case("ug_angela") => "papa_agl",
        s if s.eq_ignore_ascii_case("gekijou_a") => "what_amy",
        other => other,
    };
    DRAMA_DEMO_CATALOG
        .iter()
        .chain(super::catalog_act1b::DRAMA_DEMO_CATALOG_ACT1B.iter())
        .chain(super::catalog_act2a::ACT2A_DRAMA_DEMO_CATALOG.iter())
        .chain(super::catalog_act2b::ACT2B_DRAMA_DEMO_CATALOG.iter())
        .chain(super::catalog_bfw::BFW_DRAMA_DEMO_CATALOG.iter())
        .find(|d| d.id.eq_ignore_ascii_case(normalized))
}

/// Total number of entries across all unified cutscene catalogs (`DRAMA_DEMO_CATALOG`,
/// `DRAMA_DEMO_CATALOG_ACT1B`, `ACT2A_DRAMA_DEMO_CATALOG`, `ACT2B_DRAMA_DEMO_CATALOG`,
/// `BFW_DRAMA_DEMO_CATALOG`).
#[must_use]
pub const fn drama_demo_catalog_len() -> usize {
    DRAMA_DEMO_CATALOG.len()
        + super::catalog_act1b::DRAMA_DEMO_CATALOG_ACT1B.len()
        + super::catalog_act2a::ACT2A_DRAMA_DEMO_CATALOG.len()
        + super::catalog_act2b::ACT2B_DRAMA_DEMO_CATALOG.len()
        + super::catalog_bfw::BFW_DRAMA_DEMO_CATALOG.len()
}

/// Returns the unified catalog entry at `index` (`0..drama_demo_catalog_len()`).
#[must_use]
pub fn drama_demo_catalog_get(index: usize) -> Option<&'static DramaDemoPlayInfo> {
    let slices: [&[DramaDemoPlayInfo]; 5] = [
        DRAMA_DEMO_CATALOG,
        super::catalog_act1b::DRAMA_DEMO_CATALOG_ACT1B,
        super::catalog_act2a::ACT2A_DRAMA_DEMO_CATALOG,
        super::catalog_act2b::ACT2B_DRAMA_DEMO_CATALOG,
        super::catalog_bfw::BFW_DRAMA_DEMO_CATALOG,
    ];
    let mut rem = index;
    for slice in slices {
        if rem < slice.len() {
            return slice.get(rem);
        }
        rem -= slice.len();
    }
    None
}

/// Returns the unified catalog index matching short `id` (case-insensitive).
#[must_use]
pub fn drama_demo_catalog_position_by_id(id: &str) -> Option<usize> {
    let normalized = match id.trim() {
        s if s.eq_ignore_ascii_case("wp_closet") => "sankaku1",
        s if s.eq_ignore_ascii_case("ug_angela") => "papa_agl",
        s if s.eq_ignore_ascii_case("gekijou_a") => "what_amy",
        other => other,
    };
    DRAMA_DEMO_CATALOG
        .iter()
        .chain(super::catalog_act1b::DRAMA_DEMO_CATALOG_ACT1B.iter())
        .chain(super::catalog_act2a::ACT2A_DRAMA_DEMO_CATALOG.iter())
        .chain(super::catalog_act2b::ACT2B_DRAMA_DEMO_CATALOG.iter())
        .chain(super::catalog_bfw::BFW_DRAMA_DEMO_CATALOG.iter())
        .position(|d| d.id.eq_ignore_ascii_case(normalized))
}

/// Stage-aware unified catalog index lookup resolving cross-act `demo_no` reuse
/// (Stage 22 `demo_no == 42` -> `"go_to_ura_a"` vs. Stage 5 `demo_no == 42` -> `"machi"`).
#[must_use]
pub fn drama_demo_catalog_position_for_stage(stage: u16, demo_no: u16) -> Option<usize> {
    if stage == 22 && demo_no == 42 {
        return super::catalog_act1b::DRAMA_DEMO_CATALOG_ACT1B
            .iter()
            .position(|d| d.id == "go_to_ura_a")
            .map(|idx| DRAMA_DEMO_CATALOG.len() + idx);
    }
    DRAMA_DEMO_CATALOG
        .iter()
        .chain(super::catalog_act1b::DRAMA_DEMO_CATALOG_ACT1B.iter())
        .chain(super::catalog_act2a::ACT2A_DRAMA_DEMO_CATALOG.iter())
        .chain(super::catalog_act2b::ACT2B_DRAMA_DEMO_CATALOG.iter())
        .chain(super::catalog_bfw::BFW_DRAMA_DEMO_CATALOG.iter())
        .position(|d| d.demo_no == demo_no)
}

/// Stage-aware hybrid cutscene sequence chain lookup (`SH2-249`).
///
/// Disambiguates `demo_no == 42`: Stage 22 (`stg_hospital_1fw_b`) returns `SEQ_GO_TO_URA`
/// (`[42, 43]`), whereas Stage 5 (`stg_town_east` `machi.dds`) returns `&[]`.
#[must_use]
pub fn sequence_chain_for_stage_demo(stage: u16, demo_no: u16) -> &'static [CutsceneSequenceStep] {
    if let Some(info) = super::catalog_act1b::find_act1b_drama_demo_for_stage(stage, demo_no) {
        if !info.sequence_chain.is_empty() {
            return info.sequence_chain;
        }
    }
    sequence_chain_for_demo_no(demo_no)
}

/// Returns the 1:1 retail `CutsceneSequenceStep` chain for any `demo_no` (checking
/// `DRAMA_DEMO_CATALOG` first and falling back to retail FMV-chained demos not yet in the
/// curated 3D catalog: `56` `edi_korosu`, `63` `rouya`, and ending demos `90`/`91`/`93`/`95`/`97`/`98`/`105`).
#[must_use]
pub fn sequence_chain_for_demo_no(demo_no: u16) -> &'static [CutsceneSequenceStep] {
    if let Some(info) = find_drama_demo_by_no(demo_no) {
        if !info.sequence_chain.is_empty() {
            return info.sequence_chain;
        }
    }
    sequences::fallback_sequence_chain(demo_no)
}

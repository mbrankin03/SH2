//! 84-entry `DramaDemo_AnimInfo` table (`0x2ba080` in `SLUS_202.28`, `0x88ed20` in `sh2pc.exe`),
//! light distance decay ramp (`0x50cff0`), and per-demo FOV scale overrides (`SH2-63`).

mod table;

pub use table::DRAMA_DEMO_ANIM_INFO;

use serde::{Deserialize, Serialize};

/// Entry in the 84-element `DramaDemo_AnimInfo` table (`0x2ba080` in `SLUS_202.28`, `0x88ed20` in `sh2pc.exe`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DramaDemoAnimInfo {
    /// Actor node name in `.dds` header (up to 16 chars, e.g. `"hhh_jms_pos"`).
    pub actor_name: &'static str,
    /// Character kind identifier (`0x100` = James, `0x200` = Maria, `0x300` = Lying Figure, `0xD00` = Angela, `0xE00` = Laura, `0xF00` = Eddie, `0x1000` = Mary, `0x700` = Prop).
    pub kind_id: u16,
    /// Engine `ModelID` enum value (`1..=87`).
    pub model_id: u16,
    /// First animation ID (`aid`) triggered on the first `Key 0x11` event in the `.dds` script.
    pub start_aid: u16,
    /// Last animation ID (`aid`) in the sequential cutscene sub-clip chain.
    pub end_aid: u16,
    /// Relative `.mdl` asset path under `data/`.
    pub mdl_path: &'static str,
}

/// Looks up the [`DramaDemoAnimInfo`] entry for a `.dds` actor name (e.g. `"hhh_jms_pos"`).
pub fn find_drama_demo_anim_info(actor_name: &str) -> Option<&'static DramaDemoAnimInfo> {
    let trimmed = actor_name.trim_matches('\0').trim();
    DRAMA_DEMO_ANIM_INFO
        .iter()
        .find(|info| info.actor_name.eq_ignore_ascii_case(trimmed))
}

/// Derives the per-demo `.anm` and `.cls` file stems for a `.dds` actor node name within a demo folder.
///
/// For example, in `"data/demo/haka_agl/haka_agl.dds"`:
/// - `"hhh_jms_pos"` -> `("data/demo/haka_agl/hhh_jms.anm", Some("data/demo/haka_agl/hhh_jms.cls"))`
/// - `"agl_pos"` -> `("data/demo/haka_agl/agl.anm", Some("data/demo/haka_agl/agl.cls"))`
///
/// Cross-directory retail `File_Def` overrides verified against `sh2pc.exe` Stage 37 `ModelLoadInfo`
/// (matching `SLUS_202.28` 1:1):
/// - `#73 killer_edi_2` (`data/demo/killer_edi/killer_edi_2.dds`), `"lll_edi_pos"`:
///   `data/demo/killer_edi_d/lll_edi.anm` (`File_Def 0x007db9b4`, `ModelLoadInfo 0x008cd120`).
/// - `#75 killer_edi_4` (`data/demo/killer_edi_e/killer_edi_4.dds`), `"hhh_jms_pos"`:
///   `data/demo/killer_edi_i/hhh_jms.{anm,cls}` (`File_Def 0x007d55e4`/`0x007d55f4`,
///   `ModelLoadInfo 0x008cd364`/`0x008cd36c`).
pub fn derive_demo_actor_anm_and_cls_paths(
    dds_rel_path: &str,
    actor_name: &str,
) -> (String, Option<String>) {
    let dir = dds_rel_path
        .rsplit_once('/')
        .map(|(d, _)| d)
        .unwrap_or("data/demo");
    let trimmed = actor_name.trim_matches('\0').trim();
    let stem_raw = trimmed
        .strip_suffix("_pos")
        .or_else(|| trimmed.strip_suffix("_p"))
        .unwrap_or(trimmed);
    // Multi-instance actors (`mkn_1_pos`, `ike_2_pos`, `oni_1_pos`, `i_mtablet_1_pos`) share a single `.anm` stem
    let file_stem = stem_raw
        .strip_suffix("_1")
        .or_else(|| stem_raw.strip_suffix("_2"))
        .unwrap_or(stem_raw);

    // Cross-directory retail `File_Def` routes for Stage 37 Eddie Meat Locker DramaDemos (`SH2-523`).
    if dds_rel_path.ends_with("killer_edi_2.dds") && file_stem.eq_ignore_ascii_case("lll_edi") {
        return ("data/demo/killer_edi_d/lll_edi.anm".to_string(), None);
    }
    if dds_rel_path.ends_with("killer_edi_4.dds") && file_stem.eq_ignore_ascii_case("hhh_jms") {
        return (
            "data/demo/killer_edi_i/hhh_jms.anm".to_string(),
            Some("data/demo/killer_edi_i/hhh_jms.cls".to_string()),
        );
    }

    let anm_path = format!("{dir}/{file_stem}.anm");
    let has_cls = matches!(
        file_stem,
        "hhh_jms"
            | "hhl_jms"
            | "hhh_mar"
            | "agl"
            | "ragl"
            | "hhh_edi"
            | "rhhh_edi"
            | "lau"
            | "mry"
            | "mxx"
    );
    let cls_path = has_cls.then(|| format!("{dir}/{file_stem}.cls"));
    (anm_path, cls_path)
}

/// Authentic PS2/PC 9-bucket linear distance decay ramp table (`0x50cff0` in `sh2pc.exe`).
///
/// Each entry is `[near_distance, far_distance]` in PS2 world units (mm) selected by
/// `(trunc(light.range / 1500.0) as usize).clamp(0, 8)`.
pub const DEMO_LIGHT_DECAY_RAMP: [[f32; 2]; 9] = [
    [500.0, 2000.0],
    [1000.0, 3000.0],
    [1000.0, 4000.0],
    [1500.0, 4500.0],
    [1500.0, 5000.0],
    [1500.0, 5500.0],
    [2000.0, 6000.0],
    [2000.0, 6500.0],
    [3000.0, 7500.0],
];

/// Returns the `(near_decay, far_decay)` distance ramp for a point or spot light range
/// matching `DdsPlay` (`0x4a1240` in `sh2pc.exe`).
#[inline]
pub fn demo_light_decay_bounds(range: f32) -> (f32, f32) {
    let idx = ((range.max(0.0) / 1500.0).trunc() as usize).min(8);
    let pair = DEMO_LIGHT_DECAY_RAMP[idx];
    (pair[0], pair[1])
}

/// Per-demo FOV scale multiplier applied during cutscene playback, matching retail `sh2pc.exe`
/// `FUN_004a13c0` (`DdsPlay`, `docs/decomp/sh2pc/sh2pc_004a0000.c:1157-1170`).
///
/// # Binary Ground Truth (`sh2pc.exe` `.data`)
/// - `demo_no == 7`: `1.1` (`0x0088fa44`, IEEE-754 `0x3f8ccccd`)
/// - `demo_no == 90 | 93` (`0x5a | 0x5d`): `0.91` (`0x0088fa48`, IEEE-754 `0x3f68f5c3`)
/// - `demo_no == 100`: `1.5` (`0x0088fa4c`, IEEE-754 `0x3fc00000`)
/// - All other demos: `1.0`
///
/// # Prototype vs. Retail Drift
/// In the Jul 13, 2001 PS2 prototype `SLUS_202.28` (`DdsPlay` `0x001b1980`,
/// `Event/demoview.c:430-436`), `_VbScreenInfo = fVar13 * 1.14702` was written directly with no
/// per-demo scale switch. The per-demo multipliers above were added between the prototype and
/// retail `sh2pc.exe`.
#[inline]
pub const fn demo_fov_scale_for_demo_no(demo_no: u16) -> f32 {
    match demo_no {
        7 => 1.1,
        90 | 93 => 0.91,
        100 => 1.5,
        _ => 1.0,
    }
}

/// Per-demo FOV scale multiplier applied when skipping to the final cutscene frame, matching
/// retail `sh2pc.exe` `FUN_004a09f0` (`DramaDemoSkipLast`,
/// `docs/decomp/sh2pc/sh2pc_004a0000.c:688-691`).
///
/// # Binary Ground Truth (`sh2pc.exe` `.data`)
/// - `demo_no == 7`: `1.15` (`0x0088fa40`, IEEE-754 `0x3f933333`)
/// - All other demos: `1.0`
///
/// # Prototype vs. Retail Drift
/// In `SLUS_202.28` (`DramaDemoSkipLast` `0x001b2f10`, `Event/demoview.c:920-926`),
/// `_VbScreenInfo = fVar1 * 1.14702` had no `demo_no == 7` scale override.
#[inline]
pub const fn demo_skip_last_fov_scale_for_demo_no(demo_no: u16) -> f32 {
    match demo_no {
        7 => 1.15,
        _ => 1.0,
    }
}

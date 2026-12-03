//! Authentic PS2 (`SLUS_202.28`) and PC (`sh2pc.exe`) named sub-clip definitions for the
//! 3D Model, Animation & Texture Viewer (`SH2-34` / `SH2-36` / `SH2-57`).
//!
//! Maps each `.anm` track in [`crate::model_viewer::BESTIARY_CATALOG`] to its exact PS2 `aid`
//! sub-clip frame ranges and native playback speeds (`fps`).

mod creatures_weapons;
mod npc_angela_eddie;
mod npc_laura_mary;

use creatures_weapons::*;
use npc_angela_eddie::*;
use npc_laura_mary::*;
use sh2_core::animation::AnimationClip;

/// A named PS2 animation sub-clip within a multi-clip `.anm` file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewerSubClip {
    /// Human-readable label including the PS2 `aid` and motion description.
    pub label: &'static str,
    /// Frame range `[start_frame..=end_frame]`, native PS2 FPS, and loop flag.
    pub clip: AnimationClip,
}

impl ViewerSubClip {
    pub const fn new(label: &'static str, clip: AnimationClip) -> Self {
        Self { label, clip }
    }
}

/// Returns the slice of named PS2 animation sub-clips for a given `(model_id, anm_rel_path)` pair.
pub fn sub_clips_for_anm(model_id: &str, anm_rel_path: &str) -> &'static [ViewerSubClip] {
    match (model_id, anm_rel_path) {
        ("agl", "data/chr/agl/p_agl.anm") => AGL_PLAY_SUBCLIPS,
        ("agl", "data/demo/haka_agl/agl.anm") => AGL_HAKA_SUBCLIPS,
        ("agl", "data/demo/knife_agl/agl.anm") => AGL_KNIFE_SUBCLIPS,
        ("agl", "data/demo/papa_agl/agl.anm") => AGL_PAPA_SUBCLIPS,
        ("agl", "data/demo/fire_agl/agl.anm") => AGL_FIRE_SUBCLIPS,

        ("hhh_edi", "data/chr/edi/p_edi.anm") => EDI_PLAY_SUBCLIPS,
        ("hhh_edi", "data/demo/gero_edi/hhh_edi.anm") => EDI_GERO_SUBCLIPS,
        ("hhh_edi", "data/demo/edi_korosu/hhh_edi.anm") => EDI_KOROSU_SUBCLIPS,
        ("hhh_edi", "data/demo/bp_edi_1/hhh_edi.anm") => EDI_BP1_SUBCLIPS,
        ("hhh_edi", "data/demo/bp_edi_2/hhh_edi.anm") => EDI_BP2_SUBCLIPS,
        ("hhh_edi", "data/demo/killer_edi/hhh_edi.anm") => EDI_KILLER_SUBCLIPS,
        ("hhh_edi", "data/demo/killer_edi_e/hhh_edi.anm") => EDI_KILLER_E_SUBCLIPS,
        ("hhh_edi", "data/demo/killer_edi_i/hhh_edi.anm") => EDI_KILLER_I_SUBCLIPS,

        ("lll_edi", "data/chr/edi/lll_edi.anm") => EDB_BOSS_SUBCLIPS,
        ("lll_edi", "data/demo/killer_edi_d/lll_edi.anm") => EDB_DEATH_SUBCLIPS,

        ("lau", "data/chr/lau/p_lau.anm") => LAU_PLAY_SUBCLIPS,
        ("lau", "data/demo/kagikeri/lau.anm") => LAU_KAGIKERI_SUBCLIPS,
        ("lau", "data/demo/hei_lau/lau.anm") => LAU_HEI_SUBCLIPS,
        ("lau", "data/demo/bp_edi_1/lau.anm") => LAU_BP1_SUBCLIPS,
        ("lau", "data/demo/bp_edi_2/lau.anm") => LAU_BP2_SUBCLIPS,
        ("lau", "data/demo/hp_lau/lau.anm") => LAU_HP_SUBCLIPS,
        ("lau", "data/demo/lau_damasu/lau.anm") => LAU_DAMASU_SUBCLIPS,
        ("lau", "data/demo/lau_damasu_m/lau.anm") => LAU_DAMASU_M_SUBCLIPS,
        ("lau", "data/demo/piano_lau/lau.anm") => LAU_PIANO_SUBCLIPS,
        ("lau", "data/demo/room312/lau.anm") => LAU_ROOM312_SUBCLIPS,
        ("lau", "data/demo/exit/lau.anm") => LAU_EXIT_SUBCLIPS,
        ("lau", "data/demo/mry_yarinaoshi_i/lau.anm") => LAU_YARINAOSHI_SUBCLIPS,

        ("mry", "data/chr/mry/p_mry.anm") => MRY_PLAY_SUBCLIPS,
        ("mry", "data/demo/fukatsu_a/mry.anm") => MRY_FUKATSU_SUBCLIPS,
        ("mry", "data/demo/jisatsu_a/mry.anm") => MRY_JISATSU_SUBCLIPS,
        ("mry", "data/demo/mar_isho_a/mry.anm") => MRY_MAR_ISHO_SUBCLIPS,
        ("mry", "data/demo/mry_yarinaoshi_a/mry.anm") => MRY_YARINAOSHI_SUBCLIPS,

        ("scu", "data/chr/scu/scu.anm") => SCU_SUBCLIPS,
        ("mkn", "data/chr/mkn/mkn.anm") => MKN_SUBCLIPS,
        ("nse" | "xoo", _) => NSE_SUBCLIPS,
        ("lll_mar" | "xmar", "data/chr/mar/lll_mar.anm") => MAR_SUBCLIPS,
        ("red", "data/chr/red/red.anm") => RED_SUBCLIPS,
        ("pap", "data/chr/pap/pap.anm") => PAP_SUBCLIPS,
        ("ike", "data/chr/ike/ike.anm") => IKE_SUBCLIPS,
        ("arm", "data/chr/arm/arm.anm") => ARM_SUBCLIPS,
        ("tyu", "data/chr/tyu/tyu.anm") => TYU_SUBCLIPS,
        ("bos", "data/chr/bos/bos.anm") => BOS_SUBCLIPS,

        ("wp_handgun", "data/chr/wp/jms_weapon.anm") => WP_HANDGUN_SUBCLIPS,
        ("wp_shotgun", "data/chr/wp/jms_weapon.anm") => WP_SHOTGUN_SUBCLIPS,
        ("wp_riflgun", "data/chr/wp/jms_weapon.anm") => WP_RIFLGUN_SUBCLIPS,
        ("wp_sp", "data/chr/wp/jms_weapon.anm") => WP_SP_SUBCLIPS,
        ("wp_kakuzai", "data/chr/wp/jms_weapon.anm") => WP_KAKUZAI_SUBCLIPS,
        ("wp_pipe", "data/chr/wp/jms_weapon.anm") => WP_PIPE_SUBCLIPS,
        ("wp_nata", "data/chr/wp/jms_weapon.anm") => WP_NATA_SUBCLIPS,
        ("wp_csaw", "data/chr/wp/jms_weapon.anm") => WP_CSAW_SUBCLIPS,
        ("i_letter", "data/chr/item/p_i_letter.anm") => I_LETTER_SUBCLIPS,
        _ => &[],
    }
}

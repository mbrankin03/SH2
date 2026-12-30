//! Retail Silent Hill 2 BGM descriptors, page mappings, room lookup tables, and `_SOUND_DATA` volumes.
//!
//! Extracted and cross-verified 1:1 from:
//! - PS2 Debug Prototype ELF (`SLUS_202.28`: `sound/sh_sound.c` & `sound/snd_select.c`)
//! - Retail PC Binary (`sh2pc.exe`: `0x8A70B0` BGM files, `0x8A75D0` BGM pages, `0x8BC8C0` stage `_SOUND_DATA`, `0x494DB0` room grid lookup)

mod lookup;
mod tables;
#[cfg(test)]
mod tests;

pub use lookup::{
    bgm_grid_cell, bgm_page_entry, bgm_room_id, find_bgm_file_by_load_id, stage_glb_crd,
    stage_sound_data, STAGE_SOUND_DATA,
};
pub use tables::{
    BgmFileEntry, BgmPageEntry, SoundDataRecord, BGM_FILES, BGM_PAGES, STAGE_GLB_CRD,
};

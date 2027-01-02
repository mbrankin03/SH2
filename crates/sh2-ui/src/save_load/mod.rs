//! 1:1 PS2 / Retail PC Save & Load Screen (`MC/mc_menu.c` & `sh2pc.exe` `0x0044b3e0`).
//!
//! # Ground Truth References
//! - **PS2 Prototype (`SLUS_202.28`):**
//!   - `mcSaveMenu` (`0x00242c70`), `mcLoadMenu` (`0x00243e20`), `mcSelectData` (`0x00244a50`),
//!     `mcTellYesNo` (`0x00244940`), `mcGetBlinkAlpha` (`0x00245440`), `mcMenuControl` (`0x00244710`).
//!   - `mcDrawMenu` (`0x002456c0`), `mcDrawFrame` (`0x00245770`), `mcDrawSlot` (`0x00245e30`),
//!     `mcDrawPlace` (`0x002467a0`), `mcDrawAddInfo` (`0x00246910`), `mcDrawStatus` (`0x00246c30`),
//!     `mcDrawBG` (`0x00247310`), `mcDrawBGWord` (`0x00247630`).
//!   - `tag_curve1` (`0x0034f270`), `tag_curve2` (`0x0034f280`), `mc_cs_mes` (`0x0034f288`).
//! - **Retail PC (`sh2pc.exe`):**
//!   - `FUN_0044b3e0` (`0x0044b3e0`): loads `data/menu/mc/savebg.tbn2` (Main) or `savebg2.tbn2` (BfW).
//!   - `FUN_0044b520` (`0x0044b520`): `"%4d:%02d"` clamped to `599999` seconds.

pub mod canvas;
mod input;
pub mod messages;
pub mod render;
mod render_slots;
mod render_status;
pub mod state;

pub use canvas::McCanvas;
pub use messages::{
    resolve_save_location_msg_id, retail_mc_message_fallback, save_point_location_name,
    MC_MSG_GAME_RESULT_ID, MC_MSG_GAME_RESULT_SENTINEL, MC_MSG_QUICK_SAVE_ID, MC_MSG_REL_PATH,
    MC_MSG_SAVED_GAMES_TAB_ID, MC_MSG_SAVE_FILES_HEADER_ID, MC_MSG_STAGE_BASE_OFFSET,
};
pub use render::{
    draw_save_load_foreground, draw_save_load_foreground_with_options, draw_save_load_screen,
    save_load_blink_bar_quads, savebg_cover_uv_rect, SAVEBG2_TBN2_PATH, SAVEBG_TBN2_PATH,
    TAG_CURVE_1, TAG_CURVE_2,
};
pub use render_status::{save_load_control_hint, save_load_delete_hint};
pub use state::{
    mc_get_blink_alpha, SaveAddInfoMode, SaveLoadAction, SaveLoadConfig, SaveLoadMode,
    SaveLoadScreen, SaveLoadStep, YesNoChoice, MC_VISIBLE_ROWS,
};

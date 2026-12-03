//! Golden-vector 1:1 binary parity tests for `SH2-127`:
//! - `Event/event_sub.c` (`0x001abf50..0x001ad85b`, `sh2pc.exe` `0x004a22d0..0x004a30aa`)
//! - `Event/picture.c` (`0x001ae360..0x001af097`)
//! - `Event/event.c` `EventExecItem` (`0x001aa260`) crouch pause/restart signals
//! - `Event/item.c` helpers (`0x001ae180`, `0x001ae240`, `0x001ae330`)

use sh2_core::events::ElevatorCupboardState;
use sh2_core::types::ItemListEntry;
use sh2_core::{
    decode_cursor_axis, ev_disp_control_model_entry, ev_disp_control_model_exec,
    ev_sub_file_load_and_fade_out, ev_sub_item_get, ev_sub_item_get_and_anim, ev_sub_item_use0,
    ev_sub_map_get, ev_sub_message, ev_sub_message_retail_pc, ev_sub_movie_end, ev_sub_movie_ready,
    ev_sub_movie_start, ev_sub_picture_cursor, ev_sub_picture_display,
    ev_sub_picture_display_and_fade_in, ev_sub_picture_display_and_fade_out, ev_sub_picture_end,
    ev_sub_picture_filter, ev_sub_picture_layer, ev_sub_question, event_exec_item,
    item_combination_use_check, item_use_se_timing, picture_draw, picture_load_image, CursorBounds,
    CursorInput, CursorTintMode, DispControlModelTable, DispOnOffCommand, EvSubItemGetAndAnimInput,
    EvSubItemUseParams, EvSubPictureDisplayInput, EvSubPictureState, EventEngineEffects,
    EventFlags, EventStepState, InvalidFileLoadArgs, InventoryManager, MovieCommand,
    MovieReadyInput, MovieStartInput, MovieState, MovieTimingProfile, PictureAlphaBlend,
    PictureDrawParams, PictureFlags, PicturePrimitiveKind, PictureTestConfig, PictureUv,
    PlayerAnimSignal, ANIM_ID_PICKUP_CROUCH, ANIM_ID_PICKUP_STAND, DEMO_STATUS_MOVIE_READY_BIT,
    MOVIE_MAIN_MODE_PC, MOVIE_MAIN_MODE_PS2, PICTURE_DEFAULT_CBP, SE_ID_ITEM_GET,
    SYS_FLAG_DEMO_ACTIVE_BIT,
};

fn make_item_entry(item_kind_idx: u32, flag_id: u32) -> ItemListEntry {
    // `ItemListEntry` layout (`SLUS_202.28` `0x001aa260`): pos_x, pos_z, pos_y (f16, 0 = 0.0mm),
    // rot_y (f16), flag (`(kind << 29) | (flag_id & 0x3fff)`).
    ItemListEntry {
        pos_x: 0.0,
        pos_z: 0.0,
        pos_y: 0,
        rot_y: 0,
        flag: ((item_kind_idx & 0x7) << 29) | (flag_id & 0x3fff),
    }
}

mod items_and_messages;
mod pictures_and_coroutines;

//! Reusable 1:1 `sh2pc.exe` cutaway coroutine helpers (`EvSubPictureDisplay` `0x004a3600`,
//! `EvSubPicLoadFade` `0x004a2670` + `EvSubPicFilter50` `0x004a2830`, two-picture item-pickup
//! cutaways, and 4-frame UFO slide sequences) shared across Act 1 & Act 2 stage programs (`SH2-317`).

use crate::cutaway::CutawayOverlayEngine;
use crate::inventory::InventoryManager;

use super::super::{EventFlags, ProgContext, PROG_KEY_A, PROG_KEY_B};
use super::ProgTickOut;

/// Declarative specification for a standard single-picture retail cutaway coroutine
/// (`sh2pc.exe` `EvSubPictureDisplay` `0x004a3600` / `EvSubPicLoadFade` `0x004a2670`).
#[derive(Debug, Clone, Copy)]
pub(super) struct CutawayMsgSpec {
    /// Cutaway picture key resolved via `TextureLoader::normalize_cutaway_rel_path`
    /// (e.g. `"out_p_spana"` -> `data/pic/out/p_spana.tex`).
    pub pic: &'static str,
    /// Optional pre-cutaway stage message ID (`EvSubMessage`).
    pub pre_msg: Option<i32>,
    /// If `true`, pressing Cancel (`PROG_KEY_B`) during `pre_msg` clears `p.flag_set = false`
    /// (`DAT_01f7a954 = 0`) and exits immediately without displaying the cutaway.
    pub cancel_aborts_pre_msg: bool,
    /// Optional post-cutaway dimmed (50% `EvSubPicFilter50` `0x004a2830`) stage message ID.
    pub post_msg: Option<i32>,
    /// Optional player event animation ID (`0x0065` stand or `0x4e21` crouch).
    pub pickup_anim: Option<u16>,
    /// Optional item ID granted via `EvSubItemGet` (`0x004a23a0`) on `step 0` before cutaway
    /// (e.g., `S14#21` `0x4a` = 74 Book of Lost Memories, `S45#2` `0x4b` = 75 Crimson Ceremony).
    pub pre_item_get: Option<u8>,
    /// Optional extra event flags set when the cutaway completes.
    pub complete_flags: &'static [usize],
}

/// Executes one tick of a standard retail single-picture cutaway coroutine (`EvSubPicLoadFade`
/// `0x004a2670` -> undimmed cutaway -> Confirm/Cancel -> 50% dimmed `post_msg` -> dismiss).
pub(super) fn tick_cutaway_msg_prog(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
    spec: &CutawayMsgSpec,
) {
    match p.step {
        0 => {
            p.locked = true;
            if let Some(anim) = spec.pickup_anim {
                out.player_pickup_anim = Some(anim);
            }
            if let Some(item_id) = spec.pre_item_get {
                inventory.item_get_now(item_id);
            }
            if let Some(msg) = spec.pre_msg {
                out.active_message_id = Some(msg);
                p.step = 1;
            } else {
                overlay.set_picture(Some(spec.pic), flags);
                p.step = 2;
            }
            out.finished = false;
        }
        1 => {
            if spec.cancel_aborts_pre_msg && (down & PROG_KEY_B) != 0 {
                out.active_message_id = None;
                p.flag_set = false;
                p.locked = false;
                out.finished = true;
            } else if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                out.active_message_id = None;
                overlay.set_picture(Some(spec.pic), flags);
                p.step = 2;
                out.finished = false;
            } else {
                out.finished = false;
            }
        }
        2 => {
            if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                if let Some(msg) = spec.post_msg {
                    out.active_message_id = Some(msg);
                    p.step = 3;
                    out.finished = false;
                } else {
                    for &f in spec.complete_flags {
                        flags.set(f, true);
                    }
                    overlay.set_picture(None, flags);
                    p.locked = false;
                    out.finished = true;
                }
            } else {
                out.finished = false;
            }
        }
        3 => {
            if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                out.active_message_id = None;
                for &f in spec.complete_flags {
                    flags.set(f, true);
                }
                overlay.set_picture(None, flags);
                p.locked = false;
                out.finished = true;
            } else {
                out.finished = false;
            }
        }
        _ => out.finished = true,
    }
}

/// Declarative specification for a 2-picture item-pickup cutaway (`S18#2` `0x00590260`
/// `p_doctormemo_key` -> `p_doctormemo`, `S14#17` `0x005948c0` `statuebox` -> `statuekey` -> `statuekey2`).
#[derive(Debug, Clone, Copy)]
pub(super) struct TwoPicItemCutawaySpec {
    pub pre_msg: Option<i32>,
    pub pickup_anim: Option<u16>,
    pub initial_pic: &'static str,
    pub after_take_pic: &'static str,
    pub dimmed_msg: i32,
    pub item_get_id: u8,
    pub item_get_msg: Option<i32>,
    pub item_use_id: Option<u8>,
    pub mid_pic: Option<&'static str>,
}

/// Executes one tick of a 2-picture (or 3-picture with item use) retail cutaway coroutine.
pub(super) fn tick_two_pic_item_cutaway_prog(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    inventory: &mut InventoryManager,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
    spec: &TwoPicItemCutawaySpec,
) {
    match p.step {
        0 => {
            p.locked = true;
            if let Some(anim) = spec.pickup_anim {
                out.player_pickup_anim = Some(anim);
            }
            if let Some(msg) = spec.pre_msg {
                out.active_message_id = Some(msg);
                p.step = 1;
            } else {
                overlay.set_picture(Some(spec.initial_pic), flags);
                p.step = 2;
            }
            out.finished = false;
        }
        1 => {
            if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                out.active_message_id = None;
                overlay.set_picture(Some(spec.initial_pic), flags);
                p.step = 2;
            }
            out.finished = false;
        }
        2 => {
            if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                if let Some(use_id) = spec.item_use_id {
                    inventory.item_lose(use_id);
                }
                if let Some(mid) = spec.mid_pic {
                    overlay.set_picture(Some(mid), flags);
                }
                out.active_message_id = Some(spec.dimmed_msg);
                p.step = 3;
            }
            out.finished = false;
        }
        3 => {
            if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                inventory.item_get_now(spec.item_get_id);
                overlay.set_picture(Some(spec.after_take_pic), flags);
                if let Some(msg) = spec.item_get_msg {
                    out.active_message_id = Some(msg);
                    p.step = 4;
                } else {
                    out.active_message_id = None;
                    p.step = 5;
                }
            }
            out.finished = false;
        }
        4 => {
            if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                out.active_message_id = None;
                overlay.set_picture(None, flags);
                p.locked = false;
                out.finished = true;
            } else {
                out.finished = false;
            }
        }
        5 => {
            if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                overlay.set_picture(None, flags);
                p.locked = false;
                out.finished = true;
            } else {
                out.finished = false;
            }
        }
        _ => out.finished = true,
    }
}

/// Executes one tick of a 4-frame UFO ending slide cutaway sequence (`sh2pc.exe` Stage 22 `#5`
/// `0x0058c2e0` `ufo_ufoniwa01..04` with SE `0xeafb`/`0x4a49`, and Stage 38 `#5` `0x0057e810`
/// `ufo_ufomizu01..04` with SE `0xeafa`).
pub(super) fn tick_ufo_slides_prog(
    p: &mut ProgContext,
    down: u32,
    flags: &mut EventFlags,
    overlay: &mut CutawayOverlayEngine,
    out: &mut ProgTickOut,
    slides: [&'static str; 4],
    se_ids: &[u32],
) {
    match p.step {
        0 => {
            p.locked = true;
            out.sound_effects.extend_from_slice(se_ids);
            overlay.set_picture(Some(slides[0]), flags);
            p.step = 1;
            out.finished = false;
        }
        1..=3 => {
            if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                overlay.set_picture(Some(slides[p.step as usize]), flags);
                p.step += 1;
            }
            out.finished = false;
        }
        4 => {
            if (down & (PROG_KEY_A | PROG_KEY_B)) != 0 {
                overlay.set_picture(None, flags);
                p.locked = false;
                out.finished = true;
            } else {
                out.finished = false;
            }
        }
        _ => out.finished = true,
    }
}

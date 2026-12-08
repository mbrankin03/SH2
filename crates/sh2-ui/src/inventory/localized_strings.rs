//! Localized 1:1 Inventory UI strings decoded from retail `item_x_msg_<lang>.mes` /
//! `item_msg_<lang>.mes` (`SLUS_202.28` `Item/otn_itemmain.c` `font_print` `0x001d4c00`,
//! `sh2pc.exe` `0x00472c20..0x00472c50`) (`SH2-263`).

use sh2_assets::formats::mes::MessageTable;

use super::{CornerButton, ItemCommand};

/// Base message index for item 1 (`Health drink(s)`) in `item_msg_<lang>.mes` / `item_x_msg_<lang>.mes`
/// (`SLUS_202.28` `font_print` `0x001d4c00` lines 2007–2016: `(item_id - 1) * 2 + 0x14`).
const ITEM_MSG_FIRST_ITEM_INDEX: usize = 0x14;

/// Top header message IDs in `item_msg_<lang>.mes` (`0x0C..=0x0E`).
const MSG_ID_STATUS: usize = 0x0C;
const MSG_ID_EQUIPMENT: usize = 0x0D;
const MSG_ID_COMMAND: usize = 0x0E;

/// Bottom navigation button message IDs in `item_x_msg_<lang>.mes` (`sh2pc.exe` `0x00472c20..0x00472c50`).
const MSG_ID_OPTION_PS2: usize = 0x09;
const MSG_ID_MAP: usize = 0x0A;
const MSG_ID_MEMO: usize = 0x0B;
const MSG_ID_OPTIONS_PC: usize = 0xFA;

/// Inventory system feedback message IDs in `item_msg_<lang>.mes` / `item_x_msg_<lang>.mes`
/// (`SLUS_202.28` `font_print` `0x001d4c00`, `Item/otn_itemmain.c:2018-2053`, `DAT_0116e620 == 1..=3`).
/// `0x10` (`16`): `"It looks like I can't use that here."` (`DAT_0116e620 = 1`).
pub const ITEM_MSG_CANT_USE_HERE: usize = 0x10;
/// `0x11` (`17`): `"There's no use for just this."` (`DAT_0116e620 = 2`).
pub const ITEM_MSG_NO_USE_JUST_THIS: usize = 0x11;
/// `0x12` (`18`): `"This combination doesn't make\nany sense."` (`DAT_0116e620 = 3`).
pub const ITEM_MSG_BAD_COMBINATION: usize = 0x12;

/// Localized inventory system message (`item_msg_<lang>.mes[msg_id]`) with exact English
/// fallback from [`sh2_core::inventory::ITEM_SYSTEM_MESSAGES`].
#[must_use]
pub(crate) fn system_message(table: Option<&MessageTable>, msg_id: usize) -> Option<&str> {
    item_msg_str(table, msg_id).or_else(|| {
        sh2_core::inventory::ITEM_SYSTEM_MESSAGES
            .get(msg_id)
            .copied()
    })
}

/// Looks up message `id` from `table`, returning its first page trimmed of outer whitespace.
#[inline]
pub(crate) fn item_msg_str(table: Option<&MessageTable>, id: usize) -> Option<&str> {
    let text = table?.get(id)?.pages.first()?.trim();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

/// Localized `"Status"` top-left header (`item_msg` `0x0C`).
#[must_use]
pub(crate) fn header_status(table: Option<&MessageTable>) -> &str {
    item_msg_str(table, MSG_ID_STATUS).unwrap_or("Status")
}

/// Localized `"Equipment"` top-center header (`item_msg` `0x0D`).
#[must_use]
pub(crate) fn header_equipment(table: Option<&MessageTable>) -> &str {
    item_msg_str(table, MSG_ID_EQUIPMENT).unwrap_or("Equipment")
}

/// Localized `"Command"` top-right header (`item_msg` `0x0E`).
#[must_use]
pub(crate) fn header_command(table: Option<&MessageTable>) -> &str {
    item_msg_str(table, MSG_ID_COMMAND).unwrap_or("Command")
}

/// Localized bottom navigation button label (`Options` `0xFA`/`0x09`, `Memo` `0x0B`, `Map` `0x0A`).
#[must_use]
pub(crate) fn corner_button_label(table: Option<&MessageTable>, btn: CornerButton) -> &str {
    match btn {
        CornerButton::Option => item_msg_str(table, MSG_ID_OPTIONS_PC)
            .or_else(|| item_msg_str(table, MSG_ID_OPTION_PS2))
            .unwrap_or_else(|| btn.label()),
        CornerButton::Memo => item_msg_str(table, MSG_ID_MEMO).unwrap_or_else(|| btn.label()),
        CornerButton::Map => item_msg_str(table, MSG_ID_MAP).unwrap_or_else(|| btn.label()),
    }
}

/// Localized command window verb (`item_msg` `0x00..=0x08`, `0x0F`, `command_kind` `0x001d3610`).
#[must_use]
pub(crate) fn command_label(table: Option<&MessageTable>, cmd: ItemCommand) -> &str {
    let msg_id = match cmd {
        ItemCommand::Use => 0x00,
        ItemCommand::Reload => 0x01,
        ItemCommand::Volume => 0x02,
        ItemCommand::TurnOn => 0x04,
        ItemCommand::TurnOff => 0x05,
        ItemCommand::Look => 0x06,
        ItemCommand::Equip => 0x07,
        ItemCommand::Unequip => 0x08,
        ItemCommand::Combine => 0x0F,
    };
    item_msg_str(table, msg_id).unwrap_or_else(|| cmd.label())
}

/// Localized item display name for 1-based `item_id` (`font_print` `0x001d4c00`: `(id - 1) * 2 + 0x14`).
#[must_use]
pub(crate) fn item_name<'a>(
    table: Option<&'a MessageTable>,
    item_id: u8,
    fallback: &'a str,
) -> &'a str {
    if item_id == 0 {
        return fallback;
    }
    let idx = (item_id as usize - 1) * 2 + ITEM_MSG_FIRST_ITEM_INDEX;
    item_msg_str(table, idx).unwrap_or(fallback)
}

/// Localized item description for 1-based `item_id` (`font_print` `0x001d4c00`: `(id - 1) * 2 + 0x15`).
#[must_use]
pub(crate) fn item_description<'a>(
    table: Option<&'a MessageTable>,
    item_id: u8,
    fallback: &'a str,
) -> &'a str {
    if item_id == 0 {
        return fallback;
    }
    let idx = (item_id as usize - 1) * 2 + ITEM_MSG_FIRST_ITEM_INDEX + 1;
    item_msg_str(table, idx).unwrap_or(fallback)
}

/// Retail PC `item_x_msg_<lang>.mes` message ID for inspecting `item_id` in the Inventory
/// Examine screen (`sh2pc.exe` `FUN_004710e0` `0x004710e0` lines 1573–1648 for fullscreen
/// letters/books/boards, and `FUN_004729d0` `0x004729d0` lines 2324–2397, 2569–2600 for
/// examine captions).
#[must_use]
pub(crate) const fn item_examine_msg_id(item_id: u8) -> Option<usize> {
    match item_id {
        // `FUN_004710e0` (`0x004710e0` lines 1573–1648): Fullscreen letters, books, boards & birthday card
        0x15 => Some(0xCF), // Letter from Mary (`p_letterm.tex`, multi-page)
        0x16 => Some(0xD2), // Laura's letter (`p_laura_letter.tex`, multi-page)
        0x4A => Some(0xD3), // Book: "Lost Memories" (`p_lostmemory.tex`, multi-page)
        0x4B => Some(0xD4), // Book: "Crimson Ceremony" (`p_redreling.tex`, multi-page)
        0x4F => Some(0xF6), // White Board (`xwhitehouban.tex`, Born From a Wish)
        0x50 => Some(0xF7), // Black Board (`xblackhouban.tex`, Born From a Wish)
        0x51 => Some(0xF8), // Red Board (`xredhouban.tex`, Born From a Wish)
        0x54 => Some(0xF9), // Birthday card and present (`p_birthday.tex`, Born From a Wish)
        // `FUN_004729d0` (`0x004729d0` lines 2324–2397, 2569–2600): Item examine captions
        0x17 => Some(0xCC), // Videotape
        0x18 => Some(0xBF), // Angela's knife
        0x1C => Some(0xC0), // Clock key
        0x1D => Some(0xC4), // Courtyard key
        0x1E => Some(0xC6), // Fire escape key
        0x1F => Some(0xC8), // Lyne house key
        0x20 => Some(0xC9), // Apartment stairway key
        0x29 => Some(0xCA), // Spiral-writing key
        0x2B => Some(0xCB), // Key to hotel room 312
        0x32 => Some(0xC1), // Coin [Snake] reverse side
        0x33 => Some(0xF4), // Coin [Old Man] reverse side (`DAT_009417aa == 2`)
        0x34 => Some(0xF5), // Coin [Prisoner] reverse side (`DAT_009417aa == 2`)
        0x37 => Some(0xBE), // Dry cell battery
        0x4D => Some(0xCE), // Obsidian goblet ("A snake is carved into its stem.")
        _ => None,
    }
}

/// Returns the localized multi-page examine text slice for `item_id` from `item_x_msg_<lang>.mes`,
/// if present and non-empty.
#[must_use]
pub(crate) fn item_examine_pages(table: Option<&MessageTable>, item_id: u8) -> Option<&[String]> {
    let msg_id = item_examine_msg_id(item_id)?;
    let pages = &table?.get(msg_id)?.pages;
    if pages.is_empty() || pages.iter().all(|p| p.trim().is_empty()) {
        None
    } else {
        Some(pages.as_slice())
    }
}

/// Number of pages in the active Examine overlay for `item_id`, preferring localized
/// `item_x_msg_<lang>.mes` pages over the English `ITEM_CATALOG` fallback.
#[must_use]
pub(crate) fn item_examine_page_count(
    table: Option<&MessageTable>,
    item_id: u8,
    fallback_text: &str,
) -> usize {
    if let Some(pages) = item_examine_pages(table, item_id) {
        return pages.len().max(1);
    }
    fallback_text.split('\x0c').count().max(1)
}

/// Returns the active page text for `item_id` at `page_index`, preferring localized
/// `item_x_msg_<lang>.mes` pages over the English `ITEM_CATALOG` fallback.
#[must_use]
pub(crate) fn item_examine_page<'a>(
    table: Option<&'a MessageTable>,
    item_id: u8,
    page_index: usize,
    fallback_text: &'a str,
) -> &'a str {
    if let Some(pages) = item_examine_pages(table, item_id) {
        return pages
            .get(page_index)
            .or_else(|| pages.last())
            .map(String::as_str)
            .unwrap_or("");
    }
    let mut active_page = "";
    for (idx, page) in fallback_text.split('\x0c').enumerate() {
        active_page = page;
        if idx == page_index {
            break;
        }
    }
    active_page
}

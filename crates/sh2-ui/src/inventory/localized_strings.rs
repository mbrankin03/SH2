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

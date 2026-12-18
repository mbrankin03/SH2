//! Left and right pane rasterizers for Dev Console Tabs 1–3 (`Checkpoints`, `Stages`, `Commands`).

use sh2_core::room_loader::stage_room_descriptor;
use sh2_debug::{DevConsoleState, DevConsoleTab, COMMAND_HELP, HOTKEY_HELP, PLAYTEST_CHECKPOINTS};

use crate::font::TextRasterizer;

use super::{
    draw_shadow_text, fill_rect, truncate_ascii, DEV_CONSOLE_VISIBLE_ROWS, DIVIDER_COLOR, ROW_H,
    SELECTED_ROW_BG, TEXT_ACCENT, TEXT_CYAN, TEXT_MUTED, TEXT_WHITE,
};

pub(crate) fn draw_left_pane(
    console: &DevConsoleState,
    rasterizer: &mut TextRasterizer,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
) {
    let max_chars = (w.saturating_sub(24)) / 8;
    let header = match console.active_tab {
        DevConsoleTab::Checkpoints => "STORY CHECKPOINTS (Up/Down + Enter to warp with gear):",
        DevConsoleTab::Stages => "ALL 58 RETAIL STAGES (Up/Down + Enter to warp):",
        DevConsoleTab::Commands => "CONSOLE COMMAND REFERENCE (Type below + Enter):",
        DevConsoleTab::QaLauncher => "QA LAUNCHER:",
    };
    draw_shadow_text(
        rasterizer,
        x + 8,
        y + 7,
        &truncate_ascii(header, max_chars),
        TEXT_CYAN,
    );
    fill_rect(rasterizer, x + 4, y + 20, w - 8, 1, DIVIDER_COLOR);

    let list_top = y + 26;
    let visible_rows = ((h.saturating_sub(32)) / ROW_H).clamp(1, DEV_CONSOLE_VISIBLE_ROWS);
    let total = console.current_list_len();
    let start = console.scroll_offset.min(total.saturating_sub(1));
    let end = (start + visible_rows).min(total);

    for (vis_idx, row_idx) in (start..end).enumerate() {
        let ry = list_top + vis_idx * ROW_H;
        let selected = row_idx == console.selected_index;
        if selected {
            fill_rect(rasterizer, x + 4, ry - 2, w - 8, ROW_H - 1, SELECTED_ROW_BG);
        }
        let line = match console.active_tab {
            DevConsoleTab::Checkpoints => {
                let cp = &PLAYTEST_CHECKPOINTS[row_idx];
                format!(
                    "{}[{:5}] {}  (cp {})",
                    if selected { "> " } else { "  " },
                    cp.chapter,
                    cp.label,
                    cp.id
                )
            }
            DevConsoleTab::Stages => {
                let stage_id = (row_idx + 1) as u16;
                let (name, room) = stage_room_descriptor(stage_id)
                    .map(|d| (d.stage_name, d.default_room_id))
                    .unwrap_or(("Unknown Stage", "????"));
                format!(
                    "{}Stage {:02}: {} [{}]",
                    if selected { "> " } else { "  " },
                    stage_id,
                    name,
                    room
                )
            }
            DevConsoleTab::Commands => {
                let (syntax, desc) = COMMAND_HELP[row_idx];
                format!(
                    "{}{:<22} - {}",
                    if selected { "> " } else { "  " },
                    syntax,
                    desc
                )
            }
            DevConsoleTab::QaLauncher => String::new(),
        };
        let color = if selected { TEXT_ACCENT } else { TEXT_WHITE };
        draw_shadow_text(
            rasterizer,
            x + 8,
            ry + 2,
            &truncate_ascii(&line, max_chars),
            color,
        );
    }
}

pub(crate) fn draw_right_reference_pane(
    console: &DevConsoleState,
    rasterizer: &mut TextRasterizer,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
) {
    let max_chars = (w.saturating_sub(14)) / 8;
    draw_shadow_text(rasterizer, x + 8, y + 7, "PLAYTEST HOTKEYS:", TEXT_ACCENT);
    fill_rect(rasterizer, x + 4, y + 20, w - 8, 1, DIVIDER_COLOR);

    let mut cy = y + 26;
    for (key, desc) in HOTKEY_HELP {
        let short_key = match *key {
            "` (Backquote)" => "`",
            "\\ (Backslash)" => "\\",
            other => other,
        };
        let short_desc = desc
            .replace(
                "Open / close Developer Console GUI",
                "Open / close Dev Console GUI",
            )
            .replace(
                "Toggle Noclip / Free-Cam (WASD + Q/E + Shift)",
                "Noclip Free-Fly (WASD+Q/E)",
            )
            .replace(
                "Toggle God Mode (Full HP / Invincible)",
                "God Mode (Full HP / Invincible)",
            )
            .replace(
                "Cycle Sim Speed (1x -> 2x -> 3x -> 4x)",
                "Cycle Speed (1x..4x)",
            )
            .replace(
                "Give All Stage Keys (retail Event_List items)",
                "Give All Stage Keys (Event_List)",
            );
        let line = format!("{short_key:<4} {short_desc}");
        draw_shadow_text(
            rasterizer,
            x + 8,
            cy,
            &truncate_ascii(&line, max_chars),
            TEXT_WHITE,
        );
        cy += 15;
    }

    cy += 6;
    fill_rect(rasterizer, x + 4, cy, w - 8, 1, DIVIDER_COLOR);
    cy += 8;
    draw_shadow_text(
        rasterizer,
        x + 8,
        cy,
        "CONSOLE COMMANDS (see Tab 3 for full):",
        TEXT_CYAN,
    );
    cy += 16;

    for (cmd, desc) in COMMAND_HELP {
        if cy + 14 > y + h {
            break;
        }
        let short_cmd = cmd.split_whitespace().next().unwrap_or(cmd);
        let line = format!("{short_cmd:<9} {desc}");
        let color = if console.active_tab == DevConsoleTab::Commands {
            TEXT_MUTED
        } else {
            TEXT_WHITE
        };
        draw_shadow_text(
            rasterizer,
            x + 8,
            cy,
            &truncate_ascii(&line, max_chars),
            color,
        );
        cy += 14;
    }
}

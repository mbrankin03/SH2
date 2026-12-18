//! Interactive Developer Console & Checkpoint Warper GUI rasterizer.
//!
//! Renders [`DevConsoleState`] into a [`TextRasterizer`] with:
//! - Header bar showing active stage and live cheat badges (`NOCLIP`, `GOD`, `SPEED`).
//! - Tab bar (`CHECKPOINTS`, `STAGES (1-58)`, `COMMANDS & HOTKEYS`).
//! - Left scrollable selector pane (`Up`/`Down` + `Enter` to warp immediately).
//! - Always-visible right reference pane listing all Hotkeys and Console Commands.
//! - Bottom output log and interactive command-line prompt (`> _`).

use sh2_core::room_loader::stage_room_descriptor;
use sh2_debug::{
    DevConsoleState, DevConsoleTab, DevPlaytestAssists, COMMAND_HELP, HOTKEY_HELP,
    PLAYTEST_CHECKPOINTS,
};

use crate::font::TextRasterizer;

/// Logical pixel width of the Developer Console GUI surface.
pub const DEV_CONSOLE_WIDTH: usize = 960;

/// Logical pixel height of the Developer Console GUI surface.
pub const DEV_CONSOLE_HEIGHT: usize = 540;

/// Number of list rows visible in the left scrollable pane.
pub const DEV_CONSOLE_VISIBLE_ROWS: usize = 18;

const BG_COLOR: [u8; 4] = [11, 14, 20, 236];
const PANEL_INNER_BG: [u8; 4] = [16, 21, 30, 240];
const OUTER_BORDER: [u8; 4] = [0, 0, 0, 240];
const INNER_BORDER: [u8; 4] = [155, 180, 205, 200];
const DIVIDER_COLOR: [u8; 4] = [85, 105, 130, 170];
const HEADER_BG: [u8; 4] = [22, 30, 44, 245];
const SELECTED_ROW_BG: [u8; 4] = [42, 74, 108, 230];
const INPUT_BG: [u8; 4] = [8, 11, 16, 245];

const TEXT_WHITE: [u8; 4] = [242, 246, 252, 255];
const TEXT_MUTED: [u8; 4] = [168, 182, 198, 255];
const TEXT_ACCENT: [u8; 4] = [255, 214, 102, 255];
const TEXT_CYAN: [u8; 4] = [120, 224, 240, 255];
const TEXT_GREEN: [u8; 4] = [126, 232, 148, 255];
const TEXT_RED: [u8; 4] = [255, 128, 128, 255];

/// Renders the full Developer Console GUI into `rasterizer` (expected size `DEV_CONSOLE_WIDTH` x
/// `DEV_CONSOLE_HEIGHT`).
pub fn draw_dev_console_gui(
    console: &DevConsoleState,
    assists: &DevPlaytestAssists,
    current_stage_id: Option<u16>,
    current_room_id: &str,
    rasterizer: &mut TextRasterizer,
) {
    let w = rasterizer.width;
    let h = rasterizer.height;
    if w < 320 || h < 200 {
        return;
    }

    rasterizer.clear();
    fill_rect(rasterizer, 0, 0, w, h, BG_COLOR);
    stroke_rect(rasterizer, 0, 0, w, h, OUTER_BORDER);
    stroke_rect(rasterizer, 1, 1, w - 2, h - 2, INNER_BORDER);

    // Header bar
    let header_h = 32;
    fill_rect(rasterizer, 2, 2, w - 4, header_h, HEADER_BG);
    draw_shadow_text(
        rasterizer,
        12,
        12,
        "SILENT HILL 2 // DEVELOPER CONSOLE",
        TEXT_ACCENT,
    );

    let stage_badge = match current_stage_id {
        Some(id) => format!("STG {id} ({current_room_id})"),
        None => format!("ROOM ({current_room_id})"),
    };
    draw_shadow_text(rasterizer, 320, 12, &stage_badge, TEXT_CYAN);

    // Live cheat & playtest assist status pills on the top right
    let noclip_txt = if console.cheats.noclip {
        "[F4 NC:ON]"
    } else {
        "[F4 NC:OFF]"
    };
    let god_on = assists.god_mode_active(console.enabled);
    let god_txt = if god_on {
        "[F6 GOD:ON]"
    } else {
        "[F6 GOD:OFF]"
    };
    let scale = assists.effective_time_scale(console.enabled);
    let spd_txt = if assists.fast_forward_held && console.enabled {
        format!("[FF:{scale:.0}x]")
    } else {
        format!("[F7 SPD:{scale:.0}x]")
    };
    let skel_on = assists.skeleton_key_active(console.enabled);
    let ohk_on = assists.one_hit_kill_active(console.enabled);
    draw_shadow_text(
        rasterizer,
        468,
        12,
        noclip_txt,
        if console.cheats.noclip {
            TEXT_GREEN
        } else {
            TEXT_MUTED
        },
    );
    draw_shadow_text(
        rasterizer,
        566,
        12,
        god_txt,
        if god_on { TEXT_GREEN } else { TEXT_MUTED },
    );
    draw_shadow_text(
        rasterizer,
        670,
        12,
        &spd_txt,
        if scale > 1.05 {
            TEXT_ACCENT
        } else {
            TEXT_MUTED
        },
    );
    draw_shadow_text(
        rasterizer,
        782,
        12,
        if skel_on { "[SKEL:ON]" } else { "[SKEL:OFF]" },
        if skel_on { TEXT_GREEN } else { TEXT_MUTED },
    );
    draw_shadow_text(
        rasterizer,
        872,
        12,
        if ohk_on { "[OHK:ON]" } else { "[OHK:OFF]" },
        if ohk_on { TEXT_RED } else { TEXT_MUTED },
    );
    fill_rect(rasterizer, 2, header_h + 2, w - 4, 1, DIVIDER_COLOR);

    // Tab strip
    let tab_y = header_h + 8;
    let tabs = [
        (DevConsoleTab::Checkpoints, "[1] CHECKPOINTS (24)"),
        (DevConsoleTab::Stages, "[2] STAGES (1-58)"),
        (DevConsoleTab::Commands, "[3] COMMANDS & HOTKEYS"),
    ];
    let mut tab_x = 12;
    for (tab, label) in tabs {
        let active = console.active_tab == tab;
        let tab_w = label.len() * 8 + 16;
        if active {
            fill_rect(rasterizer, tab_x, tab_y - 3, tab_w, 16, SELECTED_ROW_BG);
            stroke_rect(rasterizer, tab_x, tab_y - 3, tab_w, 16, TEXT_ACCENT);
        } else {
            fill_rect(rasterizer, tab_x, tab_y - 3, tab_w, 16, PANEL_INNER_BG);
            stroke_rect(rasterizer, tab_x, tab_y - 3, tab_w, 16, DIVIDER_COLOR);
        }
        draw_shadow_text(
            rasterizer,
            tab_x + 8,
            tab_y + 1,
            label,
            if active { TEXT_ACCENT } else { TEXT_MUTED },
        );
        tab_x += tab_w + 10;
    }
    draw_shadow_text(
        rasterizer,
        w.saturating_sub(280),
        tab_y + 1,
        "[Tab] Switch  [Enter] Run/Warp",
        TEXT_MUTED,
    );

    // Main split pane geometry
    let body_y = tab_y + 22;
    let footer_h = 112;
    let body_h = h.saturating_sub(body_y + footer_h + 8);
    let left_w = ((w - 30) * 58) / 100;
    let right_x = 12 + left_w + 10;
    let right_w = w.saturating_sub(right_x + 12);

    // Left pane: selectable list (Checkpoints / Stages / Full Commands)
    fill_rect(rasterizer, 12, body_y, left_w, body_h, PANEL_INNER_BG);
    stroke_rect(rasterizer, 12, body_y, left_w, body_h, DIVIDER_COLOR);
    draw_left_pane(console, rasterizer, 12, body_y, left_w, body_h);

    // Right pane: always-visible Hotkeys + Command cheat-sheet
    fill_rect(rasterizer, right_x, body_y, right_w, body_h, PANEL_INNER_BG);
    stroke_rect(rasterizer, right_x, body_y, right_w, body_h, DIVIDER_COLOR);
    draw_right_reference_pane(console, rasterizer, right_x, body_y, right_w, body_h);

    // Footer: output log + command input box
    let footer_y = body_y + body_h + 8;
    fill_rect(rasterizer, 12, footer_y, w - 24, 68, PANEL_INNER_BG);
    stroke_rect(rasterizer, 12, footer_y, w - 24, 68, DIVIDER_COLOR);

    let log_len = console.output_log.len();
    let start_log = log_len.saturating_sub(4);
    for (i, line) in console.output_log[start_log..].iter().enumerate() {
        let ly = footer_y + 7 + i * 15;
        let color = if line.starts_with("ERR:") || line.starts_with("Unknown") {
            TEXT_RED
        } else if line.starts_with('>') {
            TEXT_CYAN
        } else {
            TEXT_WHITE
        };
        let truncated = truncate_ascii(line, (w - 44) / 8);
        draw_shadow_text(rasterizer, 20, ly, &truncated, color);
    }

    // Command prompt box
    let input_y = footer_y + 74;
    fill_rect(rasterizer, 12, input_y, w - 24, 24, INPUT_BG);
    stroke_rect(rasterizer, 12, input_y, w - 24, 24, TEXT_CYAN);
    let prompt = format!("> {}_", console.input_buffer);
    let prompt_trunc = truncate_ascii(&prompt, (w - 44) / 8);
    draw_shadow_text(rasterizer, 20, input_y + 8, &prompt_trunc, TEXT_ACCENT);
}

fn draw_left_pane(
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
    let row_h = 18;
    let visible_rows = ((h.saturating_sub(32)) / row_h).clamp(1, DEV_CONSOLE_VISIBLE_ROWS);
    let total = console.current_list_len();
    let start = console.scroll_offset.min(total.saturating_sub(1));
    let end = (start + visible_rows).min(total);

    for (vis_idx, row_idx) in (start..end).enumerate() {
        let ry = list_top + vis_idx * row_h;
        let selected = row_idx == console.selected_index;
        if selected {
            fill_rect(rasterizer, x + 4, ry - 2, w - 8, row_h - 1, SELECTED_ROW_BG);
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

fn draw_right_reference_pane(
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
                "Cycle Movement Speed (1x -> 2x -> 4x)",
                "Cycle Speed (1x / 2x / 4x)",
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

fn truncate_ascii(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else if max_chars > 2 {
        let mut out: String = s.chars().take(max_chars - 2).collect();
        out.push_str("..");
        out
    } else {
        s.chars().take(max_chars).collect()
    }
}

fn draw_shadow_text(
    rasterizer: &mut TextRasterizer,
    x: usize,
    y: usize,
    text: &str,
    color: [u8; 4],
) {
    rasterizer.draw_text(text, x, y, 1, color, true);
}

fn fill_rect(
    rasterizer: &mut TextRasterizer,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    color: [u8; 4],
) {
    let x_end = (x + w).min(rasterizer.width);
    let y_end = (y + h).min(rasterizer.height);
    for py in y..y_end {
        for px in x..x_end {
            rasterizer.blend_pixel(px, py, color);
        }
    }
}

fn stroke_rect(
    rasterizer: &mut TextRasterizer,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    color: [u8; 4],
) {
    if w == 0 || h == 0 {
        return;
    }
    fill_rect(rasterizer, x, y, w, 1, color);
    fill_rect(rasterizer, x, y + h - 1, w, 1, color);
    fill_rect(rasterizer, x, y, 1, h, color);
    fill_rect(rasterizer, x + w - 1, y, 1, h, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_dev_console_gui_non_empty_and_optional_preview_png() {
        let mut console = DevConsoleState::new(true);
        console.is_open = true;
        console.cheats.god_mode = true;
        console.cheats.speed_multiplier = 2.0;
        console.move_selection(4, DEV_CONSOLE_VISIBLE_ROWS);
        console.input_buffer = "cp hospital-1f".to_string();

        let mut rast = TextRasterizer::new(DEV_CONSOLE_WIDTH, DEV_CONSOLE_HEIGHT);
        let assists = DevPlaytestAssists::default();
        draw_dev_console_gui(&console, &assists, Some(6), "ap01", &mut rast);

        let non_zero = rast
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[3] > 0)
            .count();
        assert_eq!(non_zero, DEV_CONSOLE_WIDTH * DEV_CONSOLE_HEIGHT);

        if let Ok(out_path) = std::env::var("SH2_DEV_CONSOLE_PREVIEW_OUT") {
            let img = image::RgbaImage::from_raw(
                DEV_CONSOLE_WIDTH as u32,
                DEV_CONSOLE_HEIGHT as u32,
                rast.pixels,
            )
            .expect("valid RGBA image");
            img.save(&out_path).expect("save dev console preview PNG");
        }
    }
}

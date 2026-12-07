//! Interactive puzzle cursor, digit, dial, wheel, and slot HUD overlays (`SH2-254`).

use sh2_core::events::stage_programs::ActivePuzzleHudSnapshot;

use crate::atlas_font::{AtlasFont, Sh2TextColor};
use crate::font::TextRasterizer;

const PANEL_BG: [u8; 4] = [10, 12, 16, 205];
const PANEL_BORDER: [u8; 4] = [150, 155, 165, 195];
const CURSOR_BORDER: [u8; 4] = [235, 215, 130, 245];
const CURSOR_FILL: [u8; 4] = [225, 195, 105, 68];
const LIT_FILL: [u8; 4] = [170, 205, 235, 80];
const TEXT_BRIGHT: [u8; 4] = [235, 238, 244, 245];
const TEXT_DIM: [u8; 4] = [165, 172, 184, 225];

/// Draws the active interactive puzzle HUD overlay for `snapshot` into `rast`.
pub fn draw_puzzle_hud(
    snapshot: &ActivePuzzleHudSnapshot,
    font: &AtlasFont,
    rast: &mut TextRasterizer,
) {
    let w = rast.width;
    let h = rast.height;
    if w < 160 || h < 120 {
        return;
    }

    match snapshot {
        ActivePuzzleHudSnapshot::Clock { hour, minute } => {
            let line = format!("CLOCK  {hour:02}:{minute:02}");
            draw_compact_banner(
                rast,
                font,
                &line,
                "LEFT/RIGHT: Move Hands   E/BKSP: Confirm",
            );
        }
        ActivePuzzleHudSnapshot::CoinDesk {
            cursor_slot,
            selected_coin_id,
            placed,
        } => {
            let coin_name = match *selected_coin_id {
                50 => "Snake",
                51 => "Old Man",
                52 => "Prisoner",
                _ => "None",
            };
            let mut slots = String::new();
            for (i, &id) in placed.iter().enumerate() {
                let tag = match id {
                    50 => "S",
                    51 => "O",
                    52 => "P",
                    _ => "_",
                };
                if i == *cursor_slot {
                    slots.push_str(&format!("[{tag}] "));
                } else {
                    slots.push_str(&format!(" {tag}  "));
                }
            }
            let title = format!("COIN DESK  {slots} | Coin: {coin_name}");
            draw_compact_banner(
                rast,
                font,
                &title,
                "LEFT/RIGHT: Hole   UP/DOWN: Coin   E: Place   BKSP: Exit",
            );
        }
        ActivePuzzleHudSnapshot::SafeDial {
            dial_pos,
            matched_steps,
        } => {
            let title = format!(
                "SAFE DIAL  Pos: {:02}  Steps: {}/4",
                dial_pos + 1,
                matched_steps
            );
            draw_compact_banner(
                rast,
                font,
                &title,
                "LEFT/RIGHT: Turn Dial   E: Open   BKSP: Exit",
            );
        }
        ActivePuzzleHudSnapshot::HospitalKeypad { cursor, digits } => {
            let mut buf = String::new();
            for &d in digits {
                if d == 0 {
                    buf.push('-');
                } else {
                    buf.push((b'0' + d) as char);
                }
            }
            draw_keypad_3x3(
                rast,
                font,
                &format!("KEYPAD  [{buf}]"),
                *cursor,
                None,
                "ARROWS: Move   E: Press   BKSP: Exit",
            );
        }
        ActivePuzzleHudSnapshot::RoachKeypad {
            cursor,
            entered_len,
            lit_buttons,
        } => {
            draw_keypad_3x3(
                rast,
                font,
                &format!("BUG ROOM KEYPAD  ({entered_len}/3)"),
                *cursor,
                Some(*lit_buttons),
                "ARROWS: Move   E: Press   BKSP: Exit",
            );
        }
        ActivePuzzleHudSnapshot::LouiseBox {
            wheel_mode,
            cursor,
            keypad_digits,
            wheels,
            locks_open,
        } => {
            let mode = if *wheel_mode { "WHEELS" } else { "KEYPAD" };
            let locks = format!(
                "K1:{} K2:{} W:{} P:{}",
                if locks_open[0] { "OK" } else { "--" },
                if locks_open[1] { "OK" } else { "--" },
                if locks_open[2] { "OK" } else { "--" },
                if locks_open[3] { "OK" } else { "--" },
            );
            let detail = if *wheel_mode {
                format!(
                    "Wheels [{}{}{}{}] (Sel {})",
                    wheels[0],
                    wheels[1],
                    wheels[2],
                    wheels[3],
                    cursor + 1
                )
            } else {
                let d: String = keypad_digits
                    .iter()
                    .map(|&v| if v == 0 { '-' } else { (b'0' + v) as char })
                    .collect();
                format!("Keypad [{d}] (Digit {})", cursor + 1)
            };
            draw_compact_banner(
                rast,
                font,
                &format!("LOUISE BOX ({mode})  {detail}  {locks}"),
                "UP/DOWN: Mode   LEFT/RIGHT: Select   E: Act   BKSP: Exit",
            );
        }
        ActivePuzzleHudSnapshot::QuizChest { row, col, answers } => {
            draw_quiz_grid(rast, font, *row, *col, *answers);
        }
        ActivePuzzleHudSnapshot::PrisonGallows { cursor, mounted } => {
            let names = ["Oppressor", "Gluttonous Pig", "Seductress"];
            let status: String = (0..3)
                .map(|i| {
                    let mark = if mounted[i] { "SET" } else { "---" };
                    if i == *cursor {
                        format!("[{}:{mark}] ", names[i])
                    } else {
                        format!(" {}:{mark}  ", names[i])
                    }
                })
                .collect();
            draw_compact_banner(
                rast,
                font,
                &format!("GALLOWS  {status}"),
                "LEFT/RIGHT: Tablet   E: Mount   BKSP: Exit",
            );
        }
        ActivePuzzleHudSnapshot::LabyrinthCube {
            plane,
            roll,
            passage_open,
            maria_path_open,
        } => {
            let door = if *maria_path_open {
                "MARIA PATH OPEN"
            } else if *passage_open {
                "PASSAGE OPEN"
            } else {
                "CLOSED"
            };
            draw_compact_banner(
                rast,
                font,
                &format!("ROTATING CUBE  Plane:{plane} Roll:{roll}  [{door}]"),
                "ARROWS: Rotate 90 deg   E/BKSP: Exit",
            );
        }
        ActivePuzzleHudSnapshot::Hangman {
            cursor,
            pull_mode,
            pulled,
        } => {
            let mode = if *pull_mode {
                "PULL NOOSE"
            } else {
                "INSPECT CORPSE"
            };
            let slots: String = (0..6)
                .map(|i| {
                    let s = if pulled[i] { "X" } else { &(i + 1).to_string() };
                    if i == *cursor {
                        format!("[{s}]")
                    } else {
                        format!(" {s} ")
                    }
                })
                .collect();
            draw_compact_banner(
                rast,
                font,
                &format!("HANGED MEN ({mode})  {slots}"),
                "LEFT/RIGHT: Slot   E: Confirm   BKSP: Exit",
            );
        }
        ActivePuzzleHudSnapshot::MusicBox {
            cursor,
            selected_item_id,
            seats,
        } => {
            let box_label = |id: u8| match id {
                67 => "Mermaid",
                68 => "Cinderella",
                69 => "SnowWhite",
                _ => "Empty",
            };
            let mut line = String::from("MUSIC BOX  ");
            for (i, &id) in seats.iter().enumerate() {
                let s = box_label(id);
                if i == *cursor {
                    line.push_str(&format!("[{s}] "));
                } else {
                    line.push_str(&format!(" {s}  "));
                }
            }
            if *cursor == 3 {
                line.push_str("[PLAY]");
            } else {
                line.push_str(" PLAY ");
            }
            line.push_str(&format!(" | Hand: {}", box_label(*selected_item_id)));
            draw_compact_banner(
                rast,
                font,
                &line,
                "LEFT/RIGHT: Slot/Play   UP/DOWN: Box   E: Place/Play   BKSP: Exit",
            );
        }
        ActivePuzzleHudSnapshot::BriefcaseDrums {
            cursor,
            letters,
            hint_word,
        } => {
            let mut s = String::from("BRIEFCASE  ");
            for (i, &ch) in letters.iter().enumerate() {
                let c = (ch as char).to_ascii_uppercase();
                if i == *cursor {
                    s.push_str(&format!("[{c}] "));
                } else {
                    s.push_str(&format!(" {c}  "));
                }
            }
            if let Some(hint) = hint_word {
                s.push_str(&format!(" (Photo: {})", hint.to_ascii_uppercase()));
            }
            draw_compact_banner(
                rast,
                font,
                &s,
                "LEFT/RIGHT: Drum   UP/DOWN/E: Turn   BKSP: Exit",
            );
        }
        ActivePuzzleHudSnapshot::Room312Vcr { has_videotape } => {
            let status = if *has_videotape {
                "ROOM 312 VCR  [Videotape Ready]"
            } else {
                "ROOM 312 VCR  [No Videotape]"
            };
            draw_compact_banner(rast, font, status, "E: Insert Tape   BKSP: Exit");
        }
        ActivePuzzleHudSnapshot::BaldwinTombstone {
            cursor_board,
            pending_rotation,
            placed,
        } => {
            let names = ["White", "Black", "Red"];
            let mut s = String::from("TOMBSTONE  ");
            for (i, name) in names.iter().enumerate() {
                let mark = if placed[i] { "SET" } else { "---" };
                if i == *cursor_board {
                    s.push_str(&format!("[{name}:{mark}] "));
                } else {
                    s.push_str(&format!(" {name}:{mark}  "));
                }
            }
            s.push_str(&format!(" Rot: {} deg", u16::from(*pending_rotation) * 90));
            draw_compact_banner(
                rast,
                font,
                &s,
                "LEFT/RIGHT: Board   UP/DOWN: Rotate   E: Place   BKSP: Exit",
            );
        }
    }
}

fn draw_compact_banner(rast: &mut TextRasterizer, font: &AtlasFont, title: &str, hint: &str) {
    let w = rast.width;
    let h = rast.height;
    let scale = (h as f32 / 720.0).max(0.5);
    let sp = |v: f32| (v * scale).round().max(1.0) as usize;
    let box_w = (w * 7 / 10)
        .clamp(sp(440.0), sp(820.0))
        .min(w.saturating_sub(sp(24.0)));
    let box_h = sp(74.0);
    let x0 = w.saturating_sub(box_w) / 2;
    let y0 = h.saturating_sub(box_h).saturating_sub(sp(28.0));

    rast.fill_rect(x0, y0, box_w, box_h, PANEL_BG);
    rast.draw_rect_outline(x0, y0, box_w, box_h, sp(2.0), PANEL_BORDER);
    font.draw_line_centered(
        rast,
        title,
        (x0 + box_w / 2, y0 + sp(12.0)),
        sp(20.0),
        Sh2TextColor::White,
        true,
    );
    font.draw_line_centered(
        rast,
        hint,
        (x0 + box_w / 2, y0 + sp(44.0)),
        sp(15.0),
        Sh2TextColor::MutedFooter,
        true,
    );
}

fn draw_keypad_3x3(
    rast: &mut TextRasterizer,
    font: &AtlasFont,
    title: &str,
    cursor: usize,
    lit_buttons: Option<[u8; 3]>,
    hint: &str,
) {
    let w = rast.width;
    let h = rast.height;
    let scale = (h as f32 / 720.0).max(0.5);
    let sp = |v: f32| (v * scale).round().max(1.0) as usize;
    let cell = sp(58.0);
    let gap = sp(10.0);
    let grid = cell * 3 + gap * 2;
    let panel_w = (grid + sp(64.0)).max(sp(280.0));
    let panel_h = grid + sp(108.0);
    let x0 = w.saturating_sub(panel_w) / 2;
    let y0 = h.saturating_sub(panel_h) / 2;

    rast.fill_rect(x0, y0, panel_w, panel_h, PANEL_BG);
    rast.draw_rect_outline(x0, y0, panel_w, panel_h, sp(2.0), PANEL_BORDER);
    font.draw_line_centered(
        rast,
        title,
        (x0 + panel_w / 2, y0 + sp(14.0)),
        sp(20.0),
        Sh2TextColor::White,
        true,
    );

    let gx = x0 + (panel_w - grid) / 2;
    let gy = y0 + sp(50.0);
    for idx in 0..9usize {
        let r = idx / 3;
        let c = idx % 3;
        let cx = gx + c * (cell + gap);
        let cy = gy + r * (cell + gap);
        let is_cursor = idx == cursor;
        let is_lit = lit_buttons.is_some_and(|lit| lit.contains(&(idx as u8)));

        if is_cursor {
            rast.fill_rect(cx, cy, cell, cell, CURSOR_FILL);
            rast.draw_rect_outline(cx, cy, cell, cell, sp(3.0), CURSOR_BORDER);
        } else if is_lit {
            rast.fill_rect(cx, cy, cell, cell, LIT_FILL);
            rast.draw_rect_outline(cx, cy, cell, cell, sp(2.0), [190, 220, 250, 220]);
        } else {
            rast.fill_rect(cx, cy, cell, cell, [26, 30, 38, 185]);
            rast.draw_rect_outline(cx, cy, cell, cell, sp(1.0), [96, 102, 114, 170]);
        }
        let digit = format!("{}", idx + 1);
        let color = if is_cursor {
            CURSOR_BORDER
        } else {
            TEXT_BRIGHT
        };
        font.draw_line(
            rast,
            &digit,
            (cx + cell / 2 - sp(7.0), cy + sp(16.0)),
            sp(24.0),
            color,
            true,
        );
    }

    font.draw_line_centered(
        rast,
        hint,
        (x0 + panel_w / 2, y0 + panel_h - sp(28.0)),
        sp(14.0),
        Sh2TextColor::MutedFooter,
        true,
    );
}

fn draw_quiz_grid(
    rast: &mut TextRasterizer,
    font: &AtlasFont,
    sel_row: usize,
    sel_col: usize,
    answers: [u8; 3],
) {
    let w = rast.width;
    let h = rast.height;
    let scale = (h as f32 / 720.0).max(0.5);
    let sp = |v: f32| (v * scale).round().max(1.0) as usize;
    let panel_w = sp(340.0);
    let panel_h = sp(220.0);
    let x0 = w.saturating_sub(panel_w).saturating_sub(sp(36.0));
    let y0 = h.saturating_sub(panel_h) / 2;

    rast.fill_rect(x0, y0, panel_w, panel_h, PANEL_BG);
    rast.draw_rect_outline(x0, y0, panel_w, panel_h, sp(2.0), PANEL_BORDER);
    font.draw_line_centered(
        rast,
        "TRICK OR TREAT QUIZ",
        (x0 + panel_w / 2, y0 + sp(12.0)),
        sp(19.0),
        Sh2TextColor::White,
        true,
    );

    let cell_w = sp(62.0);
    let cell_h = sp(34.0);
    let row_step = sp(44.0);
    let col_step = sp(78.0);
    for (r, &selected_answer) in answers.iter().enumerate() {
        let ry = y0 + sp(48.0) + r * row_step;
        font.draw_line(
            rast,
            &format!("Q{}", r + 1),
            (x0 + sp(22.0), ry + sp(8.0)),
            sp(20.0),
            TEXT_DIM,
            true,
        );
        for c in 0..3usize {
            let cx = x0 + col_step + c * col_step;
            let is_cursor = r == sel_row && c == sel_col;
            let is_pressed = selected_answer == (c + 1) as u8;
            if is_cursor {
                rast.fill_rect(cx, ry, cell_w, cell_h, CURSOR_FILL);
                rast.draw_rect_outline(cx, ry, cell_w, cell_h, sp(3.0), CURSOR_BORDER);
            } else if is_pressed {
                rast.fill_rect(cx, ry, cell_w, cell_h, LIT_FILL);
                rast.draw_rect_outline(cx, ry, cell_w, cell_h, sp(2.0), [190, 225, 250, 220]);
            } else {
                rast.fill_rect(cx, ry, cell_w, cell_h, [24, 28, 36, 180]);
                rast.draw_rect_outline(cx, ry, cell_w, cell_h, sp(1.0), [90, 96, 108, 160]);
            }
            font.draw_line(
                rast,
                &format!("{}", c + 1),
                (cx + sp(24.0), ry + sp(6.0)),
                sp(20.0),
                if is_cursor {
                    CURSOR_BORDER
                } else {
                    TEXT_BRIGHT
                },
                true,
            );
        }
    }

    font.draw_line_centered(
        rast,
        "ARROWS: Select   E: Press   BKSP: Exit",
        (x0 + panel_w / 2, y0 + panel_h - sp(28.0)),
        sp(14.0),
        Sh2TextColor::MutedFooter,
        true,
    );
}

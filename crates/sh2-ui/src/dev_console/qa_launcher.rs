//! QA Launcher Tab (`[4] QA LAUNCHER`) rasterizer and Dev Console mouse hit-testing (`SH2-383`).

use sh2_debug::{
    DevConsoleState, DevConsoleTab, QaBadgeTone, QaLauncherContext, QaLauncherSection,
    QaLauncherState, QaSweepStatus, ALL_QA_LAUNCHER_SECTIONS, ALL_QA_SWEEPS,
};

use crate::font::TextRasterizer;

use super::{
    draw_shadow_text, fill_rect, split_pane_geometry, stroke_rect, truncate_ascii, BODY_Y,
    DEV_CONSOLE_HEIGHT, DEV_CONSOLE_TABS, DEV_CONSOLE_VISIBLE_ROWS, DEV_CONSOLE_WIDTH,
    DIVIDER_COLOR, PANEL_INNER_BG, ROW_H, SELECTED_ROW_BG, TAB_Y, TEXT_ACCENT, TEXT_CYAN,
    TEXT_GREEN, TEXT_MUTED, TEXT_RED, TEXT_WHITE,
};

/// Number of list rows visible in the `native-upgrade` QA Launcher left pane below its sub-tab strip.
pub const DEV_CONSOLE_QA_VISIBLE_ROWS: usize = 17;

/// Interactive click target returned by [`hit_test_dev_console`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DevConsoleHitTarget {
    /// Clicked one of the 4 top-level tabs (`Checkpoints`, `Stages`, `Commands`, `QaLauncher`).
    MainTab(DevConsoleTab),
    /// Clicked one of the 4 QA Launcher sub-section pills (`Tours`, `Repro`, `Assists`, `Sweeps`).
    QaSection(QaLauncherSection),
    /// Clicked a visible list row (resolved to absolute `row_idx` using `scroll_offset`).
    ListRow(usize),
}

/// Computes the exact swapchain viewport rectangle `(x, y, w, h)` used when blitting the Dev Console.
#[must_use]
pub fn dev_console_viewport_rect(win_w: f32, win_h: f32) -> (f32, f32, f32, f32) {
    let win_w = win_w.max(1.0);
    let win_h = win_h.max(1.0);
    let surf_w = DEV_CONSOLE_WIDTH as f32;
    let surf_h = DEV_CONSOLE_HEIGHT as f32;
    let scale = ((win_w * 0.92) / surf_w)
        .min((win_h * 0.90) / surf_h)
        .clamp(0.5, 1.5);
    let draw_w = (surf_w * scale).min(win_w);
    let draw_h = (surf_h * scale).min(win_h);
    let vx = ((win_w - draw_w) * 0.5).max(0.0);
    let vy = ((win_h - draw_h) * 0.5).max(0.0);
    (vx, vy, draw_w, draw_h)
}

/// Maps window physical pixel coordinates `(wx, wy)` into logical Dev Console surface coordinates
/// `(0..DEV_CONSOLE_WIDTH, 0..DEV_CONSOLE_HEIGHT)`, returning `None` if outside the overlay.
#[must_use]
pub fn window_to_dev_console_coords(
    wx: f32,
    wy: f32,
    win_w: f32,
    win_h: f32,
) -> Option<(usize, usize)> {
    let (vx, vy, draw_w, draw_h) = dev_console_viewport_rect(win_w, win_h);
    if wx < vx || wy < vy || wx >= vx + draw_w || wy >= vy + draw_h {
        return None;
    }
    let lx = (((wx - vx) / draw_w) * DEV_CONSOLE_WIDTH as f32).floor() as usize;
    let ly = (((wy - vy) / draw_h) * DEV_CONSOLE_HEIGHT as f32).floor() as usize;
    if lx < DEV_CONSOLE_WIDTH && ly < DEV_CONSOLE_HEIGHT {
        Some((lx, ly))
    } else {
        None
    }
}

/// Hit-tests logical Dev Console coordinates `(lx, ly)` against tabs, QA sub-tabs, and list rows.
#[must_use]
pub fn hit_test_dev_console(
    console: &DevConsoleState,
    list_len: usize,
    lx: usize,
    ly: usize,
) -> Option<DevConsoleHitTarget> {
    // 1. Main tab strip
    if ly >= TAB_Y.saturating_sub(3) && ly < TAB_Y + 13 {
        let mut tab_x = 12;
        for (tab, label) in DEV_CONSOLE_TABS {
            let tab_w = label.len() * 8 + 16;
            if lx >= tab_x && lx < tab_x + tab_w {
                return Some(DevConsoleHitTarget::MainTab(tab));
            }
            tab_x += tab_w + 8;
        }
    }

    let (body_h, left_w, _, _) = split_pane_geometry(DEV_CONSOLE_WIDTH, DEV_CONSOLE_HEIGHT);
    let left_x = 12;

    // 2. QA Launcher sub-section pills inside left pane header
    if console.active_tab == DevConsoleTab::QaLauncher
        && (BODY_Y + 5..BODY_Y + 23).contains(&ly)
        && lx >= left_x
        && lx < left_x + left_w
    {
        let mut sx = left_x + 8;
        for &sec in ALL_QA_LAUNCHER_SECTIONS {
            let pill_w = sec.label().len() * 8 + 14;
            if lx >= sx && lx < sx + pill_w {
                return Some(DevConsoleHitTarget::QaSection(sec));
            }
            sx += pill_w + 6;
        }
    }

    // 3. Left scrollable list rows
    if lx >= left_x + 4 && lx < left_x + left_w.saturating_sub(4) && list_len > 0 {
        let (list_top, visible_rows) = if console.active_tab == DevConsoleTab::QaLauncher {
            (
                BODY_Y + 34,
                ((body_h.saturating_sub(40)) / ROW_H).clamp(1, DEV_CONSOLE_QA_VISIBLE_ROWS),
            )
        } else {
            (
                BODY_Y + 26,
                ((body_h.saturating_sub(32)) / ROW_H).clamp(1, DEV_CONSOLE_VISIBLE_ROWS),
            )
        };
        if ly >= list_top.saturating_sub(2) {
            let rel_y = ly.saturating_sub(list_top.saturating_sub(2));
            let vis_idx = rel_y / ROW_H;
            if vis_idx < visible_rows {
                let start = console.scroll_offset.min(list_len.saturating_sub(1));
                let row_idx = start + vis_idx;
                if row_idx < list_len {
                    return Some(DevConsoleHitTarget::ListRow(row_idx));
                }
            }
        }
    }

    None
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_qa_launcher_left_pane(
    console: &DevConsoleState,
    qa_launcher: &QaLauncherState,
    qa_ctx: &QaLauncherContext<'_>,
    rasterizer: &mut TextRasterizer,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
) {
    // Sub-section tab strip (`TOURS`, `REPRO`, `ASSISTS`, `SWEEPS`)
    let mut sx = x + 8;
    let sy = y + 6;
    for &sec in ALL_QA_LAUNCHER_SECTIONS {
        let active = qa_launcher.active_section == sec;
        let label = sec.label();
        let pill_w = label.len() * 8 + 14;
        if active {
            fill_rect(rasterizer, sx, sy, pill_w, 16, SELECTED_ROW_BG);
            stroke_rect(rasterizer, sx, sy, pill_w, 16, TEXT_CYAN);
        } else {
            fill_rect(rasterizer, sx, sy, pill_w, 16, PANEL_INNER_BG);
            stroke_rect(rasterizer, sx, sy, pill_w, 16, DIVIDER_COLOR);
        }
        draw_shadow_text(
            rasterizer,
            sx + 7,
            sy + 4,
            label,
            if active { TEXT_CYAN } else { TEXT_MUTED },
        );
        sx += pill_w + 6;
    }
    draw_shadow_text(
        rasterizer,
        x + w.saturating_sub(156),
        sy + 4,
        "[<-/->] Sub-Tab",
        TEXT_MUTED,
    );
    fill_rect(rasterizer, x + 4, y + 27, w - 8, 1, DIVIDER_COLOR);

    let rows = qa_launcher.build_rows(qa_ctx);
    let list_top = y + 34;
    let visible_rows = ((h.saturating_sub(40)) / ROW_H).clamp(1, DEV_CONSOLE_QA_VISIBLE_ROWS);
    let total = rows.len();
    if total == 0 {
        draw_shadow_text(
            rasterizer,
            x + 12,
            list_top + 4,
            "(No entries available)",
            TEXT_MUTED,
        );
        return;
    }

    let selected_clamped = console.selected_index.min(total - 1);
    let start = console.scroll_offset.min(total - 1);
    let end = (start + visible_rows).min(total);

    for (vis_idx, row_idx) in (start..end).enumerate() {
        let ry = list_top + vis_idx * ROW_H;
        let selected = row_idx == selected_clamped;
        if selected {
            fill_rect(rasterizer, x + 4, ry - 2, w - 8, ROW_H - 1, SELECTED_ROW_BG);
        }

        let row = &rows[row_idx];
        let badge_w = row.badge.as_ref().map_or(0, |b| b.len() * 8 + 12);
        let label_max_chars = (w.saturating_sub(24 + badge_w)) / 8;
        let prefix = if selected { "> " } else { "  " };
        let full_label = format!("{prefix}{}", row.label);
        draw_shadow_text(
            rasterizer,
            x + 8,
            ry + 2,
            &truncate_ascii(&full_label, label_max_chars),
            if selected { TEXT_ACCENT } else { TEXT_WHITE },
        );

        if let Some(ref badge) = row.badge {
            let bx = x + w.saturating_sub(badge.len() * 8 + 10);
            draw_shadow_text(rasterizer, bx, ry + 2, badge, badge_color(row.badge_tone));
        }
    }

    if qa_launcher.active_section == QaLauncherSection::Repro
        && qa_launcher.repro_folders.is_empty()
    {
        let hint_y = list_top + (end - start) * ROW_H + 8;
        if hint_y + 12 < y + h {
            draw_shadow_text(
                rasterizer,
                x + 12,
                hint_y,
                "No reports/YYYY-MM-DD/ folders found yet (press F10 in-game).",
                TEXT_MUTED,
            );
        }
    }
}

pub(crate) fn draw_qa_launcher_right_pane(
    qa_launcher: &QaLauncherState,
    qa_ctx: &QaLauncherContext<'_>,
    rasterizer: &mut TextRasterizer,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
) {
    let max_chars = (w.saturating_sub(16)) / 8;
    draw_shadow_text(
        rasterizer,
        x + 8,
        y + 7,
        "LIVE QA STATUS & SWEEP REPORTS:",
        TEXT_ACCENT,
    );
    fill_rect(rasterizer, x + 4, y + 20, w - 8, 1, DIVIDER_COLOR);

    let mut cy = y + 28;

    // Active QA Tour card
    draw_shadow_text(rasterizer, x + 8, cy, "QA TOUR (SH2-379):", TEXT_CYAN);
    cy += 14;
    if let Some(tour) = qa_ctx.active_tour {
        let stop = tour.current();
        let l1 = format!(
            "{} [{}/{}] - {}",
            tour.playlist.display_name(),
            tour.current_index + 1,
            tour.len(),
            stop.title
        );
        draw_shadow_text(
            rasterizer,
            x + 12,
            cy,
            &truncate_ascii(&l1, max_chars),
            TEXT_GREEN,
        );
        cy += 14;
        let l2 = format!(
            "Stage {} ({}) | PgUp/PgDn or L1+R1+DPad",
            stop.stage_id,
            stop.room_id.unwrap_or("default")
        );
        draw_shadow_text(
            rasterizer,
            x + 12,
            cy,
            &truncate_ascii(&l2, max_chars),
            TEXT_MUTED,
        );
    } else {
        draw_shadow_text(
            rasterizer,
            x + 12,
            cy,
            "Inactive (pick any playlist)",
            TEXT_MUTED,
        );
        cy += 14;
    }
    cy += 18;

    // Active Repro Queue card
    fill_rect(rasterizer, x + 4, cy - 4, w - 8, 1, DIVIDER_COLOR);
    draw_shadow_text(
        rasterizer,
        x + 8,
        cy + 2,
        "F10 REPRO QUEUE (SH2-378):",
        TEXT_CYAN,
    );
    cy += 16;
    if let Some(ref repro) = qa_ctx.active_repro {
        draw_shadow_text(
            rasterizer,
            x + 12,
            cy,
            &truncate_ascii(&repro.banner_line, max_chars),
            TEXT_GREEN,
        );
        cy += 14;
        draw_shadow_text(
            rasterizer,
            x + 12,
            cy,
            &truncate_ascii(&repro.current_note, max_chars),
            TEXT_WHITE,
        );
    } else {
        let msg = format!(
            "Inactive ({} session folder(s) in reports/)",
            qa_launcher.repro_folders.len()
        );
        draw_shadow_text(
            rasterizer,
            x + 12,
            cy,
            &truncate_ascii(&msg, max_chars),
            TEXT_MUTED,
        );
        cy += 14;
    }
    cy += 18;

    // Dev Assists summary card
    fill_rect(rasterizer, x + 4, cy - 4, w - 8, 1, DIVIDER_COLOR);
    draw_shadow_text(
        rasterizer,
        x + 8,
        cy + 2,
        "SPEED ASSISTS (SH2-380):",
        TEXT_CYAN,
    );
    cy += 16;
    let dev = qa_ctx.dev_enabled;
    let assist_line = format!(
        "SKEL:{}  SPD:{:.0}x  GOD:{}  OHK:{}",
        if qa_ctx.assists.skeleton_key_active(dev) {
            "ON"
        } else {
            "OFF"
        },
        qa_ctx.assists.effective_time_scale(dev),
        if qa_ctx.assists.god_mode_active(dev) {
            "ON"
        } else {
            "OFF"
        },
        if qa_ctx.assists.one_hit_kill_active(dev) {
            "ON"
        } else {
            "OFF"
        },
    );
    draw_shadow_text(
        rasterizer,
        x + 12,
        cy,
        &truncate_ascii(&assist_line, max_chars),
        TEXT_WHITE,
    );
    cy += 20;

    // Sweep Runner status & index.html report paths
    fill_rect(rasterizer, x + 4, cy - 4, w - 8, 1, DIVIDER_COLOR);
    draw_shadow_text(
        rasterizer,
        x + 8,
        cy + 2,
        "SWEEP RUNNER (SH2-381 / SH2-382):",
        TEXT_CYAN,
    );
    cy += 18;

    for &kind in ALL_QA_SWEEPS {
        if cy + 28 > y + h {
            break;
        }
        let status = qa_launcher.sweep_status(kind);
        let badge = status.badge();
        draw_shadow_text(rasterizer, x + 12, cy, kind.label(), TEXT_WHITE);
        let bx = x + w.saturating_sub(badge.len() * 8 + 10);
        draw_shadow_text(rasterizer, bx, cy, &badge, badge_color(status.badge_tone()));
        cy += 14;

        let detail = match status {
            QaSweepStatus::Idle => format!("Out: {}/index.html", kind.default_out_dir()),
            QaSweepStatus::Running { out_dir } => {
                format!("Running... -> {}/index.html", out_dir.display())
            }
            QaSweepStatus::Finished {
                elapsed_secs,
                report_html,
                ..
            } => format!("{elapsed_secs:.1}s | {}", report_html.display()),
            QaSweepStatus::Error { message } => format!("ERR: {message}"),
        };
        let detail_color = match status {
            QaSweepStatus::Error { .. } => TEXT_RED,
            QaSweepStatus::Finished { .. } => TEXT_CYAN,
            _ => TEXT_MUTED,
        };
        draw_shadow_text(
            rasterizer,
            x + 16,
            cy,
            &truncate_ascii(&detail, max_chars.saturating_sub(1)),
            detail_color,
        );
        cy += 18;
    }
}

const fn badge_color(tone: QaBadgeTone) -> [u8; 4] {
    match tone {
        QaBadgeTone::Muted => TEXT_MUTED,
        QaBadgeTone::Accent => TEXT_ACCENT,
        QaBadgeTone::Green => TEXT_GREEN,
        QaBadgeTone::Red => TEXT_RED,
        QaBadgeTone::Cyan => TEXT_CYAN,
    }
}

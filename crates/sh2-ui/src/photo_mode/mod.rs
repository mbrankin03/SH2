//! Real-Time 6-DOF Photo Mode & `.dds` Cutscene Director Inspector 2D HUD rasterizer (`SH2-89`).

pub mod guides;

#[cfg(test)]
mod tests;

pub use guides::draw_safe_frame_guides;

use sh2_debug::{PhotoModeState, PhotoModeTab};

use crate::font::TextRasterizer;

const PANEL_BG: [u8; 4] = [10, 13, 18, 224];
const OUTER_BORDER: [u8; 4] = [0, 0, 0, 230];
const INNER_BORDER: [u8; 4] = [165, 185, 205, 195];
const DIVIDER: [u8; 4] = [95, 115, 138, 165];
const TITLE_COLOR: [u8; 4] = [245, 215, 145, 255];
const TAB_ACTIVE_BG: [u8; 4] = [48, 66, 86, 235];
const TAB_ACTIVE_FG: [u8; 4] = [255, 240, 185, 255];
const TAB_INACTIVE_FG: [u8; 4] = [150, 165, 180, 220];
const ROW_SELECTED_BG: [u8; 4] = [44, 62, 82, 225];
const LABEL_COLOR: [u8; 4] = [220, 228, 236, 255];
const VALUE_COLOR: [u8; 4] = [145, 220, 245, 255];
const VALUE_ACTIVE_COLOR: [u8; 4] = [255, 230, 135, 255];
const MUTED_COLOR: [u8; 4] = [160, 172, 186, 235];
const WARN_COLOR: [u8; 4] = [245, 145, 115, 255];
const OK_COLOR: [u8; 4] = [140, 230, 165, 255];
const TIMELINE_BG: [u8; 4] = [26, 32, 42, 235];
const TIMELINE_FILL: [u8; 4] = [235, 185, 90, 245];

/// Renders the complete Photo Mode overlay (safe-frame guides, control panel, Director Inspector,
/// and screenshot toast) into `rasterizer`.
pub fn draw_photo_mode_overlay(
    state: &PhotoModeState,
    base_grain_pct: u32,
    rasterizer: &mut TextRasterizer,
) {
    rasterizer.clear();
    if !state.active || state.pending_screenshot {
        return;
    }

    // 1. Safe-frame frustum guides (rendered behind panels; hidden when `hide_hud` is active)
    if !state.overrides.hide_hud {
        draw_safe_frame_guides(rasterizer, state.director.safe_frame_guide);
        draw_control_panel(state, base_grain_pct, rasterizer);
        if state.in_cutscene && state.director.show_overlay {
            draw_director_inspector_panel(state, rasterizer);
        }
        draw_hotkey_footer(state, rasterizer);
    }

    // 2. Transient screenshot confirmation toast
    if let Some(ref msg) = state.toast_message {
        draw_toast(msg, rasterizer);
    }
}

fn draw_panel_frame(rasterizer: &mut TextRasterizer, x: usize, y: usize, w: usize, h: usize) {
    rasterizer.fill_rect(x, y, w, h, PANEL_BG);
    rasterizer.draw_rect_outline(x, y, w, h, 1, OUTER_BORDER);
    if w > 2 && h > 2 {
        rasterizer.draw_rect_outline(x + 1, y + 1, w - 2, h - 2, 1, INNER_BORDER);
    }
}

fn draw_control_panel(
    state: &PhotoModeState,
    base_grain_pct: u32,
    rasterizer: &mut TextRasterizer,
) {
    let s = if rasterizer.width >= 2200 { 2 } else { 1 };
    let margin = 18 * s;
    let panel_w = (410 * s).min(rasterizer.width.saturating_sub(margin * 2));
    let rows = build_tab_rows(state, base_grain_pct);
    let header_h = 46 * s;
    let row_h = 20 * s;
    let telemetry_h = 54 * s;
    let panel_h = header_h + rows.len() * row_h + telemetry_h + 18 * s;
    let x = margin;
    let y = margin;

    draw_panel_frame(rasterizer, x, y, panel_w, panel_h);

    // Title
    let mode_tag = if state.in_cutscene {
        "PHOTO MODE // CUTSCENE"
    } else {
        "PHOTO MODE // 6-DOF"
    };
    rasterizer.draw_text(mode_tag, x + 12 * s, y + 10 * s, s, TITLE_COLOR, true);

    // Tabs
    let tabs: &[PhotoModeTab] = if state.in_cutscene {
        &[
            PhotoModeTab::Camera,
            PhotoModeTab::Atmosphere,
            PhotoModeTab::Director,
        ]
    } else {
        &[PhotoModeTab::Camera, PhotoModeTab::Atmosphere]
    };
    let mut tx = x + 12 * s;
    let ty = y + 25 * s;
    for &tab in tabs {
        let lbl = tab.label();
        let tw = (lbl.len() * 8 + 12) * s;
        let th = 14 * s;
        let is_cur = tab == state.active_tab;
        if is_cur {
            rasterizer.fill_rect(tx, ty, tw, th, TAB_ACTIVE_BG);
            rasterizer.draw_rect_outline(tx, ty, tw, th, 1, VALUE_ACTIVE_COLOR);
        }
        rasterizer.draw_text(
            lbl,
            tx + 6 * s,
            ty + 3 * s,
            s,
            if is_cur {
                TAB_ACTIVE_FG
            } else {
                TAB_INACTIVE_FG
            },
            true,
        );
        tx += tw + 6 * s;
    }

    rasterizer.fill_rect(
        x + 8 * s,
        y + header_h - 2 * s,
        panel_w - 16 * s,
        s,
        DIVIDER,
    );

    // Parameter rows
    let mut ry = y + header_h + 4 * s;
    for (idx, (label, value)) in rows.iter().enumerate() {
        let selected = idx == state.selected_row;
        if selected {
            rasterizer.fill_rect(
                x + 6 * s,
                ry - 2 * s,
                panel_w - 12 * s,
                row_h,
                ROW_SELECTED_BG,
            );
            rasterizer.draw_rect_outline(
                x + 6 * s,
                ry - 2 * s,
                panel_w - 12 * s,
                row_h,
                1,
                VALUE_ACTIVE_COLOR,
            );
        }
        let prefix = if selected { "> " } else { "  " };
        rasterizer.draw_text(
            &format!("{prefix}{label}"),
            x + 12 * s,
            ry + 4 * s,
            s,
            if selected {
                VALUE_ACTIVE_COLOR
            } else {
                LABEL_COLOR
            },
            true,
        );
        let val_str = if selected {
            format!("< {value} >")
        } else {
            value.clone()
        };
        let val_w = val_str.len() * 8 * s;
        let vx = (x + panel_w).saturating_sub(val_w + 14 * s);
        rasterizer.draw_text(
            &val_str,
            vx,
            ry + 4 * s,
            s,
            if selected {
                VALUE_ACTIVE_COLOR
            } else {
                VALUE_COLOR
            },
            true,
        );
        ry += row_h;
    }

    // Live 6-DOF camera telemetry block
    rasterizer.fill_rect(x + 8 * s, ry + 4 * s, panel_w - 16 * s, s, DIVIDER);
    let cam = &state.camera;
    let ty0 = ry + 10 * s;
    rasterizer.draw_text(
        &format!(
            "EYE  X:{:7.0} Y:{:7.0} Z:{:7.0} mm",
            cam.eye.x, cam.eye.y, cam.eye.z
        ),
        x + 12 * s,
        ty0,
        s,
        MUTED_COLOR,
        true,
    );
    rasterizer.draw_text(
        &format!(
            "LENS {:5.1}mm (FOV {:4.1}d) ROLL {:+5.1}d",
            cam.focal_mm,
            cam.fov_y_radians().to_degrees(),
            cam.roll_deg
        ),
        x + 12 * s,
        ty0 + 14 * s,
        s,
        MUTED_COLOR,
        true,
    );
    rasterizer.draw_text(
        &format!(
            "YAW {:5.1}d  PITCH {:+5.1}d  CLAMP:{}",
            cam.yaw.to_degrees(),
            cam.pitch.to_degrees(),
            if cam.clamp_to_room_bounds {
                "ON"
            } else {
                "OFF"
            }
        ),
        x + 12 * s,
        ty0 + 28 * s,
        s,
        MUTED_COLOR,
        true,
    );
}

fn build_tab_rows(state: &PhotoModeState, base_grain_pct: u32) -> Vec<(&'static str, String)> {
    match state.active_tab {
        PhotoModeTab::Camera => vec![
            ("Camera Mode", state.camera.mode.label().to_string()),
            ("Focal Length", format!("{:.0} mm", state.camera.focal_mm)),
            ("Camera Roll", format!("{:+.0} deg", state.camera.roll_deg)),
            (
                "Move Speed",
                format!("{:.0} mm/s", state.camera.move_speed_mm_per_sec),
            ),
            (
                "Room Bounds Clamp",
                if state.camera.clamp_to_room_bounds {
                    "ON".to_string()
                } else {
                    "OFF".to_string()
                },
            ),
            ("Reset Camera", "[ENTER]".to_string()),
        ],
        PhotoModeTab::Atmosphere => {
            let ov = &state.overrides;
            let fl = match ov.flashlight_override {
                None => "INHERIT",
                Some(true) => "FORCED ON",
                Some(false) => "FORCED OFF",
            };
            let grain = ov
                .grain_intensity_pct
                .map(|p| format!("{p}%"))
                .unwrap_or_else(|| format!("AUTO ({base_grain_pct}%)"));
            vec![
                ("Fog Density", format!("{:.1}x", ov.fog_density_scale)),
                ("Fog Color", ov.fog_color_label().to_string()),
                ("Flashlight", fl.to_string()),
                (
                    "Flashlight Anchor",
                    if ov.flashlight_detached {
                        "DETACHED".to_string()
                    } else {
                        "ATTACHED".to_string()
                    },
                ),
                ("Film Grain", grain),
                ("Vignette", format!("{:.0}%", ov.vignette_strength * 100.0)),
                (
                    "Hide HUD [H]",
                    if ov.hide_hud {
                        "HIDDEN".to_string()
                    } else {
                        "VISIBLE".to_string()
                    },
                ),
            ]
        }
        PhotoModeTab::Director => vec![
            (
                "Cutscene Playback",
                if state.director.cutscene_paused {
                    "PAUSED".to_string()
                } else {
                    "PLAYING".to_string()
                },
            ),
            ("Step Frame (30Hz)", "-1 / +1".to_string()),
            ("Scrub Timeline", "-15 / +15".to_string()),
            (
                "Safe-Frame Guide",
                state.director.safe_frame_guide.label().to_string(),
            ),
            (
                "Director Overlay",
                if state.director.show_overlay {
                    "VISIBLE".to_string()
                } else {
                    "HIDDEN".to_string()
                },
            ),
        ],
    }
}

fn draw_director_inspector_panel(state: &PhotoModeState, rasterizer: &mut TextRasterizer) {
    let s = if rasterizer.width >= 2200 { 2 } else { 1 };
    let margin = 18 * s;
    let panel_w = (440 * s).min(rasterizer.width.saturating_sub(margin * 2));
    let dir = &state.director;
    let shown_actors = dir.actors.len().min(6);
    let panel_h = (158 + shown_actors * 16) * s;
    let x = rasterizer.width.saturating_sub(panel_w + margin);
    let y = margin;

    draw_panel_frame(rasterizer, x, y, panel_w, panel_h);

    let status_badge = if dir.cutscene_paused {
        "PAUSED"
    } else {
        "PLAY"
    };
    rasterizer.draw_text(
        &format!(
            "DIRECTOR INSPECTOR // #{} ({}) [{}]",
            dir.demo_no, dir.stage_name, status_badge
        ),
        x + 12 * s,
        y + 10 * s,
        s,
        TITLE_COLOR,
        true,
    );

    // Timeline bar + 30 Hz frame counter
    let frac = if dir.max_scene_frame > 0.0 {
        (dir.scene_frame / dir.max_scene_frame).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let bar_x = x + 12 * s;
    let bar_y = y + 28 * s;
    let bar_w = panel_w - 24 * s;
    let bar_h = 10 * s;
    rasterizer.fill_rect(bar_x, bar_y, bar_w, bar_h, TIMELINE_BG);
    rasterizer.fill_rect(
        bar_x,
        bar_y,
        ((bar_w as f32) * frac).round() as usize,
        bar_h,
        TIMELINE_FILL,
    );
    rasterizer.draw_rect_outline(bar_x, bar_y, bar_w, bar_h, 1, INNER_BORDER);

    rasterizer.draw_text(
        &format!(
            "FRAME {:6.1} / {:5.0} (30Hz)  [{:.1}%]  [ / ] STEP",
            dir.scene_frame,
            dir.max_scene_frame,
            frac * 100.0
        ),
        x + 12 * s,
        y + 44 * s,
        s,
        VALUE_COLOR,
        true,
    );

    rasterizer.fill_rect(x + 8 * s, y + 58 * s, panel_w - 16 * s, s, DIVIDER);

    // Authored `.dds` camera readout
    if let Some(cam) = dir.authored_camera {
        let cut_tag = if cam.is_hard_cut { " [CUT]" } else { "" };
        rasterizer.draw_text(
            &format!(
                "DDS CAM EYE ({:.0}, {:.0}, {:.0}){cut_tag}",
                cam.eye.x, cam.eye.y, cam.eye.z
            ),
            x + 12 * s,
            y + 66 * s,
            s,
            LABEL_COLOR,
            true,
        );
        rasterizer.draw_text(
            &format!(
                "TGT ({:.0}, {:.0}, {:.0})  PLANE:{:.1}",
                cam.interest.x, cam.interest.y, cam.interest.z, cam.plane
            ),
            x + 12 * s,
            y + 80 * s,
            s,
            MUTED_COLOR,
            true,
        );
        rasterizer.draw_text(
            &format!(
                "FOV:{:.1}d  EQ:{:.1}mm  ROLL:{:+.1}d  GUIDE:{}",
                cam.fov_y_deg,
                cam.focal_mm,
                cam.roll_deg,
                dir.safe_frame_guide.label()
            ),
            x + 12 * s,
            y + 94 * s,
            s,
            MUTED_COLOR,
            true,
        );
    }

    rasterizer.fill_rect(x + 8 * s, y + 110 * s, panel_w - 16 * s, s, DIVIDER);
    rasterizer.draw_text(
        "ACTORS (SLOT / NAME / STATE / AID / ANM / CLS)",
        x + 12 * s,
        y + 118 * s,
        s,
        TITLE_COLOR,
        true,
    );

    let mut ay = y + 134 * s;
    for actor in dir.actors.iter().take(shown_actors) {
        let state_str = if actor.culled_offscreen_4x3 {
            "CULL4:3"
        } else if actor.visible {
            "VIS"
        } else {
            "HID"
        };
        let cls_str = if actor.has_cls {
            format!("C:{:.0}", actor.global_cls_frame)
        } else {
            "C:--".to_string()
        };
        let line = format!(
            "#{} {:<12} {:<7} A:{:03} F:{:5.1} {}",
            actor.slot_index,
            actor.actor_name.chars().take(12).collect::<String>(),
            state_str,
            actor.current_aid,
            actor.global_anm_frame,
            cls_str
        );
        let color = if actor.culled_offscreen_4x3 {
            WARN_COLOR
        } else if actor.visible {
            OK_COLOR
        } else {
            MUTED_COLOR
        };
        rasterizer.draw_text(&line, x + 12 * s, ay, s, color, true);
        ay += 16 * s;
    }
}

fn draw_hotkey_footer(state: &PhotoModeState, rasterizer: &mut TextRasterizer) {
    let s = if rasterizer.width >= 2200 { 2 } else { 1 };
    let text = if state.in_cutscene {
        "[WASD/QE] Fly  [Arrows] Menu  [Tab] Tab  [Space] Pause  [[ / ]] -1/+1  [Z/C] Roll  [H] HUD  [F12] Shot  [F11/Esc] Exit"
    } else {
        "[WASD/QE] Fly  [Arrows] Menu  [Tab] Tab  [Z/C] Roll  [Scroll] Zoom  [H] Hide HUD  [F12] Shot  [F11/Esc] Exit"
    };
    let bar_h = 22 * s;
    let bar_w = (text.len() * 8 + 20) * s;
    let bx = rasterizer.width.saturating_sub(bar_w) / 2;
    let by = rasterizer.height.saturating_sub(bar_h + 12 * s);
    draw_panel_frame(rasterizer, bx, by, bar_w.min(rasterizer.width), bar_h);
    rasterizer.draw_text(text, bx + 10 * s, by + 7 * s, s, LABEL_COLOR, true);
}

fn draw_toast(msg: &str, rasterizer: &mut TextRasterizer) {
    let s = if rasterizer.width >= 2200 { 2 } else { 1 };
    let tw = (msg.len() * 8 + 24) * s;
    let th = 24 * s;
    let x = rasterizer.width.saturating_sub(tw) / 2;
    let y = rasterizer.height.saturating_sub(th + 42 * s);
    draw_panel_frame(rasterizer, x, y, tw.min(rasterizer.width), th);
    rasterizer.draw_text(msg, x + 12 * s, y + 8 * s, s, OK_COLOR, true);
}

//! 2D HUD overlay for the Grapple Animation & Elevation Inspection Room (`SH2-57`).

use crate::state::AppState;
use sh2_debug::{JamesAnmSource, GRAPPLE_CATALOG};

pub(super) fn render_hud(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
) {
    state.begin_hud_overlay();

    let white = [225, 225, 225, 255];
    let yellow = [245, 210, 65, 255];
    let cyan = [105, 215, 235, 255];
    let green = [120, 230, 150, 255];
    let muted = [165, 165, 170, 255];
    let magenta = [240, 110, 200, 255];

    let entry = state.grapple_viewer.current_entry();
    let cur_idx = state.grapple_viewer.selected_index + 1;
    let total = GRAPPLE_CATALOG.len();

    // Top Title & Encounter Selector
    state.menu_rasterizer.draw_text(
        &format!(
            "[GRAPPLE ANIMATION ROOM] ENCOUNTER [{}/{}]: {}",
            cur_idx, total, entry.name
        ),
        20,
        20,
        1,
        yellow,
        true,
    );

    state.menu_rasterizer.draw_text(
        &format!("SCENARIO: {}", entry.description),
        20,
        42,
        1,
        white,
        true,
    );

    // Creature & James Animation Playhead telemetry
    let e_clip = state.grapple_viewer.active_enemy_clip();
    let j_clip = state.grapple_viewer.active_james_clip();
    let e_time = state.grapple_viewer.enemy_time;
    let j_time = state.grapple_viewer.james_time;
    let e_dur = e_clip.duration_seconds();
    let j_dur = j_clip.duration_seconds();
    let e_f = state.grapple_viewer.enemy_current_frame();
    let j_f = state.grapple_viewer.james_current_frame();

    state.menu_rasterizer.draw_text(
        &format!(
            "ENEMY ANIMATION [1 to cycle]: {} | Frame: {:.1} (Range: {}..={}) | Rate: {:.0} fps | Time: {:.2}s / {:.2}s ({})",
            state.grapple_viewer.active_enemy_clip_name(),
            e_f,
            e_clip.start_frame,
            e_clip.end_frame,
            e_clip.fps,
            if e_dur > 0.0 { e_time % e_dur } else { 0.0 },
            e_dur,
            if e_clip.looping { "LOOP" } else { "ONCE" }
        ),
        20,
        66,
        1,
        magenta,
        true,
    );

    let j_source = state.grapple_viewer.active_james_anm_source();
    let all_sources = JamesAnmSource::all();
    let src_idx = all_sources.iter().position(|&s| s == j_source).unwrap_or(0) + 1;
    state.menu_rasterizer.draw_text(
        &format!(
            "ACTIVE ANM FILE [3 / Shift+3]: [{}/{}] {} ({} frames)",
            src_idx,
            all_sources.len(),
            j_source.label(),
            j_source.total_frames()
        ),
        20,
        88,
        1,
        cyan,
        true,
    );

    let j_header = if state.grapple_viewer.is_free_scrubbing {
        format!(
            "JAMES CLIP [FREE SCRUB] [M to exit]: {} | Frame: {:.1} (Range: {}..={}) | Rate: {:.0} fps | Time: {:.2}s / {:.2}s",
            state.grapple_viewer.active_james_clip_name(),
            j_f,
            j_clip.start_frame,
            j_clip.end_frame,
            j_clip.fps,
            if j_dur > 0.0 { j_time % j_dur } else { 0.0 },
            j_dur
        )
    } else {
        format!(
            "JAMES CLIP [2 to fwd, 4 / Shift+2 to rev]: {} | Frame: {:.1} (Range: {}..={}) | Rate: {:.0} fps | Time: {:.2}s / {:.2}s ({})",
            state.grapple_viewer.active_james_clip_name(),
            j_f,
            j_clip.start_frame,
            j_clip.end_frame,
            j_clip.fps,
            if j_dur > 0.0 { j_time % j_dur } else { 0.0 },
            j_dur,
            if j_clip.looping { "LOOP" } else { "ONCE" }
        )
    };
    state
        .menu_rasterizer
        .draw_text(&j_header, 20, 110, 1, cyan, true);

    // Vertical Elevation & Spatial Alignment readout
    let cur_elevation = state.grapple_viewer.james_y_offset;
    let def_elevation = entry.default_james_y_offset;
    let lift_delta = cur_elevation - def_elevation;
    let cur_z = entry.default_anchor_offset.z + state.grapple_viewer.relative_z_offset;
    let def_z = entry.default_anchor_offset.z;
    let z_delta = state.grapple_viewer.relative_z_offset;

    state.menu_rasterizer.draw_text(
        &format!(
            "JAMES ELEVATION (Y): {:+7.1} mm [Default: {:+7.1} mm, Delta: {:+6.1} mm] [UP/DOWN or I/K (±25mm)]",
            cur_elevation, def_elevation, lift_delta
        ),
        20,
        134,
        1,
        green,
        true,
    );
    state.menu_rasterizer.draw_text(
        &format!(
            "CREATURE DIST   (Z): {:+7.1} mm [Default: {:+7.1} mm, Delta: {:+6.1} mm] [LEFT/RIGHT or J/L (±25mm)]",
            cur_z, def_z, z_delta
        ),
        20,
        156,
        1,
        green,
        true,
    );

    state.menu_rasterizer.draw_text(
        &format!("KONAMI PS2 DATA: {}", entry.notes),
        20,
        178,
        1,
        yellow,
        true,
    );

    // Playback state & Camera telemetry
    let cam = &state.grapple_viewer.camera;
    let status_str = if state.grapple_viewer.is_paused {
        "PAUSED [Step: '[' or ']']"
    } else {
        "PLAYING [Space to Pause]"
    };
    let tex_quality = state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .texture_quality;
    state.menu_rasterizer.draw_text(
        &format!(
            "STATUS: {} | SPEED: {:.2}x [-/+] | CAM DIST: {:.0} mm | SKELETON: {} [B] | TEXTURES: {} [H/T]",
            status_str,
            state.grapple_viewer.playback_speed,
            cam.distance,
            if state.grapple_viewer.skeleton_overlay {
                "ON"
            } else {
                "OFF"
            },
            tex_quality.label()
        ),
        20,
        202,
        1,
        white,
        true,
    );

    // Bottom hotkey legend
    if state.grapple_viewer.is_free_scrubbing {
        state.menu_rasterizer.draw_text(
            "[PgUp/PgDn] Shift Window (±15)  [, / .] Window Size (±5)  [Home/End] Jump Start/End  [3/Shift+3] ANM File  [M] Exit Scrub",
            20,
            664,
            1,
            yellow,
            true,
        );
    } else {
        state.menu_rasterizer.draw_text(
            "[TAB/N/P] Encounter  [1] Enemy Clip  [2/4] James Clip  [3/Shift+3] ANM File (15 Files)  [M] Free Scrub",
            20,
            664,
            1,
            white,
            true,
        );
    }
    state.menu_rasterizer.draw_text(
        "[Up/Down or I/K] James Height (Y)  [Left/Right or J/L] Dist (Z)  [Space] Pause  [[ / ]] Step  [-/+] Speed  [R] Reset  [B] Skeleton  [Esc] Exit",
        20,
        686,
        1,
        muted,
        true,
    );

    state.finish_hud_overlay(encoder, surface_view);
}

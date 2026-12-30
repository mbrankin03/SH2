//! 2D HUD telemetry overlay for the 8-Material Surface Footstep & 3D SFX Attenuation Test Chamber (`SH2-61`).

use crate::state::AppState;
use sh2_audio::{
    compute_se_call_pos_distance_f, footstep_sddata_indices,
    footstep_sddata_indices_for_cld_material,
};
use sh2_core::SurfaceMaterial;

pub(super) fn render_hud(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
) {
    state.begin_hud_overlay();

    let yellow = [245, 210, 65, 255];
    let cyan = [105, 215, 235, 255];
    let green = [120, 230, 150, 255];
    let white = [235, 235, 235, 255];
    let orange = [255, 165, 75, 255];
    let muted = [165, 165, 175, 255];

    let p_pos = state.sim_core.scenario.player_position;
    let active_mat = state.sim_core.active_floor_material;
    let is_running = state.sim_core.last_locomotion.state.is_running();

    let bank_count = state
        .audio_bank
        .as_ref()
        .map(|b| b.sddata_entry_count())
        .unwrap_or(0);
    let bank_rate = state
        .audio_bank
        .as_ref()
        .map(|b| b.primary_sample_rate())
        .unwrap_or(0);
    let pack_label = if bank_rate >= 48000 {
        "SH2:EE LOSSLESS 48 kHz (sh2e/sound/sddata.bin)"
    } else {
        "ORIGINAL PS2/PC 16-22.05 kHz (data/sound/sddata.bin)"
    };

    state.menu_rasterizer.draw_text(
        "SILENT HILL 2 - 8-MATERIAL SURFACE FOOTSTEP & 3D SFX ATTENUATION CHAMBER [SH2-61]",
        20,
        16,
        2,
        yellow,
        true,
    );

    state.menu_rasterizer.draw_text(
        &format!(
            "ACTIVE SFX BANK [B]: {} | Loaded WAVs: {} / 417 ({} Hz)",
            pack_label, bank_count, bank_rate
        ),
        20,
        44,
        1,
        green,
        true,
    );

    let (step_l, step_r) = footstep_sddata_indices_for_cld_material(
        state.active_maria,
        state.sim_core.active_floor_cld_material,
        is_running,
    );
    state.menu_rasterizer.draw_text(
        &format!(
            "CHARACTER [C]: {} | FLOOR SURFACE: {:?} ({}) | GAIT: {} | Footstep Pair: sddata[{}, {}] | Total Steps: {}",
            if state.active_maria { "Maria (Born From A Wish)" } else { "James Sunderland" },
            active_mat,
            active_mat.label(),
            if is_running { "RUN (Shift)" } else { "WALK" },
            step_l,
            step_r,
            state.surface_sfx_room.footstep_counter
        ),
        20,
        64,
        1,
        cyan,
        true,
    );

    // 8-Material Pad Table
    state.menu_rasterizer.draw_text(
        "--- 8 COLLISION FLOOR MATERIAL PADS (.cld FloorTriangle::material 0..=7 | Press [1-8] to Teleport) ---",
        20,
        90,
        1,
        yellow,
        true,
    );

    let all_mats = [
        SurfaceMaterial::Concrete,
        SurfaceMaterial::Wood,
        SurfaceMaterial::Metal,
        SurfaceMaterial::Carpet,
        SurfaceMaterial::Water,
        SurfaceMaterial::Grass,
        SurfaceMaterial::Gravel,
        SurfaceMaterial::Blood,
    ];
    for (i, &mat) in all_mats.iter().enumerate() {
        let y = 110 + i * 20;
        let (wl, wr) = footstep_sddata_indices(state.active_maria, mat, false);
        let (rl, rr) = footstep_sddata_indices(state.active_maria, mat, true);
        let is_cur = mat == active_mat;
        let row_col = if is_cur { green } else { white };
        let marker = if is_cur { ">> ACTIVE PAD <<" } else { "" };

        state.menu_rasterizer.draw_text(
            &format!(
                "[Key {}] Mat #{}: {:<22} | Walk L/R: sddata[{:>3}, {:>3}] | Run L/R: sddata[{:>3}, {:>3}] {}",
                i + 1,
                i,
                mat.label(),
                wl,
                wr,
                rl,
                rr,
                marker
            ),
            20,
            y,
            1,
            row_col,
            true,
        );
    }

    // 3D Positional Attenuation Telemetry (`SeCallPosDistanceF` `0x5155E0`)
    let emit_pos = state.surface_sfx_room.emitter_pos;
    let (listener_yaw, _) = state.sim_core.active_listener_yaw_pitch(1.0);
    let eval = compute_se_call_pos_distance_f(p_pos, listener_yaw, emit_pos, 1.0);
    let (_, preset_label) = state.surface_sfx_room.current_spatial_preset();

    state.menu_rasterizer.draw_text(
        "--- 3D POSITIONAL ATTENUATION & AZIMUTH PANNING (SeCallPosDistanceF 0x5155E0: d_min=1500, d_max=11500) ---",
        20,
        282,
        1,
        yellow,
        true,
    );
    state.menu_rasterizer.draw_text(
        &format!(
            "EMITTER BEACON [G]: (X:{:.0}, Z:{:.0}) | PLAYER: (X:{:.0}, Z:{:.0}) | 3D DISTANCE: {:.0}u | PRESET [T]: {}",
            emit_pos.x, emit_pos.z, p_pos.x, p_pos.z, eval.distance, preset_label
        ),
        20,
        302,
        1,
        cyan,
        true,
    );
    state.menu_rasterizer.draw_text(
        &format!(
            "PROXIMITY v: {:.3} | EFFECTIVE GAIN: {:.1}% | shSdCall BYTE: {} | DIR: {:+}deg | STEREO PAN: {:+.2}",
            eval.proximity_v,
            eval.effective_gain * 100.0,
            eval.driver_attenuation_byte,
            eval.direction_deg,
            eval.stereo_pan
        ),
        20,
        322,
        1,
        orange,
        true,
    );

    // Raw 417-entry `sddata.bin` Jukebox & Last Triggered Event
    let b_idx = state.surface_sfx_room.browse_sddata_idx;
    let wav_meta = state
        .audio_bank
        .as_ref()
        .and_then(|b| b.get_sddata_meta(b_idx))
        .map(|w| {
            format!(
                "{} Hz, {} ch, {} bytes, loops={} (loop_start={})",
                w.sample_rate, w.channels, w.pcm_byte_len, w.loops, w.loop_start
            )
        })
        .unwrap_or_else(|| "Unloaded".to_string());

    state.menu_rasterizer.draw_text(
        &format!(
            "SDDATA JUKEBOX [PgUp/PgDn/Enter]: Entry #{} / 416 ({}) | LAST EVENT: {}",
            b_idx, wav_meta, state.surface_sfx_room.last_triggered_desc
        ),
        20,
        348,
        1,
        green,
        true,
    );

    // Footer Controls
    state.menu_rasterizer.draw_text(
        "[WASD + Shift] Walk/Run Across 8 Material Pads  |  [1-8] Teleport to Material Pad  |  [C] Switch James / Maria",
        20,
        648,
        1,
        yellow,
        true,
    );
    state.menu_rasterizer.draw_text(
        "[H] Fire 3D Emitter SFX  |  [G] Move Emitter Distance (1500..11500u)  |  [T] Cycle 3D SFX Preset  |  [B] Swap 48kHz / PS2 Pack",
        20,
        668,
        1,
        white,
        true,
    );
    state.menu_rasterizer.draw_text(
        "[PgUp/PgDn/Enter] Browse 417 WAVs  |  [J/L] Save/Start Chime  |  [F] Flashlight  |  [V] Camera Mode  |  [X] Shoulder  |  [F4] Guides",
        20,
        688,
        1,
        muted,
        true,
    );

    state.finish_hud_overlay(encoder, surface_view);
}

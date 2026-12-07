//! Campaign 2D HUD, overlay menus (Game Over, Save/Load, Results, Credits, FMV subtitles),
//! native cutaway compositing, standalone messages, and screen fades.

use crate::rooms::combat_arena::CombatArenaRoomController;
use crate::rooms::fmv_player::render_fmv_subtitles;
use crate::rooms::RoomController;
use crate::state::AppState;
use sh2_core::campaign::{CampaignPhase, OverlayMenuKind};

use super::{cutaway, messages};

pub(super) fn render_hud(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
) {
    let Some(ref orch) = state.campaign_orchestrator else {
        return;
    };
    let fade_alpha = orch.fade.black_alpha();
    let phase_snapshot = orch.phase.clone();
    let play_time_secs = orch.play_time_secs;

    let font = sh2_ui::AtlasFont::shared(None);
    match phase_snapshot {
        CampaignPhase::GameOver => {
            crate::ingame_menus::ensure_gameover_tex_loaded(state);
            state.begin_hud_overlay();
            let tex = state
                .ingame_menus
                .cached_gameover_tex
                .as_ref()
                .map(|(w, h, rgba)| (rgba.as_slice(), *w, *h));
            sh2_ui::draw_gameover_screen(
                &state.ingame_menus.gameover,
                tex,
                font,
                &mut state.menu_rasterizer,
            );
            state.finish_hud_overlay(encoder, surface_view);
            return;
        }
        CampaignPhase::OverlayMenu(OverlayMenuKind::Save) => {
            let scenario = state.menu_ctrl.title_sm.selected_scenario;
            crate::ingame_menus::ensure_savebg_loaded(state, scenario);
            if state.ingame_menus.save_load.is_none() {
                state.ingame_menus.save_load = Some(crate::ingame_menus::build_save_load_screen(
                    state,
                    sh2_ui::SaveLoadMode::Save,
                ));
            }
            state.begin_hud_overlay();
            let bg = state
                .ingame_menus
                .cached_savebg_tex
                .as_ref()
                .map(|(w, h, rgba)| (rgba.as_slice(), *w, *h));
            if let Some(ref sl) = state.ingame_menus.save_load {
                sh2_ui::draw_save_load_screen(sl, bg, font, &mut state.menu_rasterizer);
            }
            if let Some((mx, my)) = state.last_cursor_pos {
                let norm_x = (mx as f32) / state.surface_config.width.max(1) as f32;
                let norm_y = (my as f32) / state.surface_config.height.max(1) as f32;
                sh2_ui::menu::draw_pc_mouse_cursor(&mut state.menu_rasterizer, norm_x, norm_y);
            }
            state.finish_hud_overlay(encoder, surface_view);
            return;
        }
        CampaignPhase::EndingCredits {
            showing_results: true,
            ending_stage,
        } => {
            let clear_profile =
                sh2_core::campaign::ClearDataProfile::load_from_dir(&state.menu_ctrl.save_dir);
            let action = state.sim_core.scenario.action_difficulty;
            let riddle = state.sim_core.scenario.riddle_difficulty;
            let preset = state
                .menu_ctrl
                .options_menu
                .original_config
                .detect_enhanced_preset();
            let ruleset = if preset == sh2_core::config::EnhancedPreset::Ps2Authentic {
                sh2_core::endings::RankingRuleset::Ps2Original
            } else {
                sh2_core::endings::RankingRuleset::PcDirectorCut
            };
            let mut info = state.sim_core.scenario.playing_info.clone();
            info.stage = ending_stage as u8;
            info.time = play_time_secs as f32;
            info.savecount = info.savecount.max(
                state
                    .ingame_menus
                    .save_load
                    .as_ref()
                    .and_then(|sl| sl.slots.iter().map(|s| s.snapshot.save_count).max())
                    .unwrap_or(0) as u16,
            );
            info.clear_end_kind =
                sh2_core::endings::ClearEndKind::from_clear_data(clear_profile.clear_data);
            info.clear_end_number = clear_profile.clear_data.clear_count;
            info.battle_level = match action {
                sh2_core::config::ActionDifficulty::Beginner => 0,
                sh2_core::config::ActionDifficulty::Easy => 1,
                sh2_core::config::ActionDifficulty::Normal => 2,
                sh2_core::config::ActionDifficulty::Hard => 3,
            };
            info.riddle_level = match riddle {
                sh2_core::config::RiddleDifficulty::Easy => 0,
                sh2_core::config::RiddleDifficulty::Normal => 1,
                sh2_core::config::RiddleDifficulty::Hard => 2,
                sh2_core::config::RiddleDifficulty::Extra => 3,
            };
            info.item_get = info.item_get.max(
                state
                    .sim_core
                    .scenario
                    .inventory_mgr
                    .total_items_picked_up(),
            );
            info.hidden_item_get = state.sim_core.scenario.inventory_mgr.secret_items_mask();
            let current_ending = sh2_ui::results::state::ending_from_stage(ending_stage as u8)
                .unwrap_or(sh2_core::endings::GameEnding::Leave);
            let results = sh2_ui::ResultsScreen::from_playing_info_with_ending(
                &info,
                current_ending,
                action,
                riddle,
                ruleset,
            );
            state.reset_hud_overlay_tint();
            let vp = (state.menu_rasterizer.width, state.menu_rasterizer.height);
            let fp = sh2_ui::results_render_fingerprint(&results, vp);
            let needs_redraw = state.menu_overlay_fingerprint != Some(fp);
            if needs_redraw {
                sh2_ui::draw_results_screen(&results, font, &mut state.menu_rasterizer);
                state.menu_overlay_fingerprint = Some(fp);
            }
            state.present_hud_overlay(encoder, surface_view, needs_redraw);
            return;
        }
        CampaignPhase::EndingCredits {
            showing_results: false,
            ..
        } => {
            state.begin_hud_overlay();
            if let Some(ref seq) = state.campaign_credits_seq {
                seq.render(&mut state.menu_rasterizer, font);
            }
            state.finish_hud_overlay(encoder, surface_view);
            return;
        }
        CampaignPhase::FmvPlayback { .. } => {
            state.begin_hud_overlay();
            render_fmv_subtitles(state);
            if fade_alpha > 0.005 {
                let w = state.menu_rasterizer.width;
                let h = state.menu_rasterizer.height;
                let a = (fade_alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
                state.menu_rasterizer.fill_rect(0, 0, w, h, [0, 0, 0, a]);
            }
            state.finish_hud_overlay(encoder, surface_view);
            return;
        }
        CampaignPhase::OverlayMenu(_) => {
            crate::ingame_menus::render_overlay(state, encoder, surface_view);
            return;
        }
        CampaignPhase::RoomLoading { .. } | CampaignPhase::DoorTransition { .. } => {
            if let Some(mut ls) = state.loading_screen.take() {
                drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("Campaign Loading Screen Clear Pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: surface_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                }));
                ls.apply_config_style(&state.menu_ctrl.options_menu.original_config);
                let tint = [1.0f32, 1.0, 1.0, ls.fade_alpha];
                state.render_ctx.queue.write_buffer(
                    &state.menu_uniform_buffer,
                    0,
                    bytemuck::cast_slice(&tint),
                );
                state.inventory_rasterizer.clear();
                state.inventory_overlay_fingerprint = None;
                ls.render(font, &mut state.inventory_rasterizer);
                let vp = state.ps2_ui_viewport();
                state.present_inventory_overlay_in_viewport(encoder, surface_view, vp, true);
                state.loading_screen = Some(ls);
                return;
            }
        }
        _ => {}
    }

    let show_red_cross = state
        .menu_ctrl
        .options_menu
        .original_config
        .game
        .show_low_health_cross
        && matches!(phase_snapshot, CampaignPhase::ActiveGameplay)
        && state.ingame_menus.red_cross.alpha_u8() > 0;
    let has_cutaway = cutaway::has_active_cutaway(state);
    if !has_cutaway {
        state.native_cutaway_surface = None;
    }
    let active_msg = state
        .campaign_messages
        .active_page_text()
        .map(str::to_string);
    let active_spans = state
        .campaign_messages
        .active_page_spans()
        .map(<[(u8, String)]>::to_vec);

    let active_elevator = state.sim_core.scenario.active_elevator.clone();
    let active_puzzle_hud = state.sim_core.scenario.prog_runner.active_puzzle_hud(
        &state.sim_core.scenario.flags,
        &state.sim_core.scenario.puzzle_state,
        &state.sim_core.scenario.inventory_mgr,
    );
    let has_interactive_overlay = active_elevator.is_some() || active_puzzle_hud.is_some();

    if fade_alpha <= 0.005
        && !show_red_cross
        && !has_cutaway
        && !has_interactive_overlay
        && active_msg.is_none()
    {
        CombatArenaRoomController::render_hud(state, encoder, surface_view);
        return;
    }

    if has_cutaway {
        cutaway::render_campaign_cutaway_native(state, encoder, surface_view);
    }

    let needs_hud_pass = (show_red_cross && !has_cutaway)
        || has_interactive_overlay
        || active_msg.is_some()
        || fade_alpha > 0.005;
    if needs_hud_pass {
        if show_red_cross && !has_cutaway {
            crate::ingame_menus::ensure_red_cross_tex_loaded(state);
        }
        state.begin_hud_overlay();
        if show_red_cross && !has_cutaway {
            let rc_tex = state
                .ingame_menus
                .cached_red_cross_tex
                .as_ref()
                .map(|(w, h, rgba)| (rgba.as_slice(), *w, *h));
            state
                .ingame_menus
                .red_cross
                .draw(rc_tex, &mut state.menu_rasterizer);
        }
        if let Some(ref panel) = active_elevator {
            sh2_ui::draw_elevator_panel_hud(panel, font, &mut state.menu_rasterizer);
        } else if let Some(ref puzzle_hud) = active_puzzle_hud {
            sh2_ui::draw_puzzle_hud(puzzle_hud, font, &mut state.menu_rasterizer);
        }
        if let Some(ref text) = active_msg {
            // Exact 1:1 `EvSubPictureFilter` (`0x001acdf0`) + `EvSubPictureEnd` (`0x001ace70`,
            // `Event/event_sub.c:590-604`) & `sh2pc.exe` `0x005a0b3d`: 50% black dim overlay
            // (`FIX = 64/128 -> alpha = 128`) over cutaway stills during item/inspect messages.
            if has_cutaway {
                let w = state.menu_rasterizer.width;
                let h = state.menu_rasterizer.height;
                state.menu_rasterizer.fill_rect(
                    0,
                    0,
                    w,
                    h,
                    [0, 0, 0, cutaway::EV_SUB_PICTURE_FILTER_ALPHA_U8],
                );
            }
            if let Some(ref spans) = active_spans {
                messages::draw_campaign_message_spans(&mut state.menu_rasterizer, spans);
            } else {
                messages::draw_campaign_message(&mut state.menu_rasterizer, text);
            }
        }
        if fade_alpha > 0.005 {
            let w = state.menu_rasterizer.width;
            let h = state.menu_rasterizer.height;
            let a = (fade_alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
            state.menu_rasterizer.fill_rect(0, 0, w, h, [0, 0, 0, a]);
        }
        state.finish_hud_overlay(encoder, surface_view);
    }
}

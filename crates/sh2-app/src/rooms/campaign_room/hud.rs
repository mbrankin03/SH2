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
    let orch_fade_alpha = orch.fade.black_alpha();
    let drama_fade_alpha = state
        .drama_demo_session
        .as_ref()
        .filter(|s| s.player.locks_gameplay_input())
        .map(|s| s.player.fade_alpha)
        .unwrap_or(0.0);
    let fade_alpha = orch_fade_alpha.max(drama_fade_alpha);
    let fade_rgb = if drama_fade_alpha > orch_fade_alpha {
        [0, 0, 0]
    } else {
        orch.fade.rgb_u8()
    };
    let fade_is_fully_clear = orch.fade.is_fully_clear();
    let cutaway_fade_idle = matches!(
        orch.cutaway_fade,
        sh2_core::campaign::state::CutawayFadeState::Idle
    );
    let phase_snapshot = orch.phase.clone();
    let play_time_secs = orch.play_time_secs;

    let font = sh2_ui::AtlasFont::shared(None);
    match phase_snapshot {
        CampaignPhase::GameOver => {
            crate::ingame_menus::ensure_gameover_tex_loaded(state);
            let tex = state
                .ingame_menus
                .cached_gameover_tex
                .as_ref()
                .map(|(w, h, rgba)| (rgba.as_slice(), *w, *h));
            let ui_mode = state
                .menu_ctrl
                .committed_config()
                .effective_ui_aspect_layout_mode();
            state.ingame_menus.gameover.ui_layout_mode = ui_mode;
            let go = &state.ingame_menus.gameover;
            let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x4741_4D45_4F56_4552);
            h.write_usize(state.menu_rasterizer.width);
            h.write_usize(state.menu_rasterizer.height);
            h.write_u8(ui_mode as u8);
            h.write_u8(u8::from(font.renderer().is_vector()));
            h.write_opt_texture(tex);
            h.write_u8(go.phase as u8);
            h.write_u8(go.ps2_alpha);
            h.write_u32(go.frame_counter);
            h.write_u32(go.rng_state);
            let fp = h.finish();
            state.reset_hud_overlay_tint();
            let needs_redraw = state.menu_overlay_fingerprint != Some(fp);
            if needs_redraw {
                state.menu_rasterizer.clear();
                sh2_ui::draw_gameover_screen(
                    &state.ingame_menus.gameover,
                    tex,
                    font,
                    &mut state.menu_rasterizer,
                );
                state.menu_overlay_fingerprint = Some(fp);
            }
            state.present_hud_overlay(encoder, surface_view, needs_redraw);
            return;
        }
        CampaignPhase::OverlayMenu(OverlayMenuKind::Save) | CampaignPhase::SaveMenuFadeOut => {
            if state.ingame_menus.save_load.is_none()
                && matches!(
                    phase_snapshot,
                    CampaignPhase::OverlayMenu(OverlayMenuKind::Save)
                )
            {
                state.ingame_menus.save_load = Some(crate::ingame_menus::build_save_load_screen(
                    state,
                    sh2_ui::SaveLoadMode::Save,
                ));
            }
            let fade_u8 = if fade_alpha > 0.005 {
                (fade_alpha.clamp(0.0, 1.0) * 255.0).round() as u8
            } else {
                0
            };
            let fade_overlay = (fade_u8 > 0).then_some((fade_rgb, fade_u8));
            crate::ingame_menus::render_save_load_overlay(
                state,
                encoder,
                surface_view,
                font,
                fade_overlay,
            );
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
            let mut results = sh2_ui::ResultsScreen::from_playing_info_with_ending(
                &info,
                current_ending,
                action,
                riddle,
                ruleset,
            );
            results.ui_layout_mode = state
                .menu_ctrl
                .committed_config()
                .effective_ui_aspect_layout_mode();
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
            let fade_u8 = if fade_alpha > 0.005 {
                (fade_alpha.clamp(0.0, 1.0) * 255.0).round() as u8
            } else {
                0
            };
            let sub_line = crate::rooms::fmv_player::active_fmv_subtitle_text(state);
            if sub_line.is_none() && fade_u8 == 0 {
                return;
            }
            let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x464D_5653_5542_3031);
            h.write_usize(state.menu_rasterizer.width);
            h.write_usize(state.menu_rasterizer.height);
            h.write_u8(fade_u8);
            h.write_u8(u8::from(font.renderer().is_vector()));
            if let Some(ref line) = sub_line {
                h.write_u8(1);
                h.write_str(line);
            } else {
                h.write_u8(0);
            }
            let fp = h.finish();
            state.reset_hud_overlay_tint();
            let needs_redraw = state.menu_overlay_fingerprint != Some(fp);
            if needs_redraw {
                state.menu_rasterizer.clear();
                render_fmv_subtitles(state);
                if fade_u8 > 0 {
                    let w = state.menu_rasterizer.width;
                    let h_px = state.menu_rasterizer.height;
                    state
                        .menu_rasterizer
                        .fill_rect(0, 0, w, h_px, [0, 0, 0, fade_u8]);
                }
                state.menu_overlay_fingerprint = Some(fp);
            }
            state.present_hud_overlay(encoder, surface_view, needs_redraw);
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
                        depth_slice: None,
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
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
    let active_yes_no = state.campaign_messages.active_yes_no_selected();

    let show_puzzle_hud = fade_is_fully_clear && cutaway_fade_idle && drama_fade_alpha <= 0.005;
    let show_cutaway_cursor = cutaway::should_render_cutaway_cursor(
        has_cutaway,
        fade_is_fully_clear,
        cutaway_fade_idle,
        drama_fade_alpha,
    );
    let active_elevator = show_cutaway_cursor
        .then(|| state.sim_core.scenario.active_elevator.clone())
        .flatten();
    let active_puzzle_hud = show_puzzle_hud
        .then(|| {
            state.sim_core.scenario.prog_runner.active_puzzle_hud(
                &state.sim_core.scenario.flags,
                &state.sim_core.scenario.puzzle_state,
                &state.sim_core.scenario.inventory_mgr,
            )
        })
        .flatten();
    let has_cursor_eligible_overlay =
        active_elevator.is_some() || (show_cutaway_cursor && active_puzzle_hud.is_some());

    if fade_alpha <= 0.005
        && !show_red_cross
        && !has_cutaway
        && !has_cursor_eligible_overlay
        && active_msg.is_none()
    {
        CombatArenaRoomController::render_hud(state, encoder, surface_view);
        return;
    }

    if has_cutaway {
        cutaway::render_campaign_cutaway_native(state, encoder, surface_view);
    }

    let needs_hud_pass = (show_red_cross && !has_cutaway)
        || has_cursor_eligible_overlay
        || active_msg.is_some()
        || fade_alpha > 0.005;
    if needs_hud_pass {
        let cutaway_cursor_rect = if show_cutaway_cursor && has_cursor_eligible_overlay {
            cutaway::active_cutaway_cursor_rect(
                state,
                state.menu_rasterizer.width,
                state.menu_rasterizer.height,
            )
        } else {
            None
        };
        let active_elevator_cursor = cutaway::resolve_cutaway_cursor(
            show_cutaway_cursor,
            active_elevator.as_ref(),
            cutaway_cursor_rect,
        );
        let active_puzzle_cursor = cutaway::resolve_cutaway_cursor(
            show_cutaway_cursor,
            active_puzzle_hud.as_ref(),
            cutaway_cursor_rect,
        );
        let has_cursor_overlay = active_elevator_cursor.is_some() || active_puzzle_cursor.is_some();
        if show_red_cross && !has_cutaway {
            crate::ingame_menus::ensure_red_cross_tex_loaded(state);
        }
        if has_cursor_overlay {
            crate::ingame_menus::ensure_carsol_tex_loaded(state);
        }
        let fade_u8 = if fade_alpha > 0.005 {
            (fade_alpha.clamp(0.0, 1.0) * 255.0).round() as u8
        } else {
            0
        };
        let rc_tex = if show_red_cross && !has_cutaway {
            state
                .ingame_menus
                .cached_red_cross_tex
                .as_ref()
                .map(|(w, h, rgba)| (rgba.as_slice(), *w, *h))
        } else {
            None
        };
        let carsol_tex = if has_cursor_overlay {
            state
                .ingame_menus
                .cached_map_cursor
                .as_ref()
                .map(|(w, h, rgba)| (rgba.as_slice(), *w, *h))
        } else {
            None
        };
        let ui_mode = state
            .menu_ctrl
            .committed_config()
            .effective_ui_aspect_layout_mode();
        let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x4341_4D50_4855_4431);
        h.write_usize(state.menu_rasterizer.width);
        h.write_usize(state.menu_rasterizer.height);
        h.write_u8(u8::from(font.renderer().is_vector()));
        h.write_bool(show_red_cross && !has_cutaway);
        if show_red_cross && !has_cutaway {
            h.write_u8(ui_mode as u8);
            h.write_u8(state.ingame_menus.red_cross.alpha_u8());
            h.write_opt_texture(rc_tex);
        }
        if let Some((panel, r)) = active_elevator_cursor {
            h.write_u8(1);
            h.write_str(&format!("{panel:?}"));
            h.write_opt_texture(carsol_tex);
            h.write_u32(r.offset_x.to_bits());
            h.write_u32(r.offset_y.to_bits());
            h.write_u32(r.draw_width.to_bits());
            h.write_u32(r.draw_height.to_bits());
        } else if let Some((puzzle_hud, r)) = active_puzzle_cursor {
            h.write_u8(2);
            h.write_str(&format!("{puzzle_hud:?}"));
            h.write_opt_texture(carsol_tex);
            h.write_u32(r.offset_x.to_bits());
            h.write_u32(r.offset_y.to_bits());
            h.write_u32(r.draw_width.to_bits());
            h.write_u32(r.draw_height.to_bits());
        } else {
            h.write_u8(0);
        }
        h.write_bool(has_cutaway);
        if let Some(ref spans) = active_spans {
            h.write_u8(1);
            h.write_usize(spans.len());
            for (color_idx, span_text) in spans {
                h.write_u8(*color_idx);
                h.write_str(span_text);
            }
        } else if let Some(ref text) = active_msg {
            h.write_u8(2);
            h.write_str(text);
        } else {
            h.write_u8(0);
        }
        h.write_u8(active_yes_no.map_or(0, |s| s + 1));
        h.write_u8(fade_u8);
        if fade_u8 > 0 {
            h.write_u8(fade_rgb[0]);
            h.write_u8(fade_rgb[1]);
            h.write_u8(fade_rgb[2]);
        }
        let fp = h.finish();

        state.reset_hud_overlay_tint();
        let needs_redraw = state.menu_overlay_fingerprint != Some(fp);
        if needs_redraw {
            state.menu_rasterizer.clear();
            if show_red_cross && !has_cutaway {
                state.ingame_menus.red_cross.draw_with_mode(
                    rc_tex,
                    ui_mode,
                    &mut state.menu_rasterizer,
                );
            }
            if let Some((panel, r)) = active_elevator_cursor {
                sh2_ui::draw_elevator_panel_hud(
                    panel,
                    carsol_tex,
                    Some(r),
                    &mut state.menu_rasterizer,
                );
            } else if let Some((puzzle_hud, r)) = active_puzzle_cursor {
                sh2_ui::draw_puzzle_hud(
                    puzzle_hud,
                    carsol_tex,
                    Some(r),
                    &mut state.menu_rasterizer,
                );
            }
            if let Some(ref text) = active_msg {
                // Exact 1:1 `EvSubPictureFilter` (`0x001acdf0`) + `EvSubPictureEnd` (`0x001ace70`,
                // `Event/event_sub.c:590-604`) & `sh2pc.exe` `0x005a0b3d`: 50% black dim overlay
                // (`FIX = 64/128 -> alpha = 128`) over cutaway stills during item/inspect messages.
                if has_cutaway {
                    let w = state.menu_rasterizer.width;
                    let h_px = state.menu_rasterizer.height;
                    state.menu_rasterizer.fill_rect(
                        0,
                        0,
                        w,
                        h_px,
                        [0, 0, 0, cutaway::EV_SUB_PICTURE_FILTER_ALPHA_U8],
                    );
                }
                if let Some(ref spans) = active_spans {
                    messages::draw_campaign_message_spans(&mut state.menu_rasterizer, spans);
                } else {
                    messages::draw_campaign_message(&mut state.menu_rasterizer, text);
                }
                if let Some(yes_no_sel) = active_yes_no {
                    let prompt_lines = text.split('\n').count().max(1);
                    sh2_ui::subtitle::draw_yes_no_prompt_ps2(
                        &mut state.menu_rasterizer,
                        None,
                        prompt_lines,
                        yes_no_sel,
                    );
                }
            }
            if fade_u8 > 0 {
                let w = state.menu_rasterizer.width;
                let h_px = state.menu_rasterizer.height;
                state.menu_rasterizer.fill_rect(
                    0,
                    0,
                    w,
                    h_px,
                    [fade_rgb[0], fade_rgb[1], fade_rgb[2], fade_u8],
                );
            }
            state.menu_overlay_fingerprint = Some(fp);
        }
        state.present_hud_overlay(encoder, surface_view, needs_redraw);
    }
}

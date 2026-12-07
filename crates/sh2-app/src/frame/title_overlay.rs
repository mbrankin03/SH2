//! Title screen, loading screen, scenario select, and options menu 2D overlay rendering.

use crate::state::AppState;
use sh2_ui::menu::TitlePhase;

pub(super) fn render_title_menu_overlay(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
) {
    let fade_alpha = state.menu_ctrl.title_sm.fade_alpha;
    let phase = state.menu_ctrl.title_sm.phase;

    // Update menu blit tint buffer: full brightness (`[1.0, 1.0, 1.0, ls.fade_alpha]`) while
    // rendering `LoadingScreen` so it is never dimmed by `title_sm.fade_alpha` (`SH2-75`).
    let tint = if phase == TitlePhase::TransitionToGame {
        if let Some(ref ls) = state.loading_screen {
            [1.0, 1.0, 1.0, ls.fade_alpha]
        } else {
            [fade_alpha, fade_alpha, fade_alpha, fade_alpha]
        }
    } else {
        [fade_alpha, fade_alpha, fade_alpha, fade_alpha]
    };
    state
        .render_ctx
        .queue
        .write_buffer(&state.menu_uniform_buffer, 0, bytemuck::cast_slice(&tint));

    let enhanced_title = state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .enable_enhanced_title_screen;
    let active_title_bg = if enhanced_title {
        state
            .splash_title_bg
            .as_ref()
            .or(state.splash_title_bg_original.as_ref())
    } else {
        state
            .splash_title_bg_original
            .as_ref()
            .or(state.splash_title_bg.as_ref())
    };
    let has_active_title_bg = active_title_bg.is_some();
    let is_new_game_fade_out = phase == TitlePhase::TransitionToGame
        && state.loading_screen.is_none()
        && matches!(
            state.menu_ctrl.title_sm.launch_target,
            sh2_ui::menu::LaunchTarget::Campaign {
                is_continue: false,
                ..
            }
        );
    let bg_to_draw = match phase {
        TitlePhase::SplashIntro => state
            .menu_ctrl
            .title_sm
            .boot_sequence
            .current_logo()
            .and_then(|logo| {
                let idx = match logo {
                    sh2_ui::menu::BootLogoKind::CesaWarning => 0,
                    sh2_ui::menu::BootLogoKind::SceWarning => 1,
                    sh2_ui::menu::BootLogoKind::KonamiLogo => 2,
                    sh2_ui::menu::BootLogoKind::SplashLogo => 3,
                };
                state.boot_logo_bgs[idx].as_ref()
            }),
        TitlePhase::OptionsMenu
        | TitlePhase::LoadMenu
        | TitlePhase::TestRoomsSelect
        | TitlePhase::Credits => {
            None // Authentic PS2 draws over pure black backdrop
        }
        TitlePhase::TransitionToGame if !is_new_game_fade_out => None,
        _ => active_title_bg.or(state.splash_konami_bg.as_ref()),
    };

    let win_w = state.surface_config.width.max(1) as f32;
    let win_h = state.surface_config.height.max(1) as f32;
    let ui_vp = if phase == TitlePhase::OptionsMenu
        && state.menu_ctrl.options_menu.sub_screen == sh2_ui::OptionsSubScreen::HdrCalibrationWizard
    {
        (0.0, 0.0, win_w, win_h)
    } else {
        state.ps2_ui_viewport()
    };
    // Aspect-preserving UV crop for `sh2e/pic/etc/start00.tex` (`2732×2048` = 4:3) so it fills
    // 4:3, 16:9, and 21:9 natively without horizontal stretching or black bars.
    const TEX_ASPECT: f32 = 2732.0 / 2048.0;
    let win_aspect = win_w / win_h;
    let (u0, v0, u1, v1) = if win_aspect >= TEX_ASPECT {
        let clamped_aspect = win_aspect.min(2.15);
        let v_span = (TEX_ASPECT / clamped_aspect).clamp(0.62, 1.0);
        let pad = (1.0 - v_span) * 0.5;
        (0.0f32, pad, 1.0f32, 1.0 - pad)
    } else {
        let u_span = (win_aspect / TEX_ASPECT).clamp(0.45, 1.0);
        let pad = (1.0 - u_span) * 0.5;
        (pad, 0.0f32, 1.0 - pad, 1.0f32)
    };
    let bg_uniforms = [fade_alpha, fade_alpha, fade_alpha, 1.0, u0, v0, u1, v1];
    state.render_ctx.queue.write_buffer(
        &state.title_bg_uniform_buffer,
        0,
        bytemuck::cast_slice(&bg_uniforms),
    );

    let bg_w = if win_aspect > 2.15 {
        win_h * 2.15
    } else {
        win_w
    };
    let bg_x = (win_w - bg_w) * 0.5;
    let bg_vp = (bg_x, 0.0, bg_w, win_h);

    if let Some(bg) = bg_to_draw {
        if phase == TitlePhase::SplashIntro {
            state.blitter.render_with_bind_group_in_viewport(
                encoder,
                bg,
                surface_view,
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                ui_vp,
            );
        } else {
            state.blitter.render_with_bind_group_in_viewport(
                encoder,
                bg,
                surface_view,
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                bg_vp,
            );
        }
    } else {
        let _clear_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Menu Clear Pass"),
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
        });
    }

    // Render dynamic 2D overlay at 1920x1440 (exact 4:3) into centered `ps2_ui_viewport()`
    // so Title, Difficulty, Options, Credits, ExitConfirm, and Loading stay 4K-sharp with zero stretch on any monitor.
    // During `SplashIntro`, only render the 2D fallback text if the `.tex` logo is unavailable on disk.
    if phase != TitlePhase::SplashIntro || bg_to_draw.is_none() {
        if phase == TitlePhase::ExitConfirm {
            state.draw_fullscreen_dim_scrim(encoder, surface_view, 165);
        }

        // Compute state fingerprint for static/low-frequency title phases so unchanged frames skip
        // clearing, rasterizing, and uploading the 11.06 MB 1920x1440 inventory texture (`SH2-177`).
        let rast_vp = (
            state.inventory_rasterizer.width,
            state.inventory_rasterizer.height,
        );
        let static_fp: Option<u64> = match phase {
            TitlePhase::OptionsMenu => {
                let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5449_544C_454F_5054);
                h.write_u64(sh2_ui::options_render_fingerprint(
                    &state.menu_ctrl.options_menu,
                    rast_vp,
                ));
                h.write_f32(ui_vp.0);
                h.write_f32(ui_vp.1);
                h.write_f32(ui_vp.2);
                h.write_f32(ui_vp.3);
                h.write_opt_cursor(state.last_cursor_pos);
                Some(h.finish())
            }
            TitlePhase::TestRoomsSelect => {
                let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5449_544C_4554_524D);
                h.write_usize(rast_vp.0);
                h.write_usize(rast_vp.1);
                h.write_usize(state.menu_ctrl.title_sm.test_room_index);
                h.write_f32(ui_vp.0);
                h.write_f32(ui_vp.1);
                h.write_f32(ui_vp.2);
                h.write_f32(ui_vp.3);
                h.write_opt_cursor(state.last_cursor_pos);
                Some(h.finish())
            }
            TitlePhase::Credits => {
                let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5449_544C_4543_5244);
                h.write_usize(rast_vp.0);
                h.write_usize(rast_vp.1);
                h.write_usize(state.menu_ctrl.title_sm.credits_menu_index);
                h.write_bool(state.menu_ctrl.title_sm.sh2ee_credits_available);
                h.write_bool(state.menu_ctrl.title_sm.vsr_4k_credits_available);
                let sub_tag: u8 = match state.menu_ctrl.title_sm.credits_sub_view {
                    sh2_ui::menu::CreditsSubView::ChooserMenu => 0,
                    sh2_ui::menu::CreditsSubView::AttributionScreen => 1,
                    sh2_ui::menu::CreditsSubView::PlayingMovie { .. } => 2,
                };
                h.write_u8(sub_tag);
                h.write_f32(ui_vp.0);
                h.write_f32(ui_vp.1);
                h.write_f32(ui_vp.2);
                h.write_f32(ui_vp.3);
                h.write_opt_cursor(state.last_cursor_pos);
                Some(h.finish())
            }
            TitlePhase::ExitConfirm => {
                let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5449_544C_4545_5854);
                h.write_usize(rast_vp.0);
                h.write_usize(rast_vp.1);
                h.write_usize(state.menu_ctrl.title_sm.exit_confirm_index);
                h.write_f32(ui_vp.0);
                h.write_f32(ui_vp.1);
                h.write_f32(ui_vp.2);
                h.write_f32(ui_vp.3);
                h.write_opt_cursor(state.last_cursor_pos);
                Some(h.finish())
            }
            _ => None,
        };

        let needs_redraw = match static_fp {
            Some(fp) => state.inventory_overlay_fingerprint != Some(fp),
            None => true,
        };

        if needs_redraw {
            state.inventory_rasterizer.clear();
            let font = sh2_ui::AtlasFont::shared(None);

            match phase {
                TitlePhase::TitleLogo
                | TitlePhase::MainMenu
                | TitlePhase::Credits
                | TitlePhase::ExitConfirm => {
                    if has_active_title_bg
                        && enhanced_title
                        && matches!(phase, TitlePhase::TitleLogo | TitlePhase::MainMenu)
                    {
                        if let Some(ref atlas) = state.button_sprites {
                            sh2_ui::menu::draw_pulsing_title_logo_with_style(
                                &state.menu_ctrl.title_sm,
                                atlas,
                                &mut state.inventory_rasterizer,
                                (u0, v0, u1, v1),
                                bg_vp,
                                ui_vp,
                                true,
                            );
                        }
                    }
                    sh2_ui::draw_title_screen(
                        &state.menu_ctrl.title_sm,
                        state.button_sprites.as_ref(),
                        font,
                        &mut state.inventory_rasterizer,
                    );
                }
                TitlePhase::ScenarioSelect => {
                    if has_active_title_bg && enhanced_title {
                        if let Some(ref atlas) = state.button_sprites {
                            sh2_ui::menu::draw_pulsing_title_logo_with_style(
                                &state.menu_ctrl.title_sm,
                                atlas,
                                &mut state.inventory_rasterizer,
                                (u0, v0, u1, v1),
                                bg_vp,
                                ui_vp,
                                true,
                            );
                        }
                    }
                    sh2_ui::draw_scenario_selection(
                        &state.menu_ctrl.title_sm,
                        state.button_sprites.as_ref(),
                        font,
                        &mut state.inventory_rasterizer,
                    );
                }
                TitlePhase::ActionDifficultySelect | TitlePhase::RiddleDifficultySelect => {
                    if has_active_title_bg && enhanced_title {
                        if let Some(ref atlas) = state.button_sprites {
                            sh2_ui::menu::draw_pulsing_title_logo_with_style(
                                &state.menu_ctrl.title_sm,
                                atlas,
                                &mut state.inventory_rasterizer,
                                (u0, v0, u1, v1),
                                bg_vp,
                                ui_vp,
                                true,
                            );
                        }
                    }
                    sh2_ui::draw_difficulty_selection(
                        &state.menu_ctrl.title_sm,
                        state.button_sprites.as_ref(),
                        font,
                        &mut state.inventory_rasterizer,
                    );
                }
                TitlePhase::OptionsMenu => {
                    sh2_ui::draw_options_screen(
                        &state.menu_ctrl.options_menu,
                        font,
                        &mut state.inventory_rasterizer,
                    );
                }
                TitlePhase::LoadMenu => {
                    if state.ingame_menus.save_load.is_none() {
                        crate::ingame_menus::open_save_load(state, sh2_ui::SaveLoadMode::Load);
                    }
                    let bg = state
                        .ingame_menus
                        .cached_savebg_tex
                        .as_ref()
                        .map(|(w, h, rgba)| (rgba.as_slice(), *w, *h));
                    if let Some(ref mut sl) = state.ingame_menus.save_load {
                        sl.tick(1.0 / 60.0);
                        sh2_ui::draw_save_load_screen(
                            sl,
                            bg,
                            font,
                            &mut state.inventory_rasterizer,
                        );
                    }
                }
                TitlePhase::TestRoomsSelect => {
                    sh2_ui::draw_test_rooms_screen(
                        &state.menu_ctrl.title_sm,
                        font,
                        &mut state.inventory_rasterizer,
                    );
                }
                TitlePhase::TransitionToGame => {
                    let quality = state
                        .menu_ctrl
                        .options_menu
                        .original_config
                        .video
                        .texture_quality;
                    let use_hd_footmark = quality != sh2_core::WorldTextureQuality::OriginalPs2;
                    let use_4k_footmark = quality.uses_4k_albedo();
                    if let Some(ref mut ls) = state.loading_screen {
                        ls.use_hd_footmark = use_hd_footmark;
                        ls.use_4k_footmark = use_4k_footmark;
                        ls.render(font, &mut state.inventory_rasterizer);
                    } else if is_new_game_fade_out {
                        // Retail PS2 `titleFadeOutNewGame` (`SLUS_202.28` `0x001c2ec0`,
                        // `Event/title.c:943-960`): keep drawing `titleDrawTitle()` +
                        // `titleDrawSubMenu()` while `fade_alpha` ramps smoothly to 0.0 over 2.0s.
                        if has_active_title_bg && enhanced_title {
                            if let Some(ref atlas) = state.button_sprites {
                                sh2_ui::menu::draw_pulsing_title_logo_with_style(
                                    &state.menu_ctrl.title_sm,
                                    atlas,
                                    &mut state.inventory_rasterizer,
                                    (u0, v0, u1, v1),
                                    bg_vp,
                                    ui_vp,
                                    true,
                                );
                            }
                        }
                        sh2_ui::draw_difficulty_selection(
                            &state.menu_ctrl.title_sm,
                            state.button_sprites.as_ref(),
                            font,
                            &mut state.inventory_rasterizer,
                        );
                    } else {
                        let label = state.menu_ctrl.title_sm.selected_test_room.label();
                        let center_x = state.inventory_rasterizer.width / 2;
                        let center_y = (state.inventory_rasterizer.height * 7) / 10;
                        let font_sz = (state.inventory_rasterizer.height / 30).max(16);
                        font.draw_line_centered(
                            &mut state.inventory_rasterizer,
                            &format!("LOADING STAGE: {}...", label),
                            (center_x, center_y),
                            font_sz,
                            sh2_ui::Sh2TextColor::White,
                            true,
                        );
                    }
                }
                _ => {}
            }
            if let Some((mx, my)) = state.last_cursor_pos {
                let norm_x = (mx as f32 - ui_vp.0) / ui_vp.2.max(1.0);
                let norm_y = (my as f32 - ui_vp.1) / ui_vp.3.max(1.0);
                sh2_ui::menu::draw_pc_mouse_cursor(&mut state.inventory_rasterizer, norm_x, norm_y);
            }
            state.inventory_overlay_fingerprint = static_fp;
        }

        state.present_inventory_overlay_in_viewport(encoder, surface_view, ui_vp, needs_redraw);
        let fade = state.menu_ctrl.title_sm.fade_alpha.clamp(0.0, 1.0);
        if fade < 0.999 && (phase != TitlePhase::TransitionToGame || is_new_game_fade_out) {
            let scrim_alpha = ((1.0 - fade) * 255.0).round() as u8;
            if scrim_alpha > 0 {
                state.draw_fullscreen_dim_scrim(encoder, surface_view, scrim_alpha);
            }
        }
    }
}

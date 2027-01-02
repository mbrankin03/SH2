//! Swapchain acquisition, 3D blit, HUD/overlay composition, and frame presentation.

#[cfg(feature = "dev-tools")]
use std::time::Instant;

use crate::rooms;
use crate::state::AppState;
use sh2_ui::pause::PauseSubPhase;

use super::title_overlay::render_title_menu_overlay;

/// Per-frame swapchain presentation timing breakdown returned by [`present_to_surface`] (`SH2-410`).
#[cfg_attr(not(feature = "dev-tools"), allow(dead_code))]
pub(super) struct PresentTimingsMs {
    /// 2D HUD, overlay, and menu rasterization + upload time (ms).
    pub hud_ui_ms: f32,
    /// Swapchain acquire (`surface.get_current_texture()`) wait time (ms).
    pub acquire_ms: f32,
    /// `queue.submit()` and `surface_texture.present()` time (ms), excluding `acquire_ms`.
    pub submit_present_ms: f32,
}

pub(super) fn present_to_surface(
    state: &mut AppState,
    is_in_game: bool,
    dt_sec: f32,
) -> Option<PresentTimingsMs> {
    // Synchronize runtime HDR swapchain toggle, HDR UI paper-white luminance, and QD-OLED Care
    // Mode (auto-dim + ±2 px pixel orbiting) before acquiring the swapchain frame (`SH2-97`).
    state.sync_hdr_swapchain();
    let (hdr_active, paper_white_nits, oled_care_enabled, oled_pillarbar_guard) = {
        let in_hdr_wizard = state.menu_ctrl.options_menu.sub_screen
            == sh2_ui::OptionsSubScreen::HdrCalibrationWizard;
        if in_hdr_wizard && !sh2_ui::options::has_custom_wizard_scenes() {
            let rendered = sh2_renderer::post::render_hdr_wizard_scenes();
            let wrap = |rgba: Option<Vec<u8>>| {
                rgba.map(|rgba| sh2_ui::options::WizardSceneImage {
                    width: rendered.width,
                    height: rendered.height,
                    rgba,
                    has_baked_letterbox: false,
                })
            };
            sh2_ui::options::set_custom_wizard_scenes(sh2_ui::options::WizardSceneTriptych {
                outdoor_fog: wrap(rendered.town_fog),
                dim_indoor: wrap(rendered.apartments_entrance),
                dark_night: wrap(rendered.toluca_prison),
            });
        }
        let v = if in_hdr_wizard {
            &state.menu_ctrl.options_menu.draft_config.video
        } else {
            &state.menu_ctrl.committed_config().video
        };
        (
            state.render_ctx.is_hdr_output_enabled(),
            v.hdr_paper_white_nits,
            v.oled_care_mode,
            v.oled_pillarbar_guard,
        )
    };
    let hud_fp = state
        .menu_overlay_fingerprint
        .unwrap_or(0)
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ state.inventory_overlay_fingerprint.unwrap_or(0)
        ^ ((state.sim_core.scenario.health.to_bits() as u64) << 1)
        ^ u64::from(state.ingame_menus.red_cross.alpha_u8());
    let dt_approx = state.last_frame.elapsed().as_secs_f32().clamp(0.0, 0.25);
    state
        .oled_care
        .tick(dt_approx, oled_care_enabled, oled_pillarbar_guard, hud_fp);
    let ui_rgb_scale = if hdr_active {
        sh2_renderer::post::nits_to_scrgb(paper_white_nits as f32)
    } else {
        1.0
    };
    let ui_alpha = state.oled_care.hud_opacity();
    let ui_uniforms = [
        ui_rgb_scale,
        ui_rgb_scale,
        ui_rgb_scale,
        ui_alpha,
        0.0,
        0.0,
        1.0,
        1.0,
    ];
    state.render_ctx.queue.write_buffer(
        &state.menu_uniform_buffer,
        0,
        bytemuck::cast_slice(&ui_uniforms),
    );
    state
        .blitter
        .update_ui_tint(&state.render_ctx.queue, ui_rgb_scale, ui_alpha);
    state.ui_2d.ensure_target_format(
        &state.render_ctx.device,
        state.surface_config.format,
        state.render_ctx.pipeline_cache(),
    );
    state.ui_2d.begin_frame();
    state
        .ui_2d
        .update_ui_tint(&state.render_ctx.queue, ui_rgb_scale, ui_alpha);

    #[cfg(feature = "dev-tools")]
    let t_acquire_start = Instant::now();
    let Some(ref surface) = state.surface else {
        state.frame_encoder = None;
        return None;
    };
    let (surface_texture, was_suboptimal) = match surface.get_current_texture() {
        wgpu::CurrentSurfaceTexture::Success(frame) => (frame, false),
        wgpu::CurrentSurfaceTexture::Suboptimal(frame) => (frame, true),
        wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
            state.frame_encoder = None;
            surface.configure(&state.render_ctx.device, &state.surface_config);
            state.last_hdr_swapchain_request = None;
            state.suboptimal_reconfigured_for_size = None;
            return None;
        }
        wgpu::CurrentSurfaceTexture::Timeout => {
            state.frame_encoder = None;
            tracing::debug!("Surface acquire timed out; skipping frame");
            return None;
        }
        wgpu::CurrentSurfaceTexture::Occluded => {
            state.frame_encoder = None;
            return None;
        }
        wgpu::CurrentSurfaceTexture::Validation => {
            state.frame_encoder = None;
            tracing::error!("Surface validation error on get_current_texture");
            return None;
        }
    };
    #[cfg(feature = "dev-tools")]
    let (t_hud_start, acquire_ms) = {
        let t = Instant::now();
        (t, t.duration_since(t_acquire_start).as_secs_f32() * 1000.0)
    };

    let surface_view = surface_texture
        .texture
        .create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = state.frame_encoder.take().unwrap_or_else(|| {
        state
            .render_ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Surface Present Encoder"),
            })
    });

    let mut pending_save_thumbnail: Option<super::capture::PendingFrameCapture> = None;
    if is_in_game {
        // 1:1 PS2 Status/Inventory (`look_hp` @ `0x001d9660`): pure black screen with the live
        // frozen 3D gameplay snapshot blitted strictly into the top-left `Status` box (omitted
        // during full-screen `ExamineOverlay` so nothing bleeds behind the examined item).
        if state.ingame_menus.inventory.is_open && !state.menu_ctrl.pause_menu.is_open {
            if state.ingame_menus.inventory.is_fullscreen_examine() {
                // Fullscreen `examine_main` (`0x001d3a00`) clears and blits its cached GPU
                // backdrop directly in `ingame_menus::render_examine`.
            } else {
                let sw = state.surface_config.width;
                let sh = state.surface_config.height;
                let ui_mode = state
                    .menu_ctrl
                    .committed_config()
                    .effective_ui_aspect_layout_mode();
                state.ingame_menus.inventory.ui_layout_mode = ui_mode;
                let vp = sh2_ui::inventory::HealthEcgState::snapshot_viewport_rect_with_mode(
                    sw as f32, sh as f32, ui_mode,
                );
                let hp = state.sim_core.scenario.health;
                let max_hp = state.sim_core.scenario.max_health;
                let sx = vp.2 / sh2_ui::inventory::health_ecg::STATUS_SNAPSHOT_W_512;
                let sy = vp.3 / sh2_ui::inventory::health_ecg::STATUS_SNAPSHOT_H_448;
                let strips: Vec<(u32, u32, u32, u32)> = state
                    .ingame_menus
                    .inventory
                    .health_ecg
                    .glitch_strips(hp, max_hp)
                    .into_iter()
                    .map(|s| {
                        (
                            (vp.0 + s.x_off_512 * sx).round().max(0.0) as u32,
                            (vp.1 + s.y_off_448 * sy).round().max(0.0) as u32,
                            (s.width_512 * sx).round().max(1.0) as u32,
                            (s.height_448 * sy).round().max(1.0) as u32,
                        )
                    })
                    .collect();
                state
                    .blitter
                    .render_ldr_with_bind_group_in_viewport_with_strips(
                        &mut encoder,
                        &state.blit_bind_group,
                        (&surface_view, (sw, sh)),
                        wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        vp,
                        &strips,
                    );
            }
        } else if hdr_active {
            // Linear 1:1 `Rgba16Float` scRGB HDR presentation (`SH2-97`)
            state.blitter.render_with_bind_group(
                &mut encoder,
                &state.blit_bind_group,
                &surface_view,
            );
        } else {
            state.blitter.render_ldr_with_bind_group(
                &mut encoder,
                &state.blit_bind_group,
                &surface_view,
            );
        }

        // Capture unobstructed pre-menu 3D gameplay frame for save slot thumbnails (`SH2-288`)
        // right after the 3D blit and strictly before drawing any HUD/menu/pause overlay.
        if state.ingame_menus.pending_save_thumbnail_capture {
            state.ingame_menus.pending_save_thumbnail_capture = false;
            if state
                .surface_config
                .usage
                .contains(wgpu::TextureUsages::COPY_SRC)
            {
                pending_save_thumbnail = super::capture::encode_texture_capture(
                    &state.render_ctx.device,
                    &mut encoder,
                    &surface_texture.texture,
                    surface_texture.texture.width(),
                    surface_texture.texture.height(),
                    surface_texture.texture.format(),
                );
            }
        }

        #[cfg(feature = "dev-tools")]
        let photo_hides_hud = state.photo_mode.active
            && (state.photo_mode.overrides.hide_hud || state.photo_mode.pending_screenshot);
        #[cfg(not(feature = "dev-tools"))]
        let photo_hides_hud = false;

        // Render room-specific 2D HUD overlay (suppressed while menus, pause, or Photo Mode Hide HUD are active)
        if !state.ingame_menus.is_any_open()
            && !state.menu_ctrl.pause_menu.is_open
            && !photo_hides_hud
        {
            rooms::dispatch_render_hud(state, &mut encoder, &surface_view);
            #[cfg(feature = "dev-tools")]
            crate::playtest_hud::render_playtest_overlay_if_enabled(
                state,
                &mut encoder,
                &surface_view,
            );
            #[cfg(feature = "dev-tools")]
            crate::repro_hud::render_repro_banner_if_active(state, &mut encoder, &surface_view);
            crate::ending_tracker_hud::render_ending_tracker_if_enabled(
                state,
                &mut encoder,
                &surface_view,
            );
            #[cfg(feature = "dev-tools")]
            crate::qa_tour_hud::render_qa_tour_hud_if_active(state, &mut encoder, &surface_view);
        }

        // If single-screen Status/Inventory, Paper Map, or Memo Reader is active, render it
        if state.ingame_menus.is_any_open() && !state.menu_ctrl.pause_menu.is_open {
            crate::ingame_menus::render_overlay(state, &mut encoder, &surface_view);
        }

        // If in-game pause menu is active, dim the full widescreen window edge-to-edge (or solid
        // black `look_scr` `0x0021bb90` backdrop when inside Pause -> Options), then render the
        // crisp 1920x1440 4:3 Pause/Options UI centered on top with 1:1 square pixels.
        if state.menu_ctrl.pause_menu.is_open {
            state.menu_ctrl.pause_menu.ui_layout_mode = state
                .menu_ctrl
                .committed_config()
                .effective_ui_aspect_layout_mode();
            let in_options = state.menu_ctrl.pause_menu.sub_phase == PauseSubPhase::InOptionsMenu;
            let in_hdr_wizard = in_options
                && state.menu_ctrl.options_menu.sub_screen
                    == sh2_ui::OptionsSubScreen::HdrCalibrationWizard;
            if !in_hdr_wizard {
                // `otn_option.c` (`look_scr` `0x0021bb90`): solid black backdrop for Options;
                // translucent dim scrim (`96/255`) for Pause Main / QuitConfirm.
                let backdrop_alpha = if in_options { 255 } else { 96 };
                state.draw_fullscreen_dim_scrim(&mut encoder, &surface_view, backdrop_alpha);
            }
            let vp = if in_hdr_wizard {
                (
                    0.0,
                    0.0,
                    state.surface_config.width.max(1) as f32,
                    state.surface_config.height.max(1) as f32,
                )
            } else {
                state.ps2_ui_viewport()
            };
            let rast_vp = (
                state.inventory_rasterizer.width,
                state.inventory_rasterizer.height,
            );
            let mut fp_hash = sh2_ui::UiFingerprintHasher::with_tag(0x5041_5553_455F_5752);
            let screen_fp = if in_options {
                sh2_ui::options_static_render_fingerprint(&state.menu_ctrl.options_menu, rast_vp)
            } else {
                sh2_ui::pause_render_fingerprint(&state.menu_ctrl.pause_menu, false, rast_vp)
            };
            fp_hash.write_u64(screen_fp);
            fp_hash.write_f32(vp.0);
            fp_hash.write_f32(vp.1);
            fp_hash.write_f32(vp.2);
            fp_hash.write_f32(vp.3);
            let fp = fp_hash.finish();

            let needs_redraw = state.inventory_overlay_fingerprint != Some(fp);
            if needs_redraw {
                state.inventory_rasterizer.clear();
                let font = sh2_ui::AtlasFont::shared(None);

                if in_options {
                    sh2_ui::draw_options_screen_without_arrows(
                        &state.menu_ctrl.options_menu,
                        font,
                        &mut state.inventory_rasterizer,
                    );
                } else {
                    sh2_ui::pause::draw_pause_screen_with_scrim(
                        &state.menu_ctrl.pause_menu,
                        font,
                        &mut state.inventory_rasterizer,
                        false,
                    );
                }

                state.inventory_overlay_fingerprint = Some(fp);
            }
            state.present_inventory_overlay_in_viewport(
                &mut encoder,
                &surface_view,
                vp,
                needs_redraw,
            );
            if in_options {
                crate::frame::title_overlay::render_options_arrows_gpu(
                    state,
                    &mut encoder,
                    &surface_view,
                    vp,
                );
            }
            let cursor_pos = state.visible_software_cursor_pos();
            crate::frame::title_overlay::render_software_cursor_gpu(
                state,
                &mut encoder,
                &surface_view,
                cursor_pos,
            );
            // `otn_option.c` (`fade_in` `0x002170c0` / `fade_out` `0x00217120`): `1.0` s fullscreen
            // fade scrim over Pause -> Options entry and exit transitions.
            if in_options && !in_hdr_wizard && state.menu_ctrl.pause_options_fade_alpha > 0.001 {
                let fade_a = (state.menu_ctrl.pause_options_fade_alpha.clamp(0.0, 1.0) * 255.0)
                    .round() as u8;
                if fade_a > 0 {
                    state.draw_fullscreen_dim_scrim(&mut encoder, &surface_view, fade_a);
                }
            }
        }
    } else if ((state.menu_ctrl.title_sm.attract_movie_requested
        && !state.menu_ctrl.title_sm.is_fading_out)
        || (state.menu_ctrl.title_sm.phase == sh2_ui::menu::TitlePhase::Credits
            && matches!(
                state.menu_ctrl.title_sm.credits_sub_view,
                sh2_ui::menu::CreditsSubView::PlayingMovie { .. }
            )))
        && state.fmv_session.is_some()
    {
        state.blitter.render_ldr_with_bind_group(
            &mut encoder,
            &state.blit_bind_group,
            &surface_view,
        );
        let fade = state.menu_ctrl.title_sm.fade_alpha.clamp(0.0, 1.0);
        if fade < 0.999 {
            let scrim_alpha = ((1.0 - fade) * 255.0).round() as u8;
            if scrim_alpha > 0 {
                state.draw_fullscreen_dim_scrim(&mut encoder, &surface_view, scrim_alpha);
            }
        }
    } else {
        render_title_menu_overlay(state, &mut encoder, &surface_view, dt_sec);
    }

    if state.menu_ctrl.options_menu.sub_screen == sh2_ui::OptionsSubScreen::HdrCalibrationWizard {
        let peak_nits = state
            .menu_ctrl
            .options_menu
            .draft_config
            .video
            .hdr_peak_nits;
        state.draw_hdr_peak_clip_target(&mut encoder, &surface_view, peak_nits);
    }

    #[cfg(feature = "dev-tools")]
    crate::dev_console_hud::render_dev_console_if_open(state, &mut encoder, &surface_view);

    #[cfg(feature = "dev-tools")]
    let pending_bug_screenshot = if state.bug_reporter.pending_screenshot {
        let capture = if state
            .surface_config
            .usage
            .contains(wgpu::TextureUsages::COPY_SRC)
        {
            crate::bug_reporter_hud::capture::encode_texture_capture(
                &state.render_ctx.device,
                &mut encoder,
                &surface_texture.texture,
                surface_texture.texture.width(),
                surface_texture.texture.height(),
                surface_texture.texture.format(),
            )
        } else {
            None
        };
        if capture.is_none() {
            state.bug_reporter.pending_screenshot = false;
            state.bug_reporter.mark_dirty();
        }
        capture
    } else {
        None
    };

    #[cfg(feature = "dev-tools")]
    let pending_photo_screenshot = if state.photo_mode.pending_screenshot {
        let capture = if state
            .surface_config
            .usage
            .contains(wgpu::TextureUsages::COPY_SRC)
        {
            crate::bug_reporter_hud::capture::encode_texture_capture(
                &state.render_ctx.device,
                &mut encoder,
                &surface_texture.texture,
                surface_texture.texture.width(),
                surface_texture.texture.height(),
                surface_texture.texture.format(),
            )
        } else {
            None
        };
        state.photo_mode.pending_screenshot = false;
        state.photo_mode.mark_dirty();
        capture
    } else {
        None
    };

    #[cfg(feature = "dev-tools")]
    crate::photo_mode_hud::render_photo_mode_if_active(state, &mut encoder, &surface_view);

    #[cfg(feature = "dev-tools")]
    crate::bug_reporter_hud::render_bug_reporter_if_active(state, &mut encoder, &surface_view);

    #[cfg(feature = "dev-tools")]
    let (t_submit_start, hud_ui_ms) = {
        let t = Instant::now();
        (t, t.duration_since(t_hud_start).as_secs_f32() * 1000.0)
    };
    state
        .render_ctx
        .queue
        .submit(std::iter::once(encoder.finish()));

    if let Some(pending) = pending_save_thumbnail {
        if let Some(frame) =
            super::capture::finish_texture_capture(&state.render_ctx.device, pending)
        {
            state.ingame_menus.cached_save_thumbnail = super::capture::downscale_rgba_thumbnail(
                &frame.rgba,
                frame.width,
                frame.height,
                super::capture::SAVE_THUMBNAIL_WIDTH,
                super::capture::SAVE_THUMBNAIL_HEIGHT,
            );
        }
    }

    #[cfg(feature = "dev-tools")]
    if let Some(pending) = pending_photo_screenshot {
        if let Some(frame) = crate::bug_reporter_hud::capture::finish_texture_capture(
            &state.render_ctx.device,
            pending,
        ) {
            match crate::photo_mode_hud::save_photo_screenshot(&frame) {
                Ok(msg) => {
                    tracing::info!("[PhotoMode] {msg}");
                    state.photo_mode.set_toast(msg);
                }
                Err(err) => {
                    tracing::warn!("[PhotoMode] Screenshot failed: {err}");
                    state
                        .photo_mode
                        .set_toast(format!("Screenshot failed: {err}"));
                }
            }
        }
    }

    #[cfg(feature = "dev-tools")]
    if let Some(pending) = pending_bug_screenshot {
        if let Some(frame) = crate::bug_reporter_hud::capture::finish_texture_capture(
            &state.render_ctx.device,
            pending,
        ) {
            let (w, h) = (frame.width, frame.height);
            state.bug_reporter_hud.captured_frame = Some(frame);
            state.bug_reporter.set_screenshot_ready(w, h);
        } else {
            state.bug_reporter.pending_screenshot = false;
            state.bug_reporter.mark_dirty();
        }
    }

    state.render_ctx.queue.present(surface_texture);
    if was_suboptimal {
        let cur_size = (state.surface_config.width, state.surface_config.height);
        if state.suboptimal_reconfigured_for_size != Some(cur_size) {
            if let Some(ref surface) = state.surface {
                surface.configure(&state.render_ctx.device, &state.surface_config);
            }
            state.suboptimal_reconfigured_for_size = Some(cur_size);
        }
    }
    #[cfg(feature = "dev-tools")]
    {
        let submit_present_ms = t_submit_start.elapsed().as_secs_f32() * 1000.0;
        Some(PresentTimingsMs {
            hud_ui_ms,
            acquire_ms,
            submit_present_ms,
        })
    }
    #[cfg(not(feature = "dev-tools"))]
    {
        Some(PresentTimingsMs {
            hud_ui_ms: 0.0,
            acquire_ms: 0.0,
            submit_present_ms: 0.0,
        })
    }
}

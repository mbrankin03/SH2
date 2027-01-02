//! HUD overlay blitting, cursor grab synchronization, and room exit helpers on [`AppState`].

use sh2_ui::menu::{LaunchTarget, TestRoomKind};

use super::AppState;

/// Determines whether [`AppState::sync_hdr_swapchain`] needs to query Vulkan surface capabilities
/// for `want_hdr`, caching the evaluated preference in `last_request` (`SH2-311`).
///
/// Prevents a per-frame `surface.get_capabilities()` spin loop (and `wgpu_hal::vulkan::conv`
/// present-mode warning spam) when `want_hdr == true` on an SDR-only surface.
pub(super) fn should_evaluate_hdr_swapchain(
    last_request: &mut Option<bool>,
    want_hdr: bool,
    is_hdr_now: bool,
    has_surface: bool,
) -> bool {
    if *last_request == Some(want_hdr) || !has_surface {
        return false;
    }
    *last_request = Some(want_hdr);
    want_hdr != is_hdr_now
}

impl AppState {
    /// Resets the menu uniform tint to opaque white without clearing `menu_rasterizer` (`SH2-177`).
    pub fn reset_hud_overlay_tint(&self) {
        let tint = [1.0f32, 1.0, 1.0, 1.0];
        self.render_ctx.queue.write_buffer(
            &self.menu_uniform_buffer,
            0,
            bytemuck::cast_slice(&tint),
        );
    }

    /// Resets the menu uniform tint to opaque white, invalidates the cached HUD fingerprint,
    /// and clears the software text rasterizer.
    pub fn begin_hud_overlay(&mut self) {
        self.reset_hud_overlay_tint();
        self.menu_overlay_fingerprint = None;
        self.menu_rasterizer.clear();
    }

    /// Returns `true` when `active_test_room` is a 3D exploration/gameplay room driven by `SimulationCore` (`SH2-93`).
    pub fn is_3d_gameplay_room(&self) -> bool {
        if matches!(self.active_launch_target, LaunchTarget::Campaign { .. }) {
            return true;
        }
        !matches!(
            self.active_test_room,
            TestRoomKind::ModelAndTextureViewer
                | TestRoomKind::FmvCutsceneViewer
                | TestRoomKind::GrappleAnimationRoom
                | TestRoomKind::LoadingScreenTest
                | TestRoomKind::InventoryAndItemsRoom
                | TestRoomKind::PuzzleAndCutawayRoom
                | TestRoomKind::StoryStagesAndEndingsRoom
        )
    }

    /// Clears all held gameplay locomotion, look, sprint, and weapon-ready keyboard flags (`SH2-93`).
    pub fn clear_held_gameplay_keys(&mut self) {
        self.key_forward = false;
        self.key_backward = false;
        self.key_left = false;
        self.key_right = false;
        self.key_run_held = false;
        self.key_ready_held = false;
        self.key_attack_pressed = false;
        self.key_attack_held = false;
        self.key_guard_pressed = false;
        self.key_look_up = false;
        self.key_look_down = false;
        self.key_look_left = false;
        self.key_look_right = false;
        self.key_zoom_in = false;
        self.key_zoom_out = false;
        self.key_pan_up = false;
        self.key_pan_down = false;
        #[cfg(feature = "dev-tools")]
        {
            self.dev_assists.fast_forward_held = false;
        }
        self.sim_core.input.clear_host_keyboard_state();
    }

    /// Calls `window.set_cursor_visible` only when the visibility state actually changes.
    fn set_cursor_visible_if_changed(&mut self, visible: bool) {
        if self.last_cursor_visible != Some(visible) {
            self.window.set_cursor_visible(visible);
            self.last_cursor_visible = Some(visible);
        }
    }

    /// Returns the physical-pixel pointer coordinates when the software menu cursor is currently
    /// visible, or `None` when hidden during controller/keyboard navigation (`SH2-336`).
    #[inline]
    pub(crate) fn visible_software_cursor_pos(&self) -> Option<(f64, f64)> {
        self.menu_cursor
            .is_visible()
            .then_some(self.last_cursor_pos)
            .flatten()
    }

    /// Hides the software menu cursor and latches the current pointer position as the wake anchor
    /// (`SH2-336`).
    #[inline]
    pub(crate) fn hide_software_cursor(&mut self) {
        self.menu_cursor.hide(self.last_cursor_pos);
    }

    /// Hides the software menu cursor and clears the wake anchor so the next `CursorMoved` event
    /// re-latches cleanly without waking (used on focus loss, OS-cursor overlay exit, and 3D
    /// camera cursor grab transitions, `SH2-336`).
    #[inline]
    pub(crate) fn hide_software_cursor_reset_anchor(&mut self) {
        self.menu_cursor.hide(None);
    }

    /// Returns whether the host OS mouse cursor should be visible (`SH2-236`).
    ///
    /// Menus render their own software cursor (`sh2_ui::menu::draw_pc_mouse_cursor`) and all
    /// gameplay modes (Classic PS2 Rail, OTS, FPS, cutscenes, FMVs) hide the OS cursor while the
    /// window is focused, so the host cursor is shown only when unfocused or when an OS-cursor
    /// overlay (Dev Console or Bug Reporter) is open.
    #[inline]
    pub(crate) const fn should_show_os_cursor(
        window_focused: bool,
        dev_console_open: bool,
        bug_reporter_open: bool,
    ) -> bool {
        !window_focused || dev_console_open || bug_reporter_open
    }

    /// Synchronizes Wayland/X11 relative cursor grab and cursor visibility when `OverTheShoulder`
    /// or `FirstPerson` camera mode is active in gameplay (`SH2-93`, `SH2-236`).
    pub fn sync_cursor_grab_for_camera(&mut self) {
        let cutscene_locked = self
            .drama_demo_session
            .as_ref()
            .is_some_and(|s| s.player.locks_gameplay_input());
        #[cfg(feature = "dev-tools")]
        let (dev_console_open, bug_reporter_open) =
            (self.dev_console.is_open, self.bug_reporter.is_open);
        #[cfg(not(feature = "dev-tools"))]
        let (dev_console_open, bug_reporter_open) = (false, false);
        let overlay_open = dev_console_open || bug_reporter_open;
        let show_os_cursor =
            Self::should_show_os_cursor(self.window_focused, dev_console_open, bug_reporter_open);
        let want_grab = self.window_focused
            && self.menu_ctrl.in_game_active
            && !self.menu_ctrl.pause_menu.is_open
            && !overlay_open
            && self.is_3d_gameplay_room()
            && !cutscene_locked
            && self.sim_core.active_camera_mode().is_modern()
            && !self.ingame_menus.is_any_open()
            && !self.sim_core.modern_camera.handoff.locks_camera_controls();

        let was_showing_os_cursor = self.last_cursor_visible == Some(true);
        self.set_cursor_visible_if_changed(show_os_cursor);
        if was_showing_os_cursor && !show_os_cursor {
            // Returning from unfocused window, Dev Console, or Bug Reporter: clear stale anchor
            // so the first post-return `CursorMoved` re-latches without flashing the cursor.
            self.hide_software_cursor_reset_anchor();
        }
        if want_grab == self.cursor_grabbed_for_camera {
            return;
        }
        if want_grab {
            let grabbed = self
                .window
                .set_cursor_grab(winit::window::CursorGrabMode::Locked)
                .or_else(|_| {
                    self.window
                        .set_cursor_grab(winit::window::CursorGrabMode::Confined)
                })
                .is_ok();
            if grabbed {
                self.set_cursor_visible_if_changed(false);
            }
            self.hide_software_cursor_reset_anchor();
            self.cursor_grabbed_for_camera = true;
        } else {
            let _ = self
                .window
                .set_cursor_grab(winit::window::CursorGrabMode::None);
            self.hide_software_cursor_reset_anchor();
            self.cursor_grabbed_for_camera = false;
        }
    }

    fn upload_hud_overlay_texture(&self) {
        self.render_ctx.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.menu_text_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &self.menu_rasterizer.pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * self.menu_rasterizer.width as u32),
                rows_per_image: Some(self.menu_rasterizer.height as u32),
            },
            wgpu::Extent3d {
                width: self.menu_rasterizer.width as u32,
                height: self.menu_rasterizer.height as u32,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Computes the centered 4:3 PS2 UI viewport `(x, y, w, h)` inside the live swapchain surface
    /// so authentic PS2 menus never stretch on 16:9, 16:10, 21:9, 32:9, 4K, or resized windows.
    #[must_use]
    pub fn ps2_ui_viewport(&self) -> (f32, f32, f32, f32) {
        sh2_ui::inventory::ps2_ui_canvas_rect(
            self.surface_config.width.max(1) as f32,
            self.surface_config.height.max(1) as f32,
        )
    }

    /// Blits a full-screen semi-transparent black dim scrim (`alpha` in `0..=255`) across the
    /// entire swapchain (edge-to-edge on 16:9, 21:9, 32:9, and 4K windows) with no 4:3 seam,
    /// using a 1x1 black GPU texture + uniform alpha (`SH2-175`).
    pub fn draw_fullscreen_dim_scrim(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        surface_view: &wgpu::TextureView,
        alpha: u8,
    ) {
        let uniforms = [
            1.0f32,
            1.0,
            1.0,
            f32::from(alpha) / 255.0,
            0.0,
            0.0,
            1.0,
            1.0,
        ];
        let slot = self.dim_scrim_slot;
        self.dim_scrim_slot ^= 1;
        self.render_ctx.queue.write_buffer(
            &self.dim_scrim_uniform_buffers[slot],
            0,
            bytemuck::cast_slice(&uniforms),
        );
        self.blitter.render_with_bind_group_and_load_op(
            encoder,
            &self.dim_scrim_bind_groups[slot],
            surface_view,
            wgpu::LoadOp::Load,
        );
    }

    /// Uploads (when `upload == true`) and blits the software text rasterizer buffer edge-to-edge
    /// over `surface_view` (`SH2-177`). When `upload == false`, reuses the already-uploaded GPU
    /// texture with zero CPU-to-GPU transfer.
    pub fn present_hud_overlay(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        surface_view: &wgpu::TextureView,
        upload: bool,
    ) {
        if upload {
            self.upload_hud_overlay_texture();
        }
        self.blitter.render_with_bind_group_and_load_op(
            encoder,
            &self.menu_text_bind_group,
            surface_view,
            wgpu::LoadOp::Load,
        );
    }

    /// Uploads the software text rasterizer buffer to the GPU overlay texture and blits it
    /// edge-to-edge over `surface_view` (ensuring full-window campaign fades, FMV subtitles, and
    /// debug HUDs never leave 3D scene strips peeking out on non-16:9 maximized windows).
    pub fn finish_hud_overlay(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        surface_view: &wgpu::TextureView,
    ) {
        self.present_hud_overlay(encoder, surface_view, true);
    }

    /// Applies the active QD-OLED Care pixel-orbit offset to a centered 4:3 PS2 UI viewport
    /// (`SH2-97`, `SH2-308`), keeping GPU-blitted backdrops (e.g. Memo backdrop) and foreground
    /// overlays pixel-aligned.
    #[must_use]
    pub fn ps2_ui_orbited_viewport(&self, viewport: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
        let (ox, oy) = self.oled_care.hud_orbit_offset_px();
        let sw = self.surface_config.width.max(1) as f32;
        let sh = self.surface_config.height.max(1) as f32;
        (
            (viewport.0 + ox).clamp(0.0, (sw - viewport.2).max(0.0)),
            (viewport.1 + oy).clamp(0.0, (sh - viewport.3).max(0.0)),
            viewport.2,
            viewport.3,
        )
    }

    /// Uploads (when `upload == true`) and blits the dedicated 4:3 native-height PS2 UI rasterizer
    /// buffer into `viewport` (`ps2_ui_canvas_rect`) (`SH2-177`, `SH2-124`).
    pub fn present_inventory_overlay_in_viewport(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        surface_view: &wgpu::TextureView,
        viewport: (f32, f32, f32, f32),
        upload: bool,
    ) {
        if upload {
            self.render_ctx.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.inventory_texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &self.inventory_rasterizer.pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * self.inventory_rasterizer.width as u32),
                    rows_per_image: Some(self.inventory_rasterizer.height as u32),
                },
                wgpu::Extent3d {
                    width: self.inventory_rasterizer.width as u32,
                    height: self.inventory_rasterizer.height as u32,
                    depth_or_array_layers: 1,
                },
            );
        }
        let orbited_vp = self.ps2_ui_orbited_viewport(viewport);
        self.blitter.render_with_bind_group_in_viewport(
            encoder,
            &self.inventory_bind_group,
            surface_view,
            wgpu::LoadOp::Load,
            orbited_vp,
        );
    }

    /// Synchronizes the swapchain format (`Rgba16Float` scRGB HDR vs sRGB SDR) and presentation
    /// blitter when the user toggles `VideoOptions::hdr_output` at runtime (`SH2-97`).
    pub fn sync_hdr_swapchain(&mut self) {
        let in_hdr_wizard = self.menu_ctrl.options_menu.sub_screen
            == sh2_ui::OptionsSubScreen::HdrCalibrationWizard;
        let want_hdr = if in_hdr_wizard {
            self.menu_ctrl.options_menu.draft_config.video.hdr_output
        } else {
            self.menu_ctrl.committed_config().video.hdr_output
        };
        let is_hdr_now = self.surface_config.format == wgpu::TextureFormat::Rgba16Float
            && self.render_ctx.is_hdr_output_enabled();
        if !should_evaluate_hdr_swapchain(
            &mut self.last_hdr_swapchain_request,
            want_hdr,
            is_hdr_now,
            self.surface.is_some(),
        ) {
            return;
        }
        let Some(ref surface) = self.surface else {
            return;
        };
        let caps = surface.get_capabilities(&self.render_ctx.adapter);
        let (target_format, hdr_active) =
            crate::bootstrap::gpu_init::select_surface_format(&caps.formats, want_hdr);
        if self.surface_config.format == target_format
            && self.render_ctx.is_hdr_output_enabled() == hdr_active
        {
            return;
        }
        self.surface_config.format = target_format;
        surface.configure(&self.render_ctx.device, &self.surface_config);
        self.render_ctx.set_hdr_output_enabled(hdr_active);
        self.blitter = sh2_renderer::SurfaceBlitter::new_with_cache(
            &self.render_ctx.device,
            target_format,
            self.render_ctx.pipeline_cache(),
        );
        self.ingame_menus.invalidate_gpu_backdrops();
        self.title_logo_gpu = None;
        self.software_cursor_gpu = None;
        self.options_arrows_gpu = None;
        self.blit_bind_group = self
            .render_ctx
            .create_present_blit_bind_group(&self.blitter);
        let menu_view = self
            .menu_text_texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.menu_text_bind_group = self.blitter.create_bind_group_with_uniform_buffer(
            &self.render_ctx.device,
            &menu_view,
            &self.menu_uniform_buffer,
        );
        let inv_view = self
            .inventory_texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.inventory_bind_group = self.blitter.create_bind_group_with_uniform_buffer(
            &self.render_ctx.device,
            &inv_view,
            &self.menu_uniform_buffer,
        );
        tracing::info!(
            "[HDR] Reconfigured swapchain to {:?} (HDR active = {}).",
            target_format,
            hdr_active
        );
    }

    /// Renders a physical high-nit scRGB Peak-Clipping Calibration Target (`peak_nits` outer
    /// square vs `0.90 * peak_nits` inner square) directly onto an `Rgba16Float` HDR swapchain
    /// inside the upper-right column of the HDR Calibration Wizard (`SH2-97`).
    ///
    /// Players raise `HDR Peak Nits` until the inner square barely blends into the outer square,
    /// calibrating directly against their OLED panel's exact hardware peak luminance ceiling.
    pub fn draw_hdr_peak_clip_target(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        surface_view: &wgpu::TextureView,
        peak_nits: u32,
    ) {
        if !self.render_ctx.is_hdr_output_enabled() {
            return;
        }
        let sw = self.surface_config.width.max(1) as f32;
        let sh = self.surface_config.height.max(1) as f32;
        let box_sz = (sh * 0.11).round().max(32.0);
        let right_cx = sw * (5.0 / 6.0);
        let box_x = (right_cx - box_sz * 0.5).round();
        let box_y = (sh * 0.06).round();
        let inner_pad = (box_sz * 0.25).round().max(6.0);

        let outer_scrgb = sh2_renderer::post::nits_to_scrgb(peak_nits as f32);
        let inner_scrgb = sh2_renderer::post::nits_to_scrgb(peak_nits as f32 * 0.90);

        let tex = self
            .render_ctx
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("HDR Peak Clip 1x1 White"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
        self.render_ctx.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &[255u8, 255, 255, 255],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());

        for (scrgb, vp) in [
            (outer_scrgb, (box_x, box_y, box_sz, box_sz)),
            (
                inner_scrgb,
                (
                    box_x + inner_pad,
                    box_y + inner_pad,
                    (box_sz - inner_pad * 2.0).max(4.0),
                    (box_sz - inner_pad * 2.0).max(4.0),
                ),
            ),
        ] {
            let u = [scrgb, scrgb, scrgb, 1.0, 0.0, 0.0, 1.0, 1.0];
            let buf = self
                .render_ctx
                .device
                .create_buffer(&wgpu::BufferDescriptor {
                    label: Some("HDR Peak Clip Uniform"),
                    size: 32,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
            self.render_ctx
                .queue
                .write_buffer(&buf, 0, bytemuck::cast_slice(&u));
            let bg = self.blitter.create_bind_group_with_uniform_buffer(
                &self.render_ctx.device,
                &view,
                &buf,
            );
            self.blitter.render_with_bind_group_in_viewport(
                encoder,
                &bg,
                surface_view,
                wgpu::LoadOp::Load,
                vp,
            );
        }
    }

    /// Uploads the dedicated 4:3 native-height PS2 UI rasterizer buffer and blits it into
    /// `viewport` (`ps2_ui_canvas_rect`) with 1:1 square pixels and zero horizontal font squish.
    #[cfg(feature = "dev-tools")]
    pub fn finish_inventory_overlay_in_viewport(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        surface_view: &wgpu::TextureView,
        viewport: (f32, f32, f32, f32),
    ) {
        self.inventory_overlay_fingerprint = None;
        self.present_inventory_overlay_in_viewport(encoder, surface_view, viewport, true);
    }
}

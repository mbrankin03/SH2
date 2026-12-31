//! Dynamic native-resolution 2D UI overlay resizing and live font renderer sync (`SH2-124`).

use sh2_ui::menu::TitlePhase;
use sh2_ui::pause::PauseSubPhase;
use sh2_ui::AtlasFont;

use super::AppState;

/// Upper vertical cap for software-rasterized 2D UI overlays (native 4K UHD `2160p`;
/// `native-upgrade`, `SH2-124`).
const UI_OVERLAY_MAX_HEIGHT: u32 = 2160;
/// Upper vertical cap for software-rasterized 2D UI overlays when `low_ram_profile`
/// (`handheld_low_ram_mode`) is active (`1080p`; saves ~21.5 MiB unified RAM on 1440p handhelds
/// while preserving aspect ratio; `native-upgrade`, `SH2-510`).
pub(crate) const UI_OVERLAY_LOW_RAM_MAX_HEIGHT: u32 = 1080;
/// Upper horizontal cap for software-rasterized 2D UI overlays (super-ultrawide `5120x1440`).
const UI_OVERLAY_MAX_WIDTH: u32 = 5120;
/// Minimum software-rasterizer dimensions so tiny/minimized windows never degenerate.
const UI_OVERLAY_MIN_WIDTH: u32 = 320;
const UI_OVERLAY_MIN_HEIGHT: u32 = 240;

/// Computes the target `((menu_w, menu_h), (inv_w, inv_h))` pixel dimensions for the full-swapchain
/// `menu_rasterizer` and the centered 4:3 `inventory_rasterizer` given live swapchain dimensions
/// `(swapchain_w, swapchain_h)` and `low_ram_profile` (`SH2-124`, `SH2-510`).
///
/// Preserves exact swapchain aspect ratio (1:1 native pixels up to `3840x2160` 4K and
/// `5120x1440` 32:9 ultrawide on desktop, or capped to `1080p` height when `low_ram_profile` is
/// active) while keeping the 4:3 PS2 UI canvas at matching height.
#[must_use]
pub(crate) fn compute_ui_overlay_sizes(
    swapchain_w: u32,
    swapchain_h: u32,
    low_ram_profile: bool,
) -> ((u32, u32), (u32, u32)) {
    let sw = swapchain_w.max(UI_OVERLAY_MIN_WIDTH);
    let sh = swapchain_h.max(UI_OVERLAY_MIN_HEIGHT);
    let max_height = if low_ram_profile {
        UI_OVERLAY_LOW_RAM_MAX_HEIGHT
    } else {
        UI_OVERLAY_MAX_HEIGHT
    };

    let scale_down = (UI_OVERLAY_MAX_WIDTH as f32 / sw as f32)
        .min(max_height as f32 / sh as f32)
        .min(1.0);
    let menu_w =
        ((sw as f32 * scale_down).round() as u32).clamp(UI_OVERLAY_MIN_WIDTH, UI_OVERLAY_MAX_WIDTH);
    let menu_h = ((sh as f32 * scale_down).round() as u32).clamp(UI_OVERLAY_MIN_HEIGHT, max_height);

    let (_, _, cw, ch) = sh2_ui::inventory::ps2_ui_canvas_rect(menu_w as f32, menu_h as f32);
    let inv_w = (cw.round() as u32).clamp(UI_OVERLAY_MIN_WIDTH, UI_OVERLAY_MAX_WIDTH);
    let inv_h = (ch.round() as u32).clamp(UI_OVERLAY_MIN_HEIGHT, max_height);

    ((menu_w, menu_h), (inv_w, inv_h))
}

impl AppState {
    /// Resizes `menu_rasterizer`/`menu_text_texture` and `inventory_rasterizer`/`inventory_texture`
    /// to match the live swapchain resolution (`SH2-124`, `SH2-510`), recreating GPU textures and
    /// bind groups only when dimensions actually change.
    pub(crate) fn resize_ui_overlays(&mut self, swapchain_w: u32, swapchain_h: u32) {
        let low_ram_profile = self
            .menu_ctrl
            .committed_config()
            .video
            .handheld_low_ram_mode;
        self.resize_ui_overlays_for_profile(swapchain_w, swapchain_h, low_ram_profile);
    }

    /// Resizes 2D UI overlay rasterizers and GPU textures using an explicit `low_ram_profile`
    /// height cap (`1080p` when `true`, `2160p` when `false`; `SH2-510`).
    pub(crate) fn resize_ui_overlays_for_profile(
        &mut self,
        swapchain_w: u32,
        swapchain_h: u32,
        low_ram_profile: bool,
    ) {
        let ((menu_w, menu_h), (inv_w, inv_h)) =
            compute_ui_overlay_sizes(swapchain_w, swapchain_h, low_ram_profile);

        if self
            .menu_rasterizer
            .resize(menu_w as usize, menu_h as usize)
        {
            self.menu_text_texture =
                self.render_ctx
                    .device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some("Menu Text Overlay Texture"),
                        size: wgpu::Extent3d {
                            width: menu_w,
                            height: menu_h,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::Rgba8UnormSrgb,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                        view_formats: &[],
                        texture_binding_view_dimension: None,
                    });
            let view = self
                .menu_text_texture
                .create_view(&wgpu::TextureViewDescriptor::default());
            self.menu_text_bind_group = self.blitter.create_bind_group_with_uniform_buffer(
                &self.render_ctx.device,
                &view,
                &self.menu_uniform_buffer,
            );
            self.menu_overlay_fingerprint = None;
            tracing::debug!(
                "[SH2-124] Resized menu_rasterizer overlay to {}x{}.",
                menu_w,
                menu_h
            );
        }

        if self
            .inventory_rasterizer
            .resize(inv_w as usize, inv_h as usize)
        {
            self.inventory_texture =
                self.render_ctx
                    .device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some("Inventory 4:3 Overlay Texture"),
                        size: wgpu::Extent3d {
                            width: inv_w,
                            height: inv_h,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::Rgba8UnormSrgb,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                        view_formats: &[],
                        texture_binding_view_dimension: None,
                    });
            let view = self
                .inventory_texture
                .create_view(&wgpu::TextureViewDescriptor::default());
            self.inventory_bind_group = self.blitter.create_bind_group_with_uniform_buffer(
                &self.render_ctx.device,
                &view,
                &self.menu_uniform_buffer,
            );
            self.inventory_overlay_fingerprint = None;
            tracing::debug!(
                "[SH2-124] Resized inventory_rasterizer 4:3 overlay to {}x{}.",
                inv_w,
                inv_h
            );
        }
    }

    /// Synchronizes the global [`AtlasFont`] renderer mode (`AuthenticBitmap` vs
    /// `HdVectorPalatino`) with live Options draft/committed config and invalidates UI overlay
    /// fingerprints whenever the mode changes (`SH2-124`).
    pub(crate) fn sync_ui_font_renderer(&mut self) {
        let in_pause_options = self.menu_ctrl.in_game_active
            && self.menu_ctrl.pause_menu.is_open
            && self.menu_ctrl.pause_menu.sub_phase == PauseSubPhase::InOptionsMenu;
        let in_options = (!self.menu_ctrl.in_game_active
            && self.menu_ctrl.title_sm.phase == TitlePhase::OptionsMenu)
            || in_pause_options
            || self.ingame_menus.options_from_inventory;
        let want = if in_options {
            self.menu_ctrl.options_menu.draft_config.video.font_renderer
        } else {
            self.menu_ctrl.committed_config().video.font_renderer
        };
        let font = AtlasFont::shared(None);
        if font.renderer() != want {
            font.set_renderer(want);
            self.menu_overlay_fingerprint = None;
            self.inventory_overlay_fingerprint = None;
            tracing::info!("[SH2-124] Switched UI font renderer to {:?}.", want);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::compute_ui_overlay_sizes;

    #[test]
    fn native_overlay_sizes_cover_standard_4k_ultrawide_and_portrait() {
        assert_eq!(
            compute_ui_overlay_sizes(1280, 720, false),
            ((1280, 720), (960, 720))
        );
        assert_eq!(
            compute_ui_overlay_sizes(1920, 1080, false),
            ((1920, 1080), (1440, 1080))
        );
        assert_eq!(
            compute_ui_overlay_sizes(2560, 1440, false),
            ((2560, 1440), (1920, 1440))
        );
        assert_eq!(
            compute_ui_overlay_sizes(3840, 2160, false),
            ((3840, 2160), (2880, 2160))
        );
        assert_eq!(
            compute_ui_overlay_sizes(3440, 1440, false),
            ((3440, 1440), (1920, 1440))
        );
        assert_eq!(
            compute_ui_overlay_sizes(5120, 1440, false),
            ((5120, 1440), (1920, 1440))
        );
        assert_eq!(
            compute_ui_overlay_sizes(720, 1280, false),
            ((720, 1280), (720, 540))
        );
        // 8K downscales proportionally to the 4K ceiling while keeping exact 16:9 aspect
        assert_eq!(
            compute_ui_overlay_sizes(7680, 4320, false),
            ((3840, 2160), (2880, 2160))
        );
    }

    #[test]
    fn low_ram_profile_caps_overlay_height_to_1080p_preserving_aspect() {
        // <= 1080p resolutions remain untouched under `low_ram_profile = true`.
        assert_eq!(
            compute_ui_overlay_sizes(1280, 720, true),
            ((1280, 720), (960, 720))
        );
        assert_eq!(
            compute_ui_overlay_sizes(1920, 1080, true),
            ((1920, 1080), (1440, 1080))
        );
        // 1440p handheld (e.g. AYN Thor) downscales to 1920x1080 + 1440x1080 (~21.5 MiB saved).
        assert_eq!(
            compute_ui_overlay_sizes(2560, 1440, true),
            ((1920, 1080), (1440, 1080))
        );
        // 4K downscales proportionally to 1920x1080 + 1440x1080.
        assert_eq!(
            compute_ui_overlay_sizes(3840, 2160, true),
            ((1920, 1080), (1440, 1080))
        );
        // 21:9 1440p ultrawide preserves exact 21:9 aspect at 1080p height.
        assert_eq!(
            compute_ui_overlay_sizes(3440, 1440, true),
            ((2580, 1080), (1440, 1080))
        );
        // Portrait 720x1280 caps height to 1080 while preserving aspect ratio.
        assert_eq!(
            compute_ui_overlay_sizes(720, 1280, true),
            ((608, 1080), (608, 456))
        );
    }
}

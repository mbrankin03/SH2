//! Runtime shadow composite, blur, opacity, and draw-order setters on [`RenderContext`].

use crate::{post, shadow};

use super::super::RenderContext;

impl RenderContext {
    /// Sets the dynamic PS2 room clear color (`SLUS_202.28` `kari_sh2setGS_clearcolor` `0x00175930`).
    pub fn set_room_clear_color(&self, is_night: bool, room_clear_rgba: Option<[u8; 4]>) {
        let rgba = post::resolve_ps2_room_clear_rgba(is_night, room_clear_rgba);
        self.clear_color_rgba.store(
            u32::from_le_bytes(rgba),
            std::sync::atomic::Ordering::Relaxed,
        );
    }

    /// Returns the active `wgpu::Color` for the main scene render pass (`kari_sh2setGS_clearcolor`).
    #[must_use]
    pub fn room_clear_color(&self) -> wgpu::Color {
        let rgba = self
            .clear_color_rgba
            .load(std::sync::atomic::Ordering::Relaxed)
            .to_le_bytes();
        post::ps2_clear_rgba_to_wgpu(rgba)
    }

    /// Enables or disables the 4-pass PS2 ping-pong soft stencil shadow blur (`0x001767e0`).
    /// Disabling soft shadow blur immediately releases any lazily allocated `bilateral_temp`
    /// target (`native-upgrade`, `SH2-510`).
    pub fn set_soft_shadow_blur_enabled(&self, enabled: bool) {
        self.soft_shadow_blur_enabled
            .store(enabled, std::sync::atomic::Ordering::Relaxed);
        if !enabled {
            self.shadow_blur_pipeline.invalidate_bilateral_temp();
        }
    }

    /// Sets the PS2 GS stencil shadow composite blend mode (`0x00175f90`: `0x8000000052` vs `0x8000000046`).
    pub fn set_shadow_composite_mode(&self, mode: shadow::ShadowCompositeMode) {
        let val = match mode {
            shadow::ShadowCompositeMode::Subtractive => 0u8,
            shadow::ShadowCompositeMode::Multiplicative => 1u8,
        };
        self.shadow_composite_mode
            .store(val, std::sync::atomic::Ordering::Relaxed);
        self.sync_shadow_blur_uniforms();
    }

    /// Returns the active PS2 GS stencil shadow composite blend mode (`0x00175f90`).
    #[must_use]
    pub fn shadow_composite_mode(&self) -> shadow::ShadowCompositeMode {
        let val = self
            .shadow_composite_mode
            .load(std::sync::atomic::Ordering::Relaxed);
        shadow::ShadowCompositeMode::from_filter_param(val as i32)
    }

    /// Updates the room shadow blur composite opacity (`Get_ShadowColor` `0x00176040`).
    pub fn set_shadow_blur_opacity(&self, opacity: f32) {
        self.last_shadow_blur_opacity.store(
            opacity.clamp(0.0, 1.0).to_bits(),
            std::sync::atomic::Ordering::Relaxed,
        );
        self.sync_shadow_blur_uniforms();
    }

    /// Sets whether floor drop shadows soften via the 2-pass separable bilateral blur under
    /// `EnhancedEditionSoft` (`DropShadowEnv.blur_or_mode != 0`, `SH2-445`).
    pub fn set_drop_shadow_blur_enabled(&self, enabled: bool) {
        self.drop_shadow_blur_enabled
            .store(enabled, std::sync::atomic::Ordering::Relaxed);
    }

    /// Sets the PS2 character vs. shadow draw order (`Check_DrawOrder` `0x001a08a0`).
    pub fn set_shadow_draw_order(&self, order: shadow::ShadowDrawOrder) {
        self.shadow_draw_order
            .store(order as u8, std::sync::atomic::Ordering::Relaxed);
        self.sync_shadow_blur_uniforms();
    }

    fn sync_shadow_blur_uniforms(&self) {
        let opacity = f32::from_bits(
            self.last_shadow_blur_opacity
                .load(std::sync::atomic::Ordering::Relaxed),
        );
        let apply_to_skeletal =
            self.shadow_draw_order() != shadow::ShadowDrawOrder::ShadowBeforeCharacter;
        self.shadow_blur_pipeline.update_uniforms_with_flags(
            &self.queue,
            opacity,
            self.shadow_composite_mode(),
            apply_to_skeletal,
        );
    }
}

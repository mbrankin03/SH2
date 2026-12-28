//! SH2:EE Lighting & Shadow Parity Fixes (gated on [`crate::config::LightingProfile`] /
//! [`crate::config::ShadowQualityMode`] so purist players can always select 1:1 original PS2
//! behavior).
//!
//! Decomposed into cohesive submodules (`AGENTS.md` §2):
//! - `draw_env_fixes`: `EnhancedFlashlight`, `LightingPatch` (`CemeteryLightingASM`,
//!   `HalogenLightFix`), `CatacombsMeatRoom`, `LightingTransition` movable-object room brightness
//!   overrides (`FUN_0047c2d0`), `EnemyRevealLighting`, and `SpecularFix`.
//! - `shadows`: `EnableSoftShadows`, `Room312ShadowFix`, `DisableShadowCutscene`, and
//!   `BFaWAtticFix`.
//! - `transitions`: `LightingTransitionASM` (`sh2pc.exe` `0x0050D6F0`) and
//!   `RunLightingTransition` cutscene flashlight disable.

mod draw_env_fixes;
mod shadows;
mod transitions;

#[cfg(test)]
mod tests;

pub use draw_env_fixes::{
    apply_draw_env_fixes, apply_movable_object_room_brightness_overrides, cemetery_lighting_id,
    evaluate_enemy_reveal_lighting, flashlight_wall_brightness_multiplier,
    is_halogen_fullbright_room, specular_intensity_scale, DEMO6_TUNNEL_REVEAL_HOLD_FRAME,
    ENEMY_REVEAL_MAX_LEVEL, ENEMY_REVEAL_MIN_LEVEL, HALOGEN_FULLBRIGHT_ROOMS,
    PC_ENVIRONMENT_BRIGHTNESS_MUL, PS2_FLASHLIGHT_RANGE_MM, SH2EE_FLASHLIGHT_BRIGHTNESS_MUL,
    SH2EE_FLASHLIGHT_RANGE_MM,
};
pub use shadows::{
    bfaw_attic_shadow_cutoff_y, bfaw_attic_shadow_cutoff_y_gated, resolve_room_shadow_opacity,
    sh2ee_room_shadow_opacity_u8, should_disable_cutscene_shadows,
    should_suppress_room312_balcony_shadow, ShadowChapter, ShadowFadeController, ShadowFadePhase,
    PS2_DEFAULT_SHADOW_ALPHA_GS, PS2_DEFAULT_SHADOW_OPACITY, PS2_GS_ALPHA_UNIT,
    SH2EE_DEFAULT_SHADOW_OPACITY_U8, SH2EE_SHADOW_FADE_IN_FRAMES_30HZ,
    SH2EE_SHADOW_FADE_OUT_FRAMES_30HZ,
};
pub use transitions::{
    lighting_transition_mode, should_disable_cutscene_flashlight, SpotLightTransitionMode,
};

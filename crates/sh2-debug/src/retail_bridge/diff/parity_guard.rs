//! Strict `VanillaParity` fail-fast validator for headless Golden Trace diffing (`SH2-403`).
//!
//! Ensures `--diff-trace` never produces false-positive CI or regression failures by refusing
//! to execute when any `native-upgrade` or SH2:EE enhancement enforced by
//! [`EnhancedPreset::Ps2Authentic`] is enabled on [`AppConfig`].

use sh2_core::config::{AppConfig, EnhancedPreset};

use super::TraceDiffError;

/// Construct a clean, strict 1:1 Vanilla PS2 [`AppConfig`] baseline for headless trace diffing.
///
/// Applies [`EnhancedPreset::Ps2Authentic`] onto [`AppConfig::default`] so every `native-upgrade`
/// and SH2:EE enhancement is disabled.
#[must_use]
pub fn strict_vanilla_parity_config() -> AppConfig {
    let mut cfg = AppConfig::default();
    cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    cfg
}

/// Validate that `cfg` strictly satisfies the `VanillaParity` contract
/// (`docs/10_RETAIL_PARITY_BRIDGE_AND_DEBUG_SPEC.md` §3.2).
///
/// Compares every `native-upgrade`, SH2:EE, camera, simulation, audio, rendering, and debug-timing
/// field governed by [`EnhancedPreset::Ps2Authentic`] against the canonical baseline so no modern
/// override can slip through `--diff-config`.
pub fn validate_vanilla_parity_config(cfg: &AppConfig) -> Result<(), TraceDiffError> {
    let base = strict_vanilla_parity_config();
    let mut violations = Vec::new();

    macro_rules! check_eq {
        ($field:expr, $expected:expr, $label:literal) => {
            if $field != $expected {
                violations.push(format!(
                    "{} = {:?} (must be {:?})",
                    $label, $field, $expected
                ));
            }
        };
    }

    // Video / rendering / streaming / SH2:EE presentation
    check_eq!(
        cfg.video.texture_quality,
        base.video.texture_quality,
        "video.texture_quality"
    );
    check_eq!(
        cfg.video.cutaway_quality,
        base.video.cutaway_quality,
        "video.cutaway_quality"
    );
    check_eq!(
        cfg.video.cutaway_aspect_mode,
        base.video.cutaway_aspect_mode,
        "video.cutaway_aspect_mode"
    );
    check_eq!(
        cfg.video.fog_quality,
        base.video.fog_quality,
        "video.fog_quality"
    );
    check_eq!(
        cfg.video.volumetric_light,
        base.video.volumetric_light,
        "video.volumetric_light"
    );
    check_eq!(
        cfg.video.shadow_quality,
        base.video.shadow_quality,
        "video.shadow_quality"
    );
    check_eq!(
        cfg.video.lighting_profile,
        base.video.lighting_profile,
        "video.lighting_profile"
    );
    check_eq!(
        cfg.video.outdoor_streaming_mode,
        base.video.outdoor_streaming_mode,
        "video.outdoor_streaming_mode"
    );
    check_eq!(
        cfg.video.aces_tonemapping,
        base.video.aces_tonemapping,
        "video.aces_tonemapping"
    );
    check_eq!(
        cfg.video.water_quality,
        base.video.water_quality,
        "video.water_quality"
    );
    check_eq!(
        cfg.video.enable_water_reflections,
        base.video.enable_water_reflections,
        "video.enable_water_reflections"
    );
    check_eq!(
        cfg.video.enable_oar_ripples,
        base.video.enable_oar_ripples,
        "video.enable_oar_ripples"
    );
    check_eq!(
        cfg.video.enable_spark_flash_lights,
        base.video.enable_spark_flash_lights,
        "video.enable_spark_flash_lights"
    );
    check_eq!(
        cfg.video.enable_enhanced_rain,
        base.video.enable_enhanced_rain,
        "video.enable_enhanced_rain"
    );
    check_eq!(
        cfg.video.enable_forward_fog_parallax,
        base.video.enable_forward_fog_parallax,
        "video.enable_forward_fog_parallax"
    );
    check_eq!(
        cfg.video.modern_camera_fog_compensation,
        base.video.modern_camera_fog_compensation,
        "video.modern_camera_fog_compensation"
    );
    check_eq!(
        cfg.video.contact_gtao,
        base.video.contact_gtao,
        "video.contact_gtao"
    );
    check_eq!(
        cfg.video.clustered_lighting,
        base.video.clustered_lighting,
        "video.clustered_lighting"
    );
    check_eq!(
        cfg.video.anti_aliasing,
        base.video.anti_aliasing,
        "video.anti_aliasing"
    );
    check_eq!(
        cfg.video.film_grain_style,
        base.video.film_grain_style,
        "video.film_grain_style"
    );
    check_eq!(
        cfg.video.fmv_source,
        base.video.fmv_source,
        "video.fmv_source"
    );
    check_eq!(
        cfg.video.font_renderer,
        base.video.font_renderer,
        "video.font_renderer"
    );
    check_eq!(
        cfg.video.cutscene_widescreen_mode,
        base.video.cutscene_widescreen_mode,
        "video.cutscene_widescreen_mode"
    );
    check_eq!(
        cfg.video.cutscene_border_mode,
        base.video.cutscene_border_mode,
        "video.cutscene_border_mode"
    );
    check_eq!(
        cfg.video.ui_aspect_layout_mode,
        base.video.ui_aspect_layout_mode,
        "video.ui_aspect_layout_mode"
    );

    // Audio
    check_eq!(
        cfg.audio.spatial_audio_mode,
        base.audio.spatial_audio_mode,
        "audio.spatial_audio_mode"
    );
    check_eq!(
        cfg.audio.enable_acoustic_occlusion,
        base.audio.enable_acoustic_occlusion,
        "audio.enable_acoustic_occlusion"
    );
    check_eq!(
        cfg.audio.enable_dynamic_room_acoustics,
        base.audio.enable_dynamic_room_acoustics,
        "audio.enable_dynamic_room_acoustics"
    );
    check_eq!(
        cfg.audio.enable_restored_cut_audio,
        base.audio.enable_restored_cut_audio,
        "audio.enable_restored_cut_audio"
    );
    check_eq!(
        cfg.audio.enable_chainsaw_sound_fix,
        base.audio.enable_chainsaw_sound_fix,
        "audio.enable_chainsaw_sound_fix"
    );
    check_eq!(
        cfg.audio.enable_double_footstep_fix,
        base.audio.enable_double_footstep_fix,
        "audio.enable_double_footstep_fix"
    );
    check_eq!(
        cfg.audio.audio_pack_source,
        base.audio.audio_pack_source,
        "audio.audio_pack_source"
    );

    // Controls / camera / combat
    check_eq!(
        cfg.controls.default_camera_mode,
        base.controls.default_camera_mode,
        "controls.default_camera_mode"
    );
    check_eq!(
        cfg.controls.camera_cycle_preset,
        base.controls.camera_cycle_preset,
        "controls.camera_cycle_preset"
    );
    check_eq!(
        cfg.controls.widescreen_rail_clearance,
        base.controls.widescreen_rail_clearance,
        "controls.widescreen_rail_clearance"
    );
    check_eq!(
        cfg.controls.enable_analog_trigger_rowing,
        base.controls.enable_analog_trigger_rowing,
        "controls.enable_analog_trigger_rowing"
    );
    check_eq!(
        cfg.controls.combat_input_mode,
        base.controls.combat_input_mode,
        "controls.combat_input_mode"
    );
    check_eq!(
        cfg.controls.enable_modern_fps_aiming,
        base.controls.enable_modern_fps_aiming,
        "controls.enable_modern_fps_aiming"
    );
    check_eq!(
        cfg.controls.first_person_track_event_anim_head,
        base.controls.first_person_track_event_anim_head,
        "controls.first_person_track_event_anim_head"
    );

    // Game / simulation / SH2:EE world fixes
    check_eq!(
        cfg.game.enable_delayed_fade_in,
        base.game.enable_delayed_fade_in,
        "game.enable_delayed_fade_in"
    );
    check_eq!(
        cfg.game.enable_secondary_physics,
        base.game.enable_secondary_physics,
        "game.enable_secondary_physics"
    );
    check_eq!(
        cfg.game.enable_sh2ee_world_fixes,
        base.game.enable_sh2ee_world_fixes,
        "game.enable_sh2ee_world_fixes"
    );
    check_eq!(
        cfg.game.enable_cutscene_unequip,
        base.game.enable_cutscene_unequip,
        "game.enable_cutscene_unequip"
    );
    check_eq!(
        cfg.game.enable_foot_ik,
        base.game.enable_foot_ik,
        "game.enable_foot_ik"
    );
    check_eq!(
        cfg.game.enable_hit_reaction_springs,
        base.game.enable_hit_reaction_springs,
        "game.enable_hit_reaction_springs"
    );
    check_eq!(
        cfg.game.enable_corpse_ragdoll,
        base.game.enable_corpse_ragdoll,
        "game.enable_corpse_ragdoll"
    );
    check_eq!(
        cfg.game.enable_persistent_blood_decals,
        base.game.enable_persistent_blood_decals,
        "game.enable_persistent_blood_decals"
    );

    // Debug timing overrides
    check_eq!(
        cfg.debug.instant_room_transitions,
        base.debug.instant_room_transitions,
        "debug.instant_room_transitions"
    );

    if violations.is_empty() {
        Ok(())
    } else {
        Err(TraceDiffError::VanillaParityViolation(violations))
    }
}

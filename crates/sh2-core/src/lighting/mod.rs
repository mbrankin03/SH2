//! PS2 / PC lighting, per-room `DrawEnvData` tables, SH2:EE lighting/shadow parity fixes,
//! 7-sprite lens flares, and Hyper Spray mist particle simulation (`SH2-81`).

pub mod chara_bright;
pub mod character_light;
pub mod darkness;
pub mod draw_env;
pub mod draw_env_tables;
pub mod dust;
pub mod fixes;
pub mod hyper_spray;
pub mod lens_flare;
pub mod stage_draw_hooks;

pub use chara_bright::{
    calc_bg_spot_influence, calc_distance_attenuation, calc_point_light_influence,
    draw_env_is_night_or_day, is_bg_spot_active_for_room, is_position_lit_by_room_lights,
    lookup_draw_env_by_room_code, max_room_chara_light_influence, parse_room_code_for_draw_env,
    resolve_base_ambient_scale, resolve_raw_draw_env_and_night_mode,
    resolve_room_draw_env_and_night_mode, resolve_room_night_or_day,
    sh2gfw_check_chara_dark_or_bright, update_light_intensity, CHARA_BRIGHT_THRESHOLD,
    CHARA_LIGHT_BOUNDING_RADIUS_MM, LIGHT_INTENSITY_LUMA_WEIGHTS, SPOT_SPREAD_BIAS_SCALE,
};

pub use character_light::{
    evaluate_character_lighting, CharacterLightCandidate, CharacterLightKind,
    CharacterLightingResult, SelectedCharacterLight, CHAR_LIGHT_AMBIENT_WEIGHT,
    CHAR_LIGHT_DIRECT_WEIGHT, CHAR_LIGHT_FLASHLIGHT_AMBIENT_SCALE, CHAR_LIGHT_ROOM_AMBIENT_SCALE,
    MAX_CHARACTER_ACTIVE_LIGHTS,
};
pub use darkness::{
    darkness_room_id_from_code, env_ee_room_level, env_flash_off_level_for_map,
    evaluate_ps2_flashlight_rgb, evaluate_room_darkness, is_flashlight_forced_off_map,
    is_ru_fl_off_boost_map, packed_map_id_from_draw_env, room_ids, RoomDarknessInput,
    RoomDarknessModulation, AMBIENT_SCALE_BASE, AMBIENT_SCALE_FLASH_COEFF, CAMERA_FILL_BASE,
    CAMERA_FILL_NORM, FLASH_LEVEL_OFF_POST_PICKUP, FLASH_LEVEL_OFF_PRE_PICKUP, FLASH_LEVEL_ON,
    FLASH_LEVEL_ROOM_MID, FORCE_OFF_FLASHLIGHT_MAP_IDS, ITEM_ID_FLASHLIGHT,
    PS2_DEFAULT_FLASHLIGHT_COLOR_RGB, PS2_FLASHLIGHT_COLOR_SCALE, PS2_FLASHLIGHT_INNER_COS,
    RU_FL_OFF_CAMERA_FILL_SCALE, RU_FL_OFF_FLASH_LEVEL_SCALE, SH2PC_MAP_LIGHT_SHIFT_SCALE,
};
pub use draw_env::{
    env_flash_off_level, lookup_draw_env, lookup_draw_env_for_time, resolve_room_far_clip_mm,
    DrawEnvBgSpotlight, DrawEnvData, DrawEnvDirectionalLight, DrawEnvPointLight,
    DRAW_ENV_ROOM_DAYTIME_WILDCARD, DRAW_ENV_ROOM_WILDCARD, ENV_FLASH_OFF_POST_PICKUP,
    ENV_FLASH_OFF_PRE_PICKUP, FLAG_WOODSIDE_FLASHLIGHT_PICKUP, PS2_DEFAULT_CLIP_NEAR_MM,
};
pub use draw_env_tables::{StageDrawEnvTable, ALL_STAGE_DRAW_ENV_TABLES};
pub use dust::{
    evaluate_dust_motion, should_emit_raise_dust, should_emit_raise_dust_points,
    spotlight_color_ratio, DustMote, DustSpotlightParams, DustSystem, DUST_AMBIENT_ALPHA_GS,
    DUST_BASE_HALF_EXTENT_MM, DUST_BASE_RGB_GS, DUST_BASE_RGB_NORM, DUST_DT_60HZ,
    DUST_GRAVITY_Y_MM_S2, DUST_MOTION_INFO, DUST_RGBA_END, DUST_RGBA_START, DUST_SCALE_END,
    DUST_SCALE_START, DUST_TOTAL_LIFETIME_SEC, DUST_UV_QUADRANTS, DUST_VEL_XZ_SCALE,
    DUST_VEL_Y_SCALE, GROUND_IMPACT_FOOT_Y_OFFSET_MM, MAX_DUST_MOTES,
    PLURAL_PHENOMENON_RAISE_DUST_VEL, RAISE_DUST_BURST_COUNT, RAISE_DUST_ROOM_0XAB_MAX_Y_MM,
    RAISE_DUST_ROOM_0XB8_FLAG, RAISE_DUST_ROOM_IDS,
};
pub use fixes::{
    apply_draw_env_fixes, apply_movable_object_room_brightness_overrides,
    bfaw_attic_shadow_cutoff_y, bfaw_attic_shadow_cutoff_y_gated, cemetery_lighting_id,
    evaluate_enemy_reveal_lighting, flashlight_wall_brightness_multiplier,
    is_halogen_fullbright_room, lighting_transition_mode, resolve_room_shadow_opacity,
    sh2ee_room_shadow_opacity_u8, should_disable_cutscene_flashlight,
    should_disable_cutscene_shadows, should_suppress_room312_balcony_shadow,
    specular_intensity_scale, ShadowChapter, ShadowFadeController, ShadowFadePhase,
    SpotLightTransitionMode, DEMO6_TUNNEL_REVEAL_HOLD_FRAME, ENEMY_REVEAL_MAX_LEVEL,
    ENEMY_REVEAL_MIN_LEVEL, HALOGEN_FULLBRIGHT_ROOMS, PC_ENVIRONMENT_BRIGHTNESS_MUL,
    PS2_DEFAULT_SHADOW_ALPHA_GS, PS2_DEFAULT_SHADOW_OPACITY, PS2_FLASHLIGHT_RANGE_MM,
    PS2_GS_ALPHA_UNIT, SH2EE_DEFAULT_SHADOW_OPACITY_U8, SH2EE_FLASHLIGHT_BRIGHTNESS_MUL,
    SH2EE_FLASHLIGHT_RANGE_MM, SH2EE_SHADOW_FADE_IN_FRAMES_30HZ, SH2EE_SHADOW_FADE_OUT_FRAMES_30HZ,
};
pub use hyper_spray::{
    HyperSprayColorTier, HyperSprayEmitter, SprayParticle, SprayParticlePhase,
    HYPER_SPRAY_LIFETIME_30HZ, HYPER_SPRAY_SPEED_FACTOR_0_1, HYPER_SPRAY_SPEED_FACTOR_2,
    LYING_FIGURE_SPEED_FACTOR_0, LYING_FIGURE_SPEED_FACTOR_1, LYING_FIGURE_SPEED_FACTOR_2,
    MAX_SPRAY_PARTICLES, POISON_FOG_GRAVITY_MM_S, POISON_FOG_JITTER_MM, POISON_FOG_MAX_ALPHA,
    POISON_FOG_ORIGIN_Y_OFFSET_MM, POISON_FOG_PHASE0_TICKS_30HZ, POISON_FOG_PHASE1_TICKS_30HZ,
    POISON_FOG_PHASE2_TICKS_30HZ, POISON_FOG_RADIUS_SCALE, POISON_FOG_REACH_INDOOR_MM,
    POISON_FOG_REACH_OUTDOOR_MM, SPRAY_Y_ADJUST_60HZ,
};
pub use lens_flare::{
    evaluate_lens_flares, evaluate_lens_flares_into, evaluate_ps2_lens_flare_4layer,
    evaluate_ps2_lens_flare_4layer_into, is_lens_flare_center_visible,
    sh_lens_flare_make_effect_target_rate, sh_lens_flare_make_screen_angle,
    sh_lens_flare_oresen_hokan, LensFlareQuad, LensFlareSource, LensFlareSpriteSpec,
    Ps2DirectionalLensFlareInput, LENS_FLARE_4LAYER_QUAD_COUNT, LENS_FLARE_ANGLE_MAX_RAD,
    LENS_FLARE_ANGLE_MIN_RAD, LENS_FLARE_ANGLE_TBL, LENS_FLARE_ATLAS_UVS, LENS_FLARE_DIST_MAX_MM,
    LENS_FLARE_DIST_MIN_MM, LENS_FLARE_DIST_TBL, LENS_FLARE_GHOST_POS, LENS_FLARE_GHOST_RADIUS_PX,
    LENS_FLARE_GHOST_RGB_U8, LENS_FLARE_GHOST_TEXIDX, LENS_FLARE_MAX_TARGET_RATE,
    LENS_FLARE_PRIMARY_RAY_ANGLES, LENS_FLARE_RATE_TBL, LENS_FLARE_SECONDARY_RAY_ANGLES,
    LENS_FLARE_SPRITES, LENS_FLARE_SPRITE_COUNT, PS2_LENS_FLARE_HALF_HEIGHT_PX,
    PS2_LENS_FLARE_HALF_WIDTH_PX,
};

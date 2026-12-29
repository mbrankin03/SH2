//! Shadow rendering subsystem (`SH2-81`, `SH2-136`):
//! - [`volume`]: CPU `.kg1`/`.kg2` stencil shadow volume extrusion (`0x444b20` / `0x4449f0`)
//!   and floor drop-shadow flattening (`0x5a7c90`).
//! - [`stencil`]: Two-pass Z-fail stencil shadow volume & drop-shadow GPU pipeline (`0x445540`).
//! - [`blur`]: PS2 4-pass ping-pong screen-space soft stencil shadow blur (`0x001767e0`) and
//!   dual GS composite blend modes (`0x00175f90`: `0x8000000052` vs `0x8000000046`).
//! - [`draw_order`]: `Check_DrawOrder` (`0x001a08a0`), map shadow light overrides (`0x001a6600`),
//!   James self-shadow part exclusion (`0x001a5e60`/`0x001a5f60`), and height drop-shadow alpha (`0x0018dc50`).
//! - [`pcss`]: Native Enhanced `2048x2048` GPU PCSS spotlight shadow map (static map + 4-bone LBS
//!   skeletal self-shadowing) with contact-hardening penumbras.

pub mod atlas;
pub mod bg_extrude;
pub mod bg_shadow;
pub mod blur;
pub mod draw_order;
pub mod drop_override;
pub mod drop_plane;
pub mod outdoor_parallel;
pub mod pcss;
pub mod self_shadow;
pub mod shadow_env;
pub mod shadow_off;
pub mod shape_selector;
pub mod stencil;
pub mod volume;

pub use atlas::{
    compute_spot_shadow_view_proj, ShadowAtlasAllocator, ShadowAtlasPassItem, ShadowAtlasPipeline,
    ShadowAtlasRect, ShadowAtlasSlotGpu, ShadowAtlasUniforms, ShadowTileSize,
    MAX_SHADOW_ATLAS_SLOTS, SHADOW_ATLAS_MIN_TILE, SHADOW_ATLAS_PASS_UNIFORM_STRIDE,
    SHADOW_ATLAS_SIZE, WGSL_SHADOW_ATLAS_FUNCTIONS,
};
pub use bg_extrude::{
    compute_kg2_billboard_basis, extrude_kg2_part_into, part_passes_bg_spot_cull,
    strip_passes_bg_spot_cull, BgPartExtrudeContext, BG_SPOT_CULL_PULLBACK_MM,
    BG_SPOT_CULL_RANGE_MM, BG_STRIP_TYPE4_Y_CLAMP_SLOPE, PLANAR_FRONT_CAP_INWARD_BIAS_MM,
    SHADOW_ENV_FLAG_FORCE_DRAW, SHADOW_ENV_FLAG_FORCE_Y_CLAMP, SHADOW_ENV_FLAG_SUPPRESS,
};
pub use bg_shadow::{
    bg_kg2_part_extrude_dist_mm, bg_kg2_strip_enabled, build_bg_kg2_shadow_volumes,
    build_bg_kg2_shadow_volumes_with_flags, get_spot_camera_angle, BgShadowBuildInput,
    BgShadowBuildResult, BG_KG2_SKIP_HEADER_TYPE, BG_PARALLEL_VIRTUAL_LIGHT_DIST_MM,
    MAX_BG_KG2_MAPS,
};
pub use blur::{
    evaluate_bilateral_blur_radius_px, evaluate_bilateral_depth_weight,
    evaluate_bilateral_spatial_weight, evaluate_ps2_shadow_color, BilateralSeparableCtx,
    ShadowBlurPipeline, ShadowBlurUniforms, ShadowCompositeMode, ENHANCED_BILATERAL_HALF_TAPS,
    ENHANCED_BILATERAL_MIN_RADIUS_PX, ENHANCED_BILATERAL_RADIUS_HEIGHT_RATIO,
    ENHANCED_BILATERAL_SIGMA_RATIO, GS_SHADOW_ALPHA_MULTIPLICATIVE, GS_SHADOW_ALPHA_SUBTRACTIVE,
    GS_SHADOW_TEST_MULTIPLICATIVE, GS_SHADOW_TEST_SUBTRACTIVE, PS2_DEFAULT_ROOM_SHADOW_COLOR,
    PS2_SHADOW_BLUR_PASS_COUNT, PS2_SHADOW_WORK_SIZE,
};
pub use draw_order::{
    check_draw_order, check_draw_order_at_frame, compute_drop_shadow_height_range,
    drop_shadow_height_bones, evaluate_drop_shadow_height_alpha, map_shadow_light_override,
    DropShadowHeightBones, JamesSelfShadowExclusion, ShadowDrawOrder, ShadowLightOverride,
    DRAW_ORDER_SHADOW_FIRST_MAPS, DROP_SHADOW_HEIGHT_WINDOW_MM, JAMES_HEAD_EXCLUDED_PARTS,
    JAMES_UPPER_BODY_EXCLUDED_PARTS,
};
pub use drop_override::{
    resolve_character_shadow_light, resolve_cutscene_drop_shadow_override,
    resolve_gameplay_drop_shadow_override, CharacterShadowLightInput, DropShadowOverride,
    ResolvedCharacterShadowLight, SHADOW_LIGHT_FAR_MULTIPLIER,
};
pub use outdoor_parallel::{
    sh2shd_make_reftag_pool_outdoor_for_parallel, sh2shd_renew_outdoor_man_for_parallel,
    OutdoorParallelPartEntry, OutdoorParallelPartRenewal, OutdoorParallelRefTagPool,
    OutdoorParallelStripKind, OutdoorParallelStripRef, OUTDOOR_STRIP_TYPE3_MIN_EXTRUDE_MM,
    OUTDOOR_STRIP_TYPE4_MIN_EXTRUDE_MM, SH2SHD_OUTDOOR_REFTAG_POOL_MAX_QWORDS,
};
pub use pcss::{
    compute_pcss_spotlight_view_proj, PcssShadowPipeline, PcssShadowUniforms, PCSS_SHADOW_MAP_SIZE,
    WGSL_PCSS_FUNCTIONS,
};
pub use self_shadow::{
    build_character_shadow_volumes, build_character_shadow_volumes_with_demo_env,
    build_character_shadow_volumes_with_options, check_self_para, check_self_spot,
    sh2gfw_use_stencil_shadow, sh2shd_calc_light_position_for_self,
    sh2shd_calc_light_position_for_self_spot, sh2shd_drop_shadow_light_dir,
    should_del_jms_upper_body_for_point_light, CharacterShadowBuildInput,
    CharacterShadowBuildResult, DropShadowBuildOptions, SELF_SHADOW_CAMERA_DIST_THRESHOLD_MM,
    SELF_SHADOW_CAMERA_DOT_THRESHOLD, SELF_SHADOW_EQUAL_HEIGHT_Y_FALLBACK, SELF_SHADOW_FORWARD_VEC,
    SELF_SHADOW_PELVIS_HEIGHT_OFFSET_MM,
};
pub use shadow_env::{
    apply_pc_char_shadow_light_override, check_bg_light_exist,
    is_pc_gameplay_char_shadow_suppressed, resolve_shadow_filter_override,
    sh2shd_get_demo_drop_shadow_env, sh2shd_get_demo_drop_shadow_env_at_frame,
    sh2shd_get_demo_jms_shadow_env, sh2shd_get_demo_shadow_env_for_bg,
    sh2shd_get_demo_shadow_env_for_bg_full, sh2shd_get_demo_shadow_env_for_char,
    sh2shd_get_demo_shadow_env_for_char_full, sh2shd_get_drop_shadow_env,
    sh2shd_get_jms_shadow_env, sh2shd_get_shadow_env_bg, sh2shd_get_shadow_env_bg_full,
    sh2shd_get_shadow_env_bg_full_with_flags, sh2shd_get_shadow_env_bg_with_flags,
    sh2shd_get_shadow_env_chr, sh2shd_get_shadow_env_chr_full, BgShadowLightOverride,
    CharShadowLightOverride, CharShadowLightState, DropShadowEnv, JmsShadowEnv, JmsShadowEnvAction,
    ShadowEnvEntry, AP_ENV, BW_ENV, CB_ENV, CC_ENV, DEFAULT_DROP_ENV, DEFAULT_ENV_BG,
    DEFAULT_ENV_CHR, DEMO_JMS_BIAS_TEST2, DEMO_JMS_HEIGHT_TEST2, DEMO_JMS_SCALE_TEST2, HP_ENV,
    JMS_SHADOW_ENV_DEFAULT, JMS_SHADOW_ENV_DEMO_DEFAULT, PS_ENV, RR_ENV, RU_ENV,
};
pub use shadow_off::{
    is_drop_shadow_caster_allowed, is_pc_demo_char_shadow_suppressed, ShadowOffWork,
    DEMO_4E_ALL_PARTS_CUTOFF_FRAME, SHADOW_OFF_ALL_PARTS_SENTINEL, SHADOW_OFF_MAX_BG_OBJS,
    SHADOW_OFF_MAX_BG_SLOTS, SHADOW_OFF_MAX_CHAR_PARTS, SHADOW_OFF_MAX_CHAR_SLOTS,
};
pub use shape_selector::{
    sh2shd_get_shape_no, sh2shd_get_shape_no_edb, sh2shd_get_shape_no_jms, sh2shd_get_shape_no_mar,
    sh2shd_get_shape_no_mkn, sh2shd_get_shape_no_nse, sh2shd_get_shape_no_oni,
    sh2shd_get_shape_no_p_mar, sh2shd_get_shape_no_red, sh2shd_get_shape_no_scu,
    sh2shd_make_reftag_pool_char_p_maria, sh2shd_remap_p_maria_bone_id, PMariaRefTagPart,
    PMariaRefTagPool, SH2SHD_CHAR_REFTAG_POOL_MAX_QWORDS,
};
pub use stencil::{ShadowDarkenUniforms, StencilShadowPipeline, MAX_SHADOW_VOLUME_VERTICES};
pub use volume::{
    evaluate_drop_shadow_distance_fade, evaluate_drop_shadow_env_alpha,
    evaluate_drop_shadow_plane_projection, extrude_kg1_self_parallel_planar_volume_into,
    extrude_kg1_stencil_volume, extrude_kg1_stencil_volume_filtered,
    extrude_kg1_stencil_volume_filtered_into, extrude_kg1_stencil_volume_with_spot_cull_into,
    extrude_kg2_stencil_volume, extrude_kg2_stencil_volume_filtered_into,
    extrude_kg2_stencil_volume_into, flatten_kg1_drop_shadow, flatten_kg1_drop_shadow_with_bias,
    flatten_kg1_drop_shadow_with_height_alpha, flatten_kg1_drop_shadow_with_options,
    flatten_kg1_drop_shadow_with_plane, ChrSpotCullContext, ShadowVolumeScratch,
    ShadowVolumeVertex, DEFAULT_BG_SHADOW_EXTRUDE_DIST_MM, DEFAULT_CHR_SHADOW_EXTRUDE_DIST_MM,
    DEFAULT_SHADOW_EXTRUDE_DIST_MM, DROP_SHADOW_ALPHA_MAX_BYTE, DROP_SHADOW_FADE_FAR_MM,
    DROP_SHADOW_FADE_MIN, DROP_SHADOW_FADE_NEAR_MM, DROP_SHADOW_FLOOR_BIAS_MM,
    FRONT_CAP_MAX_BIAS_FRACTION, FRONT_CAP_RAY_BIAS_MM, MAX_KG1_SHADOW_CASTERS,
    PC_DROP_SHADOW_FLOOR_BIAS_MM, PS2_DEFAULT_DROP_SHADOW_LIGHT_DIR,
};

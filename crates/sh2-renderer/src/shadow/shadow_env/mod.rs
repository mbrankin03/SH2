//! PS2 & retail PC shadow environment resolvers (`SLUS_202.28` `sh2shd/sh2shd_shadow_env.c`
//! `0x0027e310..0x00280bf0`; retail PC `sh2pc.exe` `FUN_005aaf60`..`FUN_005ada20`, `SH2-268`,
//! `SH2-440`).

pub mod demo;
pub mod gameplay;
pub mod rules;
pub mod tables;

pub use demo::{
    sh2shd_get_demo_drop_shadow_env, sh2shd_get_demo_drop_shadow_env_at_frame,
    sh2shd_get_demo_jms_shadow_env, sh2shd_get_demo_shadow_env_for_bg,
    sh2shd_get_demo_shadow_env_for_bg_full, sh2shd_get_demo_shadow_env_for_char,
    sh2shd_get_demo_shadow_env_for_char_full,
};
pub use gameplay::{
    is_pc_gameplay_char_shadow_suppressed, sh2shd_get_drop_shadow_env, sh2shd_get_jms_shadow_env,
    sh2shd_get_shadow_env_bg, sh2shd_get_shadow_env_bg_full, sh2shd_get_shadow_env_chr,
    sh2shd_get_shadow_env_chr_full,
};
pub use rules::{apply_pc_char_shadow_light_override, CharShadowLightState};
pub use tables::{
    BgShadowLightOverride, CharShadowLightOverride, DropShadowEnv, JmsShadowEnv,
    JmsShadowEnvAction, ShadowEnvEntry, AP_ENV, BW_ENV, CB_ENV, CC_ENV, DEFAULT_DROP_ENV,
    DEFAULT_ENV_BG, DEFAULT_ENV_CHR, DEMO_JMS_BIAS_TEST2, DEMO_JMS_HEIGHT_TEST2,
    DEMO_JMS_SCALE_TEST2, HP_ENV, JMS_SHADOW_ENV_DEFAULT, JMS_SHADOW_ENV_DEMO_DEFAULT, PS_ENV,
    RR_ENV, RU_ENV,
};

/// Evaluates `check_bg_light_exist` (`SLUS_202.28` `0x00280b70` / retail `sh2pc.exe` `FUN_005abde0`
/// `0x005abde0:5245-5276`):
/// - Stage `7`, Room `1`: returns `0` (retail PC addition)
/// - Stage `9`, Room `0x2a`: returns `0` (spotlight; note `ap30` is `0x1e`, returning `9` in both)
/// - Stage `0x0c`, Room `0x19`: returns `0` (retail PC addition)
/// - Stage `0x0c`, Room `0x5b`: returns `4` (parallel light)
/// - Stage `0x10`, Room `0x45`: returns `0` (retail PC addition)
/// - Otherwise: returns `9` (none)
#[must_use]
pub const fn check_bg_light_exist(stage_id: i16, room_id: i16) -> i16 {
    match (stage_id, room_id) {
        (7, 1) | (9, 0x2a) | (0x0c, 0x19) | (0x10, 0x45) => 0,
        (0x0c, 0x5b) => 4,
        _ => 9,
    }
}

#[cfg(test)]
mod tests;

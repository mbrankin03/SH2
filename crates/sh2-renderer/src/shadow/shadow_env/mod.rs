//! PS2 & retail PC shadow environment resolvers (`SLUS_202.28` `sh2shd/sh2shd_shadow_env.c`
//! `0x0027e310..0x00280bf0`; retail PC `sh2pc.exe` `FUN_005aaf60`..`FUN_005ada20`, `SH2-268`,
//! `SH2-440`, `SH2-444`).

pub mod demo;
pub mod gameplay;
pub mod rules;
pub mod tables;

use super::blur::ShadowCompositeMode;

pub use demo::{
    sh2shd_get_demo_drop_shadow_env, sh2shd_get_demo_drop_shadow_env_at_frame,
    sh2shd_get_demo_jms_shadow_env, sh2shd_get_demo_shadow_env_for_bg,
    sh2shd_get_demo_shadow_env_for_bg_full, sh2shd_get_demo_shadow_env_for_char,
    sh2shd_get_demo_shadow_env_for_char_full,
};
pub use gameplay::{
    is_pc_gameplay_char_shadow_suppressed, sh2shd_get_drop_shadow_env, sh2shd_get_jms_shadow_env,
    sh2shd_get_shadow_env_bg, sh2shd_get_shadow_env_bg_full,
    sh2shd_get_shadow_env_bg_full_with_flags, sh2shd_get_shadow_env_bg_with_flags,
    sh2shd_get_shadow_env_chr, sh2shd_get_shadow_env_chr_full,
};
pub use rules::{apply_pc_char_shadow_light_override, CharShadowLightState};
pub use tables::{
    BgShadowLightOverride, CharShadowLightOverride, DropShadowEnv, JmsShadowEnv,
    JmsShadowEnvAction, ShadowEnvEntry, AP_ENV, BW_ENV, CB_ENV, CC_ENV, DEFAULT_DROP_ENV,
    DEFAULT_ENV_BG, DEFAULT_ENV_CHR, DEMO_JMS_BIAS_TEST2, DEMO_JMS_HEIGHT_TEST2,
    DEMO_JMS_SCALE_TEST2, HP_ENV, JMS_SHADOW_ENV_DEFAULT, JMS_SHADOW_ENV_DEMO_DEFAULT, PS_ENV,
    RR_ENV, RU_ENV,
};

/// Evaluates the retail PC `DAT_01dbbda2` dynamic shadow filter override (`sh2pc.exe`
/// `FUN_005a69f0:2124-2130` -> `FUN_00445630(0, 0)` / `FUN_00445630(1, 0)`, matching
/// `SLUS_202.28` `sh2gfw_Set_FilterData` `0x00175f90`):
/// - `DAT_01dbbda2 == 1` -> `Some(ShadowCompositeMode::Subtractive)` (`FUN_00445630(0, 0)`):
///   - Cutscene `demo_id == 0x54` at `demo_frame >= 1670.0` (`FUN_005acd60:5969-5970`),
///   - Gameplay Stage `0x0b`, Room `0x15` (`ps21`, `FUN_005abed0:5452`).
/// - `DAT_01dbbda2 == 2` -> `Some(ShadowCompositeMode::Multiplicative)` (`FUN_00445630(1, 0)`):
///   - Gameplay with flashlight OFF (`!jms_spot_on`, `FUN_0050a540() == 0`) in:
///     - Stage `0x0c`, Room `0x19` (`rr25`, `FUN_005ad010:6085-6091`),
///     - Stage `0x0c`, Room `0x47` (`rr71`, `FUN_005ad010:6095-6100`),
///     - Stage `0x0d`, Room `0x35` (`ru53`, `FUN_005ad010:6109-6115`).
/// - `DAT_01dbbda2 == 0` -> `None` (preserve the caller's base [`ShadowCompositeMode`]).
#[must_use]
pub fn resolve_shadow_filter_override(
    stage_id: i16,
    room_id: i16,
    demo_id: u32,
    demo_frame: f32,
    jms_spot_on: bool,
) -> Option<ShadowCompositeMode> {
    if demo_id > 0 {
        if demo_id == 0x54 && demo_frame >= 1670.0 {
            return Some(ShadowCompositeMode::Subtractive);
        }
        return None;
    }
    if stage_id == 0x0b && room_id == 0x15 {
        return Some(ShadowCompositeMode::Subtractive);
    }
    if !jms_spot_on
        && matches!(
            (stage_id, room_id),
            (0x0c, 0x19) | (0x0c, 0x47) | (0x0d, 0x35)
        )
    {
        return Some(ShadowCompositeMode::Multiplicative);
    }
    None
}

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

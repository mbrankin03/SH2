//! Static PS2 & retail PC shadow environment tables (`SLUS_202.28` `0x00375bb0..0x00375dd8`;
//! retail PC `sh2pc.exe` `0x008ef078..0x008ef198`).

use glam::Vec3;

/// Per-room shadow volume extrusion/flag entry (`SLUS_202.28` `0x00375bc8..0x00375d98`,
/// `sh2pc.exe` `0x008ef088..0x008ef198`, 8 bytes).
///
/// `flag` values in PS2/PC `sh2shd`:
/// - `0`: standard front/back-cap stencil volume
/// - `666` (`0x029a`): suppress shadow volume
/// - `888` (`0x0378`): outdoor town-building extended flag (`cb_env`)
/// - `999` (`0x03e7`): force shadow volume / bypass cone cull
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowEnvEntry {
    pub room_id: i16,
    pub flag: i16,
    /// Extrusion / cutoff distance in PS2 world mm.
    pub dist_mm: f32,
}

impl ShadowEnvEntry {
    pub const fn new(room_id: i16, flag: i16, dist_mm: f32) -> Self {
        Self {
            room_id,
            flag,
            dist_mm,
        }
    }
}

/// Optional BG shadow light override emitted by retail `sh2pc.exe` `FUN_005abed0` (`0x005abed0`)
/// and `FUN_005ac400` (`0x005ac400`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BgShadowLightOverride {
    /// Adjusts the active BG light Y position by `delta_y_mm` (e.g. `-200.0` mm in `6:5`, `10:0x2d`).
    OffsetLightY(f32),
    /// Replaces the BG spotlight position, direction, and optional outer cone cosine
    /// (e.g. `7:1`, demo `0x1a`, `0xc:0x19` when flashlight off).
    SpotOverride {
        position_mm: Vec3,
        direction: Vec3,
        outer_cos: Option<f32>,
    },
}

/// Optional per-character shadow light override emitted by retail `sh2pc.exe` `FUN_005aaf60`
/// (`0x005aaf60`) and `FUN_005ac570` (`0x005ac570`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CharShadowLightOverride {
    /// Replaces character light position and direction (e.g. `10:0xe6`, demo `0x1a`, demo `0x4e`).
    PosAndDir { position_mm: Vec3, direction: Vec3 },
    /// Replaces only the character light Y coordinate (e.g. `0xb:0x61` -> `-1000.0` mm, `0xc47a0000`).
    SetLightY(f32),
    /// Offsets the character light X/Y coordinates (e.g. demo `0x4e` `781 <= f < 1421`: `(-50, -100)`).
    OffsetLightXy(f32, f32),
    /// Overrides point-light far distance (`param_2[0xe]`, e.g. `0xd:0x19` -> `8000.0` mm).
    SetPointFar(f32),
}

/// James self-shadow environment parameters (`SLUS_202.28` `_1231` @ `0x00375da0`, `_1232` @ `0x00375db0`;
/// retail PC `sh2pc.exe` `FUN_005ac920` `0x005ac920` & `FUN_005acd60` `0x005acd60`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JmsShadowEnv {
    /// PS2 shadow mode (`-1` = inherit caller light type, `1..=3` = self parallel,
    /// `4` = parallel, `5` = point, `6..=8` = self spot, `9` = disabled).
    pub shadow_type: i16,
    /// Horizontal projection bias in PS2 mm (`param_1 + 0x04`).
    pub bias_mm: f32,
    /// Light height offset in PS2 mm (`param_1 + 0x08`).
    pub height_mm: f32,
    /// Pelvis height-delta multiplier (`param_1 + 0x0c`).
    pub scale: f32,
}

/// Optional side-effect emitted by `sh2shd_get_jms_shadow_env` (`SLUS_202.28` `0x0027f1b0` /
/// retail PC `sh2pc.exe` `FUN_005ac920` `0x005ac920`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JmsShadowEnvAction {
    /// Stage 9, Room `0x48` (`cam_x > 17500.0`): disable James head (`0x0f, 0x08`) and set light dir.
    HideHeadWithLightDir(Vec3),
    /// Stage 9, Room `0x48` (`cam_x <= 17500.0`): disable BG shadows and set light dir.
    DisableBgShadowWithLightDir(Vec3),
    /// Stage 9, Room `0x22` (`shadow_type == 1`), Stage `0xc` Room `0x3f`, Stage `0xd` Rooms `5 | 9`:
    /// `sh2shd_del_jms_head` (`FUN_005a5760`).
    DeleteJmsHead,
    /// Retail `FUN_005ac920`: override James point-light position (and optional direction) for
    /// `10:0xe6`, `0xc:0x15` (spot off), or `0xc:0x4b` (`cam_y < -1500.0`).
    OverridePointLight {
        position_mm: Vec3,
        direction: Option<Vec3>,
    },
}

/// Drop-shadow environment parameters (`SLUS_202.28` `default_drop_env` @ `0x00375bb0`,
/// retail PC `sh2pc.exe` `DAT_008ef078`).
///
/// In `sh2pc.exe` `FUN_004445c0` (`0x004445c0:0x4445f0..0x44479a`), `param1` (`[+0x120]`) is the
/// PS2 `[0..128]` alpha at `high_y` (head) and `radius_or_alpha` (`[+0x124]`) is the PS2 `[0..128]`
/// alpha at `low_y` (feet), linearly interpolated across `high_y..low_y`, scaled by `2.0`,
/// clamped to `[0.0, 128.0]`, and divided by `255.0` for D3D8 `SRCALPHA/INVSRCALPHA` blending.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropShadowEnv {
    pub enable: u32,
    pub param1: f32,
    pub radius_or_alpha: f32,
    pub param3: f32,
    pub blur_or_mode: u32,
}

/// `default_drop_env` (`SLUS_202.28` `0x00375bb0` / `sh2pc.exe` `0x008ef078`: `[1, 0.0, 32.0, 0.0, 8]`).
pub const DEFAULT_DROP_ENV: DropShadowEnv = DropShadowEnv {
    enable: 1,
    param1: 0.0,
    radius_or_alpha: 32.0,
    param3: 0.0,
    blur_or_mode: 8,
};

/// `default_env_bg` (`SLUS_202.28` `0x00375bc8` / `sh2pc.exe` `0x008ef088`).
pub const DEFAULT_ENV_BG: ShadowEnvEntry = ShadowEnvEntry::new(1, 0, 6000.0);
/// `default_env_chr` (`SLUS_202.28` `0x00375bd0` / `sh2pc.exe` `0x008ef090`).
pub const DEFAULT_ENV_CHR: ShadowEnvEntry = ShadowEnvEntry::new(1, 0, 4000.0);

/// `cb_env` — Stage 2 (`SLUS_202.28` `0x00375be0` / `sh2pc.exe` `0x008ef098`, 2 entries).
pub const CB_ENV: [ShadowEnvEntry; 2] = [
    ShadowEnvEntry::new(0x001e, 888, 8000.0),
    ShadowEnvEntry::new(0x0025, 888, 6000.0),
];
/// `cc_env` — Stage 3 (`sh2pc.exe` `0x008ef0a8`, 6 entries).
///
/// Prototype-vs-retail drift: retail PC expands `SLUS_202.28`'s 3-entry `cc_env` with rooms
/// `0x18` (`24`), `0x2f` (`47`, `flag = 999`), and `0x35` (`53`).
pub const CC_ENV: [ShadowEnvEntry; 6] = [
    ShadowEnvEntry::new(0x0004, 0, 8000.0),
    ShadowEnvEntry::new(0x0016, 0, 8000.0),
    ShadowEnvEntry::new(0x0018, 0, 8000.0),
    ShadowEnvEntry::new(0x002f, 999, 6000.0),
    ShadowEnvEntry::new(0x0035, 0, 8000.0),
    ShadowEnvEntry::new(0x0047, 999, 6000.0),
];
/// `bw_env` — Stage 7 (`SLUS_202.28` `0x00375c10`, 3 entries).
pub const BW_ENV: [ShadowEnvEntry; 3] = [
    ShadowEnvEntry::new(0x0001, 0, 3000.0),
    ShadowEnvEntry::new(0x0005, 0, 6000.0),
    ShadowEnvEntry::new(0x0009, 0, 6000.0),
];
/// `ap_env` — Stage 9 Apartments (`SLUS_202.28` `0x00375c30` / retail PC `sh2pc.exe`
/// `0x008ef0f8`, 3 entries).
///
/// Prototype-vs-retail drift: `sh2pc.exe` `0x008ef0f8[2]` increases `room 0x0068` (`ap104`)
/// extrusion distance from `6000.0` to `8000.0` mm (matching `kagikeri` demo 9 `8000.0` mm).
pub const AP_ENV: [ShadowEnvEntry; 3] = [
    ShadowEnvEntry::new(0x0001, 0, 6000.0),
    ShadowEnvEntry::new(0x001e, 0, 3000.0),
    ShadowEnvEntry::new(0x0068, 999, 8000.0),
];
/// `hp_env` — Stage 10 Hospital (`SLUS_202.28` `0x00375c50`, 23 entries).
pub const HP_ENV: [ShadowEnvEntry; 23] = [
    ShadowEnvEntry::new(0x0005, 999, 6000.0),
    ShadowEnvEntry::new(0x0009, 999, 6000.0),
    ShadowEnvEntry::new(0x000d, 999, 6000.0),
    ShadowEnvEntry::new(0x0011, 999, 6000.0),
    ShadowEnvEntry::new(0x001d, 999, 6000.0),
    ShadowEnvEntry::new(0x0031, 999, 6000.0),
    ShadowEnvEntry::new(0x0035, 999, 6000.0),
    ShadowEnvEntry::new(0x003d, 999, 6000.0),
    ShadowEnvEntry::new(0x0041, 999, 6000.0),
    ShadowEnvEntry::new(0x0069, 999, 6000.0),
    ShadowEnvEntry::new(0x0071, 0, 8000.0),
    ShadowEnvEntry::new(0x0079, 999, 6000.0),
    ShadowEnvEntry::new(0x007d, 999, 6000.0),
    ShadowEnvEntry::new(0x0091, 999, 6000.0),
    ShadowEnvEntry::new(0x0096, 0, 8000.0),
    ShadowEnvEntry::new(0x009a, 999, 6000.0),
    ShadowEnvEntry::new(0x00b2, 0, 8000.0),
    ShadowEnvEntry::new(0x00be, 0, 6000.0),
    ShadowEnvEntry::new(0x00ca, 0, 8000.0),
    ShadowEnvEntry::new(0x00ce, 0, 8000.0),
    ShadowEnvEntry::new(0x00d2, 999, 6000.0),
    ShadowEnvEntry::new(0x00d6, 0, 8000.0),
    ShadowEnvEntry::new(0x00de, 999, 6000.0),
];
/// `ps_env` — Stage 11 Prison/Labyrinth (`SLUS_202.28` `0x00375d10` / `sh2pc.exe` `0x008ef110`, 6 entries).
pub const PS_ENV: [ShadowEnvEntry; 6] = [
    ShadowEnvEntry::new(0x0021, 999, 6000.0),
    ShadowEnvEntry::new(0x0033, 999, 6000.0),
    ShadowEnvEntry::new(0x005d, 0, 8000.0),
    ShadowEnvEntry::new(0x0071, 999, 6000.0),
    ShadowEnvEntry::new(0x0091, 0, 2500.0),
    ShadowEnvEntry::new(0x00bd, 999, 6000.0),
];
/// `rr_env` — Stage 12 Hotel (`sh2pc.exe` `0x008ef140`, 10 entries).
///
/// Prototype-vs-retail drift: `sh2pc.exe` `0x008ef140[4]` sets room `0x001d` (`29`) `flag = 999`
/// (was `0` in `SLUS_202.28`).
pub const RR_ENV: [ShadowEnvEntry; 10] = [
    ShadowEnvEntry::new(0x0005, 999, 6000.0),
    ShadowEnvEntry::new(0x0009, 999, 6000.0),
    ShadowEnvEntry::new(0x0015, 666, 6000.0),
    ShadowEnvEntry::new(0x0019, 999, 8000.0),
    ShadowEnvEntry::new(0x001d, 999, 8000.0),
    ShadowEnvEntry::new(0x0025, 999, 6000.0),
    ShadowEnvEntry::new(0x0033, 999, 6000.0),
    ShadowEnvEntry::new(0x0043, 0, 6000.0),
    ShadowEnvEntry::new(0x0047, 999, 6000.0),
    ShadowEnvEntry::new(0x0057, 999, 6000.0),
];
/// `ru_env` — Stage 13 Nightmare Hotel (`SLUS_202.28` `0x00375d90` / `sh2pc.exe` `0x008ef190`, 1 entry).
pub const RU_ENV: [ShadowEnvEntry; 1] = [ShadowEnvEntry::new(0x003d, 999, 6000.0)];

/// Retail PC gameplay default James self-shadow env (`sh2pc.exe` `FUN_005ac920` `0x005ac920:5737`:
/// `bias = 100.0` `0x42c80000`, `height = 1500.0` `0x44bb8000`, `scale = 1.0`).
///
/// Prototype-vs-retail drift: `SLUS_202.28` `_1232` (`0x00375db0`) used `bias = 200.0`.
pub const JMS_SHADOW_ENV_DEFAULT: JmsShadowEnv = JmsShadowEnv {
    shadow_type: -1,
    bias_mm: 100.0,
    height_mm: 1500.0,
    scale: 1.0,
};
/// Retail PC demo default James self-shadow env (`sh2pc.exe` `FUN_005acd60` `0x005acd60:5886-5889`:
/// `bias = 200.0` `0x43480000`, `height = 1500.0` `0x44bb8000`, `scale = 1.0`).
///
/// Prototype-vs-retail drift: `SLUS_202.28` `_1231` (`0x00375da0`) used `(600.0, 900.0, 10.0)`.
pub const JMS_SHADOW_ENV_DEMO_DEFAULT: JmsShadowEnv = JmsShadowEnv {
    shadow_type: -1,
    bias_mm: 200.0,
    height_mm: 1500.0,
    scale: 1.0,
};

/// `height_test2$1327` (`0x00375dc0`), `scale_test2$1328` (`0x00375dc8`), `bias_test2$1329` (`0x00375dd0`).
pub const DEMO_JMS_HEIGHT_TEST2: f32 = 1300.0;
pub const DEMO_JMS_SCALE_TEST2: f32 = 10.0;
pub const DEMO_JMS_BIAS_TEST2: f32 = 300.0;

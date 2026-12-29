//! Dynamic per-stage fog & clip-plane controllers from retail `sh2pc.exe`:
//! - Observation Deck `ob01` intro cutscene (`0x005a13c0`, `demo_id == 0x5d`)
//! - Forest Trail / Cemetery `ca*` (`0x005a02b0`, `0x005a03d0`)
//! - Town East `cb*` (`0x0059eab0`)
//! - Toluca Lake `cd*` (`0x0057e760`)
//! - Nighttime Town (`cb*`/`cc*`) camera-depth `fog_near` lerp (`FUN_0047c7a0`)

use super::DynamicDirectionalLightOverride;

/// Nighttime Town (`cb*`/`cc*`) camera-depth `fog_near` minimum output in PS2 mm
/// (`sh2pc.exe` `FUN_0047c7a0`, `0x00803824 = 3000.0`).
pub const NIGHT_TOWN_FOG_NEAR_MIN_MM: f32 = 3_000.0;
/// Nighttime Town (`cb*`/`cc*`) camera-depth `fog_near` maximum output in PS2 mm
/// (`sh2pc.exe` `FUN_0047c7a0`, `0x00803828 = 6500.0`).
pub const NIGHT_TOWN_FOG_NEAR_MAX_MM: f32 = 6_500.0;
/// Nighttime Town camera-space depth `z` clamp minimum (`sh2pc.exe` `0x0080382c = 2000.0`).
pub const NIGHT_TOWN_FOG_Z_MIN_MM: f32 = 2_000.0;
/// Nighttime Town camera-space depth `z` clamp maximum (`sh2pc.exe` `0x00803828 = 6500.0`).
pub const NIGHT_TOWN_FOG_Z_MAX_MM: f32 = 6_500.0;

/// Forest Trail `ca*` (`0x005a02b0`) directional light 1 direction (`sh2pc.exe` `0x008e7840`).
const CA_FOREST_DIR_LIGHT_1_DIR: [f32; 3] = [-0.93, 0.116, -0.349];
/// Forest Trail `ca*` (`0x005a02b0`) directional light 1 RGB color (`sh2pc.exe` `0x008e7850`).
const CA_FOREST_DIR_LIGHT_1_COLOR: [f32; 3] = [0.25, 0.20, 0.20];

/// Observation Deck `ob01` demo `0x5d` (`0x005a13c0`) directional light 1 direction (`0x008e7bd0`).
const OB01_DEMO5D_DIR_LIGHT_1_DIR: [f32; 3] = [-0.513, 0.814, -0.272283];
/// Observation Deck `ob01` demo `0x5d` (`0x005a13c0`) directional light 1 color (`0x008e7be0`).
const OB01_DEMO5D_DIR_LIGHT_1_COLOR: [f32; 3] = [1.25, 1.25, 1.25];
/// Observation Deck `ob01` demo `0x5d` (`0x005a13c0`) `FOGCOL` & `clearcolor` RGB (`0x008e7bf8`).
const OB01_DEMO5D_FOGCOL_RGB: [u8; 3] = [0x78, 0x78, 0x82];

/// Town East `cb*` (`0x0059eab0`, `event_progress == 3`) Martin St. alley anchor (`0x008e6e08..10`).
const CB_PROGRESS3_ANCHOR_MM: [f32; 3] = [1_750.0, -1_378.0, -38_222.0];

/// Partial dynamic fog & far-clip override emitted by stage `PreDraw` controllers (`SH2-393`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StageFogOverride {
    /// Override `fog_near` in PS2 mm (`DAT_00942c34`).
    pub fog_near_mm: Option<f32>,
    /// Override `fog_far` in PS2 mm (`DAT_00942c30`).
    pub fog_far_mm: Option<f32>,
    /// Override PS2 GS `fog_max` (`0..=255`, `_DAT_00942c38`; shader `fog_max = (255 - gs) / 255`).
    pub fog_max_gs: Option<f32>,
    /// Override PS2 GS `fog_min` (`0..=255`, `_DAT_00942c3c`; shader `fog_min = (255 - gs) / 255`).
    pub fog_min_gs: Option<f32>,
    /// Override camera far clip plane in PS2 mm (`DAT_00942958`).
    pub clip_far_mm: Option<f32>,
    /// Override `FOGCOL` RGB (`DAT_00942c20..22`).
    pub fog_color_rgb: Option<[u8; 3]>,
    /// Override 3D fog particle tint RGB (`fogSetColor` `0x00487510`, normalized `byte / 128.0`).
    pub particle_color_rgb: Option<[f32; 3]>,
}

/// Evaluates `sh2pc.exe` `FUN_0047c7a0` (`0x0047c7a0`, `sh2pc_00470000.c:9514-9554`):
/// Nighttime Town (`cb*` area `2` or `cc*` area `3`) camera-depth `fog_near` linear ramp.
///
/// Active only when `is_night` (`Flag 251`), `area_id == 2 || area_id == 3`, and `demo_id == 0`.
/// Clamps `player_view_z_mm` to `[2000.0, 6500.0]` and linearly maps it to `[3000.0, 6500.0]`.
#[inline]
#[must_use]
pub fn evaluate_night_town_cam_depth_fog_near(
    area_id: u32,
    is_night: bool,
    demo_id: u32,
    player_view_z_mm: f32,
) -> Option<f32> {
    if !is_night || demo_id != 0 || (area_id != 2 && area_id != 3) {
        return None;
    }
    let z = player_view_z_mm.clamp(NIGHT_TOWN_FOG_Z_MIN_MM, NIGHT_TOWN_FOG_Z_MAX_MM);
    let near = ((z - NIGHT_TOWN_FOG_Z_MIN_MM)
        * (NIGHT_TOWN_FOG_NEAR_MAX_MM - NIGHT_TOWN_FOG_NEAR_MIN_MM))
        / (NIGHT_TOWN_FOG_Z_MAX_MM - NIGHT_TOWN_FOG_Z_MIN_MM)
        + NIGHT_TOWN_FOG_NEAR_MIN_MM;
    Some(near)
}

/// Evaluates `sh2pc.exe` `0x005a13c0` (Observation Deck `ob01` intro cutscene `demo_id == 0x5d`).
#[must_use]
pub fn evaluate_ob01_cutscene_fog(
    demo_id: u32,
) -> Option<(StageFogOverride, [u8; 3], DynamicDirectionalLightOverride)> {
    if demo_id != 0x5d {
        return None;
    }
    let fog = StageFogOverride {
        fog_far_mm: Some(53_000.0),
        fog_near_mm: None,
        fog_max_gs: Some(100.0),
        fog_min_gs: Some(255.0),
        clip_far_mm: Some(53_000.0),
        fog_color_rgb: Some(OB01_DEMO5D_FOGCOL_RGB),
        particle_color_rgb: Some([1.0, 1.0, 1.0]), // `0x80 / 128.0` (`0x008e7bfc`)
    };
    let dir = DynamicDirectionalLightOverride {
        slot: 1,
        direction: OB01_DEMO5D_DIR_LIGHT_1_DIR,
        color: OB01_DEMO5D_DIR_LIGHT_1_COLOR,
        character_only: false,
    };
    Some((fog, OB01_DEMO5D_FOGCOL_RGB, dir))
}

/// Forest Trail `ca*` demo `0x5a` (`0x005a042a..0x005a0521`) directional light 1 direction (`0x008e7860`).
const CA_DEMO5A_DIR_LIGHT_1_DIR: [f32; 3] = [-0.46, 0.478, 0.748];
/// Forest Trail `ca*` demo `0x5a` (`0x005a042a..0x005a0521`) directional light 1 color (`0x008e7894`).
const CA_DEMO5A_DIR_LIGHT_1_COLOR: [f32; 3] = [1.85, 1.2, 0.95];
/// Forest Trail `ca*` demo `0x5a` (`0x005a042a..0x005a0521`) ambient RGB (`0x008e7884`).
pub const CA_DEMO5A_AMBIENT_RGB: [f32; 3] = [1.0, 0.9, 0.8];
/// Forest Trail `ca*` demo `0x5a` (`0x005a042a..0x005a0521`) `FOGCOL` & `clearcolor` RGB (`0x008e787c`).
pub const CA_DEMO5A_FOGCOL_RGB: [u8; 3] = [105, 93, 90];
/// Forest Trail `ca*` demo `0x5a` (`0x005a042a..0x005a0521`) `fogSetColor` particle RGB (`0x008e7880..82`).
const CA_DEMO5A_PARTICLE_RGB: [f32; 3] = [133.0 / 128.0, 117.0 / 128.0, 101.0 / 128.0];

/// Output of [`evaluate_ca_forest_fog`] (`sh2pc.exe` `0x005a03d0` / `0x005a02b0` / `0x005a042a`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaForestFogOutput {
    /// Dynamic fog & far-clip override.
    pub fog: StageFogOverride,
    /// Optional directional light 1 override.
    pub dir_light: Option<DynamicDirectionalLightOverride>,
    /// Optional ambient RGB override (`demo_id == 0x5a`).
    pub ambient_rgb: Option<[f32; 3]>,
    /// Optional `clearcolor` RGB override (`demo_id == 0x5a`).
    pub clear_color_rgb: Option<[u8; 3]>,
}

/// Evaluates `sh2pc.exe` `0x005a03d0` -> `FUN_005a02b0(dist, 2000.0)` and `demo_id == 0x5a`
/// (`0x005a042a..0x005a0521`) for Forest Trail / Cemetery (`ca*`).
#[must_use]
pub fn evaluate_ca_forest_fog(
    demo_id: u32,
    event_progress: i32,
    cam_pos_mm: [f32; 3],
) -> Option<CaForestFogOutput> {
    if demo_id == 3 || demo_id == 4 {
        return None;
    }
    if demo_id == 0x5a {
        let fog = StageFogOverride {
            fog_far_mm: Some(29_000.0),
            fog_near_mm: Some(3_800.0),
            clip_far_mm: Some(30_000.0),
            fog_color_rgb: Some(CA_DEMO5A_FOGCOL_RGB),
            particle_color_rgb: Some(CA_DEMO5A_PARTICLE_RGB),
            ..Default::default()
        };
        let dir = DynamicDirectionalLightOverride {
            slot: 1,
            direction: CA_DEMO5A_DIR_LIGHT_1_DIR,
            color: CA_DEMO5A_DIR_LIGHT_1_COLOR,
            character_only: false,
        };
        return Some(CaForestFogOutput {
            fog,
            dir_light: Some(dir),
            ambient_rgb: Some(CA_DEMO5A_AMBIENT_RGB),
            clear_color_rgb: Some(CA_DEMO5A_FOGCOL_RGB),
        });
    }
    let raw_param1 = if event_progress == 2 {
        (cam_pos_mm[0] * cam_pos_mm[0]
            + cam_pos_mm[1] * cam_pos_mm[1]
            + cam_pos_mm[2] * cam_pos_mm[2])
            .sqrt()
    } else {
        10_000.0
    };
    let clamped = raw_param1.min(10_000.0);
    // `u = (clamped - 10000.0) * 0.0001` in `[-1.0, 0.0]` (`FUN_005a02b0:162-170`)
    let u = (clamped - 10_000.0) * 0.0001;
    let fog_far = 5_500.0 - (17_635.0 - 5_500.0) * u;
    let fog_near = 3_000.0 - (10_000.0 - 3_000.0) * u;
    let fog_max = 20.0 - (21.0 - 20.0) * u;
    let fog_min = 235.0 - (234.0 - 235.0) * u;
    let clip_far = (7_500.0 - (18_000.0 - 7_500.0) * u) + 2_000.0;
    let fog = StageFogOverride {
        fog_far_mm: Some(fog_far),
        fog_near_mm: Some(fog_near),
        fog_max_gs: Some(fog_max),
        fog_min_gs: Some(fog_min),
        clip_far_mm: Some(clip_far),
        ..Default::default()
    };
    let dir = DynamicDirectionalLightOverride {
        slot: 1,
        direction: CA_FOREST_DIR_LIGHT_1_DIR,
        color: CA_FOREST_DIR_LIGHT_1_COLOR,
        character_only: false,
    };
    Some(CaForestFogOutput {
        fog,
        dir_light: Some(dir),
        ambient_rgb: None,
        clear_color_rgb: None,
    })
}

/// Evaluates `sh2pc.exe` `0x0059eab0` (Town East `cb*` dynamic fog controller).
#[must_use]
pub fn evaluate_cb_town_east_fog(
    is_night: bool,
    demo_id: u32,
    demo_frame: f32,
    event_progress: i32,
    cam_pos_mm: [f32; 3],
) -> Option<StageFogOverride> {
    if demo_id == 5 {
        // `0x0059ec29..0x0059ec84`: linear ramp over `0..=115` frames
        let t = demo_frame.clamp(0.0, 115.0);
        return Some(StageFogOverride {
            fog_far_mm: Some(5_500.0 + t * (1_400.0 / 115.0)),
            fog_near_mm: Some(3_000.0 + t * (500.0 / 115.0)),
            ..Default::default()
        });
    }
    if (6..=8).contains(&demo_id) && cam_pos_mm[2] >= 50_000.0 && cam_pos_mm[0] <= 48_000.0 {
        return Some(StageFogOverride {
            fog_far_mm: Some(6_500.0),
            fog_near_mm: Some(6_000.0),
            clip_far_mm: Some(12_000.0),
            ..Default::default()
        });
    }
    if event_progress == 3 {
        let dx = cam_pos_mm[0] - CB_PROGRESS3_ANCHOR_MM[0];
        let dy = cam_pos_mm[1] - CB_PROGRESS3_ANCHOR_MM[1];
        let dz = cam_pos_mm[2] - CB_PROGRESS3_ANCHOR_MM[2];
        let dist = (dx * dx + dy * dy + dz * dz).sqrt().min(3_500.0);
        return Some(StageFogOverride {
            fog_far_mm: Some(6_900.0 - dist * 0.4),
            fog_near_mm: Some(3_500.0 - dist * (1.0 / 7.0)),
            clip_far_mm: Some(8_100.0),
            ..Default::default()
        });
    }
    if !is_night {
        return Some(StageFogOverride {
            fog_far_mm: Some(5_500.0),
            fog_near_mm: Some(3_000.0),
            clip_far_mm: Some(7_500.0),
            ..Default::default()
        });
    }
    None
}

/// Evaluates `sh2pc.exe` `0x0057e760` (Toluca Lake `cd*` dynamic fog controller).
#[must_use]
pub fn evaluate_cd_toluca_lake_fog(demo_id: u32, demo_frame: f32) -> Option<StageFogOverride> {
    match demo_id {
        0x4d => {
            if demo_frame <= 1_350.0 {
                Some(StageFogOverride {
                    fog_far_mm: Some(20_000.0),
                    clip_far_mm: Some(20_000.0),
                    ..Default::default()
                })
            } else {
                Some(StageFogOverride {
                    fog_far_mm: Some(30_000.0),
                    clip_far_mm: Some(35_000.0),
                    ..Default::default()
                })
            }
        }
        0x4c => None,
        0 => Some(StageFogOverride {
            fog_far_mm: Some(5_500.0),
            clip_far_mm: Some(7_500.0),
            ..Default::default()
        }),
        0x61 => Some(StageFogOverride {
            fog_far_mm: Some(50_000.0),
            fog_near_mm: Some(5_000.0),
            clip_far_mm: Some(50_000.0),
            ..Default::default()
        }),
        _ => None,
    }
}

//! Verbatim retail `DrawEnvData +0x05` (`fake_spot_lights`), `BgIsOut` (`0x001b0cd0`),
//! per-frame character spotlight context, and 1:1 `sh2gfw_set_CommonCharacterLight` (`0x00130d20`)
//! character pool population shared by gameplay and cutscenes (`SH2-439`).

use glam::Vec3;
use sh2_core::lighting::DrawEnvData;

use super::super::jms_spot::{BASE_REFLECTION_HIGHLIGHT_RGB, CHARACTER_DAYTIME_REFLECTION_SCALE};
use super::CharacterLightPool;

/// Verbatim 64-byte `DrawEnvData +0x05` (`fake_spot_lights`) record extracted 1:1 from retail
/// `sh2pc.exe` (`0x007f41d0..0x008037e0`, `FUN_00508e40:6064-6086`) and `SLUS_202.28`
/// `sh2gfw_set_CommonCharacterLight` (`0x00130d20:1096-1114`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawEnvFakeSpot {
    /// Linear RGB color (`+0x00..+0x0b`).
    pub color: [f32; 3],
    /// Outer cone spread cosine (`+0x10`, passed with `spread_inner = 1.0` to `LightSetFakeSpot`).
    pub spread_outer: f32,
    /// Near attenuation distance in PS2 mm (`+0x18`).
    pub near_mm: f32,
    /// Far attenuation distance in PS2 mm (`+0x1c`).
    pub far_mm: f32,
    /// World-space position in PS2 mm (`+0x20..+0x2b`).
    pub position: [f32; 3],
    /// World-space spotlight axis direction (`+0x30..+0x3b`, normalized by `SetupDrawEnvData`).
    pub direction: [f32; 3],
}

/// Retail `ER_DrawEnvData` (`stage=6`, rooms `er01`, `er05`, wildcard) fake spotlight (`+0xe0`).
const ER_FAKE_SPOTS: [DrawEnvFakeSpot; 1] = [DrawEnvFakeSpot {
    color: [2.0, 2.0, 2.0],
    spread_outer: 0.9880,
    near_mm: 3200.0,
    far_mm: 6600.0,
    position: [-21300.0, 0.0, 21000.0],
    direction: [1.0, 0.0, 0.0],
}];

/// Retail `RR_DrawEnvData` (`stage=12`, room `rr41`) fake spotlight (`+0xb0`).
const RR41_FAKE_SPOTS: [DrawEnvFakeSpot; 1] = [DrawEnvFakeSpot {
    color: [1.4, 1.4, 1.4],
    spread_outer: 0.8660,
    near_mm: 1500.0,
    far_mm: 5000.0,
    position: [-60000.0, -1180.0, 57050.0],
    direction: [0.0, 1180.0, 3320.0012],
}];

/// Retail `RR_DrawEnvData` (`stage=12`, room `rr71`) fake spotlights (`+0xb0`, `+0xf0`).
const RR71_FAKE_SPOTS: [DrawEnvFakeSpot; 2] = [
    DrawEnvFakeSpot {
        color: [1.4, 1.4, 1.4],
        spread_outer: 0.9660,
        near_mm: 2500.0,
        far_mm: 3500.0,
        position: [20600.0, -1220.0, -62540.0],
        direction: [0.0, 587.5, 2145.0012],
    },
    DrawEnvFakeSpot {
        color: [1.4, 1.4, 1.4],
        spread_outer: 0.9063,
        near_mm: 2000.0,
        far_mm: 2750.0,
        position: [19400.0, -1150.0, -62420.0],
        direction: [0.0, 685.0, 2025.0],
    },
];

/// Retail `RU_DrawEnvData` (`stage=13`, room `ru37`) fake spotlight (`+0xe0`).
const RU37_FAKE_SPOTS: [DrawEnvFakeSpot; 1] = [DrawEnvFakeSpot {
    color: [2.0, 2.0, 2.0],
    spread_outer: 0.9300,
    near_mm: 19000.0,
    far_mm: 21500.0,
    position: [-18270.0, 19000.0, 59200.0],
    direction: [0.0, -20000.0, 0.0],
}];

/// Retail `RU_DrawEnvData` (`stage=13`, room `ru53`) fake spotlights (`+0xb0`, `+0xf0`).
const RU53_FAKE_SPOTS: [DrawEnvFakeSpot; 2] = [
    DrawEnvFakeSpot {
        color: [1.0, 1.0, 1.0],
        spread_outer: 0.9660,
        near_mm: 2500.0,
        far_mm: 3500.0,
        position: [20600.0, -1220.0, -62540.0],
        direction: [0.0, 587.5, 2145.0012],
    },
    DrawEnvFakeSpot {
        color: [1.0, 1.0, 1.0],
        spread_outer: 0.9063,
        near_mm: 2000.0,
        far_mm: 2750.0,
        position: [19400.0, -1150.0, -62420.0],
        direction: [0.0, 685.0, 2025.0],
    },
];

/// Returns the verbatim retail `DrawEnvData +0x05` (`Get_NowFakeSpotNum` `0x00250e80`) fake
/// spotlight entries for `env`, gated on `((env.flags >> 8) & 0xff) as i8 > 0`.
#[must_use]
pub fn draw_env_fake_spots(env: &DrawEnvData) -> &'static [DrawEnvFakeSpot] {
    let fspot_count = ((env.flags >> 8) & 0xff) as i8;
    if fspot_count <= 0 {
        return &[];
    }
    match (env.stage_id, env.room_no) {
        (6, 1 | 5) | (0xffff, 0xffff) => &ER_FAKE_SPOTS,
        (12, 41) => &RR41_FAKE_SPOTS,
        (12, 71) => &RR71_FAKE_SPOTS,
        (13, 37) => &RU37_FAKE_SPOTS,
        (13, 53) => &RU53_FAKE_SPOTS,
        _ => &[],
    }
}

/// Exact `SLUS_202.28` `BgIsOut` (`0x001b0cd0`, `Event/stg_name.c:1042-1056`) & retail `sh2pc.exe`
/// `FUN_004948d0` (`0x004948d0:2426-2436`): returns `true` only for outdoor stages `1..=4`
/// (`CA`, `CB`, `CC`, `CD`) and retail Born From a Wish outdoor town `0x11` (17).
#[must_use]
#[inline]
pub const fn is_bg_is_out(stage_id: u16) -> bool {
    (stage_id >= 1 && stage_id <= 4) || stage_id == 0x11
}

/// Per-frame spotlight snapshot carried on [`CharacterLightPool`] so `skeletal_pass` can apply
/// 1:1 `sh2gfw_set_JmsLIGHT` (`0x00130050`) vs `sh2gfw_set_OtherLIGHT` (`0x00130710`) per actor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CharacterSpotSnapshot {
    /// World-space spotlight origin in PS2 mm.
    pub position: Vec3,
    /// Unit world-space spotlight direction.
    pub direction: Vec3,
    /// Raw unattenuated spotlight RGB color (e.g. `DrawEnvData.flashlight_color * spot_gain`
    /// = `[7.0, 7.0, 7.0]`, NOT the `0.15x` BG-scaled `evaluate_ps2_flashlight_rgb`).
    pub color: Vec3,
    /// Inner spotlight cone cosine (`PS2_FLASHLIGHT_INNER_COS` = `1.0`).
    pub inner_cos: f32,
    /// Outer spotlight cone cosine.
    pub outer_cos: f32,
    /// Linear attenuation near distance in PS2 mm.
    pub near_mm: f32,
    /// Linear attenuation far distance in PS2 mm.
    pub far_mm: f32,
}

/// Per-frame character lighting context stored inside [`CharacterLightPool`] for 1:1
/// `sh2gfw_set_JmsLIGHT` (`0x00130050`), `sh2gfw_set_OtherLIGHT` (`0x00130710`), and
/// `Reverse_Light` (`0x0012ff30`) evaluation inside `skeletal_pass`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CharacterLightFrameContext {
    /// `true` when `sh2gfw_set_CommonCharacterLight` populated this pool with full per-actor
    /// context (distinguishes live frames from synthetic unit-test pools).
    pub active: bool,
    /// James's pocket flashlight in raw unattenuated `DrawEnvData.flashlight_color * spot_gain`
    /// units (`sh2gde_getspotKTParams` `0x00175c00`), present when flashlight is ON.
    pub james_flashlight: Option<CharacterSpotSnapshot>,
    /// Active BG fake spotlight (`sh2gde_CheckSpot_JmsOrBG() == 0`, e.g. `ap30`, `ru05`, `ru09`).
    pub bg_spot: Option<CharacterSpotSnapshot>,
    /// Active `.dds` cutscene spotlight (`sh2gfw_Check_DemoSpotLight() != 0`).
    pub demo_spot: Option<CharacterSpotSnapshot>,
    /// Whether James currently owns the flashlight (`(_item >> 15 & 1) != 0`; controls `0x516`
    /// Wood Side Rm 205 mannequin dress fixed light in `0x001303b0` / `0x00130710`).
    pub has_flashlight: bool,
    /// `true` during Born From a Wish so Maria (`0x10e` / `0x12e`) is treated as the flashlight
    /// carrier per retail `sh2pc.exe` `FUN_00508d50` (`0x00508d50:5854,5865`).
    pub is_bfw_maria: bool,
    /// `RoomNameJms()` ID for `Reverse_Light` (`0x0012ff30`: `0x24` mirrors Z, else mirrors X).
    pub room_name_id: u16,
    /// `true` when `day && BgIsOut()` (`0x00130d20:1012-1016`).
    pub is_day_outdoor: bool,
    /// Signed `DrawEnvData +0x05` (`Check_NowSpotFakeOrJms` `0x00250ea0`): when `< 0`, James's
    /// pocket spotlight is suppressed on non-James characters in `sh2gfw_set_OtherLIGHT`.
    pub fake_spot_num: i8,
}

/// Populates `pool` slots `1..=11` identically to `SLUS_202.28` `sh2gfw_set_CommonCharacterLight`
/// (`0x00130d20:982-1125`) and `sh2pc.exe` `FUN_00508e40` (`0x00508e40:5904-6096`):
///
/// - **Slots 2 & 3 (Parallels, bypassing `para_num` BG zeroing via `Get_NowPallarelCol` `0x00251000`):**
///   - `para_num == 0` or `para_num == 1`: Slot 2 = `(dir[1], raw_col[1])`, Slot 3 = `(dir[2], raw_col[2])`.
///   - `para_num >= 2`: Slot 2 = `(dir[1], raw_col[1])`, Slot 3 = `(dir[2], raw_col[0])`.
/// - **Slot 1 (`dir[0]` / `0x2ad880`):** ONLY when `!is_night && is_bg_is_out(stage_id)` (`0x00130d20:1012-1016`).
/// - **Slot 4 (Reflection):** `dir[2]` (`0x2ad8a0`) at `0.5` Day / `1.0` Night (`0x00130d20:1020-1057`).
/// - **`.dds` `DemoLightKind::Directional` overrides** (`sh2gfw_Get_ParallelDemoLight` `0x00130d20:1062-1066`):
///   applied to Slots 2 & 3 **BEFORE** `fake_point_lights` (`+0x06`) and `fake_spot_lights` (`+0x05`).
/// - **Slots 5..11 (Point lights):** `DrawEnvData` point lights (`+0x07`, up to 5) followed by
///   `.dds` `DemoLightKind::Point` (up to 3, clamped to `< 12`).
/// - **`fake_point_lights` (`+0x06`) & `fake_spot_lights` (`+0x05`):** overwrite Slots `2..=3`
///   (`iVar3 = 2` at `0x00130d20:1084-1105`) **AFTER** `.dds` directional overrides.
pub fn populate_common_character_lights(
    pool: &mut CharacterLightPool,
    env: Option<&DrawEnvData>,
    is_night: bool,
    fallback_refl_dir: Vec3,
    demo_parallels: &[(usize, Vec3, Vec3)],
    demo_points: &[(Vec3, Vec3, f32, f32)],
) {
    pool.delete_all();
    let refl_scale = if is_night {
        1.0
    } else {
        CHARACTER_DAYTIME_REFLECTION_SCALE
    };
    let refl_color = Vec3::from_array(BASE_REFLECTION_HIGHLIGHT_RGB) * refl_scale;

    if let Some(env) = env {
        let d0 = Vec3::from_array(env.directional_lights[0].direction).normalize_or(Vec3::Z);
        let d1 = Vec3::from_array(env.directional_lights[1].direction).normalize_or(Vec3::Z);
        let d2 = Vec3::from_array(env.directional_lights[2].direction).normalize_or(Vec3::Z);
        let c0 = Vec3::from_array(env.directional_lights[0].color);
        let c1 = Vec3::from_array(env.directional_lights[1].color);
        let c2 = Vec3::from_array(env.directional_lights[2].color);

        // `sh2gfw_set_CommonCharacterLight` (`0x00130d20:994-1052`, `Get_NowPallarelCol` `0x00251000`):
        // characters bypass `SetupDrawEnvData` `para_num` BG zeroing.
        if env.para_num == 2 {
            pool.set_parallel(2, d1, c1);
            pool.set_parallel(3, d2, c0);
        } else {
            // `para_num == 0` or `para_num == 1` (both read unzeroed `c1` and `c2`)
            pool.set_parallel(2, d1, c1);
            pool.set_parallel(3, d2, c2);
        }

        // `dir[0]` (`0x2ad880` / `0x2ad8b0`) is ONLY set on characters when `day && BgIsOut()`
        // (`SLUS_202.28` `0x00130d20:1012-1016`, `sh2pc.exe` `FUN_00508e40:5944-5950`).
        if !is_night && is_bg_is_out(env.stage_id) {
            pool.set_parallel(1, d0, c0);
        }

        // Reflection highlight seeded from `dir[2]` (`0x2ad8a0`) at `0.5` Day / `1.0` Night
        // (`SLUS_202.28` `0x00130d20:1020-1057`, `sh2pc.exe` `FUN_00508e40:5953-5995`).
        pool.set_reflection(4, d2, refl_color);
    } else {
        pool.set_reflection(4, fallback_refl_dir, refl_color);
    }

    // `.dds` `DemoLightKind::Directional` overrides Slots 2..=3 BEFORE `fake_point`/`fake_spot`
    // (`SLUS_202.28` `0x00130d20:1062-1066`: `sh2gfw_Get_ParallelDemoLight(iVar1 - 1, ...)`).
    for &(slot_idx, dir, col) in demo_parallels {
        if slot_idx < 2 {
            pool.set_parallel(2 + slot_idx, dir, col);
        }
    }

    // Slots 5..11: room `DrawEnvData` point lights (`+0x07`, up to 5) + `.dds` demo point lights.
    let mut next_extra_slot = 5usize;
    if let Some(env) = env {
        for pt in env.active_point_lights() {
            if next_extra_slot >= 12 {
                break;
            }
            let col = Vec3::from_array(pt.color);
            if col.max_element() > 1e-4 && pt.far_dist > 0.0 && pt.far_dist >= pt.near_dist {
                pool.set_point(
                    next_extra_slot,
                    Vec3::from_array(pt.position),
                    col,
                    pt.near_dist,
                    pt.far_dist,
                );
                next_extra_slot += 1;
            }
        }
    }
    for &(pos, col, near_mm, far_mm) in demo_points {
        if next_extra_slot >= 12 {
            break;
        }
        if col.max_element() > 1e-4 && far_mm > 0.0 && far_mm >= near_mm {
            pool.set_point(next_extra_slot, pos, col, near_mm, far_mm);
            next_extra_slot += 1;
        }
    }

    // `DrawEnvData +0x06` (`fake_point_lights`) and `+0x05` (`fake_spot_lights`) write into
    // Slots `2..=3` (`iVar3 = 2` at `0x00130d20:1084-1112`), taking precedence over `.dds`
    // directional overrides when present.
    if let Some(env) = env {
        let mut fake_slot = 2usize;
        for fpt in env.active_fake_point_lights() {
            if fake_slot >= 4 {
                break;
            }
            let col = Vec3::from_array(fpt.color);
            if col.max_element() > 1e-4 && fpt.far_dist > 0.0 && fpt.far_dist >= fpt.near_dist {
                pool.set_fake_point(
                    fake_slot,
                    Vec3::from_array(fpt.position),
                    col,
                    fpt.near_dist,
                    fpt.far_dist,
                );
                fake_slot += 1;
            }
        }
        for fsp in draw_env_fake_spots(env) {
            if fake_slot >= 4 {
                break;
            }
            let col = Vec3::from_array(fsp.color);
            if col.max_element() > 1e-4 && fsp.far_mm > 0.0 && fsp.far_mm >= fsp.near_mm {
                pool.set_fake_spot(
                    fake_slot,
                    Vec3::from_array(fsp.position),
                    Vec3::from_array(fsp.direction),
                    col,
                    fsp.near_mm,
                    fsp.far_mm,
                    1.0,
                    fsp.spread_outer,
                );
                fake_slot += 1;
            }
        }
    }
}

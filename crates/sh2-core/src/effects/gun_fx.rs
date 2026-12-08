//! GunFire 12-vane radial muzzle flash & GunSmoke expanding billboard VFX (`SH2-268`).
//!
//! Ported 1:1 from `Effect/ef_stage.c` (`SLUS_202.28` `0x0013e140..0x0013f8c0`) and
//! `Effect/ef_common.c` (`0x0013c120..0x0013c354`, `0x0013da70`).
//!
//! ## Prototype (`SLUS_202.28`) vs Retail PC (`sh2pc.exe`) Notes
//! - **GunFire** (`SLUS_202.28` `InitEffectObjectGunFire` `0x0013e140`): 12 radial vanes (`0xc`),
//!   1 frame (`0.025 s`, `0x3ccccccd`), uniform vertex alpha `0x26`, UV cell `(2, 6)` in the 8x8
//!   `data/pic/effect/playable0.tbn2` atlas (`EFCTSetAlphaEnvironment` `0x0013d710`, `ALPHA_1 = 0x48`
//!   additive). Retail `sh2pc.exe` (`FUN_004f3c20` `0x004f3c20`) reduced this to 6 vanes × 3 frames
//!   (`0.075 s`), zeroed tip vertex alpha, and scaled per frame by `0.5` (`FUN_004f3820`).
//! - **GunSmoke** (`SLUS_202.28` `InitEffectObjectGunSmoke` `0x0013e2c0`, `sh2pc.exe` `0x004f38c0`):
//!   3 layers (`GetStageEffectLayerNum(5) = 3` at `sh2pc.exe` `0x004f3730`), 8 frames × `0.1 s`
//!   (`0.8 s` total), expanding by `(dt / 0.8) * 130.0` mm (`SetGunSmokeObjectPos` `0x0013f370`),
//!   random roll in `[-180°, +180°]`, random tile among 3 cells `(2,7), (3,6), (3,7)`, and
//!   piecewise `EFCTDecreaseAlpha` (`0x0013f8c0`) decay.

use glam::{Mat3, Vec3};
use std::f32::consts::{PI, TAU};

use super::FxRng;

/// Number of radial muzzle-flash vanes in `SLUS_202.28` `InitEffectObjectGunFire` (`0x0013e140`, `0xc`).
///
/// Retail `sh2pc.exe` (`0x004f3c20`) uses 6 vanes across 3 frames.
pub const GUN_FIRE_VANE_COUNT: usize = 12;

/// GunFire frame duration in seconds (`SLUS_202.28` `0x0013e140`: `InitEffectAnimData(0x3ccccccd, 1, 0)`).
pub const GUN_FIRE_FRAME_DURATION_S: f32 = f32::from_bits(0x3ccc_cccd); // 0.025 s

/// GunFire angular jitter range in degrees (`SLUS_202.28` `0x0013e140`: `GetSpriteRotAngle(0x40c90fdb, 0xc, i, 0x1e)`).
pub const GUN_FIRE_JITTER_DEG: i32 = 30;

/// GunFire UV rect `[u_min, v_base, u_max, v_tip]` (`SLUS_202.28` `SetGunFireSTValue` `0x0013f5f0`
/// / `FUN_0013f680` `0x0013f680`): `v0=(0.25, 0.875)`, `v1=(0.375, 0.875)`, `v2=(0.25, 0.75)`,
/// `v3=(0.375, 0.75)` in the 8x8 `data/pic/effect/playable0.tbn2` atlas.
pub const GUN_FIRE_UV_RECT: [f32; 4] = [
    f32::from_bits(0x3e80_0000), // 0.25
    f32::from_bits(0x3f60_0000), // 0.875 (muzzle base)
    f32::from_bits(0x3ec0_0000), // 0.375
    f32::from_bits(0x3f40_0000), // 0.75  (muzzle tip)
];

/// Indoor GunFire RGBA in PS2 0..128 GS scale (`SLUS_202.28` `GetGunFireColor` `0x0013e8e0`).
pub const GUN_FIRE_COLOR_INDOOR_GS: [u8; 4] = [0x24, 0x20, 0x20, 0x26];

/// Outdoor / bright GunFire RGBA in PS2 0..128 GS scale (`SLUS_202.28` `GetGunFireColor` `0x0013e8e0`).
pub const GUN_FIRE_COLOR_OUTDOOR_GS: [u8; 4] = [0x28, 0x28, 0x28, 0x26];

/// GunSmoke single-frame duration in seconds (`SLUS_202.28` `0x0013e2c0`: `InitEffectAnimData(0x3dcccccd, 8, 0)`).
pub const GUN_SMOKE_FRAME_DURATION_S: f32 = f32::from_bits(0x3dcc_cccd); // 0.1 s

/// GunSmoke animation frame count (`SLUS_202.28` `0x0013e2c0`: `8` frames -> `0.8 s` total).
pub const GUN_SMOKE_FRAME_COUNT: u32 = 8;

/// GunSmoke total lifetime in seconds (`8 * 0.1 = 0.8 s`, `SetGunSmokeObjectPos` `0x0013f370`).
pub const GUN_SMOKE_LIFETIME_S: f32 = 0.8;

/// Number of GunSmoke layers spawned per shot (`sh2pc.exe` `GetStageEffectLayerNum(5)` `0x004f3730`).
pub const GUN_SMOKE_LAYER_COUNT: usize = 3;

/// GunSmoke expansion numerator in PS2 world mm over `0.8 s` (`SLUS_202.28` `SetGunSmokeObjectPos`
/// `0x0013f370`: `(dt / 0.8) * 130.0`, i.e., `162.5 mm/s`).
pub const GUN_SMOKE_EXPAND_PER_LIFETIME_MM: f32 = 130.0;

/// Indoor GunSmoke RGBA in PS2 0..128 GS scale (`SLUS_202.28` `GetGunSmokeColor` `0x0013e960`).
pub const GUN_SMOKE_COLOR_INDOOR_GS: [u8; 4] = [0x1a, 0x1a, 0x1f, 0x60];

/// Outdoor / bright GunSmoke RGBA in PS2 0..128 GS scale (`SLUS_202.28` `GetGunSmokeColor` `0x0013e960`).
pub const GUN_SMOKE_COLOR_OUTDOOR_GS: [u8; 4] = [0x2a, 0x2a, 0x2a, 0x60];

/// Three 8x8 atlas UV rects `[u_min, v_min, u_max, v_max]` for `SetGunSmokeSTValue`
/// (`SLUS_202.28` `0x0013f6a0`, `sh2pc.exe` `0x004f3660`, step `0.125`):
/// - Variant 0: `(col=2, row=7)` -> `[0.25, 0.875, 0.375, 1.0]`
/// - Variant 1: `(col=3, row=6)` -> `[0.375, 0.75, 0.5, 0.875]`
/// - Variant 2: `(col=3, row=7)` -> `[0.375, 0.875, 0.5, 1.0]`
pub const GUN_SMOKE_UV_TILES: [[f32; 4]; 3] = [
    [0.25, 0.875, 0.375, 1.0],
    [0.375, 0.75, 0.5, 0.875],
    [0.375, 0.875, 0.5, 1.0],
];

/// Degrees-to-radians constant from `SLUS_202.28` (`0.017453292` = `PI / 180.0`).
pub const EFCT_DEG_TO_RAD: f32 = PI / 180.0;

/// Weapon kind for `GetGunFireObjectSize` (`0x0013e490`) & `GetGunSmokeObjectSize` (`0x0013e830`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum GunFxWeaponKind {
    /// Handgun (`param_1 == 1`).
    Handgun = 1,
    /// Shotgun (`param_1 == 2`).
    Shotgun = 2,
    /// Hunting Rifle (`param_1 == 3`).
    Rifle = 3,
}

/// Returns `(width_mm, height_mm, length_mm)` for GunFire (`SLUS_202.28` `GetGunFireObjectSize`
/// `0x0013e490`, `sh2pc.exe` `0x004f3c20`).
#[must_use]
pub const fn gun_fire_object_size(weapon: GunFxWeaponKind) -> (f32, f32, f32) {
    match weapon {
        // 0x42c00000 = 96.0, 0x42c00000 = 96.0, 0x43100000 = 144.0
        GunFxWeaponKind::Handgun => (
            f32::from_bits(0x42c0_0000),
            f32::from_bits(0x42c0_0000),
            f32::from_bits(0x4310_0000),
        ),
        // 0x43900000 = 288.0, 0x43900000 = 288.0, 0x42c00000 = 96.0
        GunFxWeaponKind::Shotgun => (
            f32::from_bits(0x4390_0000),
            f32::from_bits(0x4390_0000),
            f32::from_bits(0x42c0_0000),
        ),
        // 0x42900000 = 72.0, 0x42900000 = 72.0, 0x43340000 = 180.0
        GunFxWeaponKind::Rifle => (
            f32::from_bits(0x4290_0000),
            f32::from_bits(0x4290_0000),
            f32::from_bits(0x4334_0000),
        ),
    }
}

/// Returns `(width_mm, height_mm)` for GunSmoke (`SLUS_202.28` `GetGunSmokeObjectSize` `0x0013e830`,
/// `sh2pc.exe` `0x004f38c0`).
#[must_use]
pub const fn gun_smoke_object_size(weapon: GunFxWeaponKind) -> (f32, f32) {
    match weapon {
        // 0x43020000 = 130.0
        GunFxWeaponKind::Handgun => (f32::from_bits(0x4302_0000), f32::from_bits(0x4302_0000)),
        // 0x43340000 = 180.0
        GunFxWeaponKind::Shotgun => (f32::from_bits(0x4334_0000), f32::from_bits(0x4334_0000)),
        // 0x43200000 = 160.0
        GunFxWeaponKind::Rifle => (f32::from_bits(0x4320_0000), f32::from_bits(0x4320_0000)),
    }
}

/// Returns GunFire RGBA in PS2 0..128 GS scale (`SLUS_202.28` `GetGunFireColor` `0x0013e8e0`).
///
/// Uses `(0x24, 0x20, 0x20, 0x26)` indoors (`!is_outdoor && !force_bright`), otherwise
/// `(0x28, 0x28, 0x28, 0x26)`.
#[must_use]
pub const fn gun_fire_color(is_outdoor: bool, force_bright: bool) -> [u8; 4] {
    if !is_outdoor && !force_bright {
        GUN_FIRE_COLOR_INDOOR_GS
    } else {
        GUN_FIRE_COLOR_OUTDOOR_GS
    }
}

/// Returns GunSmoke RGBA in PS2 0..128 GS scale (`SLUS_202.28` `GetGunSmokeColor` `0x0013e960`).
///
/// Uses `(0x1a, 0x1a, 0x1f, 0x60)` indoors (`!is_outdoor && !force_bright`), otherwise
/// `(0x2a, 0x2a, 0x2a, 0x60)`.
#[must_use]
pub const fn gun_smoke_color(is_outdoor: bool, force_bright: bool) -> [u8; 4] {
    if !is_outdoor && !force_bright {
        GUN_SMOKE_COLOR_INDOOR_GS
    } else {
        GUN_SMOKE_COLOR_OUTDOOR_GS
    }
}

/// Computes `GetSpriteRotAngle(full_angle, count, index, jitter_deg)` (`SLUS_202.28` `0x0013da70`).
///
/// Formula: `index * (full_angle / count) + ((rand % (jitter_deg + 1)) - (jitter_deg >> 1)) * (PI / 180)`.
#[must_use]
pub fn sprite_rot_angle(
    full_angle_rad: f32,
    count: usize,
    index: usize,
    jitter_deg: i32,
    rng: &mut FxRng,
) -> f32 {
    let base = (index as f32) * (full_angle_rad / (count.max(1) as f32));
    let span = (jitter_deg.max(0) + 1) as u32;
    let rand_deg = (rng.next_u32() % span) as i32 - (jitter_deg >> 1);
    base + (rand_deg as f32) * EFCT_DEG_TO_RAD
}

/// Returns the piecewise alpha decay rate (PS2 GS alpha units/sec) from `EFCTDecreaseAlpha`
/// (`SLUS_202.28` `0x0013f8c0`, `ef_stage.c` lines 916–934):
/// - `alpha == 0`: `0.0`
/// - `1..=9` (`< 10`): `30.0`
/// - `10..=31` (`< 0x20`): `60.0`
/// - `32..=47` (`< 0x30`): `120.0`
/// - `>= 48`: `150.0`
#[must_use]
pub const fn efct_decrease_alpha_rate(alpha_gs: u8) -> f32 {
    if alpha_gs == 0 {
        0.0
    } else if alpha_gs < 10 {
        30.0
    } else if alpha_gs < 0x20 {
        60.0
    } else if alpha_gs < 0x30 {
        120.0
    } else {
        150.0
    }
}

/// Applies one frame of `EFCTDecreaseAlpha` (`SLUS_202.28` `0x0013f8c0`) to `alpha_gs` (0..128 scale),
/// returning the updated alpha saturated at `0`.
///
/// Mirrors PS2 `fptosi(dt * rate)` integer truncation while clamping at zero to prevent underflow.
#[must_use]
pub fn efct_decrease_alpha_step(alpha_gs: u8, dt: f32) -> u8 {
    let rate = efct_decrease_alpha_rate(alpha_gs);
    if rate <= 0.0 || dt <= 0.0 {
        return alpha_gs;
    }
    let dec = (dt * rate).trunc().max(0.0) as u32;
    alpha_gs.saturating_sub(dec.min(u32::from(u8::MAX)) as u8)
}

/// Computes `vwVectorToAngle` `(pitch_x, yaw_y)` from a muzzle forward direction vector
/// (`GunFireLocalRotV` `0x0013e730`, aligning local `+Z` to `dir`).
#[must_use]
pub fn gun_fire_dir_angles(dir: Vec3) -> (f32, f32) {
    let d = dir.normalize_or(Vec3::Z);
    let horiz = (d.x * d.x + d.z * d.z).sqrt();
    let pitch_x = (-d.y).atan2(horiz);
    let yaw_y = d.x.atan2(d.z);
    (pitch_x, yaw_y)
}

/// Builds the 3x3 vane orientation matrix for `GunFireLocalRotV` (`SLUS_202.28` `0x0013e730`):
/// `RotY(yaw_y) * RotX(pitch_x) * RotZ(roll_z)` (applied in PS2 order Z, then X, then Y).
#[must_use]
pub fn gun_fire_vane_matrix(roll_z: f32, pitch_x: f32, yaw_y: f32) -> Mat3 {
    Mat3::from_rotation_y(yaw_y) * Mat3::from_rotation_x(pitch_x) * Mat3::from_rotation_z(roll_z)
}

/// One radial muzzle-flash vane (`FUN_0013e710` `0x0013e710` + `GunFireLocalRotV` `0x0013e730`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GunFireVane {
    /// Local roll angle around muzzle `+Z` axis in radians (`GetSpriteRotAngle` `0x0013da70`).
    pub roll_z_rad: f32,
    /// Four local-space rotated vertices `[v0, v1, v2, v3]` relative to `origin_mm`:
    /// `v0=(-w/2, 0, 0)`, `v1=(+w/2, 0, 0)`, `v2=(-w/2, +h/2, len)`, `v3=(+w/2, +h/2, len)`.
    pub local_verts: [Vec3; 4],
}

/// Active 12-vane GunFire muzzle flash instance (`Effect/ef_stage.c` `0x0013e140`, `0x0013ec60`).
#[derive(Debug, Clone)]
pub struct GunFireEffect {
    /// World-space muzzle origin in PS2 mm.
    pub origin_mm: Vec3,
    /// Unit muzzle forward direction.
    pub direction: Vec3,
    /// Weapon class determining `(width, height, length)` via `GetGunFireObjectSize`.
    pub weapon: GunFxWeaponKind,
    /// Vane width in PS2 mm.
    pub width_mm: f32,
    /// Vane height in PS2 mm.
    pub height_mm: f32,
    /// Vane forward length in PS2 mm.
    pub length_mm: f32,
    /// Vertex RGBA in PS2 0..128 GS scale (`GetGunFireColor` `0x0013e8e0`).
    pub rgba_gs: [u8; 4],
    /// Elapsed time in seconds.
    pub age_s: f32,
    /// Total lifetime in seconds (`0.025 s` in `SLUS_202.28`).
    pub lifetime_s: f32,
    /// 12 radial vanes (`GUN_FIRE_VANE_COUNT`).
    pub vanes: [GunFireVane; GUN_FIRE_VANE_COUNT],
}

/// Active expanding GunSmoke billboard instance (`Effect/ef_stage.c` `0x0013e2c0`, `0x0013ed10`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GunSmokeEffect {
    /// World-space position in PS2 mm.
    pub pos_mm: Vec3,
    /// Per-axis sway velocity in PS2 mm/s (`shSway1f(-(s*0.1), (s*0.1)/2.0)`).
    pub sway_vel_mm_s: Vec3,
    /// Current billboard width in PS2 mm (expands by `(dt / 0.8) * 130.0`).
    pub width_mm: f32,
    /// Current billboard height in PS2 mm (expands by `(dt / 0.8) * 130.0`).
    pub height_mm: f32,
    /// Billboard Z-roll angle in radians (`((rand % 361) - 180) * PI / 180`).
    pub rot_z_rad: f32,
    /// Current RGBA in PS2 0..128 GS scale (`alpha` decays via `EFCTDecreaseAlpha` `0x0013f8c0`).
    pub rgba_gs: [u8; 4],
    /// Fractional alpha accumulator so 60 Hz steps match 30 Hz PS2 `EFCTDecreaseAlpha` decay.
    pub alpha_f32: f32,
    /// Atlas UV rect `[u_min, v_min, u_max, v_max]` from `GUN_SMOKE_UV_TILES`.
    pub uv_rect: [f32; 4],
    /// Weapon class that spawned this puff.
    pub weapon: GunFxWeaponKind,
    /// Elapsed time in seconds.
    pub age_s: f32,
    /// Total lifetime in seconds (`0.8 s`).
    pub lifetime_s: f32,
}

/// Manages active `Effect/ef_stage.c` GunFire & GunSmoke effects (`SetGunFire` `0x0013c120`,
/// `SetGunSmoke` `0x0013c250`).
#[derive(Debug, Clone, Default)]
pub struct GunFxSystem {
    pub flashes: Vec<GunFireEffect>,
    pub smokes: Vec<GunSmokeEffect>,
}

impl GunFxSystem {
    /// Spawns a 12-vane GunFire flash (`InitEffectObjectGunFire` `0x0013e140`) and
    /// `GUN_SMOKE_LAYER_COUNT` (3) GunSmoke puffs (`InitEffectObjectGunSmoke` `0x0013e2c0`).
    pub fn spawn_gunshot(
        &mut self,
        muzzle_pos_mm: Vec3,
        muzzle_dir: Vec3,
        weapon: GunFxWeaponKind,
        is_outdoor: bool,
        force_bright: bool,
        rng: &mut FxRng,
    ) {
        self.spawn_gun_fire(
            muzzle_pos_mm,
            muzzle_dir,
            weapon,
            is_outdoor,
            force_bright,
            rng,
        );
        for _ in 0..GUN_SMOKE_LAYER_COUNT {
            self.spawn_gun_smoke(muzzle_pos_mm, weapon, is_outdoor, force_bright, rng);
        }
    }

    /// Spawns a single 12-vane GunFire flash (`InitEffectObjectGunFire` `0x0013e140`).
    pub fn spawn_gun_fire(
        &mut self,
        muzzle_pos_mm: Vec3,
        muzzle_dir: Vec3,
        weapon: GunFxWeaponKind,
        is_outdoor: bool,
        force_bright: bool,
        rng: &mut FxRng,
    ) {
        let dir = muzzle_dir.normalize_or(Vec3::Z);
        let (w, h, len) = gun_fire_object_size(weapon);
        let rgba_gs = gun_fire_color(is_outdoor, force_bright);
        let (pitch_x, yaw_y) = gun_fire_dir_angles(dir);
        let base_quad = [
            Vec3::new(-w * 0.5, 0.0, 0.0),
            Vec3::new(w * 0.5, 0.0, 0.0),
            Vec3::new(-w * 0.5, h * 0.5, len),
            Vec3::new(w * 0.5, h * 0.5, len),
        ];
        let vanes = std::array::from_fn(|i| {
            let roll_z_rad =
                sprite_rot_angle(TAU, GUN_FIRE_VANE_COUNT, i, GUN_FIRE_JITTER_DEG, rng);
            let rot = gun_fire_vane_matrix(roll_z_rad, pitch_x, yaw_y);
            GunFireVane {
                roll_z_rad,
                local_verts: [
                    rot * base_quad[0],
                    rot * base_quad[1],
                    rot * base_quad[2],
                    rot * base_quad[3],
                ],
            }
        });
        self.flashes.push(GunFireEffect {
            origin_mm: muzzle_pos_mm,
            direction: dir,
            weapon,
            width_mm: w,
            height_mm: h,
            length_mm: len,
            rgba_gs,
            age_s: 0.0,
            lifetime_s: GUN_FIRE_FRAME_DURATION_S,
            vanes,
        });
    }

    /// Spawns a single GunSmoke puff (`InitEffectObjectGunSmoke` `0x0013e2c0`).
    pub fn spawn_gun_smoke(
        &mut self,
        muzzle_pos_mm: Vec3,
        weapon: GunFxWeaponKind,
        is_outdoor: bool,
        force_bright: bool,
        rng: &mut FxRng,
    ) {
        let (w, h) = gun_smoke_object_size(weapon);
        let rgba_gs = gun_smoke_color(is_outdoor, force_bright);
        let vx = rng.sway(-(w * 0.1), (w * 0.1) * 0.5);
        let vy = rng.sway(-(h * 0.1), (h * 0.1) * 0.5);
        let rot_deg = (rng.next_u32() % 0x169) as i32 - 0xb4;
        let rot_z_rad = (rot_deg as f32) * EFCT_DEG_TO_RAD;
        let variant = (rng.next_u32() % 3) as usize;
        self.smokes.push(GunSmokeEffect {
            pos_mm: muzzle_pos_mm,
            sway_vel_mm_s: Vec3::new(vx, vy, 0.0),
            width_mm: w,
            height_mm: h,
            rot_z_rad,
            rgba_gs,
            alpha_f32: f32::from(rgba_gs[3]),
            uv_rect: GUN_SMOKE_UV_TILES[variant],
            weapon,
            age_s: 0.0,
            lifetime_s: GUN_SMOKE_LIFETIME_S,
        });
    }

    /// Advances active GunFire & GunSmoke effects by `dt` seconds (`DrawGunFire` `0x0013ec60`,
    /// `DrawGunSmoke` `0x0013ed10`, `SetGunSmokeObjectPos` `0x0013f370`, `EFCTDecreaseAlpha` `0x0013f8c0`).
    pub fn step(&mut self, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        for f in &mut self.flashes {
            f.age_s += dt;
        }
        self.flashes.retain(|f| f.age_s < f.lifetime_s);

        let expand = (dt / GUN_SMOKE_LIFETIME_S) * GUN_SMOKE_EXPAND_PER_LIFETIME_MM;
        for s in &mut self.smokes {
            s.age_s += dt;
            s.width_mm += expand;
            s.height_mm += expand;
            s.pos_mm += s.sway_vel_mm_s * dt;
            let rate = efct_decrease_alpha_rate(s.rgba_gs[3]);
            s.alpha_f32 = (s.alpha_f32 - dt * rate).max(0.0);
            s.rgba_gs[3] = s.alpha_f32.trunc() as u8;
        }
        self.smokes.retain(|s| s.age_s < s.lifetime_s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gun_fire_and_smoke_sizes_match_slus_ef_stage() {
        assert_eq!(
            gun_fire_object_size(GunFxWeaponKind::Handgun),
            (96.0, 96.0, 144.0)
        );
        assert_eq!(
            gun_fire_object_size(GunFxWeaponKind::Shotgun),
            (288.0, 288.0, 96.0)
        );
        assert_eq!(
            gun_fire_object_size(GunFxWeaponKind::Rifle),
            (72.0, 72.0, 180.0)
        );

        assert_eq!(
            gun_smoke_object_size(GunFxWeaponKind::Handgun),
            (130.0, 130.0)
        );
        assert_eq!(
            gun_smoke_object_size(GunFxWeaponKind::Shotgun),
            (180.0, 180.0)
        );
        assert_eq!(
            gun_smoke_object_size(GunFxWeaponKind::Rifle),
            (160.0, 160.0)
        );
    }

    #[test]
    fn gun_fire_and_smoke_colors_match_indoor_outdoor_slus() {
        assert_eq!(gun_fire_color(false, false), [0x24, 0x20, 0x20, 0x26]);
        assert_eq!(gun_fire_color(true, false), [0x28, 0x28, 0x28, 0x26]);
        assert_eq!(gun_fire_color(false, true), [0x28, 0x28, 0x28, 0x26]);

        assert_eq!(gun_smoke_color(false, false), [0x1a, 0x1a, 0x1f, 0x60]);
        assert_eq!(gun_smoke_color(true, false), [0x2a, 0x2a, 0x2a, 0x60]);
        assert_eq!(gun_smoke_color(false, true), [0x2a, 0x2a, 0x2a, 0x60]);
    }

    #[test]
    fn efct_decrease_alpha_piecewise_rates_match_slus_0013f8c0() {
        assert_eq!(efct_decrease_alpha_rate(0), 0.0);
        assert_eq!(efct_decrease_alpha_rate(1), 30.0);
        assert_eq!(efct_decrease_alpha_rate(9), 30.0);
        assert_eq!(efct_decrease_alpha_rate(10), 60.0);
        assert_eq!(efct_decrease_alpha_rate(0x1f), 60.0);
        assert_eq!(efct_decrease_alpha_rate(0x20), 120.0);
        assert_eq!(efct_decrease_alpha_rate(0x2f), 120.0);
        assert_eq!(efct_decrease_alpha_rate(0x30), 150.0);
        assert_eq!(efct_decrease_alpha_rate(0x60), 150.0);

        // At 30 Hz (dt = 1/30 s), alpha=96 drops by trunc(150/30) = 5 -> 91
        assert_eq!(efct_decrease_alpha_step(0x60, 1.0 / 30.0), 91);
        // At alpha=40 (< 0x30), drops by trunc(120/30) = 4 -> 36
        assert_eq!(efct_decrease_alpha_step(40, 1.0 / 30.0), 36);
        // At alpha=20 (< 0x20), drops by trunc(60/30) = 2 -> 18
        assert_eq!(efct_decrease_alpha_step(20, 1.0 / 30.0), 18);
        // At alpha=5 (< 10), drops by trunc(30/30) = 1 -> 4
        assert_eq!(efct_decrease_alpha_step(5, 1.0 / 30.0), 4);
        assert_eq!(efct_decrease_alpha_step(0, 1.0 / 30.0), 0);
    }

    #[test]
    fn gun_fire_12_vanes_and_gun_smoke_expansion_and_expiry() {
        let mut rng = FxRng::new(42);
        let mut sys = GunFxSystem::default();
        sys.spawn_gunshot(
            Vec3::new(100.0, -1200.0, 500.0),
            Vec3::Z,
            GunFxWeaponKind::Handgun,
            false,
            false,
            &mut rng,
        );
        assert_eq!(sys.flashes.len(), 1);
        assert_eq!(sys.smokes.len(), GUN_SMOKE_LAYER_COUNT);
        assert_eq!(sys.flashes[0].vanes.len(), 12);

        // Vanes span 0..TAU with +-15 deg jitter
        for (i, vane) in sys.flashes[0].vanes.iter().enumerate() {
            let expected = (i as f32) * (TAU / 12.0);
            assert!((vane.roll_z_rad - expected).abs() <= 15.0 * EFCT_DEG_TO_RAD + 1e-4);
            // Tip vertices have z == length (144.0) when firing along +Z
            assert!((vane.local_verts[2].z - 144.0).abs() < 1e-3);
            assert!((vane.local_verts[3].z - 144.0).abs() < 1e-3);
        }

        // Step 0.03s -> GunFire expires (lifetime 0.025s), GunSmoke expands by (0.03/0.8)*130 = 4.875 mm
        let initial_w = sys.smokes[0].width_mm;
        sys.step(0.03);
        assert!(sys.flashes.is_empty());
        assert_eq!(sys.smokes.len(), GUN_SMOKE_LAYER_COUNT);
        assert!((sys.smokes[0].width_mm - (initial_w + 4.875)).abs() < 1e-3);
        assert!(sys.smokes[0].rgba_gs[3] < 0x60);

        // Step past 0.8s -> all GunSmoke expires
        sys.step(0.8);
        assert!(sys.smokes.is_empty());
    }
}

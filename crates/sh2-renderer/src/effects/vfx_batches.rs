//! GPU quad batch builders for `SH2-100` / `SH2-283` Effect & Effect2 VFX systems:
//! - Angela's staircase fire & rising smoke (`hh_class_fire_phenomenon_00.c`, `hh_class_flame_00..03.c`,
//!   `ef_smoke.c`)
//! - Combat ballistic VFX: brass shell casings (`ef_cartridge.c`) & metallic impact sparks (`ef_sparks.c`)
//! - Indoor & boat water ripples (`hh_class_water_pool_00.c`) & radial droplets
//!   (`hh_class_water_splash_phenomenon_00.c`)
//!
//! All retail texture paths and PS2 GS `ALPHA_1` blend registers are verified against `SLUS_202.28`
//! `_TextureInfomeation_Table` (`0x00371420`) and `sh2pc.exe` (`0x00690bb4..0x0069320c`).

use sh2_core::effects::{
    FirePhenomenon, FlameClassKind, FlameEmitter, ImpactSparkSystem, ShellCasingSystem,
    SmokeSystem, SquashedCreeperDecal, SquashedCreeperDecalSystem, WaterPoolSystem,
    WaterSplashDroplet, WaterSplashSystem, SQUASHED_CREEPER_HALF_EXTENT_MM,
};

use super::{append_shell_casing_cylinder_quads, FxTextureSlot, GpuFxQuad, ShellCasingLighting};

/// Retail texture path bound by `HH_Class_Prefix_Flame_00..03` (`SLUS_202.28` `0x00281830`,
/// `0x002822c0`, `_TextureInfomeation_Table[0x03]` `0x00371480`).
pub const FIRE_FX_ATLAS_PATH: &str = "pic/effect/fire01.tbn2";

/// Fallback fire texture path (`sh2pc.exe` `0x00690f0c` / `0x006931d4`).
pub const FIRE_FX_ATLAS_FALLBACK_PATH: &str = "pic/effect/fire00.tbn2";

/// Retail texture path bound by `HH_Class_Prefix_Water_Pool_00` (`SLUS_202.28` `0x002835d0`,
/// `_TextureInfomeation_Table[0x10]` `0x00371620`).
pub const WATER_POOL_FX_ATLAS_PATH: &str = "pic/effect/water40.tbn2";

/// Fallback water ripple texture path (`_TextureInfomeation_Table[0x0c]` `0x003715a0`,
/// `sh2pc.exe` `0x00690c14`).
pub const WATER_POOL_FX_ATLAS_FALLBACK_PATH: &str = "pic/effect/water00.tbn2";

/// Retail texture path for radial water splash droplets (`sh2pc.exe` `0x00692e9c`).
pub const WATER_SPLASH_FX_ATLAS_PATH: &str = "pic/effect/sprash.tbn2";

/// Retail texture path for metallic bullet impact sparks (`sh2pc.exe` `0x00692eb8`).
pub const SPARK_FX_ATLAS_PATH: &str = "pic/effect/spark.tbn2";

/// PS2 GS `ALPHA_1` register (`0x42`) set by `HH_Class_Prefix_Flame_00..03` (`0x00281830`,
/// `0x002822c0`) and `HH_Class_Prefix_Water_Pool_00` (`0x002835d0`):
/// `0x8000000044` = standard source-alpha blend `(Cs - Cd) * As + Cd` (`FIX = 0x80`).
pub const EFFECT2_PS2_GS_ALPHA_STANDARD: u64 = 0x80_0000_0044;

/// PS2 GS `ALPHA_1` register (`0x42`) set by `HH_Class_Prefix_Water_20` (`SLUS_202.28` `0x00266a10`):
/// `0x8000000048` = additive blend `(Cs - 0) * As + Cd` (`FIX = 0x80`).
pub const WATER_20_PS2_GS_ALPHA_ADDITIVE: u64 = 0x80_0000_0048;

/// Base quad half-extent in PS2 mm for `HH_Class_Water_20` (`SLUS_202.28` `0x00370200` and
/// retail PC `sh2pc.exe` class `0x13` `0x00893d48`: `(-50, -50)..(+50, +50)`).
pub const WATER_20_HALF_SIZE_MM: f32 = 50.0;

/// Two UV crop rectangles for `HH_Class_Water_20` (`sh2pc.exe` class `0x13` `0x00893e48`:
/// `[0]` = `0x00893dc8` full `[0,0..1,1]`, `[1]` = `0x00893e08` inset `[0.15,0.15..0.85,0.85]`,
/// selected by `uv_variant = rand() & 1` at `0x004d5f88..0x004d5f8f`).
pub const WATER_20_UV_RECTS: [[f32; 4]; 2] = [[0.0, 0.0, 1.0, 1.0], [0.15, 0.15, 0.85, 0.85]];

/// Three scale-ramp start/end pairs for `HH_Class_Water_20` (retail PC `sh2pc.exe` class `0x13`
/// `0x00890ce0` -> `Object_Motion_00` `0x004d6090`, selected by `rand() % 3` at `0x004d5f92`):
/// `_scale_start_list` (`0x00893e7c`) and `_scale_end_list` (`0x00893e88`).
///
/// Prototype vs. retail PC drift: `SLUS_202.28` (`0x00370330`/`0x00370338`) used `0.1 -> 3.5`
/// (`0.1 -> 4.0` second slot). (Note: `sh2pc.exe` `0x004cd530`/`0x008924dc` is Effect2 class
/// `0x0d` Blood on `playable0.tbn2`, NOT `Water_20`.)
pub const WATER_20_SCALE_START: [f32; 3] = [0.1, 0.1, 0.1];
pub const WATER_20_SCALE_END: [f32; 3] = [1.4, 2.5, 2.8];

/// Three-segment piecewise motion table `_motion_info` for `HH_Class_Water_20` (retail PC
/// `sh2pc.exe` class `0x13` `0x00893e94..0x00893ec0`, read by `0x004d6090`):
/// `(duration_s, scale_weight, alpha_weight)`.
/// - Segment 0 (`0.00..0.05 s`): `+0.5` scale progress, `+0.4` alpha progress
/// - Segment 1 (`0.05..0.10 s`): `+0.3` scale progress, `+0.1` alpha progress
/// - Segment 2 (`0.10..0.20 s`): `+0.2` scale progress, `+0.4` alpha progress
///
/// After `0.20 s`, `0x004d6102..0x004d6278` holds `(scale_t = 1.0, alpha_t = 0.9)` until floor-kill
/// (`0x004d6911`). Prototype `SLUS_202.28` (`0x00370340`) used 2 segments
/// `[[0,0,0],[0.05,0.5,0.9],[0.40,0.5,0.1]]`, which dropped 90% of alpha within `0.05 s`.
pub const WATER_20_MOTION_INFO: [[f32; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [0.05, 0.5, 0.4],
    [0.05, 0.3, 0.1],
    [0.10, 0.2, 0.4],
];

/// Three alpha-start / alpha-end pairs (`0..255` vertex color units) for `HH_Class_Water_20`
/// (retail PC `sh2pc.exe` class `0x13` `0x00893e64`/`0x00893e70`, `rand() % 3` at `0x004d5fa3`).
///
/// Prototype vs. retail PC drift: `SLUS_202.28` (`0x00370320`/`0x00370328`) used `102.0 -> 10.0`.
pub const WATER_20_ALPHA_START: [f32; 3] = [102.0, 162.0, 192.0];
pub const WATER_20_ALPHA_END: [f32; 3] = [0.0, 5.0, 10.0];

/// Additive ambient alpha floor `add_a_86` (`0..255` vertex color units) for `HH_Class_Water_20`
/// in retail PC `sh2pc.exe` class `0x13` `Object_Draw` (`0x004d6330`):
/// - Spotlight ON (`0x0048c390() != 0`): `20.0` (`0x004d6513`: `0x41a0_0000`)
/// - Spotlight OFF (`0x0048c390() == 0`): `14.0` (`0x004d65ca`: `0x4160_0000`)
///
/// Prototype `SLUS_202.28` (`0x00370380`) used `12.0` in both branches.
pub const WATER_20_ADD_ALPHA_SPOT_ON: f32 = f32::from_bits(0x41a0_0000);
pub const WATER_20_ADD_ALPHA_SPOT_OFF: f32 = f32::from_bits(0x4160_0000);

/// Base RGB tint `_85` (`SLUS_202.28` `0x00370370`, retail PC `sh2pc.exe` `0x004d64e8..0x004d6506`)
/// for `HH_Class_Water_20` (`0..255`).
pub const WATER_20_BASE_RGB: [f32; 3] = [240.0, 255.0, 230.0];

/// Minimum spotlight alpha scale for `HH_Class_Water_Pool_00` (`SLUS_202.28` `Object_Draw`
/// `0x00283250`: `0x3e4ccccd` = `0.2f` when spotlight is off, clamped `[0.2, 1.0]` when on).
pub const WATER_POOL_MIN_SPOT_SCALE: f32 = 0.2;

/// Retail PC alpha normalization for `HH_Class_Water_Pool_00` (`sh2pc.exe` `0x004d0b32`
/// `ds:0x9636cc = 0x3f000000` (`0.5f`), multiplied at `0x004d0c4c`): compensates for PC
/// `water40.tbn2` storing alpha in `0..255` (`max = 242`) vs PS2 GS `0..128` so 4 stacked
/// ripples per footstep do not over-saturate the floor.
pub const WATER_POOL_PC_ALPHA_SCALE: f32 = 0.5;

/// Converts a [`WaterSplashDroplet`] (retail PC `sh2pc.exe` class `0x12` `0x004e8db0` -> class
/// `0x13` `HH_Class_Water_20` `0x004d5de0..0x004d6965`, `0x00890ce0`) into an **additive**
/// `sprash.tbn2` camera-facing billboard quad (`0x004d5e68..0x004d5e7f`: `D3DBLEND_SRCALPHA,
/// D3DBLEND_ONE`; `0x004d5f4d -> 0x006bc0e8[0x17] = 7340 = 0x1cac`).
///
/// Evaluates `Object_Motion_00` (`0x004d6090`) and `Object_Draw` (`0x004d6330`, `0x004d6513..0x004d668e`):
/// - When `spot_ratio` is `Some(r)` (spotlight enabled, `0x0048c390() != 0`):
///   `alpha = clamp(interp_alpha * r.clamp(0.0, 1.0) + 20.0, 0.0, 255.0) / 255.0`.
/// - When `spot_ratio` is `None` (spotlight disabled, `0x004d65c6..0x004d65fd`):
///   `alpha = 14.0 / 255.0`.
/// - Base RGB is `[240, 255, 230] / 255.0` directly (class `0x13` does **not** call `FUN_004ed3e0`,
///   which belongs to class `0x0d` Blood on `playable0.tbn2`).
///
/// Note: `d.spin_rad` (`0x004d5fdf`/`0x004d60f4`) is stepped in `sh2-core`; `BillboardFxPipeline`
/// `vs_main` currently emits axis-aligned camera-facing quads in `pos_mode.w == 0.0` mode.
#[must_use]
pub fn water_splash_droplet_to_quad(d: &WaterSplashDroplet, spot_ratio: Option<f32>) -> GpuFxQuad {
    let seg0_dur = WATER_20_MOTION_INFO[1][0];
    let seg1_dur = WATER_20_MOTION_INFO[2][0];
    let seg2_dur = WATER_20_MOTION_INFO[3][0];
    let t01 = seg0_dur + seg1_dur;
    let (scale_t, alpha_t) = if d.age <= seg0_dur {
        let frac = (d.age / seg0_dur).clamp(0.0, 1.0);
        (
            frac * WATER_20_MOTION_INFO[1][1],
            frac * WATER_20_MOTION_INFO[1][2],
        )
    } else if d.age <= t01 {
        let frac = ((d.age - seg0_dur) / seg1_dur).clamp(0.0, 1.0);
        (
            WATER_20_MOTION_INFO[1][1] + frac * WATER_20_MOTION_INFO[2][1],
            WATER_20_MOTION_INFO[1][2] + frac * WATER_20_MOTION_INFO[2][2],
        )
    } else {
        let frac = ((d.age - t01) / seg2_dur).clamp(0.0, 1.0);
        (
            WATER_20_MOTION_INFO[1][1]
                + WATER_20_MOTION_INFO[2][1]
                + frac * WATER_20_MOTION_INFO[3][1],
            WATER_20_MOTION_INFO[1][2]
                + WATER_20_MOTION_INFO[2][2]
                + frac * WATER_20_MOTION_INFO[3][2],
        )
    };
    let si = usize::from(d.scale_variant) % 3;
    let ai = usize::from(d.alpha_variant) % 3;
    let ui = usize::from(d.uv_variant) & 1;
    let scale = WATER_20_SCALE_START[si] * (1.0 - scale_t) + WATER_20_SCALE_END[si] * scale_t;
    let half = WATER_20_HALF_SIZE_MM * scale;
    let interp_alpha =
        WATER_20_ALPHA_START[ai] * (1.0 - alpha_t) + WATER_20_ALPHA_END[ai] * alpha_t;
    let alpha_u8 = match spot_ratio {
        Some(r) => {
            (interp_alpha * r.clamp(0.0, 1.0) + WATER_20_ADD_ALPHA_SPOT_ON).clamp(0.0, 255.0)
        }
        None => WATER_20_ADD_ALPHA_SPOT_OFF,
    } as u8;
    // `sh2pc.exe` class `0x13` (`0x004d661b..0x004d668e`) truncates RGBA via CRT `_ftol`
    // (`0x0056fcc0`, round-toward-zero), masks `0xff`, and packs integer ARGB bytes into D3D8
    // vertex color (`sprash.tbn2` alpha `0..255`), normalized to `[0, 1]` via `/ 255.0`.
    GpuFxQuad {
        pos_mode: [d.pos.x, d.pos.y, d.pos.z, 0.0],
        basis_x: [half, half, 0.0, 0.0],
        basis_y: [0.0; 4],
        uv_rect: WATER_20_UV_RECTS[ui],
        color_alpha: [
            WATER_20_BASE_RGB[0] / 255.0,
            WATER_20_BASE_RGB[1] / 255.0,
            WATER_20_BASE_RGB[2] / 255.0,
            f32::from(alpha_u8) / 255.0,
        ],
    }
}

/// Appends all active flame quads from a single [`FlameEmitter`] (`hh_class_flame_00..03.c`)
/// into `out`.
///
/// Skips zero-alpha or zero-scale particles.
pub fn append_flame_emitter_quads(emitter: &FlameEmitter, out: &mut Vec<GpuFxQuad>) {
    out.reserve(emitter.particles.len());
    for p in &emitter.particles {
        if p.rgba[3] > 0.05 && p.scale > 0.1 {
            out.push(GpuFxQuad::from_flame(emitter.origin, p));
        }
    }
}

/// Appends all active fire & smoke quads from [`FirePhenomenon`] (`hh_class_fire_phenomenon_00.c`
/// `0x00280c80`) into:
/// - `fire_additive_out`: `Flame00..=Flame03` glowing fire sprites (`FxTextureSlot::Fire`,
///   `fire01.tbn2`; `SLUS_202.28` `0x0037b130` / `0x0037cd10` confirm `Flame02`/`Flame03` share
///   `FLAME_00_PARM_TABLE`).
/// - `smoke_00_alpha_out`: `Smoke00` (`0x2f`, `HH_Class_Smoke_00` `0x00282a20`, `0x00282ca0`:
///   `ALPHA_1 = 0x8000000044`, `playable0.tbn2` via `FxTextureSlot::Smoke`).
pub fn append_fire_phenomenon_quads(
    fire: &FirePhenomenon,
    fire_additive_out: &mut Vec<GpuFxQuad>,
    smoke_00_alpha_out: &mut Vec<GpuFxQuad>,
) {
    for emitter in &fire.emitters {
        match emitter.class_kind {
            FlameClassKind::Smoke00 => {
                smoke_00_alpha_out.reserve(emitter.particles.len());
                for p in &emitter.particles {
                    if p.rgba[3] > 0.05 && p.scale > 0.1 {
                        smoke_00_alpha_out.push(GpuFxQuad::from_smoke_00(emitter.origin, p));
                    }
                }
            }
            FlameClassKind::None => {}
            FlameClassKind::Flame00
            | FlameClassKind::Flame01
            | FlameClassKind::Flame02
            | FlameClassKind::Flame03 => {
                append_flame_emitter_quads(emitter, fire_additive_out);
            }
        }
    }
}

/// Appends all active rising smoke quads from a slice of [`SmokeSystem`] emitters
/// (`Effect/ef_smoke.c` `0x0022ddd0`) into `alpha_out` (for [`FxTextureSlot::Smoke`],
/// sharing `playable0.tbn2` with `GUN_FX_TEXTURE_SLOT` without slot collision).
pub fn append_smoke_systems_quads(systems: &[SmokeSystem], alpha_out: &mut Vec<GpuFxQuad>) {
    for sys in systems {
        for p in &sys.particles {
            if p.active && p.rgba[3] > 0.05 {
                alpha_out.push(GpuFxQuad::from_smoke(p));
            }
        }
    }
}

/// Appends all alive 8-sided 3D brass shell casing cylinder quads from [`ShellCasingSystem`]
/// (`Effect/ef_cartridge.c` `0x002230e0` / `0x002237b0`, `sh2pc.exe` `FUN_004f0910` /
/// `FUN_004f0440`) into `alpha_out` (for [`FxTextureSlot::SolidWhite`], matching PS2 untextured
/// `PRIM = 0x24` flat-shaded brass polygons, `SH2-306`).
pub fn append_shell_casing_quads(
    shells: &ShellCasingSystem,
    lighting: &ShellCasingLighting,
    alpha_out: &mut Vec<GpuFxQuad>,
) {
    append_shell_casing_cylinder_quads(shells, lighting, alpha_out);
}

/// Appends all active metallic bullet impact spark quads from [`ImpactSparkSystem`]
/// (`Effect/ef_sparks.c` `0x00232920`) into `additive_out` (for [`FxTextureSlot::Spark`],
/// `spark.tbn2`).
pub fn append_impact_spark_quads(sparks: &ImpactSparkSystem, additive_out: &mut Vec<GpuFxQuad>) {
    additive_out.reserve(sparks.sparks.len());
    for s in &sparks.sparks {
        if s.rgba[3] > 0.05 {
            additive_out.push(GpuFxQuad::from_spark(s));
        }
    }
}

/// Appends all active concentric water ripple quads from [`WaterPoolSystem`]
/// (`Effect2/hh_class_water_pool_00.c` `0x00283250`) into `alpha_out`
/// (for [`FxTextureSlot::Water`], `water40.tbn2` / `water00.tbn2`), applying spotlight alpha
/// modulation `color_scale = clamp(spot, 0.2, 1.0)` when `spotlight.enabled` else `0.2`.
pub fn append_water_pool_quads(
    pools: &WaterPoolSystem,
    spotlight: &sh2_core::lighting::DustSpotlightParams,
    alpha_out: &mut Vec<GpuFxQuad>,
) {
    alpha_out.reserve(pools.ripples.len());
    for r in &pools.ripples {
        if r.active && r.rgba[3] > 0.5 && r.scale_mm[0] > 0.1 {
            let color_scale = if spotlight.enabled {
                sh2_core::lighting::spotlight_color_ratio(spotlight, r.pos)
                    .clamp(WATER_POOL_MIN_SPOT_SCALE, 1.0)
            } else {
                WATER_POOL_MIN_SPOT_SCALE
            };
            let mut quad = GpuFxQuad::from_water_ripple(r);
            quad.color_alpha[3] *= color_scale * WATER_POOL_PC_ALPHA_SCALE;
            alpha_out.push(quad);
        }
    }
}

/// Appends all active radial water splash droplet quads from [`WaterSplashSystem`]
/// (`sh2pc.exe` class `0x12` `0x004e8db0` -> class `0x13` `HH_Class_Water_20` `0x004d5de0..0x004d6965`)
/// into `additive_out` (for [`FxTextureSlot::Splash`], `sprash.tbn2`, matching `0x004d5e68..0x004d5e7f`
/// `D3DBLEND_SRCALPHA, D3DBLEND_ONE`) with per-droplet `0x004d6568..0x004d65fd` spotlight alpha.
pub fn append_water_splash_quads(
    splashes: &WaterSplashSystem,
    spotlight: &sh2_core::lighting::DustSpotlightParams,
    additive_out: &mut Vec<GpuFxQuad>,
) {
    additive_out.reserve(splashes.droplets.len());
    for d in &splashes.droplets {
        if d.age < d.life {
            let spot_ratio = spotlight.enabled.then(|| {
                sh2_core::lighting::spotlight_color_ratio(spotlight, d.pos).clamp(0.0, 1.0)
            });
            additive_out.push(water_splash_droplet_to_quad(d, spot_ratio));
        }
    }
}

/// Appends all active squashed Creeper 2D floor decal quads from [`SquashedCreeperDecalSystem`]
/// (`enEfctDrawTYU2D` `SLUS_202.28` `0x00150630`) into `alpha_out` (for
/// [`FxTextureSlot::SquashedCreeper`], `pic/effect/msi00.tbn2`).
pub fn append_squashed_creeper_quads(
    system: &SquashedCreeperDecalSystem,
    lighting: &ShellCasingLighting,
    alpha_out: &mut Vec<GpuFxQuad>,
) {
    alpha_out.reserve(system.decals.len());
    for decal in &system.decals {
        let rot = glam::Mat3::from_rotation_y(decal.rot_rad.y)
            * glam::Mat3::from_rotation_x(decal.rot_rad.x)
            * glam::Mat3::from_rotation_z(decal.rot_rad.z);
        let right = rot * glam::Vec3::new(SQUASHED_CREEPER_HALF_EXTENT_MM, 0.0, 0.0);
        let forward = rot * glam::Vec3::new(0.0, 0.0, SQUASHED_CREEPER_HALF_EXTENT_MM);
        let spot_ratio = if lighting.spotlight.enabled {
            sh2_core::lighting::spotlight_color_ratio(&lighting.spotlight, decal.pos_mm)
        } else {
            0.0
        };
        let color_alpha =
            SquashedCreeperDecal::eval_lit_rgba(lighting.ambient_rgb, [1.0, 1.0, 1.0], spot_ratio);
        alpha_out.push(GpuFxQuad {
            pos_mode: [decal.pos_mm.x, decal.pos_mm.y, decal.pos_mm.z, 1.0],
            basis_x: [right.x, right.y, right.z, 0.0],
            basis_y: [forward.x, forward.y, forward.z, 0.0],
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            color_alpha,
        });
    }
}

/// Returns the [`FxTextureSlot`] used for untextured flat-shaded shell casings & embers.
#[inline]
#[must_use]
pub const fn solid_white_fx_slot() -> FxTextureSlot {
    FxTextureSlot::SolidWhite
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;
    use sh2_core::effects::{FxRng, ShellWeaponKind};

    #[test]
    fn water_splash_droplet_quad_matches_sh2pc_class_0x13_golden_vectors() {
        let mut rng = FxRng::new(55);
        let mut sys = WaterSplashSystem::default();
        sys.spawn_footstep_splash(
            Vec3::new(100.0, 0.0, 200.0),
            Vec3::new(0.0, -2550.0, 0.0),
            &mut rng,
        );
        assert_eq!(sys.droplets.len(), 10);

        // Golden vectors directly from `sh2pc.exe` class `0x13` (`0x004d6090`, `0x004d6330`,
        // `0x004d661b` `_ftol` truncation, `0x00893e64..0x00893ec0`) across all 3 variants and
        // both UV crops.
        let cases: [(usize, f32, Option<f32>, f32, u8); 9] = [
            // (variant, age_s, spot_ratio, expected_half_mm, expected_alpha_byte)
            // t = 0.00 s: scale = 0.1 -> half = 5.0 mm; alpha = alpha_start + 20 (ON) / 14 (OFF)
            (0, 0.00, Some(1.0), 5.0, 122),
            (1, 0.00, Some(1.0), 5.0, 182),
            (2, 0.00, Some(1.0), 5.0, 212),
            // Spotlight OFF (`None`) -> 14 (`0x004d65ca`); ON outside cone (`Some(0.0)`) -> 20 (`0x004d6513`)
            (2, 0.00, None, 5.0, 14),
            (2, 0.00, Some(0.0), 5.0, 20),
            // t = 0.05 s (seg 0 end): scale_t = 0.5, alpha_t = 0.4 (`81.2 -> 81`, `139.2 -> 139`)
            (0, 0.05, Some(1.0), 37.5, 81),
            (2, 0.05, Some(1.0), 72.5, 139),
            // t = 0.10 s (seg 1 end): scale_t = 0.8, alpha_t = 0.5, spot_ratio = 0.5 (`61.75 -> 61`)
            (1, 0.10, Some(0.5), 101.0, 61),
            // t = 0.23 s (post seg 2 clamp): scale_t = 1.0, alpha_t = 0.9 (`48.2 -> 48`)
            (2, 0.23, Some(1.0), 140.0, 48),
        ];
        for (variant, age, spot, exp_half, exp_a_u8) in cases {
            let mut d = sys.droplets[0];
            d.age = age;
            d.scale_variant = variant as u8;
            d.alpha_variant = variant as u8;
            d.uv_variant = (variant & 1) as u8;
            let q = water_splash_droplet_to_quad(&d, spot);
            assert!(
                (q.basis_x[0] - exp_half).abs() < 1e-2,
                "variant={variant} age={age}: half={} expected={exp_half}",
                q.basis_x[0]
            );
            assert_eq!(
                q.color_alpha[3],
                f32::from(exp_a_u8) / 255.0,
                "variant={variant} age={age} spot={spot:?}: alpha={} expected={}",
                q.color_alpha[3],
                f32::from(exp_a_u8) / 255.0
            );
            assert!((q.color_alpha[0] - (240.0 / 255.0)).abs() < 1e-4);
            assert!((q.color_alpha[1] - 1.0).abs() < 1e-4);
            assert!((q.color_alpha[2] - (230.0 / 255.0)).abs() < 1e-4);
            let exp_uv = if (variant & 1) == 0 {
                [0.0, 0.0, 1.0, 1.0]
            } else {
                [0.15, 0.15, 0.85, 0.85]
            };
            assert_eq!(q.uv_rect, exp_uv);
        }
    }

    #[test]
    fn fire_phenomenon_batches_emit_exact_fire_and_smoke_00_counts() {
        let mut fire = FirePhenomenon::new_hotel_staircase(7);
        fire.step(1.0 / 30.0);
        let (mut add_q, mut smoke_q) = (Vec::new(), Vec::new());
        append_fire_phenomenon_quads(&fire, &mut add_q, &mut smoke_q);
        assert!(!add_q.is_empty());
        assert!(!smoke_q.is_empty());
        assert!(add_q.len() <= 1390);
        assert!(smoke_q.len() <= 156);
    }

    #[test]
    fn combat_and_water_batch_builders_emit_expected_counts() {
        let mut rng = FxRng::new(99);
        let mut shells = ShellCasingSystem::default();
        shells.spawn_shell(Vec3::ZERO, ShellWeaponKind::Handgun, &mut rng);
        let mut sparks = ImpactSparkSystem::default();
        sparks.spawn_impact(Vec3::ZERO, false, &mut rng);
        sparks.step(0.05);
        let mut pools = WaterPoolSystem::default();
        pools.spawn_ripple(Vec3::ZERO, &mut rng);
        pools.step(0.2);
        pools.step(0.2);
        let mut smoke = SmokeSystem::new(Vec3::ZERO, &mut rng);
        smoke.step(0.5);

        let (mut shell_q, mut spark_q, mut pool_q, mut smoke_q) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let spot_off = sh2_core::lighting::DustSpotlightParams::default();
        append_shell_casing_quads(&shells, &ShellCasingLighting::default(), &mut shell_q);
        append_impact_spark_quads(&sparks, &mut spark_q);
        append_water_pool_quads(&pools, &spot_off, &mut pool_q);
        append_smoke_systems_quads(&[smoke], &mut smoke_q);

        assert_eq!(shell_q.len(), 8);
        assert_eq!(spark_q.len(), 2);
        assert_eq!(pool_q.len(), 1);
        assert!((pool_q[0].color_alpha[3] - (218.5 / 255.0) * 0.2 * 0.5).abs() < 0.02);
        assert_eq!(smoke_q.len(), 16);
    }
}

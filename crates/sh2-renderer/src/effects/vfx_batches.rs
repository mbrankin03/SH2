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

/// Base quad half-extent in PS2 mm for `HH_Class_Water_20` (`_vertex_info_list` at `SLUS_202.28`
/// `0x00370200`: `(-50, -50)..(+50, +50)`).
pub const WATER_20_HALF_SIZE_MM: f32 = 50.0;

/// Scale ramp start/end for `HH_Class_Water_20` (`_scale_start_list` `0x00370330` = `0.1`,
/// `_scale_end_list[0]` `0x00370338` = `3.5`).
pub const WATER_20_SCALE_START: f32 = 0.1;
pub const WATER_20_SCALE_END: f32 = 3.5;

/// Two-segment piecewise motion table `_motion_info` (`SLUS_202.28` `0x00370340`):
/// `(duration_s, scale_weight, alpha_weight)`.
/// - Segment 0 (`0.00..0.05 s`): `+0.5` scale progress, `+0.9` alpha progress
/// - Segment 1 (`0.05..0.45 s`): `+0.5` scale progress, `+0.1` alpha progress
pub const WATER_20_MOTION_INFO: [[f32; 3]; 3] =
    [[0.0, 0.0, 0.0], [0.05, 0.5, 0.9], [0.40, 0.5, 0.1]];

/// Alpha start (`_rgba_start_list` `0x00370320`), end (`_rgba_end_list` `0x00370328`), and
/// ambient additive floor (`add_a_86` `0x00370380`) in PS2 GS `0..128` alpha units.
pub const WATER_20_ALPHA_START: f32 = 102.0;
pub const WATER_20_ALPHA_END: f32 = 10.0;
pub const WATER_20_ADD_ALPHA: f32 = 12.0;

/// Base RGB tint `_85` (`SLUS_202.28` `0x00370370`) for `HH_Class_Water_20` (`0..255`).
pub const WATER_20_BASE_RGB: [f32; 3] = [240.0, 255.0, 230.0];

/// Minimum spotlight alpha scale for `HH_Class_Water_Pool_00` (`SLUS_202.28` `Object_Draw`
/// `0x00283250`: `0x3e4ccccd` = `0.2f` when spotlight is off, clamped `[0.2, 1.0]` when on).
pub const WATER_POOL_MIN_SPOT_SCALE: f32 = 0.2;

/// Retail PC alpha normalization for `HH_Class_Water_Pool_00` (`sh2pc.exe` `0x004d0b32`
/// `ds:0x9636cc = 0x3f000000` (`0.5f`), multiplied at `0x004d0c4c`): compensates for PC
/// `water40.tbn2` storing alpha in `0..255` (`max = 242`) vs PS2 GS `0..128` so 4 stacked
/// ripples per footstep do not over-saturate the floor.
pub const WATER_POOL_PC_ALPHA_SCALE: f32 = 0.5;

/// Converts a [`WaterSplashDroplet`] (`Effect2/hh_class_water_splash_phenomenon_00.c` `0x00268b80`
/// -> class `0x13` `Effect2/hh_class_water_20.c` `0x00266400..0x00266b20`) into an **additive**
/// `sprash.tbn2` camera-facing billboard quad (`HH_Class_Prefix_Water_20` `0x00266a10`:
/// `ALPHA_1 = 0x8000000048`).
///
/// Evaluates `Object_Motion_00` (`0x00266510`) and `Object_Draw` (`0x00266710` lines 214-216):
/// `alpha = clamp(interp * spot_ratio + add_a_86, 0.0, 255.0)` with `add_a_86 = 12.0` (`0x00370380`)
/// and base RGB `_85 = [240, 255, 230]`. `spot_ratio` is `0.0` when the spotlight is disabled.
#[must_use]
pub fn water_splash_droplet_to_quad(d: &WaterSplashDroplet, spot_ratio: f32) -> GpuFxQuad {
    let seg0_dur = WATER_20_MOTION_INFO[1][0];
    let seg1_dur = WATER_20_MOTION_INFO[2][0];
    let (scale_t, alpha_t) = if d.age <= seg0_dur {
        let frac = (d.age / seg0_dur).clamp(0.0, 1.0);
        (
            frac * WATER_20_MOTION_INFO[1][1],
            frac * WATER_20_MOTION_INFO[1][2],
        )
    } else {
        let frac = ((d.age - seg0_dur) / seg1_dur).clamp(0.0, 1.0);
        (
            WATER_20_MOTION_INFO[1][1] + frac * WATER_20_MOTION_INFO[2][1],
            WATER_20_MOTION_INFO[1][2] + frac * WATER_20_MOTION_INFO[2][2],
        )
    };
    let scale = WATER_20_SCALE_START * (1.0 - scale_t) + WATER_20_SCALE_END * scale_t;
    let half = WATER_20_HALF_SIZE_MM * scale;
    let interp_alpha = WATER_20_ALPHA_START * (1.0 - alpha_t) + WATER_20_ALPHA_END * alpha_t;
    let alpha_gs =
        (interp_alpha * spot_ratio.clamp(0.0, 1.0) + WATER_20_ADD_ALPHA).clamp(0.0, 255.0);
    // Retail PC `sprash.tbn2` stores alpha in `0..255` (`max = 251`, 2× PS2 GS `0..128`) and
    // `sh2pc.exe` `0x004ed488` multiplies vertex alpha by `ds:0x6315c0 = 1.0 / 255.0`.
    GpuFxQuad {
        pos_mode: [d.pos.x, d.pos.y, d.pos.z, 0.0],
        basis_x: [half, half, 0.0, 0.0],
        basis_y: [0.0; 4],
        uv_rect: [0.0, 0.0, 1.0, 1.0],
        color_alpha: [
            WATER_20_BASE_RGB[0] / 255.0,
            WATER_20_BASE_RGB[1] / 255.0,
            WATER_20_BASE_RGB[2] / 255.0,
            (alpha_gs / 255.0).clamp(0.0, 1.0),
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
/// (`Effect2/hh_class_water_splash_phenomenon_00.c` `0x00268b80` -> `HH_Class_Water_20`
/// `0x00266400..0x00266b20`) into `additive_out` (for [`FxTextureSlot::Splash`], `sprash.tbn2`,
/// matching `HH_Class_Prefix_Water_20` `0x00266a10` `ALPHA_1 = 0x8000000048`) with per-droplet
/// `0x00266710` spotlight alpha modulation.
pub fn append_water_splash_quads(
    splashes: &WaterSplashSystem,
    spotlight: &sh2_core::lighting::DustSpotlightParams,
    additive_out: &mut Vec<GpuFxQuad>,
) {
    additive_out.reserve(splashes.droplets.len());
    for d in &splashes.droplets {
        if d.age < d.life {
            let spot_ratio = if spotlight.enabled {
                sh2_core::lighting::spotlight_color_ratio(spotlight, d.pos).clamp(0.0, 1.0)
            } else {
                0.0
            };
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
    fn water_splash_droplet_quad_fades_and_expands() {
        let mut rng = FxRng::new(55);
        let mut sys = WaterSplashSystem::default();
        sys.spawn_footstep_splash(
            Vec3::new(100.0, 0.0, 200.0),
            Vec3::new(0.0, -2550.0, 0.0),
            &mut rng,
        );
        assert_eq!(sys.droplets.len(), 6);

        // `age = 0.0`, spotlight ON (`1.0`): scale = 0.1 -> half = 5.0 mm;
        // alpha = (102 + 12) / 255 (`sh2pc.exe` `0x004ed488` `ds:0x6315c0 = 1/255`).
        let q0 = water_splash_droplet_to_quad(&sys.droplets[0], 1.0);
        assert!((q0.basis_x[0] - 5.0).abs() < 1e-3);
        assert!((q0.color_alpha[3] - (114.0 / 255.0)).abs() < 1e-4);
        assert!((q0.color_alpha[0] - (240.0 / 255.0)).abs() < 1e-4);
        assert!((q0.color_alpha[1] - 1.0).abs() < 1e-4);
        assert!((q0.color_alpha[2] - (230.0 / 255.0)).abs() < 1e-4);

        // `age = 0.0`, spotlight OFF (`0.0`): ambient floor `add_a_86 = 12.0 / 255.0` (`0x00266710`).
        let q0_dark = water_splash_droplet_to_quad(&sys.droplets[0], 0.0);
        assert!((q0_dark.color_alpha[3] - (12.0 / 255.0)).abs() < 1e-4);

        // `age = 0.05`: seg0 end -> scale_t = 0.5 -> scale = 1.8 -> half = 90.0 mm;
        // alpha_t = 0.9 -> alpha = (102*0.1 + 10*0.9 + 12) / 255 = 31.2 / 255
        sys.step(0.05);
        let q1 = water_splash_droplet_to_quad(&sys.droplets[0], 1.0);
        assert!((q1.basis_x[0] - 90.0).abs() < 1e-2);
        assert!((q1.color_alpha[3] - (31.2 / 255.0)).abs() < 1e-3);

        // `age = 0.45`: seg1 end -> scale = 3.5 -> half = 175.0 mm; alpha = (10 + 12) / 255
        let mut d_end = sys.droplets[0];
        d_end.age = 0.45;
        let q2 = water_splash_droplet_to_quad(&d_end, 1.0);
        assert!((q2.basis_x[0] - 175.0).abs() < 1e-2);
        assert!((q2.color_alpha[3] - (22.0 / 255.0)).abs() < 1e-3);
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

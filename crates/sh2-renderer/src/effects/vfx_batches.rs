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
    SmokeSystem, WaterPoolSystem, WaterSplashDroplet, WaterSplashSystem,
};

use super::{FxTextureSlot, GpuFxQuad};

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

/// Half-extent in PS2 mm for a [`WaterSplashDroplet`] billboard quad (`sprash.tbn2`,
/// `Effect2/hh_class_water_splash_phenomenon_00.c` `0x00268b80`).
pub const WATER_SPLASH_DROPLET_HALF_SIZE_MM: f32 = 36.0;

/// Converts a [`WaterSplashDroplet`] (`Effect2/hh_class_water_splash_phenomenon_00.c` `0x00268b80`)
/// into an alpha-blended `sprash.tbn2` camera-facing billboard quad.
///
/// The droplet fades smoothly over `age / life` (`0.45 s`) and expands slightly as it arcs under
/// `2450.0 mm/s^2` gravity.
#[must_use]
pub fn water_splash_droplet_to_quad(d: &WaterSplashDroplet) -> GpuFxQuad {
    let t = (d.age / d.life.max(1e-4)).clamp(0.0, 1.0);
    let half = WATER_SPLASH_DROPLET_HALF_SIZE_MM * (0.65 + 0.55 * t);
    let alpha = (1.0 - t) * 0.85;
    GpuFxQuad {
        pos_mode: [d.pos.x, d.pos.y, d.pos.z, 0.0],
        basis_x: [half, half, 0.0, 0.0],
        basis_y: [0.0; 4],
        uv_rect: [0.0, 0.0, 1.0, 1.0],
        color_alpha: [0.85, 0.90, 0.96, alpha.clamp(0.0, 1.0)],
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

/// Appends all active fire quads from [`FirePhenomenon`] (`hh_class_fire_phenomenon_00.c`
/// `0x00280c80`) into:
/// - `fire_additive_out`: `Flame00` / `Flame01` / `Flame03` glowing fire sprites (`FxTextureSlot::Fire`)
/// - `dark_smoke_alpha_out`: `Flame02` dark billowing fire smoke (`base_rgba = [30..40]`, `FxTextureSlot::Fire`)
/// - `ember_additive_out`: native-upgrade [`sh2_core::effects::FireEmber`] sparks
///   (`FxTextureSlot::SolidWhite`, empty when `native_upgrade == false`)
pub fn append_fire_phenomenon_quads(
    fire: &FirePhenomenon,
    native_upgrade: bool,
    fire_additive_out: &mut Vec<GpuFxQuad>,
    dark_smoke_alpha_out: &mut Vec<GpuFxQuad>,
    ember_additive_out: &mut Vec<GpuFxQuad>,
) {
    for emitter in &fire.emitters {
        match emitter.class_kind {
            FlameClassKind::Flame02 => append_flame_emitter_quads(emitter, dark_smoke_alpha_out),
            FlameClassKind::None => {}
            FlameClassKind::Flame00 | FlameClassKind::Flame01 | FlameClassKind::Flame03 => {
                append_flame_emitter_quads(emitter, fire_additive_out);
            }
        }
    }
    if native_upgrade {
        ember_additive_out.reserve(fire.embers.len());
        for e in &fire.embers {
            ember_additive_out.push(GpuFxQuad::from_ember(e));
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

/// Appends all alive brass shell casing quads from [`ShellCasingSystem`] (`Effect/ef_cartridge.c`
/// `0x002230e0` / `0x002237b0`) into `alpha_out` (for [`FxTextureSlot::SolidWhite`], matching
/// PS2 untextured `PRIM = 0x24` flat-shaded brass polygons).
pub fn append_shell_casing_quads(shells: &ShellCasingSystem, alpha_out: &mut Vec<GpuFxQuad>) {
    alpha_out.reserve(shells.shells.len());
    for s in &shells.shells {
        if s.alive {
            alpha_out.push(GpuFxQuad::from_shell(s));
        }
    }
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
/// (for [`FxTextureSlot::Water`], `water40.tbn2` / `water00.tbn2`).
pub fn append_water_pool_quads(pools: &WaterPoolSystem, alpha_out: &mut Vec<GpuFxQuad>) {
    alpha_out.reserve(pools.ripples.len());
    for r in &pools.ripples {
        if r.active && r.rgba[3] > 0.5 && r.scale_mm[0] > 0.1 {
            alpha_out.push(GpuFxQuad::from_water_ripple(r));
        }
    }
}

/// Appends all active radial water splash droplet quads from [`WaterSplashSystem`]
/// (`Effect2/hh_class_water_splash_phenomenon_00.c` `0x00268b80`) into `alpha_out`
/// (for [`FxTextureSlot::Splash`], `sprash.tbn2`).
pub fn append_water_splash_quads(splashes: &WaterSplashSystem, alpha_out: &mut Vec<GpuFxQuad>) {
    alpha_out.reserve(splashes.droplets.len());
    for d in &splashes.droplets {
        if d.age < d.life {
            alpha_out.push(water_splash_droplet_to_quad(d));
        }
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
            Vec3::new(0.0, 800.0, 0.0),
            &mut rng,
        );
        assert_eq!(sys.droplets.len(), 6);

        let mut early = Vec::new();
        append_water_splash_quads(&sys, &mut early);
        assert_eq!(early.len(), 6);
        let early_half = early[0].basis_x[0];
        let early_alpha = early[0].color_alpha[3];

        sys.step(0.2);
        let mut later = Vec::new();
        append_water_splash_quads(&sys, &mut later);
        assert_eq!(later.len(), 6);
        assert!(later[0].basis_x[0] > early_half);
        assert!(later[0].color_alpha[3] < early_alpha);
    }

    #[test]
    fn fire_phenomenon_batches_gate_embers_on_native_upgrade() {
        let mut fire = FirePhenomenon::new_hotel_staircase(7);
        fire.step(1.0 / 30.0, false);
        let (mut add_v, mut smoke_v, mut emb_v) = (Vec::new(), Vec::new(), Vec::new());
        append_fire_phenomenon_quads(&fire, false, &mut add_v, &mut smoke_v, &mut emb_v);
        assert!(!add_v.is_empty());
        assert!(emb_v.is_empty());

        fire.step(1.0 / 30.0, true);
        let (mut add_e, mut smoke_e, mut emb_e) = (Vec::new(), Vec::new(), Vec::new());
        append_fire_phenomenon_quads(&fire, true, &mut add_e, &mut smoke_e, &mut emb_e);
        assert!(!add_e.is_empty());
        assert!(!emb_e.is_empty());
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
        append_shell_casing_quads(&shells, &mut shell_q);
        append_impact_spark_quads(&sparks, &mut spark_q);
        append_water_pool_quads(&pools, &mut pool_q);
        append_smoke_systems_quads(&[smoke], &mut smoke_q);

        assert_eq!(shell_q.len(), 1);
        assert_eq!(spark_q.len(), 2);
        assert_eq!(pool_q.len(), 1);
        assert_eq!(smoke_q.len(), 16);
    }
}

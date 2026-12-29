//! Runtime VFX state & frame dispatch for Fire/Smoke, Shell Casings, Bullet Impact Sparks,
//! Indoor/Boat Water Ripples & Splashes, and Toluca Lake Boatmask (`SH2-283`).
//!
//! Keeps `AppState` and `weather_fx.rs` lean (`AGENTS.md` §2) while ensuring strict Vanilla PS2
//! parity: modern enhancements (`SparkFlashLight`) are strictly gated behind
//! `video.enable_spark_flash_lights`. `ru21` fire & smoke match `SLUS_202.28` / `sh2pc.exe` 1:1.

use glam::Vec3;
use sh2_core::ai::creatures::insects::AmbientFlyController;
use sh2_core::collision::{CollisionWorld, EyeRayMode};
use sh2_core::combat::{WeaponGrip, SH2_ATTACK_LIST};
use sh2_core::effects::{
    FirePhenomenon, FxRng, ImpactSparkSystem, ShellCasingSystem, ShellWeaponKind, SmokeSystem,
    SquashedCreeperDecalSystem, WaterPoolSystem, WaterSplashSystem,
};
use sh2_renderer::effects::{
    append_fire_phenomenon_quads, append_impact_spark_quads, append_shell_casing_quads,
    append_smoke_systems_quads, append_squashed_creeper_quads, append_water_pool_quads,
    append_water_splash_quads, solid_white_fx_slot, FxTextureSlot, GpuFxQuad, ShellCasingLighting,
};

/// `HH_Effect_Object_WaterSplash_Impact_Post` (`SLUS_202.28` `0x0025adc0` line 304):
/// vertical position offset (`y - 50.0` mm) applied to footstep/oar water splash posts.
pub(crate) const WATER_SPLASH_IMPACT_Y_OFFSET_MM: f32 = -50.0;

/// `HH_Effect_Object_WaterSplash_Impact_Post` (`SLUS_202.28` `0x0025adc0` lines 302, 305):
/// base impact velocity `0x0036ed30 = (0.0, -2500.0, 0.0)` with `y -= 50.0` (`-2550.0` mm/s).
pub(crate) const WATER_SPLASH_IMPACT_VEL_MM_S: [f32; 3] = [0.0, -2550.0, 0.0];

/// Reusable runtime state & zero-allocation GPU scratch buffers for `SH2-283` VFX systems.
#[derive(Default)]
pub(crate) struct RuntimeVfxState {
    /// Lakeview Hotel Otherworld Angela staircase fire (`stg_hotel_fire.c` / `ru21`).
    pub fire_phenomenon: Option<FirePhenomenon>,
    /// Room code for which `fire_phenomenon` was instantiated.
    pub fire_room_code: String,
    /// Active rising smoke bursts (`Effect/ef_smoke.c`).
    pub smoke_systems: Vec<SmokeSystem>,
    /// Active brass shell casings (`Effect/ef_cartridge.c`).
    pub shell_casings: ShellCasingSystem,
    /// Active bullet impact sparks (`Effect/ef_sparks.c`).
    pub impact_sparks: ImpactSparkSystem,
    /// Active concentric water ripples (`Effect2/hh_class_water_pool_00.c`).
    pub water_pools: WaterPoolSystem,
    /// Active 6-droplet radial water splashes (`Effect2/hh_class_water_splash_phenomenon_00.c`).
    pub water_splashes: WaterSplashSystem,
    /// Persistent room-scoped squashed Creeper 2D decals (`enEfctSetTYU2D` `0x00150590`).
    pub squashed_creepers: SquashedCreeperDecalSystem,
    /// Enemy IDs of Creepers that have already emitted a squashed 2D decal in the current room.
    pub squashed_creeper_ids: Vec<u32>,
    /// Ambient room flies (`Enemy/en_fly.c` `0x001db2a0`, `stg_tgs_trial.c:1555`).
    pub ambient_flies: Vec<AmbientFlyController>,
    /// Room code for which `ambient_flies` were spawned.
    pub ambient_fly_room_code: String,
    /// Prevents re-triggering `EFCTSetDramaDemoAngelaPapa` (`0x0013c360`) on subsequent cutscene frames.
    pub angela_papa_glass_triggered: bool,

    pub fire_additive_scratch: Vec<GpuFxQuad>,
    pub fire_dark_smoke_scratch: Vec<GpuFxQuad>,
    pub smoke_scratch: Vec<GpuFxQuad>,
    pub shell_scratch: Vec<GpuFxQuad>,
    pub spark_scratch: Vec<GpuFxQuad>,
    pub water_pool_scratch: Vec<GpuFxQuad>,
    pub water_splash_scratch: Vec<GpuFxQuad>,
    pub squashed_creeper_scratch: Vec<GpuFxQuad>,
}

impl RuntimeVfxState {
    /// Clears all transient per-room VFX (called on room transitions and exit to Title).
    pub(crate) fn clear_room_vfx(&mut self) {
        self.fire_phenomenon = None;
        self.fire_room_code.clear();
        self.smoke_systems.clear();
        self.shell_casings.shells.clear();
        self.impact_sparks.sparks.clear();
        self.impact_sparks.flashes.clear();
        self.water_pools.ripples.clear();
        self.water_splashes.droplets.clear();
        self.squashed_creepers.clear();
        self.squashed_creeper_ids.clear();
        self.ambient_flies.clear();
        self.ambient_fly_room_code.clear();
        self.angela_papa_glass_triggered = false;
    }
}

/// Returns `true` when `room_code` is Angela's burning staircase (`Stage 47`, `stg_hotel_fire`,
/// `ru21` in `sh2-core/src/room_loader/descriptors.rs`).
#[inline]
pub(crate) fn is_hotel_fire_room(room_code: &str) -> bool {
    room_code.eq_ignore_ascii_case("ru21")
}

/// Ensures [`RuntimeVfxState::fire_phenomenon`] is active in Angela's burning staircase (`ru21`)
/// and cleared when leaving that room.
pub(crate) fn sync_hotel_fire_for_room(vfx: &mut RuntimeVfxState, current_room: &str) {
    if is_hotel_fire_room(current_room) {
        if vfx.fire_phenomenon.is_none() || !vfx.fire_room_code.eq_ignore_ascii_case(current_room) {
            vfx.fire_phenomenon = Some(FirePhenomenon::new_hotel_staircase(0x5348_3247));
            vfx.fire_room_code = current_room.to_owned();
        }
    } else if vfx.fire_phenomenon.is_some() {
        vfx.fire_phenomenon = None;
        vfx.fire_room_code.clear();
    }
}

/// Maps an equipped [`WeaponGrip`] to its `Effect/ef_cartridge.c` [`ShellWeaponKind`]
/// (`EFCTSetDischargeCartridge` `0x00222420`: `1 = Handgun`, `2 = Shotgun`, `3 = Rifle`).
#[inline]
pub(crate) const fn shell_weapon_kind(weapon: WeaponGrip) -> Option<ShellWeaponKind> {
    match weapon {
        WeaponGrip::Handgun | WeaponGrip::MariaRevolver => Some(ShellWeaponKind::Handgun),
        WeaponGrip::Shotgun => Some(ShellWeaponKind::Shotgun),
        WeaponGrip::HuntingRifle => Some(ShellWeaponKind::Rifle),
        _ => None,
    }
}

/// Returns the exact `SLUS_202.28` `SH2_ATTACK_LIST` firearm `max_range` in PS2 mm for `weapon`
/// (`Handgun` / `MariaRevolver` = `7500.0`, `Shotgun` = `5000.0`, `HuntingRifle` = `9000.0`).
#[inline]
pub(crate) const fn firearm_max_range_mm(weapon: WeaponGrip) -> f32 {
    match weapon {
        WeaponGrip::Handgun => SH2_ATTACK_LIST[1].max_range,
        WeaponGrip::Shotgun => SH2_ATTACK_LIST[4].max_range,
        WeaponGrip::HuntingRifle => SH2_ATTACK_LIST[6].max_range,
        WeaponGrip::MariaRevolver => SH2_ATTACK_LIST[25].max_range,
        _ => 0.0,
    }
}

/// Computes the exact `EFCTSetDischargeCartridge` (`SLUS_202.28` `0x00222420` lines 53–108)
/// breech ejection position from `weapon_start` (`shGetJamesWeaponStartPos` `0x00120510`) and
/// `weapon_end` (`shGetJamesWeaponEndPos` `0x00120540`):
/// - Handgun (`param_1 == 1`): `0.6 * start + 0.4 * end` (`0x3f19999a`, `0x3ecccccd`)
/// - Shotgun (`param_1 == 2`): `start + (start - end) * -0.33` (`0xbea8f5c3`)
/// - Rifle (`param_1 == 3`): `start + (start - end) * -0.1` (`0xbdcccccd`)
#[inline]
#[must_use]
pub(crate) fn cartridge_breech_pos(
    weapon_start: Vec3,
    weapon_end: Vec3,
    kind: ShellWeaponKind,
) -> Vec3 {
    match kind {
        ShellWeaponKind::Handgun => weapon_start * 0.6 + weapon_end * 0.4,
        ShellWeaponKind::Shotgun => weapon_start + (weapon_start - weapon_end) * -0.33,
        ShellWeaponKind::Rifle => weapon_start + (weapon_start - weapon_end) * -0.1,
    }
}

/// Emits an ejected brass shell casing (`EFCTSetDischargeCartridge` `0x00222420`) and, when a
/// shot hits room geometry (`.cld` wall or floor via `clCheckHitEyes` `0x00138ea0`), spawns
/// metallic bullet impact sparks (`Effect/ef_sparks.c` `0x00232c00`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn emit_firearm_ballistic_fx(
    vfx: &mut RuntimeVfxState,
    weapon: WeaponGrip,
    weapon_start_pos: Vec3,
    muzzle_pos: Vec3,
    muzzle_dir: Vec3,
    max_range_mm: f32,
    hit_enemy: bool,
    collision: Option<&CollisionWorld>,
    enable_spark_flash_lights: bool,
    rng: &mut FxRng,
) {
    let Some(shell_kind) = shell_weapon_kind(weapon) else {
        return;
    };

    let breech_pos = cartridge_breech_pos(weapon_start_pos, muzzle_pos, shell_kind);
    vfx.shell_casings.spawn_shell(breech_pos, shell_kind, rng);

    if !hit_enemy && max_range_mm > 0.0 {
        if let Some(col) = collision {
            let dir = muzzle_dir.normalize_or(Vec3::Z);
            let target = muzzle_pos + dir * max_range_mm;
            if let Some(hit) = col.check_hit_eyes(muzzle_pos, target, EyeRayMode::NoThru, None, &[])
            {
                vfx.impact_sparks
                    .spawn_impact(hit.point, enable_spark_flash_lights, rng);
            }
        }
    }
}

/// Spawns concentric water ripples (`hh_class_water_pool_00.c`) and a 6-droplet radial splash
/// (`hh_class_water_splash_phenomenon_00.c`) at `world_pos` for wet footsteps or rowboat oar dips.
pub(crate) fn emit_water_step_or_oar_fx(
    vfx: &mut RuntimeVfxState,
    world_pos: Vec3,
    impact_vel: Vec3,
    rng: &mut FxRng,
) {
    vfx.water_pools.spawn_ripple(world_pos, rng);
    vfx.water_splashes
        .spawn_footstep_splash(world_pos, impact_vel, rng);
}

/// Steps all [`RuntimeVfxState`] simulations by `dt_secs` and populates its reusable GPU quad
/// scratch buffers, ready to append into `BillboardFxPipeline` additive and alpha draw batches.
pub(crate) fn step_and_build_vfx_quads(
    vfx: &mut RuntimeVfxState,
    current_room: &str,
    floor_y_mm: f32,
    dt_secs: f32,
    shell_lighting: &ShellCasingLighting,
) {
    sync_hotel_fire_for_room(vfx, current_room);

    vfx.fire_additive_scratch.clear();
    vfx.fire_dark_smoke_scratch.clear();
    if let Some(ref mut fire) = vfx.fire_phenomenon {
        fire.step(dt_secs);
        append_fire_phenomenon_quads(
            fire,
            &mut vfx.fire_additive_scratch,
            &mut vfx.fire_dark_smoke_scratch,
        );
    }

    vfx.smoke_scratch.clear();
    if !vfx.smoke_systems.is_empty() {
        for sys in &mut vfx.smoke_systems {
            sys.step(dt_secs);
        }
        vfx.smoke_systems.retain(|s| !s.is_finished());
        append_smoke_systems_quads(&vfx.smoke_systems, &mut vfx.smoke_scratch);
    }

    vfx.shell_scratch.clear();
    if !vfx.shell_casings.shells.is_empty() {
        vfx.shell_casings.step(dt_secs, floor_y_mm);
        append_shell_casing_quads(&vfx.shell_casings, shell_lighting, &mut vfx.shell_scratch);
    }

    vfx.spark_scratch.clear();
    if !vfx.impact_sparks.sparks.is_empty() || !vfx.impact_sparks.flashes.is_empty() {
        vfx.impact_sparks.step(dt_secs);
        append_impact_spark_quads(&vfx.impact_sparks, &mut vfx.spark_scratch);
    }

    vfx.water_pool_scratch.clear();
    if !vfx.water_pools.ripples.is_empty() {
        vfx.water_pools.step(dt_secs);
        append_water_pool_quads(
            &vfx.water_pools,
            &shell_lighting.spotlight,
            &mut vfx.water_pool_scratch,
        );
    }

    vfx.water_splash_scratch.clear();
    if !vfx.water_splashes.droplets.is_empty() {
        vfx.water_splashes.step(dt_secs);
        append_water_splash_quads(
            &vfx.water_splashes,
            &shell_lighting.spotlight,
            &mut vfx.water_splash_scratch,
        );
    }

    vfx.squashed_creeper_scratch.clear();
    if !vfx.squashed_creepers.is_empty() {
        append_squashed_creeper_quads(
            &vfx.squashed_creepers,
            shell_lighting,
            &mut vfx.squashed_creeper_scratch,
        );
    }
}

/// Appends non-empty [`RuntimeVfxState`] GPU batches into `additive_batches` and `alpha_batches`.
pub(crate) fn push_vfx_draw_batches<'a>(
    vfx: &'a RuntimeVfxState,
    additive_batches: &mut Vec<(FxTextureSlot, &'a [GpuFxQuad])>,
    alpha_batches: &mut Vec<(FxTextureSlot, &'a [GpuFxQuad])>,
) {
    if !vfx.fire_additive_scratch.is_empty() {
        additive_batches.push((FxTextureSlot::Fire, &vfx.fire_additive_scratch));
    }
    if !vfx.spark_scratch.is_empty() {
        additive_batches.push((FxTextureSlot::Spark, &vfx.spark_scratch));
    }
    if !vfx.water_splash_scratch.is_empty() {
        // `HH_Class_Prefix_Water_20` (`SLUS_202.28` `0x00266a10`: `ALPHA_1 = 0x8000000048`;
        // retail PC `sh2pc.exe` class `0x13` `0x004d6280` -> `0x004d5e68..0x004d5e7f`:
        // `D3DBLEND_SRCALPHA, D3DBLEND_ONE`, spawned by class `0x12` `0x004e8df9`).
        additive_batches.push((FxTextureSlot::Splash, &vfx.water_splash_scratch));
    }

    if !vfx.fire_dark_smoke_scratch.is_empty() {
        // `HH_Class_Prefix_Smoke_00` (`SLUS_202.28` `0x00282ca0`): `ALPHA_1 = 0x8000000044`, `playable0.tbn2`.
        alpha_batches.push((FxTextureSlot::Smoke, &vfx.fire_dark_smoke_scratch));
    }
    if !vfx.smoke_scratch.is_empty() {
        alpha_batches.push((FxTextureSlot::Smoke, &vfx.smoke_scratch));
    }
    if !vfx.shell_scratch.is_empty() {
        alpha_batches.push((solid_white_fx_slot(), &vfx.shell_scratch));
    }
    if !vfx.water_pool_scratch.is_empty() {
        alpha_batches.push((FxTextureSlot::Water, &vfx.water_pool_scratch));
    }
    if !vfx.squashed_creeper_scratch.is_empty() {
        alpha_batches.push((
            FxTextureSlot::SquashedCreeper,
            &vfx.squashed_creeper_scratch,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_core::collision::CollisionWorld;

    #[test]
    fn hotel_fire_activates_in_ru21_and_clears_elsewhere() {
        let mut vfx = RuntimeVfxState::default();
        sync_hotel_fire_for_room(&mut vfx, "er01");
        assert!(vfx.fire_phenomenon.is_none());

        sync_hotel_fire_for_room(&mut vfx, "ru21");
        assert!(vfx.fire_phenomenon.is_some());

        step_and_build_vfx_quads(
            &mut vfx,
            "ru21",
            0.0,
            1.0 / 30.0,
            &ShellCasingLighting::default(),
        );
        assert!(!vfx.fire_additive_scratch.is_empty());
        assert!(!vfx.fire_dark_smoke_scratch.is_empty());
        assert!(vfx.fire_additive_scratch.len() <= 1390);
        assert!(vfx.fire_dark_smoke_scratch.len() <= 156);

        let (mut add_b, mut alpha_b) = (Vec::new(), Vec::new());
        push_vfx_draw_batches(&vfx, &mut add_b, &mut alpha_b);
        assert!(alpha_b.iter().any(|(slot, q)| *slot == FxTextureSlot::Smoke
            && q.len() == vfx.fire_dark_smoke_scratch.len()));

        sync_hotel_fire_for_room(&mut vfx, "ru22");
        assert!(vfx.fire_phenomenon.is_none());
    }

    #[test]
    fn ballistic_fx_spawns_shell_and_wall_impact_sparks() {
        let mut vfx = RuntimeVfxState::default();
        let mut rng = FxRng::new(42);
        let world = CollisionWorld::create_synthetic_room(4000.0, 4000.0, 2600.0, 400.0, 400.0);

        let start = Vec3::new(0.0, -1100.0, -200.0);
        let end = Vec3::new(0.0, -1100.0, 0.0);
        emit_firearm_ballistic_fx(
            &mut vfx,
            WeaponGrip::Handgun,
            start,
            end,
            Vec3::Z,
            firearm_max_range_mm(WeaponGrip::Handgun),
            false,
            Some(&world),
            true,
            &mut rng,
        );
        assert_eq!(vfx.shell_casings.shells.len(), 1);
        assert!((vfx.shell_casings.shells[0].pos.z - (-120.0)).abs() < 1e-3);
        assert_eq!(vfx.impact_sparks.sparks.len(), 2);
        assert_eq!(vfx.impact_sparks.flashes.len(), 1);
    }

    #[test]
    fn water_step_emits_ripple_and_ten_droplets() {
        let mut vfx = RuntimeVfxState::default();
        let mut rng = FxRng::new(13);
        emit_water_step_or_oar_fx(&mut vfx, Vec3::ZERO, Vec3::new(0.0, 800.0, 0.0), &mut rng);
        assert_eq!(vfx.water_pools.ripples.len(), 1);
        assert_eq!(vfx.water_splashes.droplets.len(), 10);
    }
}

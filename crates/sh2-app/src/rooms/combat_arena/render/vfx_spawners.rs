//! Runtime spawners for Eddie gunfire/casings, squashed Creeper 2D decals, Ambient Flies,
//! Broken Glass bursts, and Rising Smoke bursts (`SH2-398`).
//!
//! # Ground Truth (`SLUS_202.28`)
//! - Eddie GunFire & Casings: `enEDBSetGunFire` (`0x0014d780` -> `EFCTSetGunFireEddie` `0x0013c0d0`)
//!   and `enEDBSetCartridge` (`0x0014d8a0` -> `EFCTSetDischargeCartridgeEddie` `0x00222940`, 6 shells).
//! - Squashed Creeper 2D Decal: `enTYUCtrlDead` (`0x00166870`, `en_tyu.c:950`) ->
//!   `enEfctSetTYU2D` (`0x00150590`) / `enEfctDrawTYU2D` (`0x00150630`).
//! - Ambient Fly: `flyInit` (`0x001db2a0`, `Enemy/en_fly.c`) spawned in Brookhaven Hospital room
//!   `0x3a` (`hp58`, `stg_tgs_trial.c:1554-1555`) at `0x00355fb0 = (-140000.0, -800.0, 17500.0)` mm.
//! - Broken Glass & Smoke: `EFCTSetDramaDemoAngelaPapa` (`0x0013c360`) -> `EFCTSetBrokenGlass`
//!   (`0x0013c3f0`) at `0x002a99f0 = (19799.402, -290.5385, 61208.95)` mm, dir `0x002a9a00 =
//!   (0.491818, -0.790657, -0.364660)` + `EFCTSetSmoke` (`0x0013c4e0`) at `origin + (0, 50, 0)` mm.

use crate::rooms::combat_arena::render::skinning::SkinnedEnemyDraw;
use crate::state::AppState;
use glam::Vec3;
use sh2_core::ai::creatures::insects::{sh_sway_1f, AmbientFlyController};
use sh2_core::ai::ActiveEnemy;
use sh2_core::cutscene::CS_PS_ANGELA_BOSS_START_DEMO_NO;
use sh2_core::effects::{GunFxWeaponKind, SmokeSystem};
use sh2_renderer::effects::GpuFxQuad;

/// `SLUS_202.28` `enEDBSetGunFire` (`0x0014d780`, `en_edb.c:2094-2095`): skeleton bone indices
/// `0x1e` (`30`) and `0x1f` (`31`) averaged to locate Eddie's revolver hand anchor.
pub(crate) const EDDIE_GUN_BONE_A: usize = 0x1e;
/// `SLUS_202.28` `enEDBSetGunFire` (`0x0014d780:2095`) & `enEDBSetCartridge` (`0x0014d8a0:2146`):
/// skeleton bone index `0x1f` (`31`).
pub(crate) const EDDIE_GUN_BONE_B: usize = 0x1f;

/// Extracts a character-local bone translation (`enGetSkeletonVector` `SLUS_202.28` `0x00146120`)
/// from a column-major world-space bone matrix in [`SkinnedEnemyDraw::world_bone_matrices`].
///
/// Inverse-rotates `(world_bone_pos - skinned.pos)` by `-skinned.yaw` so it matches the local
/// coordinates expected by `EddieController::gun_fire_world_pose` and
/// `EddieController::cartridge_eject_world_pos`. Returns [`Vec3::ZERO`] if `bone_idx` is absent.
#[must_use]
pub(crate) fn extract_enemy_local_bone(skinned: &SkinnedEnemyDraw, bone_idx: usize) -> Vec3 {
    let Some(m) = skinned.world_bone_matrices.get(bone_idx) else {
        return Vec3::ZERO;
    };
    let bone_world = Vec3::new(m[3][0], m[3][1], m[3][2]);
    let dw = bone_world - skinned.pos;
    let (sin_y, cos_y) = skinned.yaw.sin_cos();
    Vec3::new(
        dw.x * cos_y - dw.z * sin_y,
        dw.y,
        dw.x * sin_y + dw.z * cos_y,
    )
}

/// `SLUS_202.28` `0x00355fb0` (`stg_tgs_trial.c:1555`): Brookhaven Hospital Room `0x3a` (`hp58`)
/// `flyInit` world origin in PS2 mm.
pub(crate) const AMBIENT_FLY_HP58_ORIGIN_MM: Vec3 = Vec3::new(-140_000.0, -800.0, 17_500.0);

/// `SLUS_202.28` `0x002a99f0` (`EFCTSetDramaDemoAngelaPapa` `0x0013c360`): broken glass origin in PS2 mm.
pub(crate) const ANGELA_PAPA_GLASS_ORIGIN_MM: Vec3 = Vec3::new(19_799.402, -290.538_5, 61_208.95);

/// `SLUS_202.28` `0x002a9a00` (`EFCTSetDramaDemoAngelaPapa` `0x0013c360`): broken glass velocity direction.
pub(crate) const ANGELA_PAPA_GLASS_DIR: Vec3 = Vec3::new(0.491_818, -0.790_657, -0.364_66);

/// `SLUS_202.28` `EFCTSetDramaDemoAngelaPapa` (`0x0013c360:269`): `+50.0` mm Y offset applied
/// before calling `EFCTSetSmoke(&uStack_40, 2)`.
pub(crate) const ANGELA_PAPA_SMOKE_Y_OFFSET_MM: f32 = 50.0;

/// Returns `true` when `room_code` is Brookhaven Hospital Room `0x3a` (`hp58`), where
/// `stg_tgs_trial.c:1554-1555` spawns `flyInit(0x355fb0)`.
#[inline]
pub(crate) fn is_ambient_fly_room(room_code: &str) -> bool {
    room_code.eq_ignore_ascii_case("hp58")
}

/// Polls all runtime VFX spawners for the current frame:
/// 1. Eddie boss revolver muzzle flash & 6-shell reload ejection (`en_edb.c:2130,2159`),
/// 2. Squashed Creeper 2D decals on Creeper death (`en_tyu.c:950`),
/// 3. `EFCTSetDramaDemoAngelaPapa` (`0x0013c360`) broken glass + rising smoke during
///    `CS_PS_ANGELA_BOSS_START` (`demo_no == 67`),
/// 4. `AmbientFlyController` (`en_fly.c`) in Brookhaven Hospital room `hp58`.
pub(crate) fn poll_runtime_vfx_spawners(state: &mut AppState, dt_secs: f32) {
    poll_eddie_and_creeper_vfx(state);
    sync_drama_demo_glass_and_smoke(state);
    sync_and_step_ambient_flies(state, dt_secs);
}

fn poll_eddie_and_creeper_vfx(state: &mut AppState) {
    let skinned_enemies = &state.skinned_enemies_scratch[..state.skinned_enemies_count];
    for enemy in &mut state.combat_arena.ai.enemies {
        match &mut enemy.controller {
            ActiveEnemy::Eddie(eddie) => {
                if eddie.gun_fire_fx_event || eddie.cartridge_eject_fx_event {
                    let skinned = skinned_enemies.iter().find(|s| s.enemy_id == eddie.id);
                    let bone_30 = skinned.map_or(Vec3::ZERO, |s| {
                        extract_enemy_local_bone(s, EDDIE_GUN_BONE_A)
                    });
                    let bone_31 = skinned.map_or(Vec3::ZERO, |s| {
                        extract_enemy_local_bone(s, EDDIE_GUN_BONE_B)
                    });
                    if eddie.gun_fire_fx_event {
                        eddie.gun_fire_fx_event = false;
                        let (muzzle_pos, muzzle_dir) = eddie.gun_fire_world_pose(bone_30, bone_31);
                        state.gun_fx_system.spawn_gunshot(
                            muzzle_pos,
                            muzzle_dir,
                            GunFxWeaponKind::Handgun,
                            false,
                            true,
                            &mut state.fx_rng,
                        );
                    }
                    if eddie.cartridge_eject_fx_event {
                        eddie.cartridge_eject_fx_event = false;
                        let eject_pos = eddie.cartridge_eject_world_pos(bone_31);
                        state.vfx.shell_casings.spawn_eddie_revolver_casings(
                            eject_pos,
                            eddie.yaw,
                            &mut state.fx_rng,
                        );
                    }
                }
            }
            ActiveEnemy::Creeper(creeper)
                if creeper.stats.health <= 0.0
                    && !state.vfx.squashed_creeper_ids.contains(&creeper.id) =>
            {
                state.vfx.squashed_creeper_ids.push(creeper.id);
                state
                    .vfx
                    .squashed_creepers
                    .spawn(creeper.position, Vec3::new(0.0, creeper.yaw, 0.0));
            }
            _ => {}
        }
    }
}

fn sync_drama_demo_glass_and_smoke(state: &mut AppState) {
    let in_angela_papa_demo = state.drama_demo_session.as_ref().is_some_and(|s| {
        s.player.locks_gameplay_input() && s.player.info.demo_no == CS_PS_ANGELA_BOSS_START_DEMO_NO
    });
    if in_angela_papa_demo && !state.vfx.angela_papa_glass_triggered {
        state.vfx.angela_papa_glass_triggered = true;
        trigger_angela_papa_glass_and_smoke(state);
    } else if !in_angela_papa_demo {
        state.vfx.angela_papa_glass_triggered = false;
    }
}

/// Triggers `EFCTSetDramaDemoAngelaPapa` (`SLUS_202.28` `0x0013c360`):
/// spawns an `ef_broken_glass.c` 300-shard window burst (`0x0013c3f0`) + `ef_smoke.c` rising
/// smoke burst (`0x0013c4e0`) at the exact PS2 coordinates.
pub(crate) fn trigger_angela_papa_glass_and_smoke(state: &mut AppState) {
    state.glass_system.trigger_window_burst(
        ANGELA_PAPA_GLASS_ORIGIN_MM,
        ANGELA_PAPA_GLASS_DIR,
        &mut state.fx_rng,
    );
    let smoke_origin =
        ANGELA_PAPA_GLASS_ORIGIN_MM + Vec3::new(0.0, ANGELA_PAPA_SMOKE_Y_OFFSET_MM, 0.0);
    state
        .vfx
        .smoke_systems
        .push(SmokeSystem::new(smoke_origin, &mut state.fx_rng));
}

fn sync_and_step_ambient_flies(state: &mut AppState, dt_secs: f32) {
    let current_room = state.sim_core.scenario.current_room.as_str();
    if is_ambient_fly_room(current_room) {
        if state.vfx.ambient_flies.is_empty()
            || !state
                .vfx
                .ambient_fly_room_code
                .eq_ignore_ascii_case(current_room)
        {
            state.vfx.ambient_flies.clear();
            state
                .vfx
                .ambient_flies
                .push(AmbientFlyController::new(AMBIENT_FLY_HP58_ORIGIN_MM, 0.0));
            state.vfx.ambient_fly_room_code = current_room.to_owned();
        }
        let mut sway_seed = state.fx_rng.next_u32();
        for fly in &mut state.vfx.ambient_flies {
            let sway_y = sh_sway_1f(&mut sway_seed, -25.0, 0.1);
            let sway_yaw = sh_sway_1f(&mut sway_seed, -0.034_906_585, 0.1);
            fly.update(sway_y, sway_yaw, dt_secs);
        }
    } else if !state.vfx.ambient_flies.is_empty() {
        state.vfx.ambient_flies.clear();
        state.vfx.ambient_fly_room_code.clear();
    }
}

/// Appends active [`AmbientFlyController`] billboards (`en_fly.c`) to `insect_quads` (`fly1.tbn2`).
pub(crate) fn append_ambient_fly_quads(
    flies: &[AmbientFlyController],
    insect_quads: &mut Vec<GpuFxQuad>,
) {
    for fly in flies {
        insect_quads.push(GpuFxQuad::from_ambient_fly(fly));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambient_fly_room_matches_hp58_case_insensitively() {
        assert!(is_ambient_fly_room("hp58"));
        assert!(is_ambient_fly_room("HP58"));
        assert!(!is_ambient_fly_room("hp57"));
    }

    #[test]
    fn append_ambient_fly_quads_emits_fly1_billboard() {
        let mut fly = AmbientFlyController::new(AMBIENT_FLY_HP58_ORIGIN_MM, 0.0);
        fly.update(5.0, 0.01, 1.0 / 30.0);
        let mut quads = Vec::new();
        append_ambient_fly_quads(&[fly], &mut quads);
        assert_eq!(quads.len(), 1);
        assert_eq!(quads[0].pos_mode[3], 0.0);
    }

    #[test]
    fn extract_eddie_bones_30_31_places_muzzle_and_casings_at_hand_height() {
        use sh2_core::ai::creatures::eddie::EddieController;
        use sh2_core::ai::creatures::EnemySpecies;
        use sh2_core::ai::sensory::DifficultyLevel;

        let yaw = 0.7_f32;
        let eddie_pos = Vec3::new(1000.0, 0.0, -2000.0);
        let eddie = EddieController::new(42, eddie_pos, yaw, true, DifficultyLevel::Normal);

        // Simulated hand/revolver bones `0x1e` (30) & `0x1f` (31) at ~`-1200` mm hand height.
        let b30_local = Vec3::new(140.0, -1180.0, 260.0);
        let b31_local = Vec3::new(150.0, -1220.0, 310.0);
        let (s, c) = yaw.sin_cos();
        let to_world = |l: Vec3| eddie_pos + Vec3::new(l.x * c + l.z * s, l.y, -l.x * s + l.z * c);
        let mut world_bones = vec![glam::Mat4::IDENTITY.to_cols_array_2d(); 32];
        world_bones[EDDIE_GUN_BONE_A] =
            glam::Mat4::from_translation(to_world(b30_local)).to_cols_array_2d();
        world_bones[EDDIE_GUN_BONE_B] =
            glam::Mat4::from_translation(to_world(b31_local)).to_cols_array_2d();

        let skinned = SkinnedEnemyDraw {
            enemy_id: 42,
            species: EnemySpecies::Eddie,
            pos: eddie_pos,
            yaw,
            skin_matrices: Vec::new(),
            world_bone_matrices: world_bones,
        };

        let ex30 = extract_enemy_local_bone(&skinned, EDDIE_GUN_BONE_A);
        let ex31 = extract_enemy_local_bone(&skinned, EDDIE_GUN_BONE_B);
        assert!((ex30 - b30_local).length() < 1e-3);
        assert!((ex31 - b31_local).length() < 1e-3);

        let (muzzle_pos, _dir) = eddie.gun_fire_world_pose(ex30, ex31);
        let eject_pos = eddie.cartridge_eject_world_pos(ex31);
        // Muzzle Y = (-1180 + -1220)/2 - 75 = -1275 mm; Eject Y = -1220 - 40 = -1260 mm (well above floor 0).
        assert!((muzzle_pos.y - (-1275.0)).abs() < 1e-3);
        assert!((eject_pos.y - (-1260.0)).abs() < 1e-3);
    }
}

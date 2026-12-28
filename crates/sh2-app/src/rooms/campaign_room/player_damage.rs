//! Thin `sh2-app` consumer for scripted mid-room player damage & knockback
//! (`shBattleSetDamage` / retail PC `sh2pc.exe` `FUN_00545330` `0x00545330`, e.g. Stage 47
//! `ru21` `ev_prog[2]` `0x00575580`: `attack_kind = 0x3e`, `hp_ratio = 0.05`,
//! `knockback_mm = [0.0, 0.0, -250.0]`).

use crate::state::AppState;
use sh2_core::campaign::ScriptedPlayerDamage;
use sh2_core::collision::{CollisionConfig, CollisionWorld};
use sh2_core::combat::{CombatController, CombatMode};
use sh2_core::endings::PlayingInfo;

/// Applies a [`ScriptedPlayerDamage`] command cleanly without requiring a GPU `AppState`,
/// syncing `scenario_hp`, `playing_info`, and collision-resolved knockback on recoil entry.
#[allow(clippy::too_many_arguments)]
pub(super) fn apply_scripted_player_damage_core(
    player: &mut CombatController,
    scenario_hp: &mut f32,
    _scenario_pos: &mut glam::Vec3,
    _arena_pos: &mut glam::Vec3,
    playing_info: &mut PlayingInfo,
    _collision: &CollisionWorld,
    _collision_cfg: &CollisionConfig,
    rng_seed: u32,
    dmg: ScriptedPlayerDamage,
) {
    let prev_hp = player.health;
    let prev_mode = player.mode;
    let damage_hp = player.max_health * dmg.hp_ratio;
    player.apply_damage_with_attack_id(
        damage_hp,
        false,
        Some(u32::from(dmg.attack_kind)),
        rng_seed,
    );
    let new_hp = player.health;
    if new_hp < prev_hp {
        playing_info.record_james_damage(prev_hp - new_hp);
    }
    *scenario_hp = new_hp;
    let entered_recoil = !matches!(prev_mode, CombatMode::Hurt | CombatMode::Dying)
        && matches!(player.mode, CombatMode::Hurt | CombatMode::Dying);
    if entered_recoil && player.mode == CombatMode::Hurt {
        // `sh2pc.exe` `FUN_00545330` (`0x00545330`) stores `knockback_mm` (`[0, 0, -250.0]` at
        // `+0x104..+0x10c`) as the recoil direction; `FUN_005594b0` (`0x005594b0`) slides James
        // smoothly at `600.0 mm/s` across frames `< 5` @ 30 Hz (`100.0 mm` total) instead of
        // teleporting `250.0 mm` in a single frame.
        player.arm_hurt_recoil(glam::Vec3::from_array(dmg.knockback_mm), dmg.attack_kind);
    }
}

/// Applies a [`ScriptedPlayerDamage`] command to `state.combat_arena.player`, syncing
/// `ScenarioState::health`, `PlayingInfo` damage telemetry, and collision-resolved knockback.
pub(super) fn apply_scripted_player_damage(state: &mut AppState, dmg: ScriptedPlayerDamage) {
    let seed = state.sim_core.tick_counter as u32;
    apply_scripted_player_damage_core(
        &mut state.combat_arena.player,
        &mut state.sim_core.scenario.health,
        &mut state.sim_core.scenario.player_position,
        &mut state.combat_arena.player_position,
        &mut state.sim_core.scenario.playing_info,
        &state.sim_core.collision,
        &state.sim_core.collision_config,
        seed,
        dmg,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ru21_fire_wall_damage_applies_5pct_recoil_sfx_and_knockback() {
        let collision =
            CollisionWorld::create_synthetic_room(10_000.0, 10_000.0, 3_000.0, 0.0, 0.0);
        let cfg = CollisionConfig::default();
        let mut player = CombatController::new(false, false);
        player.max_health = 100.0;
        player.health = 100.0;
        let mut scenario_hp = 100.0;
        let mut scenario_pos = glam::Vec3::ZERO;
        let mut arena_pos = glam::Vec3::ZERO;
        let mut playing_info = PlayingInfo::default();

        apply_scripted_player_damage_core(
            &mut player,
            &mut scenario_hp,
            &mut scenario_pos,
            &mut arena_pos,
            &mut playing_info,
            &collision,
            &cfg,
            1,
            ScriptedPlayerDamage {
                attack_kind: 0x3e,
                hp_ratio: 0.05,
                knockback_mm: [0.0, 0.0, -250.0],
            },
        );
        assert!((player.health - 95.0).abs() < 1e-4);
        assert!((scenario_hp - 95.0).abs() < 1e-4);
        assert_eq!(player.mode, CombatMode::Hurt);
        assert!(matches!(player.pending_sfx, Some(0x2b0c..=0x2b0e)));
        // `FUN_00545330` + `FUN_005594b0` must NOT teleport `-250.0 mm` on entry; it arms
        // smooth `-Z` recoil at `600.0 mm/s` across `5` frames @ 30 Hz (`10` ticks @ 60 Hz = `-100.0 mm`).
        assert_eq!(scenario_pos.z, 0.0);
        assert_eq!(arena_pos.z, 0.0);
        let mut recoil = player.hurt_recoil.expect("0x3e must arm smooth recoil");
        for _ in 0..10 {
            let disp = recoil.step(1.0 / 60.0);
            scenario_pos =
                collision.resolve_character_movement(scenario_pos, scenario_pos + disp, &cfg);
        }
        assert!(
            (scenario_pos.z - (-100.0)).abs() < 1e-2,
            "expected smooth -100.0 mm recoil over 10 ticks, got {}",
            scenario_pos.z
        );
        assert_eq!(recoil.active_velocity(), glam::Vec3::ZERO);
        arena_pos = scenario_pos;
        assert!((playing_info.jms_damage_total - 5.0).abs() < 1e-4);

        // Fatal blow emits `0x2b10` (`11024`) and enters `CombatMode::Dying`.
        player.health = 3.0;
        player.invulnerability_timer = 0.0;
        player.mode = CombatMode::Free;
        apply_scripted_player_damage_core(
            &mut player,
            &mut scenario_hp,
            &mut scenario_pos,
            &mut arena_pos,
            &mut playing_info,
            &collision,
            &cfg,
            2,
            ScriptedPlayerDamage {
                attack_kind: 0x3e,
                hp_ratio: 0.05,
                knockback_mm: [0.0, 0.0, -250.0],
            },
        );
        assert_eq!(player.health, 0.0);
        assert_eq!(scenario_hp, 0.0);
        assert_eq!(player.mode, CombatMode::Dying);
        assert_eq!(player.pending_sfx, Some(0x2b10));

        // Repeated hit while already `Dying` must NOT apply spurious knockback.
        let pos_when_dying = scenario_pos;
        apply_scripted_player_damage_core(
            &mut player,
            &mut scenario_hp,
            &mut scenario_pos,
            &mut arena_pos,
            &mut playing_info,
            &collision,
            &cfg,
            3,
            ScriptedPlayerDamage {
                attack_kind: 0x3e,
                hp_ratio: 0.05,
                knockback_mm: [0.0, 0.0, -250.0],
            },
        );
        assert_eq!(scenario_pos, pos_when_dying);
        assert_eq!(arena_pos, pos_when_dying);
    }

    #[test]
    fn ru21_stage47_ev_prog_2_flows_through_prog_step_to_player_damage() {
        use sh2_core::campaign::{CampaignOrchestrator, CampaignPhase, CampaignTickInput};
        use sh2_core::config::OutdoorStreamingMode;
        use sh2_core::scenario::ScenarioKind;
        use sh2_core::simulation::SimulationCore;

        let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
        sim.collision =
            CollisionWorld::create_synthetic_room(10_000.0, 10_000.0, 3_000.0, 0.0, 0.0);
        let mut orch = CampaignOrchestrator::from_saved_stage(
            47,
            Some("ru21".to_string()),
            [0.0, 0.0, 0.0],
            0.0,
            OutdoorStreamingMode::ClassicPs2LoadBg2x2,
            false,
        );
        for _ in 0..8 {
            if matches!(orch.phase, CampaignPhase::RoomLoading { .. }) {
                orch.notify_room_assets_loaded();
                let _ = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
            } else {
                break;
            }
        }
        assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
        sim.scenario.flags.set(482, true);
        sim.scenario.prog_runner.start(47, 2, 0);

        let effects = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
        let dmg = effects
            .scripted_player_damage
            .expect("prog_step must forward Stage (47, 2) ScriptedPlayerDamage");
        assert_eq!(dmg.attack_kind, 0x3e);

        let mut player = CombatController::new(false, false);
        player.max_health = 100.0;
        player.health = 100.0;
        let mut arena_pos = sim.scenario.player_position;
        apply_scripted_player_damage_core(
            &mut player,
            &mut sim.scenario.health,
            &mut sim.scenario.player_position,
            &mut arena_pos,
            &mut sim.scenario.playing_info,
            &sim.collision,
            &sim.collision_config,
            1,
            dmg,
        );
        assert!((player.health - 95.0).abs() < 1e-4);
        assert!((sim.scenario.health - 95.0).abs() < 1e-4);
        assert_eq!(player.mode, CombatMode::Hurt);
        assert!(matches!(player.pending_sfx, Some(0x2b0c..=0x2b0e)));
        let recoil = player
            .hurt_recoil
            .expect("Stage (47, 2) must arm smooth recoil");
        assert!((recoil.dir_xz.z - (-1.0)).abs() < 1e-4);
        assert!((recoil.speed_mm_s - 600.0).abs() < 1e-4);
        assert_eq!(sim.scenario.player_position.z, 0.0);
        assert_eq!(arena_pos.z, 0.0);
    }
}

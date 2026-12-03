use super::*;
use crate::campaign::{CampaignOrchestrator, CampaignPhase, CampaignTickInput};
use crate::config::OutdoorStreamingMode;
use crate::events::horror_triggers::{
    FLAG_APART_ROOM209_WHISPER_DONE, FLAG_PRISON_BATHROOM_JUMPSCARE_DONE,
    FLAG_PRISON_BATHROOM_KNOCKED, SE_APART_ROOM205_TV_STATIC, SE_APART_ROOM209_WHISPER,
    SE_PRISON_BATHROOM_STALL_BANG, SE_PRISON_INVISIBLE_PRISONER, SE_SOCIETY_STAIRCASE_AMBIENT,
};
use crate::events::{STG4_FLAG_NG_PLUS, STG4_SE_CHAINSAW_IDLE};
use crate::simulation::SimulationCore;
use glam::Vec3;

fn advance_connect_to_gameplay(
    orch: &mut CampaignOrchestrator,
    sim: &mut SimulationCore,
) -> Vec<CampaignEffects> {
    let mut all = Vec::new();
    for _ in 0..24 {
        let eff = orch.step(sim, &CampaignTickInput::default(), 1.0 / 60.0);
        if eff.load_room.is_some() {
            orch.notify_room_assets_loaded();
        }
        all.push(eff);
        if matches!(orch.phase, CampaignPhase::ActiveGameplay) {
            break;
        }
    }
    assert!(
        matches!(orch.phase, CampaignPhase::ActiveGameplay),
        "expected ActiveGameplay, got {:?}",
        orch.phase
    );
    all
}

#[test]
fn stage4_forest_wind_crow_rustle_passer_and_stage_exit_via_orchestrator() {
    let mut sim = SimulationCore::default();
    sim.scenario.flags.set(STG4_FLAG_NG_PLUS, true);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        4,
        Some("ca11".to_string()),
        [1000.0, 0.0, -40_000.0],
        -1.5,
        OutdoorStreamingMode::default(),
        false,
    );

    let load_effects = advance_connect_to_gameplay(&mut orch, &mut sim);
    // `EvSoundCallAfterLoad` (`0x0059fc70`) must start looping wind `0x2742` and NG+ chainsaw `0x4268`.
    assert!(
        load_effects.iter().any(|e| e
            .looping_se_starts
            .iter()
            .any(|&(id, _)| id == STG4_SE_FOREST_WIND)),
        "Forest Trail must start looping wind 0x2742 on load"
    );
    assert!(
        load_effects.iter().any(|e| e
            .stage_positional_sounds
            .iter()
            .any(|p| p.se_id == STG4_SE_CHAINSAW_IDLE)),
        "Forest Trail NG+ must start chainsaw idle 0x4268 on load"
    );

    // 1. Live wind volume modulation + distant crow `0x9c88` spawn (`x > 0, -90000 < z < -30000`).
    orch.stage_audio.forest.crow_timer = 0.01;
    let eff = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    assert!(
        eff.looping_se_volumes
            .iter()
            .any(|&(id, vol)| id == STG4_SE_FOREST_WIND && vol > 0.0),
        "Forest wind 0x2742 volume must modulate every tick"
    );
    assert!(
        eff.stage_positional_sounds
            .iter()
            .any(|p| p.se_id == STG4_SE_AMBIENT_CROW),
        "Distant crow 0x9c88 must spawn in (-90000 < z < -30000, x > 0)"
    );
    assert!(orch.stage_audio.forest.crow_playing);

    // 2. When `active_stage_se_ids` no longer reports `0x9c88`, `crow_playing` must clear (`SeCheck`).
    let _ = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    assert!(
        !orch.stage_audio.forest.crow_playing,
        "crow_playing must clear once 0x9c88 finishes playing in se_pool"
    );

    // 3. Behind-James rustle `0x9c86`: spawns when `x < -20000` & yaw in `(-3π/4, -π/4)`,
    //    updates while moving (`speed >= 1.2`), and stops immediately when James stops (`speed < 1.2`).
    sim.snap_player_transform(Vec3::new(-30_000.0, 0.0, -40_000.0), -1.5);
    sim.locomotion.speed_mps = 2.0;
    orch.stage_audio.forest.rustle_timer = 0.01;
    let rustle_spawn = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    assert!(
        rustle_spawn
            .stage_positional_sounds
            .iter()
            .any(|p| p.se_id == STG4_SE_AMBIENT_RUSTLE),
        "Behind-James rustle 0x9c86 must spawn"
    );
    assert!(
        rustle_spawn
            .updated_positional_sounds
            .iter()
            .any(|p| p.se_id == STG4_SE_AMBIENT_RUSTLE),
        "Behind-James rustle 0x9c86 must update position while moving"
    );

    // Stop moving while `0x9c86` is reported active -> must emit `stop_sound_effects` for `0x9c86`.
    sim.locomotion.speed_mps = 0.0;
    let mut stop_input = CampaignTickInput::default();
    stop_input.active_stage_se_ids.push(STG4_SE_AMBIENT_RUSTLE);
    let rustle_stop = orch.step(&mut sim, &stop_input, 1.0 / 60.0);
    assert!(
        rustle_stop
            .stop_sound_effects
            .contains(&STG4_SE_AMBIENT_RUSTLE),
        "Behind-James rustle 0x9c86 must stop immediately when speed < 1.2"
    );

    // 4. Distant passing footsteps `0x9c87` (`x > 0, z < -25000`).
    sim.snap_player_transform(Vec3::new(1000.0, 0.0, -40_000.0), -1.5);
    orch.stage_audio.forest.passer_timer = 0.01;
    let passer_eff = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    assert!(
        passer_eff
            .stage_positional_sounds
            .iter()
            .any(|p| p.se_id == STG4_SE_AMBIENT_PASSER),
        "Distant passing footsteps 0x9c87 must spawn"
    );
    assert!(
        passer_eff
            .updated_positional_sounds
            .iter()
            .any(|p| p.se_id == STG4_SE_AMBIENT_PASSER),
        "Distant passing footsteps 0x9c87 must sweep X via updated_positional_sounds"
    );

    // 5. Transitioning from Stage 4 to Stage 5 (`TownEast`) must emit `stop_all_stage_ambient_se`.
    let mut exit_effects = CampaignEffects::default();
    orch.stage_audio.on_stage_or_room_enter(
        5,
        0x06,
        &mut sim.scenario.flags,
        &mut orch.horror_triggers,
        &mut orch.rng,
        &mut exit_effects,
    );
    assert!(
        exit_effects.stop_all_stage_ambient_se,
        "Leaving Stage 4 for Stage 5 must stop all previous looping/spatial ambient SEs"
    );
}

#[test]
fn apartments_society_prison_and_gamewide_stages_trigger_cleanly() {
    let mut coord = StageAudioCoordinator::new();
    let mut horror = StageEventDispatcher::new();
    let mut flags = EventFlags::new();
    let mut rng = Sh2Rng::new(0x1234_5678);

    // 1. Wood Side Apartments E 2F Room `0x18` (Room 205/208 TV static `0x3E80` when `flag(69)`).
    flags.set(69, true);
    let mut eff = CampaignEffects::default();
    coord.on_stage_or_room_enter(7, 0x18, &mut flags, &mut horror, &mut rng, &mut eff);
    assert!(
        eff.stage_positional_sounds
            .iter()
            .any(|p| p.se_id == SE_APART_ROOM205_TV_STATIC && (p.volume - 0.3).abs() < 1e-4),
        "ApartE2f Room 0x18 must start TV static 0x3E80 at vol 0.3"
    );
    assert!(flags.get(70));

    // 2. Blue Creek Apartments W 2F Room `0x28` (Room 209 orbiting whisper `0x9C70`).
    flags.set(FLAG_APART_ROOM209_WHISPER_DONE, false);
    horror.on_room_init(StageId::ApartW2f, 0x28, &mut flags, &mut rng);
    let mut eff = CampaignEffects::default();
    coord.tick_all_time(
        11,
        0x28,
        [19_000.0, 0.0, 0.0],
        0.0,
        0.0,
        1.0 / 60.0,
        false,
        &[],
        &mut flags,
        &mut horror,
        &mut rng,
        &mut eff,
    );
    assert!(
        eff.stop_all_stage_ambient_se,
        "Stage change stops previous TV static"
    );
    assert!(
        eff.stage_positional_sounds
            .iter()
            .any(|p| p.se_id == SE_APART_ROOM209_WHISPER),
        "Room 209 whisper 0x9C70 must spawn"
    );
    assert!(
        eff.updated_positional_sounds
            .iter()
            .any(|p| p.se_id == SE_APART_ROOM209_WHISPER),
        "Room 209 whisper 0x9C70 must immediately orbit via updated_positional_sounds"
    );

    // 3. Historical Society Room `0x5d` descending staircase ambient `0x9C73`.
    horror.society_staircase_timer = 0.01;
    let mut eff = CampaignEffects::default();
    coord.tick_all_time(
        28,
        0x5d,
        [-11_520.0, 20_000.0, 40_151.7],
        0.0,
        0.0,
        0.05,
        false,
        &[],
        &mut flags,
        &mut horror,
        &mut rng,
        &mut eff,
    );
    assert!(
        eff.stage_positional_sounds
            .iter()
            .any(|p| p.se_id == SE_SOCIETY_STAIRCASE_AMBIENT),
        "Historical Society Room 0x5d must trigger 0x9C73"
    );

    // 4. Toluca Prison North Room `0x73` bathroom stall bang `0x427D`.
    flags.set(FLAG_PRISON_BATHROOM_KNOCKED, true);
    flags.set(FLAG_PRISON_BATHROOM_JUMPSCARE_DONE, false);
    horror.prison_n_bathroom_z_threshold = -20_000.0;
    let mut fired_bang = false;
    for _ in 0..16 {
        flags.set(FLAG_PRISON_BATHROOM_KNOCKED, true);
        let mut eff = CampaignEffects::default();
        coord.tick_all_time(
            31,
            0x73,
            [-138_700.0, 0.0, -19_000.0],
            0.0,
            0.0,
            1.0 / 60.0,
            false,
            &[],
            &mut flags,
            &mut horror,
            &mut rng,
            &mut eff,
        );
        if eff
            .stage_positional_sounds
            .iter()
            .any(|p| p.se_id == SE_PRISON_BATHROOM_STALL_BANG)
        {
            fired_bang = true;
            break;
        }
    }
    assert!(
        fired_bang,
        "Toluca Prison North Room 0x73 must trigger 0x427D"
    );

    // 5. Toluca Prison South Room `0x72` invisible prisoner `0x4682`.
    horror.prison_s_prisoner_timer = 0.01;
    let mut eff = CampaignEffects::default();
    coord.tick_all_time(
        32,
        0x72,
        [-140_000.0, 0.0, 20_000.0],
        0.0,
        0.0,
        0.05,
        false,
        &[],
        &mut flags,
        &mut horror,
        &mut rng,
        &mut eff,
    );
    assert!(
        eff.stage_positional_sounds
            .iter()
            .any(|p| p.se_id == SE_PRISON_INVISIBLE_PRISONER),
        "Toluca Prison South Room 0x72 must trigger 0x4682"
    );

    // 6. Audited Act 1/Act 2 `EvSoundCallAfterLoad` stages: TownWest `0x4269`, Boat `0x3CF0`,
    //    Hotel1fF `0x44C6`, EndLeave `0x4DB8`.
    let mut eff = CampaignEffects::default();
    coord.on_stage_or_room_enter(14, 0, &mut flags, &mut horror, &mut rng, &mut eff);
    assert!(eff
        .stage_positional_sounds
        .iter()
        .any(|p| p.se_id == SE_TOWN_WEST_AMBIENT));

    let mut eff = CampaignEffects::default();
    coord.on_stage_or_room_enter(38, 0, &mut flags, &mut horror, &mut rng, &mut eff);
    assert!(eff.stage_positional_sounds.iter().any(|p| {
        p.se_id == SE_BOAT_LAKE_AMBIENT
            && p.pos.is_none()
            && p.flags == SE_FLAG_NO_DISTANCE_MANAGED_2D
    }));

    let mut eff = CampaignEffects::default();
    coord.on_stage_or_room_enter(39, 0xa7, &mut flags, &mut horror, &mut rng, &mut eff);
    assert!(eff
        .stage_positional_sounds
        .iter()
        .any(|p| p.se_id == SE_HOTEL_1F_AMBIENT));

    let mut eff = CampaignEffects::default();
    coord.on_stage_or_room_enter(48, 0, &mut flags, &mut horror, &mut rng, &mut eff);
    assert!(eff
        .looping_se_starts
        .iter()
        .any(|&(id, _)| id == SE_RAIN_AMBIENT));
}

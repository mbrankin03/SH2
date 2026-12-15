//! Curated deterministic campaign and combat `.replay` routes (`SH2-327`).
//!
//! Covers five canonical Silent Hill 2 campaign stretches using binary-derived entry poses from
//! `resolve_canonical_stage_entry_pose` (`SLUS_202.28` / `sh2pc.exe`):
//! 1. `er01_restroom_explore`: Stage 2 Opening Restroom (`er01`, `stg_toilet` `0x008e7e80`)
//! 2. `ob01_observation_deck`: Stage 3 Observation Deck (`ob01`, `stg_ovservation` `0x008e7a48`)
//! 3. `ca_forest_trail`: Stage 4 Forest Trail (`ca11`, `stg_forest` `0x008e7538`)
//! 4. `ap_woodside_apartments`: Stage 7 Wood Side Apartments 2F (`ap30`, `stg_apart_e2f` `0x008e2d88`)
//! 5. `hp_brookhaven_combat`: Stage 18 Brookhaven Hospital 1F (`hp01`, `stg_hospital_1f_f`
//!    `0x008da078`) with live `CombatArena` + `AiSubsystem` Nurse & Lying Figure encounter.

use crate::config::{ActionDifficulty, RiddleDifficulty};

use super::{
    ReplayCombatSetup, ReplayControlScheme, ReplayEnemySpawn, ReplayEnemySpecies, ReplayInputFrame,
    ReplayRecording, ReplayWeaponKind, REPLAY_FORMAT_VERSION,
};

/// Metadata descriptor for a built-in `.replay` regression route.
#[derive(Debug, Clone)]
pub struct BuiltInRouteSpec {
    /// Stable route identifier (also used as `<id>.replay` filename).
    pub id: &'static str,
    /// Human-readable description of the campaign stretch exercised.
    pub description: &'static str,
    /// Serializable `.replay` input trace.
    pub recording: ReplayRecording,
}

/// Returns all 5 built-in deterministic campaign & combat `.replay` routes (`SH2-327`).
#[must_use]
pub fn built_in_replay_routes() -> Vec<BuiltInRouteSpec> {
    vec![
        BuiltInRouteSpec {
            id: "er01_restroom_explore",
            description: "Stage 2 Opening Restroom (er01) tank walk, turn, and interact sweep",
            recording: route_er01_restroom(),
        },
        BuiltInRouteSpec {
            id: "ob01_observation_deck",
            description: "Stage 3 Observation Deck (ob01) outdoor .cld & .cam rail traversal",
            recording: route_ob01_observation_deck(),
        },
        BuiltInRouteSpec {
            id: "ca_forest_trail",
            description: "Stage 4 Forest Trail (ca11) outdoor streaming run & turn sequence",
            recording: route_ca_forest_trail(),
        },
        BuiltInRouteSpec {
            id: "ap_woodside_apartments",
            description: "Stage 7 Wood Side Apartments 2F (ap30) indoor .cld, flashlight & flags",
            recording: route_ap_woodside_apartments(),
        },
        BuiltInRouteSpec {
            id: "hp_brookhaven_combat",
            description:
                "Stage 18 Brookhaven Hospital 1F (hp01) Handgun combat vs Nurse & Lying Figure",
            recording: route_hp_brookhaven_combat(),
        },
    ]
}

/// Looks up a built-in `.replay` route by its stable `id`.
#[must_use]
pub fn find_built_in_route(id: &str) -> Option<BuiltInRouteSpec> {
    built_in_replay_routes().into_iter().find(|r| r.id == id)
}

fn push_segment(frames: &mut Vec<ReplayInputFrame>, count: usize, template: ReplayInputFrame) {
    for _ in 0..count {
        frames.push(template);
    }
}

/// Stage 2 Opening Restroom (`er01`, `stg_toilet` `sh2pc 0x008e7e80`).
fn route_er01_restroom() -> ReplayRecording {
    let mut frames = Vec::with_capacity(120);
    // Turn left toward the restroom exit corridor, walk forward, run, then interact.
    push_segment(
        &mut frames,
        24,
        ReplayInputFrame {
            turn: 0.75,
            ..Default::default()
        },
    );
    push_segment(
        &mut frames,
        42,
        ReplayInputFrame {
            forward: 1.0,
            run: false,
            ..Default::default()
        },
    );
    push_segment(
        &mut frames,
        36,
        ReplayInputFrame {
            forward: 1.0,
            turn: -0.25,
            run: true,
            ..Default::default()
        },
    );
    frames.push(ReplayInputFrame {
        action_pressed: true,
        ..Default::default()
    });
    push_segment(&mut frames, 17, ReplayInputFrame::default());

    ReplayRecording {
        format_version: REPLAY_FORMAT_VERSION,
        name: "er01_restroom_explore".to_string(),
        seed: 0x3270_0001,
        start_stage_id: 2,
        start_room_override: Some("er01".to_string()),
        start_pos_mm: None,
        start_yaw_rad: None,
        control_scheme: ReplayControlScheme::Tank,
        action_difficulty: ActionDifficulty::Normal,
        riddle_difficulty: RiddleDifficulty::Normal,
        initial_flags: vec![],
        initial_items: vec![(20, 1), (21, 1)],
        combat_setup: None,
        frames,
    }
}

/// Stage 3 Observation Deck (`ob01`, `stg_ovservation` `sh2pc 0x008e7a48`).
fn route_ob01_observation_deck() -> ReplayRecording {
    let mut frames = Vec::with_capacity(140);
    // Run along the Observation Deck overlook, turn toward the car/stairs, and walk.
    push_segment(
        &mut frames,
        45,
        ReplayInputFrame {
            forward: 1.0,
            run: true,
            ..Default::default()
        },
    );
    push_segment(
        &mut frames,
        30,
        ReplayInputFrame {
            forward: 0.8,
            turn: 0.5,
            run: false,
            ..Default::default()
        },
    );
    push_segment(
        &mut frames,
        45,
        ReplayInputFrame {
            forward: 1.0,
            run: true,
            ..Default::default()
        },
    );
    push_segment(&mut frames, 20, ReplayInputFrame::default());

    ReplayRecording {
        format_version: REPLAY_FORMAT_VERSION,
        name: "ob01_observation_deck".to_string(),
        seed: 0x3270_0002,
        start_stage_id: 3,
        start_room_override: Some("ob01".to_string()),
        start_pos_mm: None,
        start_yaw_rad: None,
        control_scheme: ReplayControlScheme::Tank,
        action_difficulty: ActionDifficulty::Normal,
        riddle_difficulty: RiddleDifficulty::Normal,
        initial_flags: vec![],
        initial_items: vec![(20, 1), (21, 1)],
        combat_setup: None,
        frames,
    }
}

/// Stage 4 Forest Trail (`ca11`, `stg_forest` `sh2pc 0x008e7538`).
fn route_ca_forest_trail() -> ReplayRecording {
    let mut frames = Vec::with_capacity(150);
    // Run down the forest path, curve right, then walk steadily with brief pause.
    push_segment(
        &mut frames,
        60,
        ReplayInputFrame {
            forward: 1.0,
            run: true,
            ..Default::default()
        },
    );
    push_segment(
        &mut frames,
        35,
        ReplayInputFrame {
            forward: 1.0,
            turn: -0.4,
            run: true,
            ..Default::default()
        },
    );
    push_segment(
        &mut frames,
        40,
        ReplayInputFrame {
            forward: 1.0,
            run: false,
            ..Default::default()
        },
    );
    push_segment(&mut frames, 15, ReplayInputFrame::default());

    ReplayRecording {
        format_version: REPLAY_FORMAT_VERSION,
        name: "ca_forest_trail".to_string(),
        seed: 0x3270_0003,
        start_stage_id: 4,
        start_room_override: Some("ca11".to_string()),
        start_pos_mm: None,
        start_yaw_rad: None,
        control_scheme: ReplayControlScheme::Tank,
        action_difficulty: ActionDifficulty::Normal,
        riddle_difficulty: RiddleDifficulty::Normal,
        initial_flags: vec![],
        initial_items: vec![(20, 1), (21, 1)],
        combat_setup: None,
        frames,
    }
}

/// Stage 7 Wood Side Apartments 2F (`ap30`, `stg_apart_e2f` `sh2pc 0x008e2d88`).
fn route_ap_woodside_apartments() -> ReplayRecording {
    let mut frames = Vec::with_capacity(120);
    // Toggle flashlight (item 24), walk through Room 205 in Analog 2D mode, and interact.
    frames.push(ReplayInputFrame {
        flashlight_toggle: true,
        ..Default::default()
    });
    push_segment(
        &mut frames,
        40,
        ReplayInputFrame {
            forward: 1.0,
            run: false,
            ..Default::default()
        },
    );
    push_segment(
        &mut frames,
        40,
        ReplayInputFrame {
            forward: 0.7,
            turn: 0.7,
            run: true,
            ..Default::default()
        },
    );
    frames.push(ReplayInputFrame {
        action_pressed: true,
        ..Default::default()
    });
    push_segment(&mut frames, 38, ReplayInputFrame::default());

    ReplayRecording {
        format_version: REPLAY_FORMAT_VERSION,
        name: "ap_woodside_apartments".to_string(),
        seed: 0x3270_0004,
        start_stage_id: 7,
        start_room_override: Some("ap30".to_string()),
        start_pos_mm: Some([-20_000.0, 0.0, 20_800.0]),
        start_yaw_rad: Some(std::f32::consts::PI),
        control_scheme: ReplayControlScheme::AnalogDirectional,
        action_difficulty: ActionDifficulty::Normal,
        riddle_difficulty: RiddleDifficulty::Normal,
        initial_flags: vec![32, 33],
        // Photo (20), Letter (21), Flashlight (24), Radio (25).
        initial_items: vec![(20, 1), (21, 1), (24, 1), (25, 1)],
        combat_setup: None,
        frames,
    }
}

/// Stage 18 Brookhaven Hospital 1F (`hp01`, `stg_hospital_1f_f` `sh2pc 0x008da078`) combat route.
fn route_hp_brookhaven_combat() -> ReplayRecording {
    let mut frames = Vec::with_capacity(120);
    // Raise Handgun and fire rhythmic shots while advancing slightly, exercising
    // `shBattleExecAttackQueue` (`0x00123760`) + `enExecTask` (`0x001413f0`) on every tick.
    for tick in 0..120usize {
        let fire = tick >= 12 && tick % 18 == 0;
        let step_forward = if (60..78).contains(&tick) { 0.6 } else { 0.0 };
        frames.push(ReplayInputFrame {
            forward: step_forward,
            aim_held: tick >= 4 && !(60..78).contains(&tick),
            attack_triggered: fire,
            ..Default::default()
        });
    }

    ReplayRecording {
        format_version: REPLAY_FORMAT_VERSION,
        name: "hp_brookhaven_combat".to_string(),
        seed: 0x3270_0005,
        start_stage_id: 18,
        start_room_override: Some("hp01".to_string()),
        start_pos_mm: None,
        start_yaw_rad: None,
        control_scheme: ReplayControlScheme::Tank,
        action_difficulty: ActionDifficulty::Normal,
        riddle_difficulty: RiddleDifficulty::Normal,
        initial_flags: vec![],
        // Handgun (3) + Handgun Bullets (13) + Health Drink (0).
        initial_items: vec![(0, 2), (3, 1), (13, 30)],
        combat_setup: Some(ReplayCombatSetup {
            weapon: ReplayWeaponKind::Handgun,
            enemies: vec![
                ReplayEnemySpawn {
                    species: ReplayEnemySpecies::Nurse,
                    offset_mm: [0.0, 0.0, 1_600.0],
                    yaw_rad: std::f32::consts::PI,
                },
                ReplayEnemySpawn {
                    species: ReplayEnemySpecies::LyingFigure,
                    offset_mm: [700.0, 0.0, 2_200.0],
                    yaw_rad: std::f32::consts::PI,
                },
            ],
        }),
        frames,
    }
}

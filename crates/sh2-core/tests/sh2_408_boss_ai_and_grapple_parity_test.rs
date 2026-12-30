//! End-to-end live-pipeline 1:1 PS2/PC parity tests for `SH2-408`:
//! 1. Controller grab-escape struggle timing (`shGetDT()`) & Beginner auto-drain (`sh2pc 0x00556970`).
//! 2. Pyramid Head `ap88` walk-progress attack gate (`47999 < walk_anim_progress`), `0.25×`
//!    endurance slowdown sub-tick interpolation, bone-36 Great Knife overhead cleave hit + non-wipe
//!    on mid-swing damage (`enREDSetDamage` `0x0015f480`).
//! 3. Flesh Lips `hp37` `SH2_ATTACK_LIST[60]` hit-window grapple gating (`28..=31`) & grapple
//!    clip progression (`GRAB_DESCEND` -> `GRAB_LATCH` -> `CHOKE_HOLD`).
//! 4. Abstract Daddy `ps97` `enSetNewSize(150.0)` reach cap + retail bone-14 `shGetEnemyPAPAttackPos`
//!    (`0x00106170`) + live 8-hit Rush armor break (`enPAPCtrlRush` `SLUS 0x0015ae80`, retail PC `sh2pc.exe`).

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{compute_bind_locals, evaluate_pose_into, parse_anm};
use sh2_assets::formats::mdls::parse_mdl;
use sh2_core::ai::creatures::abstract_daddy::{PapState, PAP_RUSH_ARMOR_BREAK_HITS_PC};
use sh2_core::ai::creatures::anim::{
    CreatureAnimStateKind, CreatureAnimationController, FleshLipsAnimClips, PyramidHeadAnimClips,
};
use sh2_core::ai::creatures::flesh_lips::{IkeState, IKE_ACTIVE_Y_MM};
use sh2_core::ai::creatures::pyramid_head::{
    PyramidHeadController, RedState, RED_ATTACK_ID_CLEAVE_PC,
};
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::sensory::{DifficultyLevel, PerceivableTarget, RoomLighting};
use sh2_core::ai::spawn::EnemySpawnVariant;
use sh2_core::ai::ActiveEnemy;
use sh2_core::combat::attack_list::get_attack_spec;
use sh2_core::combat::enemy_attack::{
    dispatch_enemy_attack_with_radius, EnemyAttackGuardInput, EnemyAttackWork,
};
use sh2_core::combat::targeting::GuardState;
use sh2_core::combat::{CombatArena, CombatMode};

const DT_60HZ: f32 = 1.0 / 60.0;

fn retail_asset_bytes(rel: &str) -> Option<Vec<u8>> {
    let resolved = sh2_assets::AssetPathResolver::resolve().game_root.join(rel);
    if resolved.exists() {
        return std::fs::read(&resolved).ok();
    }
    let fallback = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2")
        .join(rel);
    if !fallback.exists() {
        return None;
    }
    std::fs::read(&fallback).ok()
}

fn eval_world_bones(
    mdl_rel: &str,
    anm_rel: &str,
    frame_idx: usize,
    pos: Vec3,
    yaw: f32,
) -> Option<Vec<Mat4>> {
    let mdl_bytes = retail_asset_bytes(mdl_rel)?;
    let anm_bytes = retail_asset_bytes(anm_rel)?;
    let mdl = parse_mdl(&mdl_bytes).expect("parse retail .mdl");
    let anm = parse_anm(&anm_bytes, mdl.parents.len(), &mdl.parents).expect("parse retail .anm");
    let bind_locals = compute_bind_locals(&mdl.parents, &mdl.initial_matrices);
    let mut pose_scratch = Vec::new();
    evaluate_pose_into(
        &mdl.parents,
        &bind_locals,
        &anm.frames[frame_idx],
        &mut pose_scratch,
    );
    let world_col = Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw);
    Some(
        pose_scratch
            .iter()
            .map(|local_row| world_col * Mat4::from_cols_array_2d(local_row).transpose())
            .collect(),
    )
}

#[test]
fn test_sh2_408_grapple_struggle_dt_and_beginner_auto_drain() {
    // 1. Normal difficulty: 0 presses -> zero passive decay; 60 Hz `dt = 1/60` per press escapes.
    let mut arena = CombatArena::new();
    arena.ai.difficulty = DifficultyLevel::Normal;
    let pap_idx = 6;
    arena.player_position = Vec3::ZERO;
    arena.ai.enemies[pap_idx].snap_pose(Vec3::new(0.0, 0.0, 350.0), std::f32::consts::PI);
    arena.ai.enemies[pap_idx].set_attacking(true);
    arena.tick(false, false, false, DT_60HZ);
    assert_eq!(arena.player.mode, CombatMode::Held);
    assert!(arena.grapple_session.is_some());

    let initial_gauge = arena.grapple_session.as_ref().unwrap().struggle_gauge;
    arena.register_grapple_struggle_input_dt(0, DT_60HZ, false);
    assert_eq!(
        arena.grapple_session.as_ref().unwrap().struggle_gauge,
        initial_gauge,
        "Normal difficulty must have zero passive struggle decay when presses == 0"
    );

    // 15 triggers at 60 Hz drain exactly `15 * (1/60) = 0.25s`.
    arena.register_grapple_struggle_input_dt(15, DT_60HZ, false);
    let after_15 = arena.grapple_session.as_ref().unwrap().struggle_gauge;
    assert!((after_15 - (initial_gauge - 0.25)).abs() < 1e-4);

    // 2. Beginner difficulty (`sh2pc.exe FUN_00556970` `DAT_01dbbff4 == '\0'`):
    //    0 presses drains `1 * dt` per tick automatically until breakout!
    let mut beg_arena = CombatArena::new();
    beg_arena.ai.difficulty = DifficultyLevel::Beginner;
    beg_arena.player_position = Vec3::ZERO;
    beg_arena.ai.enemies[pap_idx].snap_pose(Vec3::new(0.0, 0.0, 350.0), std::f32::consts::PI);
    beg_arena.ai.enemies[pap_idx].set_attacking(true);
    beg_arena.tick(false, false, false, DT_60HZ);
    assert_eq!(beg_arena.player.mode, CombatMode::Held);

    for _ in 0..45 {
        beg_arena.register_grapple_struggle_input_dt(0, DT_60HZ, true);
        beg_arena.tick(false, false, false, DT_60HZ);
    }
    assert!(
        beg_arena.grapple_session.is_none()
            || beg_arena.grapple_session.as_ref().unwrap().struggle_gauge <= 0.0,
        "Beginner difficulty must passively drain struggle gauge and break out with 0 presses"
    );
}

#[test]
fn test_sh2_408_pyramid_head_walk_gate_slowmo_alpha_and_bone36_cleave_hit() {
    // 1. Walk-progress gate (`47999 < walk_anim_progress`) in `RedState::Stairs` (`sh2pc 0x004c0262`).
    let mut ph = PyramidHeadController::new(1, Vec3::new(98_850.0, -1700.0, -99_200.0), 0.0);
    ph.state = RedState::Stairs;
    ph.sub_state = 3;
    ph.attack_count = 3;
    let stair_target =
        PerceivableTarget::new(Vec3::new(98_850.0, -1700.0, -98_200.0), 0.0, true, false);
    ph.update(
        &stair_target,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        DT_60HZ,
    );
    assert_eq!(
        ph.state,
        RedState::Stairs,
        "PH must walk >= 20 frames (`walk_anim_progress > 47999`) before swinging on stairs"
    );

    // After ~20 walk frames (`walk_anim_progress > 47999.0`), PH enters `Attack` (Cleave `51`).
    ph.walk_anim_progress = 48_000.0;
    ph.update(
        &stair_target,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        DT_60HZ,
    );
    assert_eq!(ph.state, RedState::Attack);
    assert_eq!(ph.active_attack_id, Some(RED_ATTACK_ID_CLEAVE_PC));

    // 2. Sub-tick alpha extrapolation at `0.25×` endurance slowdown must be monotonic across tick
    //    boundaries (zero 4× forward overshoot / backward sawtooth stutter at 240 FPS).
    let mut anim = CreatureAnimationController::new(
        CreatureAnimStateKind::AttackSecondary,
        PyramidHeadAnimClips::OVERHEAD_EXECUTION,
        0.0,
    );
    anim.set_playback_rate_scale(0.25);
    let mut prev_pos = 0.0_f32;
    for _tick in 0..8 {
        for sub in 0..4 {
            let alpha = sub as f32 * 0.25;
            let (f0, _f1, frac) = anim.evaluate_sample_cursor_at_alpha(alpha);
            let pos = f0 as f32 + frac;
            assert!(
                pos + 1e-5 >= prev_pos,
                "0.25x sub-tick cursor snapped backward: {prev_pos} -> {pos} (alpha={alpha})"
            );
            prev_pos = pos;
        }
        anim.update(DT_60HZ * 0.25, 0.0);
    }

    // 3. Live retail `red.mdl` + `red.anm` bone-36 (`shGetEnemyREDAttackPos` `0x0011ccd0`)
    //    OVERHEAD_EXECUTION (`51`) frame 167 (rel 70): tip reaches `~1393 mm` (+200 mm James = 1593 mm).
    //    Shooting PH mid-swing (`enREDSetDamage`) must NOT wipe `attack_work`!
    let mut arena = CombatArena::new();
    arena.ai.enemies.clear();
    arena.ai.difficulty = DifficultyLevel::Normal;
    arena.ai.spawn_enemy_with_variant(
        EnemySpecies::PyramidHead,
        1,
        Vec3::ZERO,
        0.0,
        EnemySpawnVariant {
            sub_type: 6,
            ..Default::default()
        },
    );
    if let ActiveEnemy::PyramidHead(ref mut ctrl) = arena.ai.enemies[0].controller {
        ctrl.state = RedState::Attack;
        ctrl.active_attack_id = Some(RED_ATTACK_ID_CLEAVE_PC);
        ctrl.attack_count = 3;
    }
    arena.ai.enemies[0].anim_mut().transition_to(
        CreatureAnimStateKind::AttackSecondary,
        PyramidHeadAnimClips::OVERHEAD_EXECUTION,
        0.0,
        Some((
            PyramidHeadAnimClips::OVERHEAD_HIT_START,
            PyramidHeadAnimClips::OVERHEAD_HIT_END,
        )),
        None,
    );
    let blend_dur = arena.ai.enemies[0].anim().transition_duration();
    arena.ai.enemies[0].anim_mut().update(blend_dur, 0.0);
    arena.ai.enemies[0].anim_mut().seek_relative_frame(70);

    // Shooting PH mid-swing must preserve `attack_work.prev_weapon_tip` (not wipe it via `init()`).
    arena.ai.enemies[0].attack_work.prev_weapon_tip = Some(Vec3::new(0.0, -300.0, 1390.0));
    let handgun = get_attack_spec(1).unwrap();
    arena.ai.apply_hit_to_enemy(0, handgun, [0.0, 1.0]);
    assert!(
        arena.ai.enemies[0].attack_work.prev_weapon_tip.is_some(),
        "Shooting PH mid-swing must NOT wipe `attack_work` (`enREDSetDamage` does not stagger)"
    );

    // Place James at `z = 1520 mm` (outside headless 1450 mm fallback, inside real bone-36 tip 1592.6 mm).
    if let Some(bone_mats) = eval_world_bones(
        "data/chr/red/red.mdl",
        "data/chr/red/red.anm",
        167,
        Vec3::ZERO,
        0.0,
    ) {
        arena.ai.enemies[0].world_bone_matrices = bone_mats;
        arena.player_position = Vec3::new(0.0, 0.0, 1520.0);
        arena.player_yaw = std::f32::consts::PI;
        arena.tick(false, false, false, DT_60HZ);
        assert_eq!(
            arena.player.mode,
            CombatMode::Dying,
            "Bone-36 Great Knife overhead cleave must instant-kill James at z = 1520 mm"
        );
        assert_eq!(arena.player.health, -1.0);
    } else {
        eprintln!(
            "Skipping retail red.mdl/red.anm bone-36 cleave check (retail assets not present)"
        );
    }
}

#[test]
fn test_sh2_408_flesh_lips_grapple_hit_window_and_clip_progression() {
    let mut arena = CombatArena::new();
    arena.ai.enemies.clear();
    arena.ai.difficulty = DifficultyLevel::Normal;
    arena.ai.spawn_enemy(
        EnemySpecies::FleshLips,
        1,
        Vec3::new(0.0, IKE_ACTIVE_Y_MM, 0.0),
        0.0,
    );
    // Start Flesh Lips in `IkeState::Attack sub_state = 1` at relative frame `0` of `GRAB_DESCEND` (`23..=54`).
    if let ActiveEnemy::FleshLips(ref mut ike) = arena.ai.enemies[0].controller {
        ike.state = IkeState::Attack;
        ike.sub_state = 1;
        ike.active_attack_id = Some(60);
    }
    arena.ai.enemies[0].anim_mut().transition_to(
        CreatureAnimStateKind::AttackPrimary,
        FleshLipsAnimClips::GRAB_DESCEND,
        0.0,
        Some((
            FleshLipsAnimClips::ATTACK_HIT_START,
            FleshLipsAnimClips::ATTACK_HIT_END,
        )),
        None,
    );
    arena.player_position = Vec3::new(0.0, 0.0, 40.0);

    // Early frames (`0..27`) of `GRAB_DESCEND` must NOT latch (`SH2_ATTACK_LIST[60]` window `28..=31`).
    for _ in 0..20 {
        arena.tick(false, false, false, DT_60HZ);
    }
    assert_ne!(
        arena.player.mode,
        CombatMode::Held,
        "Flesh Lips must NOT latch on early frames before SH2_ATTACK_LIST[60] window 28..=31"
    );

    // Advance into hit window (`28..=31`, ~56 ticks @ 60 Hz for 28 frames @ 30 fps) -> latches!
    for _ in 0..50 {
        arena.tick(false, false, false, DT_60HZ);
        if arena.player.mode == CombatMode::Held {
            break;
        }
    }
    assert_eq!(arena.player.mode, CombatMode::Held);

    // Keep ticking while held: Flesh Lips MUST progress `GRAB_DESCEND` -> `GRAB_LATCH` -> `CHOKE_HOLD`
    // instead of freezing on `GRAB_DESCEND`!
    let mut saw_latch = false;
    let mut saw_choke_hold = false;
    for _ in 0..120 {
        arena.player.health = 100.0; // prevent grapple DOT death during anim progression check
        arena.tick(false, false, false, DT_60HZ);
        let clip = arena.ai.enemies[0].anim().current_clip();
        if clip.start_frame == FleshLipsAnimClips::GRAB_LATCH.start_frame {
            saw_latch = true;
        }
        if clip.start_frame == FleshLipsAnimClips::CHOKE_HOLD.start_frame {
            saw_choke_hold = true;
            break;
        }
    }
    assert!(
        saw_latch,
        "Flesh Lips must transition into GRAB_LATCH (55..=69)"
    );
    assert!(
        saw_choke_hold,
        "Flesh Lips must transition into CHOKE_HOLD (87..=110) while holding James"
    );
}

#[test]
fn test_sh2_408_abstract_daddy_attack_radius_bone14_and_live_rush_break() {
    // 1. `enSetNewSize(150.0)` radius override shrinks fallback reach from 1000 mm to 750 mm
    //    so James at 900 mm is NOT grabbed from afar.
    let grab_atk = get_attack_spec(63).unwrap();
    let mut work = EnemyAttackWork {
        prev_weapon_tip: Some(Vec3::new(0.0, -650.0, 550.0)),
        ..EnemyAttackWork::default()
    };
    let mut guard = GuardState::default();
    let out_far = dispatch_enemy_attack_with_radius(
        EnemySpecies::AbstractDaddy,
        grab_atk,
        &mut work,
        5,
        Vec3::ZERO,
        0.0,
        Vec3::new(0.0, 0.0, 900.0),
        std::f32::consts::PI,
        &mut guard,
        EnemyAttackGuardInput::default(),
        2,
        false,
        0,
        None,
        Some(150.0),
    );
    assert!(
        !out_far.hit_player,
        "Abstract Daddy with enSetNewSize(150.0) must not grab James from 900 mm away"
    );

    // 2. Retail `pap.mdl` + `pap.anm` bone 14 (`shGetEnemyPAPAttackPos` `0x00106170`) connects at
    //    close range (`z = 550 mm`, inside `enPAPCanSeePlayer` `< 605 mm` trigger range).
    if let Some(bone_mats) = eval_world_bones(
        "data/chr/pap/pap.mdl",
        "data/chr/pap/pap.anm",
        55,
        Vec3::ZERO,
        0.0,
    ) {
        let mut bone_work = EnemyAttackWork {
            prev_weapon_tip: Some(Vec3::new(200.0, -1180.0, 810.0)),
            ..EnemyAttackWork::default()
        };
        let out_close = dispatch_enemy_attack_with_radius(
            EnemySpecies::AbstractDaddy,
            grab_atk,
            &mut bone_work,
            5,
            Vec3::ZERO,
            0.0,
            Vec3::new(0.0, 0.0, 550.0),
            std::f32::consts::PI,
            &mut guard,
            EnemyAttackGuardInput::default(),
            2,
            false,
            0,
            Some(&bone_mats),
            Some(150.0),
        );
        assert!(out_close.hit_player && out_close.is_hug);
    } else {
        eprintln!("Skipping retail pap.mdl/pap.anm bone-14 grab check (retail assets not present)");
    }

    // 3. Live `boss_damage` pipeline: 7 handgun hits during `PapState::Rush` keep rushing,
    //    and the 8th hit breaks out into `PapState::Damage` (`sh2pc 0x004b7411..0x004b7417`).
    let mut arena = CombatArena::new();
    arena.ai.enemies.clear();
    arena.ai.difficulty = DifficultyLevel::Normal;
    arena.ai.spawn_enemy_with_variant(
        EnemySpecies::AbstractDaddy,
        1,
        Vec3::ZERO,
        0.0,
        EnemySpawnVariant {
            sub_type: 6,
            ..Default::default()
        },
    );
    if let ActiveEnemy::AbstractDaddy(ref mut pap) = arena.ai.enemies[0].controller {
        pap.state = PapState::Rush;
        pap.sub_state = 1;
        pap.rush_hit_count = 0;
    }
    let handgun = get_attack_spec(1).unwrap();
    for hit in 1..PAP_RUSH_ARMOR_BREAK_HITS_PC {
        arena.ai.apply_hit_to_enemy(0, handgun, [0.0, 1.0]);
        assert!(
            matches!(
                arena.ai.enemies[0].controller,
                ActiveEnemy::AbstractDaddy(ref pap) if pap.state == PapState::Rush && pap.rush_hit_count == hit
            ),
            "Live Rush armor must hold on handgun hit #{hit}"
        );
    }
    arena.ai.apply_hit_to_enemy(0, handgun, [0.0, 1.0]);
    assert!(
        matches!(
            arena.ai.enemies[0].controller,
            ActiveEnemy::AbstractDaddy(ref pap) if pap.state == PapState::Damage
        ),
        "8th handgun hit in live pipeline must break Abstract Daddy out of Rush"
    );
}

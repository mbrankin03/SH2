//! Revolver bone `0x1f` aim-pitch parity, live `CombatArena::tick` firing ticks (`Shoot sub 2`,
//! `Shoot sub 4`, `Escape2 sub 5`), invulnerability / `CombatMode::Hurt` / `guard_armed` gating,
//! and `Shoot`/`Escape` animation clip mapping parity.

use crate::{
    eddie_mut, load_eddie_col_mats, make_eddie_arena, maybe_write_proof, pitch_deg_for_frame,
    DT_60HZ,
};
use glam::{Mat4, Vec3};
use sh2_core::ai::creatures::anim::{CreatureAnimationController, EddieBossAnimClips};
use sh2_core::ai::creatures::eddie::{EdbState, EddieController, EDB_ATTACK_ID_SHOOT_PC};
use sh2_core::ai::sensory::DifficultyLevel;
use sh2_core::combat::{CombatInputSnapshot, CombatMode};
use std::fmt::Write as _;

#[test]
fn sh2_447_bone_31_aim_pitch_unified_fire_tick_and_invuln_sfx() {
    let (Some(mats_121), Some(mats_122), Some(mats_123)) = (
        load_eddie_col_mats(121),
        load_eddie_col_mats(122),
        load_eddie_col_mats(123),
    ) else {
        return;
    };
    let (p121, y121, o121, d121) = pitch_deg_for_frame(&mats_121);
    let (p122, y122, o122, d122) = pitch_deg_for_frame(&mats_122);
    let (p123, y123, o123, d123) = pitch_deg_for_frame(&mats_123);

    assert!(
        p121.abs() < 1.0,
        "f=121 must be flat aim, got {p121:.2} deg"
    );
    assert!(
        p122 > 20.0,
        "f=122 must have upward recoil, got {p122:.2} deg"
    );
    assert!(
        p123 > 65.0,
        "f=123 must have steep recoil, got {p123:.2} deg"
    );

    let mut bone_csv =
        String::from("frame,pitch_deg,y_at_1500mm,orig_x,orig_y,orig_z,dir_x,dir_y,dir_z\n");
    for (f, p, y, o, d) in [
        (121, p121, y121, o121, d121),
        (122, p122, y122, o122, d122),
        (123, p123, y123, o123, d123),
    ] {
        let _ = writeln!(
            bone_csv,
            "{f},{p:.4},{y:.2},{:.2},{:.2},{:.2},{:.4},{:.4},{:.4}",
            o.x, o.y, o.z, d.x, d.y, d.z
        );
    }
    maybe_write_proof("bone_31_comparison.csv", &bone_csv);

    // Close-range (1500 mm) and point-blank (650 mm) live CombatArena firing ticks using f=121 bones.
    for dist_mm in [1500.0_f32, 650.0_f32] {
        let mut arena = make_eddie_arena(Vec3::ZERO, 0.0, Vec3::new(0.0, 0.0, dist_mm), false);
        arena.ai.enemies[0].world_bone_matrices = mats_121.clone();
        {
            let e = eddie_mut(&mut arena);
            e.state = EdbState::Shoot;
            e.sub_state = 2;
            e.anim_finished = true;
        }
        arena.tick(false, false, false, DT_60HZ);

        let e = eddie_mut(&mut arena);
        assert!(
            e.gun_fire_fx_event,
            "dist={dist_mm}: gun_fire_fx_event on fire tick"
        );
        assert_eq!(e.active_attack_id, Some(EDB_ATTACK_ID_SHOOT_PC));
        assert_eq!(e.sub_state, 3);
        assert!(
            arena
                .pending_enemy_sfx
                .iter()
                .any(|ev| ev.se_id == 0x4719 && ev.is_3d),
            "dist={dist_mm}: expected 3D 0x4719 gunshot SFX, got {:?}",
            arena.pending_enemy_sfx
        );
        assert!(
            (arena.player.health - 76.0).abs() < 1e-3,
            "dist={dist_mm}: expected 24.0 damage from f=121 flat shot, got HP={}",
            arena.player.health
        );
    }

    // Invulnerable James (`invulnerability_timer > 0.0`): still emits 3D `0x4719` +
    // `gun_fire_fx_event`, takes zero damage, and does NOT mutate `guard_state.guard_armed`.
    let mut invuln_arena = make_eddie_arena(Vec3::ZERO, 0.0, Vec3::new(0.0, 0.0, 1500.0), false);
    invuln_arena.player.invulnerability_timer = 0.5;
    invuln_arena.player.guard_state.guard_armed = false;
    invuln_arena.ai.enemies[0].world_bone_matrices = mats_121.clone();
    {
        let e = eddie_mut(&mut invuln_arena);
        e.state = EdbState::Shoot;
        e.sub_state = 2;
        e.anim_finished = true;
    }
    invuln_arena.tick_with_collision_input(
        CombatInputSnapshot {
            guard_pressed: true,
            guard_held: true,
            ..Default::default()
        },
        None,
        DT_60HZ,
    );
    assert!(eddie_mut(&mut invuln_arena).gun_fire_fx_event);
    assert!(
        invuln_arena
            .pending_enemy_sfx
            .iter()
            .any(|ev| ev.se_id == 0x4719 && ev.is_3d),
        "invulnerable James must still hear 3D 0x4719 gunshot SFX"
    );
    assert_eq!(
        invuln_arena.player.health, 100.0,
        "invulnerable James must take 0 damage"
    );
    assert!(
        !invuln_arena.player.guard_state.guard_armed,
        "guard_armed must not mutate while invulnerability_timer > 0.0"
    );

    // `CombatMode::Hurt` (`shBattleNoDamageHumanJames` `0x00124d10`, even when
    // `invulnerability_timer == 0.0`): still emits 3D `0x4719`, deals zero damage,
    // and leaves `guard_state.guard_armed` unmutated.
    let mut hurt_arena = make_eddie_arena(Vec3::ZERO, 0.0, Vec3::new(0.0, 0.0, 1500.0), false);
    hurt_arena.player.mode = CombatMode::Hurt;
    hurt_arena.player.invulnerability_timer = 0.0;
    hurt_arena.player.guard_state.guard_armed = false;
    hurt_arena.ai.enemies[0].world_bone_matrices = mats_121.clone();
    {
        let e = eddie_mut(&mut hurt_arena);
        e.state = EdbState::Shoot;
        e.sub_state = 2;
        e.anim_finished = true;
    }
    hurt_arena.tick_with_collision_input(
        CombatInputSnapshot {
            guard_pressed: true,
            guard_held: true,
            ..Default::default()
        },
        None,
        DT_60HZ,
    );
    assert!(eddie_mut(&mut hurt_arena).gun_fire_fx_event);
    assert!(
        hurt_arena
            .pending_enemy_sfx
            .iter()
            .any(|ev| ev.se_id == 0x4719 && ev.is_3d),
        "hurt James must still hear 3D 0x4719 gunshot SFX"
    );
    assert_eq!(
        hurt_arena.player.health, 100.0,
        "CombatMode::Hurt James must take 0 damage"
    );
    assert!(
        !hurt_arena.player.guard_state.guard_armed,
        "guard_armed must not mutate while CombatMode::Hurt"
    );

    // Recoiled f=123 bone pose misses overhead at 1500 mm (demonstrating the pre-fix bug).
    let mut recoil_arena = make_eddie_arena(Vec3::ZERO, 0.0, Vec3::new(0.0, 0.0, 1500.0), false);
    recoil_arena.ai.enemies[0].world_bone_matrices = mats_123;
    {
        let e = eddie_mut(&mut recoil_arena);
        e.state = EdbState::Shoot;
        e.sub_state = 2;
        e.anim_finished = true;
    }
    recoil_arena.tick(false, false, false, DT_60HZ);
    assert_eq!(
        recoil_arena.player.health, 100.0,
        "f=123 recoil (+70.76 deg) misses overhead"
    );
}

#[test]
fn sh2_447_live_arena_shoot_sub4_and_escape2_sub5_fire_ticks() {
    let Some(mats_121) = load_eddie_col_mats(121) else {
        return;
    };

    // Phase 2 `Shoot sub 4` live `CombatArena::tick` with `mats_121`:
    // unifies `active_attack_id = Some(58)` + `gun_fire_fx_event`, emits 3D `0x4719`, hits James.
    let mut sub4_arena = make_eddie_arena(Vec3::ZERO, 0.0, Vec3::new(0.0, 0.0, 1500.0), true);
    sub4_arena.ai.enemies[0].world_bone_matrices = mats_121.clone();
    {
        let e = eddie_mut(&mut sub4_arena);
        e.state = EdbState::Shoot;
        e.sub_state = 4;
        e.timer_ticks = 0.0;
        e.anim_finished = true;
    }
    sub4_arena.tick(false, false, false, DT_60HZ);
    {
        let e = eddie_mut(&mut sub4_arena);
        assert!(
            e.gun_fire_fx_event,
            "Shoot sub 4 must raise gun_fire_fx_event"
        );
        assert_eq!(e.active_attack_id, Some(EDB_ATTACK_ID_SHOOT_PC));
        assert_eq!(e.sub_state, 3);
    }
    assert!(
        sub4_arena
            .pending_enemy_sfx
            .iter()
            .any(|ev| ev.se_id == 0x4719 && ev.is_3d),
        "Shoot sub 4 must emit 3D 0x4719 gunshot SFX, got {:?}",
        sub4_arena.pending_enemy_sfx
    );
    assert!(
        (sub4_arena.player.health - 76.0).abs() < 1e-3,
        "Shoot sub 4 f=121 flat shot must deal 24.0 damage, got HP={}",
        sub4_arena.player.health
    );

    // Room 1 `Escape2 sub 5` live `CombatArena::tick` with world-translated `mats_121` at the
    // Room 1 door coordinates: unifies `active_attack_id` + `gun_fire_fx_event`, emits 3D `0x4719`,
    // and hits James cleanly.
    let eddie_door_pos = Vec3::new(100_000.0, 0.0, -99_500.0);
    let james_door_pos = Vec3::new(100_000.0, 0.0, -98_000.0);
    let mats_121_door: Vec<Mat4> = mats_121
        .iter()
        .map(|m| Mat4::from_translation(eddie_door_pos) * *m)
        .collect();
    let mut esc2_arena = make_eddie_arena(eddie_door_pos, 0.0, james_door_pos, false);
    esc2_arena.ai.enemies[0].world_bone_matrices = mats_121_door;
    {
        let e = eddie_mut(&mut esc2_arena);
        e.state = EdbState::Escape2;
        e.sub_state = 5;
        e.anim_finished = true;
    }
    esc2_arena.tick(false, false, false, DT_60HZ);
    {
        let e = eddie_mut(&mut esc2_arena);
        assert!(
            e.gun_fire_fx_event,
            "Escape2 sub 5 must raise gun_fire_fx_event"
        );
        assert_eq!(e.active_attack_id, Some(EDB_ATTACK_ID_SHOOT_PC));
        assert_eq!(e.sub_state, 6);
    }
    assert!(
        esc2_arena
            .pending_enemy_sfx
            .iter()
            .any(|ev| ev.se_id == 0x4719 && ev.is_3d),
        "Escape2 sub 5 must emit 3D 0x4719 gunshot SFX, got {:?}",
        esc2_arena.pending_enemy_sfx
    );
    assert!(
        (esc2_arena.player.health - 76.0).abs() < 1e-3,
        "Escape2 sub 5 f=121 flat shot must deal 24.0 damage, got HP={}",
        esc2_arena.player.health
    );
}

#[test]
fn sh2_447_shoot_and_escape_clip_mapping_parity() {
    let mut anim = CreatureAnimationController::new_eddie_boss();
    let mut edb = EddieController::new(1, Vec3::ZERO, 0.0, false, DifficultyLevel::Normal);

    edb.state = EdbState::Shoot;
    edb.sub_state = 5;
    anim.sync_eddie(&edb);
    assert_eq!(anim.current_clip(), EddieBossAnimClips::RELOAD_TURN);

    edb.sub_state = 6;
    anim.sync_eddie(&edb);
    assert_eq!(anim.current_clip(), EddieBossAnimClips::STAND);

    edb.sub_state = 7;
    edb.turn_dir_left = true;
    anim.sync_eddie(&edb);
    assert_eq!(anim.current_clip(), EddieBossAnimClips::TURN_LEFT);

    edb.turn_dir_left = false;
    anim.sync_eddie(&edb);
    assert_eq!(anim.current_clip(), EddieBossAnimClips::TURN_RIGHT);

    edb.state = EdbState::Escape;
    edb.sub_state = 1;
    edb.turn_dir_left = true;
    anim.sync_eddie(&edb);
    assert_eq!(anim.current_clip(), EddieBossAnimClips::TURN_LEFT);

    edb.sub_state = 6;
    anim.sync_eddie(&edb);
    assert_eq!(anim.current_clip(), EddieBossAnimClips::AIM_DRAW);
}

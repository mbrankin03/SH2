use super::*;

#[test]
fn test_request_next_attack_is_ok_all_weapons() {
    // Handgun ID 1: `[first + 9 ..= last + 9]`
    let hg1_first = ATK_HANDGUN_STANDING.first_hit_frame as u16;
    let hg1_last = ATK_HANDGUN_STANDING.last_hit_frame as u16;
    assert!(!request_next_attack_is_ok(
        ATK_HANDGUN_STANDING.id,
        hg1_first + 8,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_HANDGUN_STANDING.id,
        hg1_first + 9,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_HANDGUN_STANDING.id,
        hg1_last + 9,
        false
    ));
    assert!(!request_next_attack_is_ok(
        ATK_HANDGUN_STANDING.id,
        hg1_last + 10,
        false
    ));

    // Handgun ID 2: `[first + 9 ..= last + 9]`
    let hg2_first = ATK_HANDGUN.first_hit_frame as u16;
    let hg2_last = ATK_HANDGUN.last_hit_frame as u16;
    assert!(!request_next_attack_is_ok(
        ATK_HANDGUN.id,
        hg2_first + 8,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_HANDGUN.id,
        hg2_first + 9,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_HANDGUN.id,
        hg2_last + 9,
        false
    ));
    assert!(!request_next_attack_is_ok(
        ATK_HANDGUN.id,
        hg2_last + 10,
        false
    ));

    // Uncomboable attacks: Shotgun (4), Rifle (6), Plank Heavy (14), Pipe Overhead/Lunge (17, 18),
    // Great Knife (19..=22), Chainsaw (23, 24), Maria Cleaver Heavy (30)
    for id in [
        3,
        ATK_SHOTGUN.id,
        5,
        ATK_HUNTING_RIFLE.id,
        7,
        ATK_PLANK_HEAVY.id,
        ATK_PIPE_OVERHEAD.id,
        ATK_PIPE_LUNGE.id,
        ATK_GREAT_KNIFE_SWING_1.id,
        ATK_GREAT_KNIFE_SWING_2.id,
        ATK_GREAT_KNIFE_OVERHEAD_1.id,
        ATK_GREAT_KNIFE_OVERHEAD_2.id,
        ATK_CHAINSAW_LIGHT.id,
        ATK_CHAINSAW_THRUST.id,
        27,
        ATK_MARIA_CLEAVER_HEAVY.id,
    ] {
        for frame in 0..=40 {
            assert!(
                !request_next_attack_is_ok(id, frame, false),
                "attack_id {id} must never allow combo at frame {frame}"
            );
            assert!(
                !request_next_attack_is_ok(id, frame, true),
                "attack_id {id} must never allow combo even when rebounding at frame {frame}"
            );
        }
    }

    // Wooden Plank Light (ID 12, last=15): `[17..=19]` or rebounding
    let last_pl = ATK_PLANK_LIGHT.last_hit_frame as u16;
    assert!(!request_next_attack_is_ok(
        ATK_PLANK_LIGHT.id,
        last_pl + 1,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_PLANK_LIGHT.id,
        last_pl + 2,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_PLANK_LIGHT.id,
        last_pl + 4,
        false
    ));
    assert!(!request_next_attack_is_ok(
        ATK_PLANK_LIGHT.id,
        last_pl + 5,
        false
    ));
    assert!(request_next_attack_is_ok(ATK_PLANK_LIGHT.id, 2, true));

    // Steel Pipe Swing (ID 15, last=12): `[14..=16]` or rebounding
    let last_ps = ATK_PIPE_SWING.last_hit_frame as u16;
    assert!(!request_next_attack_is_ok(
        ATK_PIPE_SWING.id,
        last_ps + 1,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_PIPE_SWING.id,
        last_ps + 2,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_PIPE_SWING.id,
        last_ps + 4,
        false
    ));
    assert!(!request_next_attack_is_ok(
        ATK_PIPE_SWING.id,
        last_ps + 5,
        false
    ));
    assert!(request_next_attack_is_ok(ATK_PIPE_SWING.id, 0, true));

    // Maria Cleaver Light (ID 28): `[last+2..=last+4]` or rebounding
    let last_mc = ATK_MARIA_CLEAVER_LIGHT.last_hit_frame as u16;
    assert!(!request_next_attack_is_ok(
        ATK_MARIA_CLEAVER_LIGHT.id,
        last_mc + 1,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_MARIA_CLEAVER_LIGHT.id,
        last_mc + 2,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_MARIA_CLEAVER_LIGHT.id,
        last_mc + 4,
        false
    ));
    assert!(!request_next_attack_is_ok(
        ATK_MARIA_CLEAVER_LIGHT.id,
        last_mc + 5,
        false
    ));

    // Hyper Spray (ID 8): `[last-2..=last]`
    let last_sp = ATK_HYPER_SPRAY_1.last_hit_frame as u16;
    assert!(!request_next_attack_is_ok(
        ATK_HYPER_SPRAY_1.id,
        last_sp - 3,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_HYPER_SPRAY_1.id,
        last_sp - 2,
        false
    ));
    assert!(request_next_attack_is_ok(
        ATK_HYPER_SPRAY_1.id,
        last_sp,
        false
    ));
    assert!(!request_next_attack_is_ok(
        ATK_HYPER_SPRAY_1.id,
        last_sp + 1,
        false
    ));
}

#[test]
fn test_authentic_clip_duration_and_speed_parity() {
    let duration = |w: WeaponGrip, m: CombatMode, id: Option<u32>, heavy: bool| {
        let (frames, speed_ps2) = resolve_combat_clip_timing(w, m, id, heavy, 0);
        let fps = (speed_ps2 / 2048.0) * 30.0;
        (frames, speed_ps2, frames / fps)
    };

    // Plank Heavy: 28 frames @ speed 1024 (15.0 fps) -> 1.8667s
    let (f, s, dur) = duration(
        WeaponGrip::WoodenPlank,
        CombatMode::Swing,
        Some(ATK_PLANK_HEAVY.id),
        true,
    );
    assert_eq!(f, 28.0);
    assert!((s - 1024.0).abs() < 0.01);
    assert!((dur - 28.0 / 15.0).abs() < 0.01);

    // Great Knife Overhead: speed 768 (11.25 fps)
    let (f_gk, s_gk, dur_gk) = duration(
        WeaponGrip::GreatKnife,
        CombatMode::Swing,
        Some(ATK_GREAT_KNIFE_OVERHEAD_1.id),
        true,
    );
    assert!((s_gk - 768.0).abs() < 0.01, "Great Knife speed={s_gk}");
    assert!(f_gk >= 30.0 && dur_gk > 2.5, "Great Knife dur={dur_gk}");

    // Chainsaw Light: speed 1536 (22.5 fps)
    let (_f_cs, s_cs, dur_cs) = duration(
        WeaponGrip::Chainsaw,
        CombatMode::Swing,
        Some(ATK_CHAINSAW_LIGHT.id),
        false,
    );
    assert!(
        s_cs < 2048.0 && dur_cs > 1.0,
        "Chainsaw speed={s_cs}, dur={dur_cs}"
    );

    // Stomp: 18 frames @ speed 512 (7.5 fps) -> 2.40s
    let (f_st, s_st, dur_st) = duration(WeaponGrip::WoodenPlank, CombatMode::Stomp, None, true);
    assert_eq!(f_st, 18.0);
    assert!((s_st - 512.0).abs() < 0.01);
    assert!((dur_st - 2.40).abs() < 0.01);

    // Hunting Rifle: 31 frames @ speed 1280 (18.75 fps)
    let (f_rf, s_rf, _) = duration(
        WeaponGrip::HuntingRifle,
        CombatMode::Shot,
        Some(ATK_HUNTING_RIFLE.id),
        false,
    );
    assert_eq!(f_rf, 31.0);
    assert!((s_rf - 1280.0).abs() < 0.01);

    // Shotgun: 51 frames @ speed 1792 (26.25 fps)
    let (f_sg, s_sg, _) = duration(
        WeaponGrip::Shotgun,
        CombatMode::Shot,
        Some(ATK_SHOTGUN.id),
        false,
    );
    assert_eq!(f_sg, 51.0);
    assert!((s_sg - 1792.0).abs() < 0.01);

    // Handgun ID 1 (30 frames @ 1792) vs ID 2 (15 frames @ 1792)
    let (f_hg1, s_hg1, _) = duration(
        WeaponGrip::Handgun,
        CombatMode::Shot,
        Some(ATK_HANDGUN_STANDING.id),
        false,
    );
    let (f_hg2, s_hg2, _) = duration(
        WeaponGrip::Handgun,
        CombatMode::Shot,
        Some(ATK_HANDGUN.id),
        false,
    );
    assert_eq!(f_hg1, 30.0);
    assert_eq!(f_hg2, 15.0);
    assert!((s_hg1 - 1792.0).abs() < 0.01);
    assert!((s_hg2 - 1792.0).abs() < 0.01);
}

#[test]
fn test_melee_multi_frame_miss_then_hit_sweep_and_prev_tip_seeding() {
    let mut arena = CombatArena::new();
    arena.free_aim_mode = true;
    arena.ai.difficulty = DifficultyLevel::Easy; // disable standing-enemy rebound so we inspect hit registration cleanly
    arena.player.equip_weapon(WeaponGrip::WoodenPlank);
    arena.player.mode = CombatMode::Ready;
    // Place enemy off to the side where initial windup misses, then sweep blade across enemy
    arena.ai.enemies[0].snap_pose(Vec3::new(0.0, 0.0, 500.0), 0.0);
    let hp_before = arena.ai.enemies[0].stats().health;

    // Trigger Plank Light swing (ID 12, first_hit_frame = 8, last_hit_frame = 11)
    let dt = 1.0 / 60.0;
    arena.tick_isolated(true, true, true, dt, 0);
    arena.tick_isolated(true, false, false, dt, 0);
    assert_eq!(arena.player.mode, CombatMode::Swing);
    assert_eq!(arena.player.active_attack.unwrap().id, ATK_PLANK_LIGHT.id);

    // Before `first_hit_frame`, point weapon to the right (+X): `prev_blade_tip` MUST be seeded!
    arena.player_bone_pose = PlayerCombatBonePose {
        weapon_bone0_pos: Some(Vec3::new(0.0, -1000.0, 200.0)),
        weapon_bone1_pos: Some(Vec3::new(300.0, -1000.0, 200.0)),
        ..Default::default()
    };
    arena.player.anim_frame = 6.0;
    arena.tick_isolated(true, false, false, dt, 0);
    assert!(
        arena.prev_blade_tip.is_some(),
        "prev_blade_tip must be seeded before first_hit_frame (0x00121370 L704)"
    );
    assert!(!arena.attack_hit_registered);

    // Frame 12 (first_hit_frame): weapon still swung right (+X), misses enemy at Z=450 -> MUST NOT lock out!
    arena.ai.enemies[0].snap_pose(Vec3::new(0.0, 0.0, 450.0), 0.0);
    arena.player.anim_frame = ATK_PLANK_LIGHT.first_hit_frame as f32;
    arena.tick_isolated(true, false, false, dt, 0);
    assert!(
        !arena.attack_hit_registered,
        "Plank miss on first_hit_frame must NOT lock out subsequent active frames"
    );
    assert_eq!(arena.ai.enemies[0].stats().health, hp_before);

    // Frame 13: weapon sweeps across to the left (-X, Z=600), sweeping through enemy via 5-ray `clswPerc`!
    arena.ai.enemies[0].snap_pose(Vec3::new(0.0, 0.0, 450.0), 0.0);
    arena.player_bone_pose = PlayerCombatBonePose {
        weapon_bone0_pos: Some(Vec3::new(0.0, -1000.0, 200.0)),
        weapon_bone1_pos: Some(Vec3::new(-100.0, -1000.0, 600.0)),
        ..Default::default()
    };
    arena.player.anim_frame = (ATK_PLANK_LIGHT.first_hit_frame + 1) as f32;
    arena.tick_isolated(true, false, false, dt, 0);
    assert!(
        arena.attack_hit_registered,
        "Swept blade crossing enemy on frame 9 must register hit"
    );
    assert!(
        arena.ai.enemies[0].stats().health < hp_before,
        "Enemy must take damage from swept melee arc"
    );
}

#[test]
fn test_elevated_floor_stomp_and_plank_stomp_eligibility() {
    let mut arena = CombatArena::new();
    arena.free_aim_mode = true;
    let dt = 1.0 / 60.0;
    let floor_y = -3400.0;

    arena.player_position = Vec3::new(0.0, floor_y, 0.0);
    arena.ai.enemies[0].snap_pose(Vec3::new(0.0, floor_y, 300.0), 0.0);
    arena.ai.enemies[0].force_downed(10.0);

    // Wooden Plank MUST be eligible to Stomp/Kick downed enemies (`PlayerCheckAttack` 0x0021c920)
    arena.player.equip_weapon(WeaponGrip::WoodenPlank);
    arena.player.mode = CombatMode::Ready;

    arena.tick_isolated(true, true, true, dt, 0);
    for _ in 0..15 {
        arena.tick_isolated(true, false, true, dt, 0);
    }
    assert_eq!(
        arena.player.mode,
        CombatMode::Stomp,
        "Wooden Plank must trigger Stomp on downed enemy"
    );

    // Advance into active stomp window and confirm enemy dies on elevated floor y = -3400.0
    arena.player.anim_frame = 4.0;
    arena.tick_isolated(true, false, false, dt, 0);
    assert!(
        arena.ai.enemies[0].is_dead(),
        "Stomp on elevated floor y=-3400.0 must hit and kill downed enemy"
    );
}

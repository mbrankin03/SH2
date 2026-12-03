use super::*;

#[test]
fn sh2_attack_list_has_72_retail_entries_and_correct_dispatch() {
    assert_eq!(SH2_ATTACK_LIST.len(), 72);
    assert!(get_attack_spec(71).is_some());
    assert!(get_attack_spec(72).is_none());

    // Firearms & Hyper Spray
    assert_eq!(SH2_ATTACK_LIST[1].ap, 120.0);
    assert_eq!(SH2_ATTACK_LIST[2].kind, 3);
    assert_eq!(
        ATK_HANDGUN.dispatch_kind(),
        AttackDispatchKind::GunshotTypeA
    );
    assert_eq!(
        ATK_SHOTGUN.dispatch_kind(),
        AttackDispatchKind::GunshotTypeB
    );
    assert_eq!(ATK_HUNTING_RIFLE.kind, 7);
    assert_eq!(ATK_HUNTING_RIFLE.min_range, -350.0);
    assert_eq!(ATK_HUNTING_RIFLE.max_range, 9000.0);
    assert_eq!(
        ATK_HYPER_SPRAY_1.dispatch_kind(),
        AttackDispatchKind::HumanFog
    );
    assert_eq!(ATK_HYPER_SPRAY_1.min_range, -125.0);
    assert_eq!(ATK_HYPER_SPRAY_1.max_range, 1000.0);

    // Pipe Lunge, Great Knife, Chainsaw
    assert_eq!(ATK_PIPE_LUNGE.id, 18);
    assert_eq!(ATK_PIPE_LUNGE.kind, 3);
    assert_eq!(ATK_PIPE_LUNGE.ap, 130.0);
    assert_eq!(ATK_PIPE_LUNGE.sp, 50.0);
    assert!(!ATK_PIPE_LUNGE.is_multi_hit());

    assert_eq!(ATK_GREAT_KNIFE_SWING_1.id, 19);
    assert_eq!(ATK_GREAT_KNIFE_SWING_1.ap, 600.0);
    assert_eq!(ATK_GREAT_KNIFE_SWING_1.max_range, 725.0);
    assert!(ATK_GREAT_KNIFE_SWING_1.is_multi_hit());
    assert_eq!(ATK_GREAT_KNIFE_OVERHEAD_1.id, 21);
    assert_eq!(ATK_GREAT_KNIFE_OVERHEAD_1.ap, 1000.0);
    assert!(ATK_GREAT_KNIFE_OVERHEAD_1.is_multi_hit());

    assert_eq!(ATK_CHAINSAW_LIGHT.id, 23);
    assert_eq!(ATK_CHAINSAW_LIGHT.ap, 250.0);
    assert_eq!(ATK_CHAINSAW_LIGHT.max_range, 525.0);
    assert!(ATK_CHAINSAW_LIGHT.is_multi_hit());
    assert_eq!(ATK_CHAINSAW_THRUST.id, 24);
    assert_eq!(ATK_CHAINSAW_THRUST.kind, 3);
    assert_eq!(ATK_CHAINSAW_THRUST.ap, 300.0);
    assert!(ATK_CHAINSAW_THRUST.is_multi_hit());

    // Born From a Wish Maria weapons (+6 shift)
    assert_eq!(ATK_MARIA_REVOLVER_1.id, 25);
    assert_eq!(ATK_MARIA_REVOLVER_1.ap, 150.0);
    assert_eq!(ATK_MARIA_REVOLVER_1.max_range, 7500.0);
    assert_eq!(ATK_MARIA_REVOLVER_2.id, 26);
    assert_eq!(ATK_MARIA_CLEAVER_LIGHT.id, 28);
    assert_eq!(ATK_MARIA_CLEAVER_LIGHT.ap, 60.0);
    assert_eq!(ATK_MARIA_CLEAVER_LIGHT.min_range, -100.0);
    assert_eq!(ATK_MARIA_CLEAVER_LIGHT.max_range, 250.0);
    assert!(ATK_MARIA_CLEAVER_LIGHT.is_multi_hit());
    assert_eq!(ATK_MARIA_CLEAVER_COMBO.ap, 35.0);
    assert_eq!(ATK_MARIA_CLEAVER_HEAVY.ap, 60.0);

    // Kicks (31..=35), Stomps (36..=40), Enemy attacks (42..=71)
    assert_eq!(
        SH2_ATTACK_LIST[31].dispatch_kind(),
        AttackDispatchKind::HumanFinish
    );
    assert_eq!(
        SH2_ATTACK_LIST[40].dispatch_kind(),
        AttackDispatchKind::HumanFinish
    );
    assert_eq!(SH2_ATTACK_LIST[41].id, 0);
    assert_eq!(
        SH2_ATTACK_LIST[42].dispatch_kind(),
        AttackDispatchKind::Enemy
    );
    assert_eq!(SH2_ATTACK_LIST[54].kind, 6);
    assert_eq!(SH2_ATTACK_LIST[54].ap, 0.2);
    assert_eq!(SH2_ATTACK_LIST[69].kind, 6);
    assert_eq!(SH2_ATTACK_LIST[69].ap, 0.05);
}

#[test]
fn sh2_attack_list_matches_retail_sh2pc_exe_binary_if_present() {
    let exe_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/sh2pc.exe");
    if !exe_path.exists() {
        return;
    }

    let data = std::fs::read(&exe_path).expect("read sh2pc.exe");
    let pe_off = u32::from_le_bytes(data[0x3c..0x40].try_into().unwrap()) as usize;
    let num_sec = u16::from_le_bytes(data[pe_off + 6..pe_off + 8].try_into().unwrap()) as usize;
    let opt_sz = u16::from_le_bytes(data[pe_off + 20..pe_off + 22].try_into().unwrap()) as usize;
    let img_base = u32::from_le_bytes(data[pe_off + 52..pe_off + 56].try_into().unwrap());
    let sec_off = pe_off + 24 + opt_sz;

    let va_to_off = |va: u32| -> usize {
        let rva = va - img_base;
        for i in 0..num_sec {
            let s = sec_off + i * 40;
            let vsize = u32::from_le_bytes(data[s + 8..s + 12].try_into().unwrap());
            let vaddr = u32::from_le_bytes(data[s + 12..s + 16].try_into().unwrap());
            let rsize = u32::from_le_bytes(data[s + 16..s + 20].try_into().unwrap());
            let rptr = u32::from_le_bytes(data[s + 20..s + 24].try_into().unwrap());
            if rva >= vaddr && rva < vaddr + vsize.max(rsize) {
                return (rptr + (rva - vaddr)) as usize;
            }
        }
        panic!("VA {:#x} not found in PE sections", va);
    };

    for base_va in [0x0062_9000u32, 0x006e_c380u32] {
        let off = va_to_off(base_va);
        for (i, spec) in SH2_ATTACK_LIST.iter().enumerate() {
            let o = off + i * 0x24;
            let id = u16::from_le_bytes(data[o..o + 2].try_into().unwrap()) as u32;
            let kind = u16::from_le_bytes(data[o + 2..o + 4].try_into().unwrap()) as u8;
            let ap = f32::from_le_bytes(data[o + 4..o + 8].try_into().unwrap());
            let sp = f32::from_le_bytes(data[o + 8..o + 12].try_into().unwrap());
            let min_range = f32::from_le_bytes(data[o + 12..o + 16].try_into().unwrap());
            let max_range = f32::from_le_bytes(data[o + 16..o + 20].try_into().unwrap());
            let first_hit_frame = data[o + 0x20];
            let last_hit_frame = data[o + 0x21];

            assert_eq!(spec.id, id, "entry {i} id mismatch at {base_va:#x}");
            assert_eq!(spec.kind, kind, "entry {i} kind mismatch at {base_va:#x}");
            assert_eq!(spec.ap, ap, "entry {i} ap mismatch at {base_va:#x}");
            assert_eq!(spec.sp, sp, "entry {i} sp mismatch at {base_va:#x}");
            assert_eq!(spec.min_range, min_range, "entry {i} min_range mismatch");
            assert_eq!(spec.max_range, max_range, "entry {i} max_range mismatch");
            assert_eq!(
                spec.first_hit_frame, first_hit_frame,
                "entry {i} start frame"
            );
            assert_eq!(spec.last_hit_frame, last_hit_frame, "entry {i} end frame");
        }
    }
}

#[test]
fn weapon_sfx_and_per_gun_dry_fire_parity() {
    let dt = 1.0 / 60.0;

    // 1. Handgun shot = 11028 (0x2b14) on `first_hit_frame`, dry-fire = 11030 (0x2b16)
    let mut ctrl = CombatController::new(false, false);
    ctrl.equip_weapon(WeaponGrip::Handgun);
    ctrl.mode = CombatMode::Ready;
    ctrl.handle_combat_inputs(true, true, true, false, dt);
    assert_eq!(ctrl.pending_sfx, None);
    ctrl.anim_frame = ctrl.active_attack.unwrap().first_hit_frame as f32;
    ctrl.handle_combat_inputs(true, false, false, false, dt);
    assert_eq!(ctrl.pending_sfx, Some(SE_HANDGUN_SHOT));

    ctrl.mode = CombatMode::Ready;
    ctrl.loaded_rounds[0] = 0;
    ctrl.spare_rounds[0] = 0;
    ctrl.handle_combat_inputs(true, true, true, false, dt);
    assert_eq!(ctrl.pending_sfx, Some(SE_HANDGUN_DRY_FIRE));

    // 2. Shotgun shot = 11051 (0x2b2b) on `first_hit_frame`, dry-fire = 11052 (0x2b2c)
    ctrl.equip_weapon(WeaponGrip::Shotgun);
    ctrl.mode = CombatMode::Ready;
    ctrl.handle_combat_inputs(true, true, true, false, dt);
    assert_eq!(ctrl.pending_sfx, None);
    ctrl.anim_frame = ctrl.active_attack.unwrap().first_hit_frame as f32;
    ctrl.handle_combat_inputs(true, false, false, false, dt);
    assert_eq!(ctrl.pending_sfx, Some(SE_SHOTGUN_SHOT));

    ctrl.mode = CombatMode::Ready;
    ctrl.loaded_rounds[1] = 0;
    ctrl.spare_rounds[1] = 0;
    ctrl.handle_combat_inputs(true, true, true, false, dt);
    assert_eq!(ctrl.pending_sfx, Some(SE_SHOTGUN_DRY_FIRE));

    // 3. Hunting Rifle shot = 11048 (0x2b28) on `first_hit_frame`, dry-fire = 11049 (0x2b29)
    ctrl.equip_weapon(WeaponGrip::HuntingRifle);
    ctrl.mode = CombatMode::Ready;
    ctrl.handle_combat_inputs(true, true, true, false, dt);
    assert_eq!(ctrl.pending_sfx, None);
    ctrl.anim_frame = ctrl.active_attack.unwrap().first_hit_frame as f32;
    ctrl.handle_combat_inputs(true, false, false, false, dt);
    assert_eq!(ctrl.pending_sfx, Some(SE_RIFLE_SHOT));

    ctrl.mode = CombatMode::Ready;
    ctrl.loaded_rounds[2] = 0;
    ctrl.spare_rounds[2] = 0;
    ctrl.handle_combat_inputs(true, true, true, false, dt);
    assert_eq!(ctrl.pending_sfx, Some(SE_RIFLE_DRY_FIRE));

    // 4. Maria Revolver shot = 11028 on `first_hit_frame` (first shot = ID 25, chained = ID 26), dry-fire = 11030
    ctrl.equip_weapon(WeaponGrip::MariaRevolver);
    ctrl.mode = CombatMode::Ready;
    ctrl.handle_combat_inputs(true, true, true, false, dt);
    assert_eq!(ctrl.active_attack.unwrap().id, ATK_MARIA_REVOLVER_1.id);
    ctrl.anim_frame = ctrl.active_attack.unwrap().first_hit_frame as f32;
    ctrl.handle_combat_inputs(true, false, false, false, dt);
    assert_eq!(ctrl.pending_sfx, Some(SE_HANDGUN_SHOT));
    ctrl.mode = CombatMode::Ready;
    ctrl.handle_combat_inputs(true, true, true, false, dt);
    assert_eq!(ctrl.active_attack.unwrap().id, ATK_MARIA_REVOLVER_2.id);

    ctrl.mode = CombatMode::Ready;
    ctrl.loaded_rounds[3] = 0;
    ctrl.spare_rounds[3] = 0;
    ctrl.handle_combat_inputs(true, true, true, false, dt);
    assert_eq!(ctrl.pending_sfx, Some(SE_HANDGUN_DRY_FIRE));
}

#[test]
fn missing_weapons_great_knife_chainsaw_pipe_lunge_and_maria_cleaver() {
    let dt = 1.0 / 60.0;

    // Pipe Lunge dispatch (ID 18) on stationary light tap
    let mut ctrl = CombatController::new(false, false);
    ctrl.equip_weapon(WeaponGrip::SteelPipe);
    ctrl.mode = CombatMode::Ready;
    ctrl.handle_combat_inputs(true, true, true, false, dt);
    ctrl.handle_combat_inputs(true, false, false, false, dt);
    assert_eq!(ctrl.active_attack.unwrap().id, ATK_PIPE_LUNGE.id);

    // Great Knife multi-hit (ID 19 horizontal 600 AP, ID 21 overhead 1000 AP)
    let mut arena = CombatArena::new();
    arena.player.equip_weapon(WeaponGrip::GreatKnife);
    arena.player.mode = CombatMode::Ready;
    // Place Pyramid Head (high HP) within Great Knife 725mm blade reach
    arena.ai.enemies[7].snap_pose(Vec3::new(0.0, 0.0, 600.0), 0.0);
    let hp_before = arena.ai.enemies[7].stats().health;

    arena.tick(true, true, true, dt);
    arena.tick(true, false, false, dt);
    assert_eq!(arena.player.active_attack.unwrap().id, 19);

    // Two distinct active frames (10 and 11) register multi-hit damage with `enCheckDamage`
    // (`0x001423a0`) consecutive-hit division: hit 1 = 600/1 = 600.0, hit 2 = 600/2 = 300.0.
    arena.player.anim_frame = 10.0;
    arena.tick(true, false, false, dt);
    let hp_after_f10 = arena.ai.enemies[7].stats().health;
    assert_eq!(hp_before - hp_after_f10, 600.0);

    arena.player.anim_frame = 11.0;
    arena.tick(true, false, false, dt);
    let hp_after_f11 = arena.ai.enemies[7].stats().health;
    assert_eq!(hp_after_f10 - hp_after_f11, 300.0);

    // Chainsaw light (ID 23) & heavy thrust (ID 24)
    ctrl.mode = CombatMode::Ready;
    ctrl.equip_weapon(WeaponGrip::Chainsaw);
    ctrl.handle_combat_inputs(true, true, true, false, dt);
    ctrl.handle_combat_inputs(true, false, false, false, dt);
    assert_eq!(ctrl.active_attack.unwrap().id, ATK_CHAINSAW_LIGHT.id);

    ctrl.mode = CombatMode::Ready;
    ctrl.handle_combat_inputs(true, true, true, false, dt);
    for _ in 0..15 {
        ctrl.handle_combat_inputs(true, false, true, false, dt);
    }
    assert_eq!(ctrl.active_attack.unwrap().id, ATK_CHAINSAW_THRUST.id);

    // Maria Chinese Cleaver light (ID 28) & heavy (ID 30)
    ctrl.mode = CombatMode::Ready;
    ctrl.equip_weapon(WeaponGrip::MariaChineseCleaver);
    ctrl.handle_combat_inputs(true, true, true, false, dt);
    ctrl.handle_combat_inputs(true, false, false, false, dt);
    assert_eq!(ctrl.active_attack.unwrap().id, ATK_MARIA_CLEAVER_LIGHT.id);

    ctrl.mode = CombatMode::Ready;
    ctrl.handle_combat_inputs(true, true, true, false, dt);
    for _ in 0..15 {
        ctrl.handle_combat_inputs(true, false, true, false, dt);
    }
    assert_eq!(ctrl.active_attack.unwrap().id, ATK_MARIA_CLEAVER_HEAVY.id);
}

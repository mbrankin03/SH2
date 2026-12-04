//! Golden-vector tests for all 24 retail `sh2pc.exe` `FUN_0048f100` enemy condition selectors,
//! `CharaAdminEnemyEntryCheck` (`0x001cc7e0`) room/defeat gating, `0x020c`/`0x020d` Bug Room
//! creepers, and species `sub_type` initial states (`SH2-246`).

use super::*;
use crate::ai::creatures::abstract_daddy::PapState;
use crate::ai::creatures::creeper::TyuState;
use crate::ai::creatures::lying_figure::ScuState;
use crate::ai::creatures::mannequin::MknState;
use crate::ai::creatures::nurse::NseState;
use crate::ai::creatures::pyramid_head::RedState;
use crate::ai::creatures::twin_pyramid_head::OniState;
use crate::ai::sensory::{PerceivableTarget, RoomLighting};
use crate::campaign::room_name::room_name_for_stage_pos;
use crate::campaign::CampaignEnemySpawn;
use crate::events::EventFlags;
use crate::inventory::InventoryManager;

fn ctx<'a>(flags: &'a EventFlags) -> EnemySpawnConditionContext<'a> {
    EnemySpawnConditionContext::from_flags(DifficultyLevel::Normal, flags)
}

#[test]
fn test_all_24_sh2pc_fun_0048f100_selectors_golden_vectors() {
    let mut f = EventFlags::new();

    // 0x0040: flag(43) && !flag(251)
    assert!(!evaluate_enemy_entry_condition(0x0040, &ctx(&f)));
    f.set(43, true);
    assert!(evaluate_enemy_entry_condition(0x0040, &ctx(&f)));
    f.set(251, true);
    assert!(!evaluate_enemy_entry_condition(0x0040, &ctx(&f)));
    f.reset();

    // 0x0080: flag(67) | 0x00c0: flag(483) | 0x0100: flag(91) | 0x0140: flag(146)
    for (sel, bit) in [
        (0x0080, 67),
        (0x00c0, 483),
        (0x0100, 91),
        (0x0140, 146),
        (0x0240, 335),
        (0x04c0, 395),
        (0x0500, 413),
        (0x0540, 446),
        (0x05c0, 711),
        (0x0600, 720),
    ] {
        assert!(!evaluate_enemy_entry_condition(sel, &ctx(&f)), "{sel:#06x}");
        f.set(bit, true);
        assert!(evaluate_enemy_entry_condition(sel, &ctx(&f)), "{sel:#06x}");
        f.set(bit, false);
    }

    // 0x0180: flag(68) && !flag(70) (ap50 Pyramid Head behind bars)
    assert!(!evaluate_enemy_entry_condition(0x0180, &ctx(&f)));
    f.set(68, true);
    assert!(evaluate_enemy_entry_condition(0x0180, &ctx(&f)));
    f.set(70, true);
    assert!(!evaluate_enemy_entry_condition(0x0180, &ctx(&f)));
    f.reset();

    // 0x01c0: !flag(68) || flag(70)
    assert!(evaluate_enemy_entry_condition(0x01c0, &ctx(&f)));
    f.set(68, true);
    assert!(!evaluate_enemy_entry_condition(0x01c0, &ctx(&f)));
    f.set(70, true);
    assert!(evaluate_enemy_entry_condition(0x01c0, &ctx(&f)));
    f.reset();

    // 0x0200: (!flag(68) || flag(70)) && has_flashlight (item_id 18)
    let mut inv = InventoryManager::new();
    assert!(!evaluate_enemy_entry_condition(
        0x0200,
        &ctx(&f).with_inventory(&inv)
    ));
    inv.give_raw(ENEMY_COND_ITEM_FLASHLIGHT, 1);
    assert!(evaluate_enemy_entry_condition(
        0x0200,
        &ctx(&f).with_inventory(&inv)
    ));
    f.set(68, true);
    assert!(!evaluate_enemy_entry_condition(
        0x0200,
        &ctx(&f).with_inventory(&inv)
    ));
    f.set(70, true);
    assert!(evaluate_enemy_entry_condition(
        0x0200,
        &ctx(&f).with_inventory(&inv)
    ));
    f.reset();

    // 0x0280: flag(365) && player.x >= 58600.0
    f.set(365, true);
    assert!(!evaluate_enemy_entry_condition(
        0x0280,
        &ctx(&f).with_player_x(58_599.9)
    ));
    assert!(evaluate_enemy_entry_condition(
        0x0280,
        &ctx(&f).with_player_x(58_600.0)
    ));
    f.reset();

    // 0x02c0: !flag(329) || flag(330)
    assert!(evaluate_enemy_entry_condition(0x02c0, &ctx(&f)));
    f.set(329, true);
    assert!(!evaluate_enemy_entry_condition(0x02c0, &ctx(&f)));
    f.set(330, true);
    assert!(evaluate_enemy_entry_condition(0x02c0, &ctx(&f)));
    f.reset();

    // 0x0300: flag(154) && !flag(251)
    assert!(!evaluate_enemy_entry_condition(0x0300, &ctx(&f)));
    f.set(154, true);
    assert!(evaluate_enemy_entry_condition(0x0300, &ctx(&f)));
    f.set(251, true);
    assert!(!evaluate_enemy_entry_condition(0x0300, &ctx(&f)));
    f.reset();

    // 0x0340: !has_dry_cell_battery (item_id 55 consumed in Bug Room)
    let mut inv_bat = InventoryManager::new();
    assert!(evaluate_enemy_entry_condition(
        0x0340,
        &ctx(&f).with_inventory(&inv_bat)
    ));
    inv_bat.give_raw(ENEMY_COND_ITEM_DRY_CELL_BATTERY, 1);
    assert!(!evaluate_enemy_entry_condition(
        0x0340,
        &ctx(&f).with_inventory(&inv_bat)
    ));

    // 0x0380: flag(251) && !flag(619)
    assert!(!evaluate_enemy_entry_condition(0x0380, &ctx(&f)));
    f.set(251, true);
    assert!(evaluate_enemy_entry_condition(0x0380, &ctx(&f)));
    f.set(619, true);
    assert!(!evaluate_enemy_entry_condition(0x0380, &ctx(&f)));
    f.reset();

    // 0x03c0: !flag(482)
    assert!(evaluate_enemy_entry_condition(0x03c0, &ctx(&f)));
    f.set(482, true);
    assert!(!evaluate_enemy_entry_condition(0x03c0, &ctx(&f)));
    f.reset();

    // 0x0400: flag(154) && (!flag(156) || flag(157)) && !flag(162)
    f.set(154, true);
    assert!(evaluate_enemy_entry_condition(0x0400, &ctx(&f)));
    f.set(156, true);
    assert!(!evaluate_enemy_entry_condition(0x0400, &ctx(&f)));
    f.set(157, true);
    assert!(evaluate_enemy_entry_condition(0x0400, &ctx(&f)));
    f.set(162, true);
    assert!(!evaluate_enemy_entry_condition(0x0400, &ctx(&f)));
    f.reset();

    // 0x0440: flag(154) && !flag(162)
    f.set(154, true);
    assert!(evaluate_enemy_entry_condition(0x0440, &ctx(&f)));
    f.set(162, true);
    assert!(!evaluate_enemy_entry_condition(0x0440, &ctx(&f)));
    f.reset();

    // 0x0480: !flag(99) && !flag(101)
    assert!(evaluate_enemy_entry_condition(0x0480, &ctx(&f)));
    f.set(99, true);
    assert!(!evaluate_enemy_entry_condition(0x0480, &ctx(&f)));
    f.set(99, false);
    f.set(101, true);
    assert!(!evaluate_enemy_entry_condition(0x0480, &ctx(&f)));
    f.reset();

    // 0x0580: player.x >= -24600.0
    assert!(!evaluate_enemy_entry_condition(
        0x0580,
        &ctx(&f).with_player_x(-24_600.1)
    ));
    assert!(evaluate_enemy_entry_condition(
        0x0580,
        &ctx(&f).with_player_x(-24_600.0)
    ));
}

#[test]
fn test_chara_admin_enemy_entry_check_defeat_bit_and_room_name() {
    let mut flags = EventFlags::new();
    let spawn = CampaignEnemySpawn {
        kind: 0x0208,
        id: 12,
        position_mm: [20_000.0, 0.0, 20_000.0],
        rot_y_raw: 0,
        status: 12,
        condition: 0x0000,
    };
    let spawn_room = room_name_for_stage_pos(7, spawn.position_mm);
    assert_ne!(spawn_room, 0);

    // Wrong indoor room -> rejected; matching room -> accepted.
    assert!(!enemy_entry_check(
        7,
        &spawn,
        &ctx(&flags).with_room_name(spawn_room + 1)
    ));
    assert!(enemy_entry_check(
        7,
        &spawn,
        &ctx(&flags).with_room_name(spawn_room)
    ));

    // Defeat bit `EventFlags[8192 + 12]` set -> rejected permanently.
    flags.set(ENEMY_DEFEAT_FLAG_BASE + 12, true);
    assert!(!enemy_entry_check(
        7,
        &spawn,
        &ctx(&flags).with_room_name(spawn_room)
    ));
}

#[test]
fn test_species_subtype_initial_states_and_bug_room_creepers() {
    let mut ai = AiSubsystem::default();

    // 1. Stage 7 ap50 Pyramid Head (`0x0208`, `sub_type == 12` = `0x0c`): passive behind bars.
    let (sp, var) = EnemySpawnVariant::from_kind_and_status(0x0208, 12).unwrap();
    ai.spawn_enemy_with_variant(sp, 12, Vec3::ZERO, 0.0, var);
    if let ActiveEnemy::PyramidHead(ref mut ph) = ai.enemies[0].controller {
        assert!(ph.is_event_actor);
        assert_eq!(ph.state, RedState::Stand);
        assert_eq!(ph.stats.health, 1_000_000.0);
        let target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 1000.0), 0.0, true, false);
        ph.update(
            &target,
            RoomLighting::default(),
            DifficultyLevel::Normal,
            0.5,
        );
        assert_eq!(ph.state, RedState::Stand);
        assert_eq!(ph.position, Vec3::ZERO);
    } else {
        panic!("Expected PyramidHead");
    }

    // 2. Stage 7 Room 205 Mannequin (`sub_type == 9`) + ambush `10/11` + corpse `13/14`.
    let m9 = MannequinController::new_with_subtype(
        1,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
        9,
        Default::default(),
    );
    assert_eq!(m9.state, MknState::Event);
    let m10 = MannequinController::new_with_subtype(
        2,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
        10,
        Default::default(),
    );
    assert_eq!(m10.state, MknState::Fall);
    let m11 = MannequinController::new_with_subtype(
        3,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
        11,
        Default::default(),
    );
    assert_eq!(m11.state, MknState::Fall2);
    let m13 = MannequinController::new_with_subtype(
        4,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
        13,
        Default::default(),
    );
    assert_eq!(m13.state, MknState::Dying);
    assert_eq!(m13.stats.health, 0.0);

    // 3. Bug Room Creepers `0x020c` (`enTY2`, HP=1.0) & `0x020d` (`enTY3`, HP=8.0, OnWall).
    let (sp_c, var_c) = EnemySpawnVariant::from_kind_and_status(0x020c, 2).unwrap();
    assert_eq!(sp_c, EnemySpecies::Creeper);
    let c2 = CreeperController::new_for_kind_and_subtype(
        10,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
        var_c.raw_kind,
        2,
    );
    assert_eq!(c2.stats.health, 1.0);
    assert_eq!(c2.state, TyuState::Straight);

    let (sp_d, var_d) = EnemySpawnVariant::from_kind_and_status(0x020d, 1).unwrap();
    assert_eq!(sp_d, EnemySpecies::Creeper);
    let c3 = CreeperController::new_for_kind_and_subtype(
        11,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
        var_d.raw_kind,
        1,
    );
    assert_eq!(c3.stats.health, 8.0);
    assert_eq!(c3.state, TyuState::OnWall);

    // 4. Abstract Daddy `0x0d` (event/NoDamage), Twin PH `0x0d` (dead) & `0` (Labyrinth),
    //    Nurse `1..5`, and Lying Figure `18` (BFaW crawl).
    let mut pap = AbstractDaddyController::new_with_subtype(
        20,
        Vec3::ZERO,
        0.0,
        0x0d,
        DifficultyLevel::Normal,
    );
    assert!(pap.is_event_actor);
    let hp_before = pap.stats.health;
    pap.receive_hit(500.0, 1, false, 0, 0.5);
    assert_eq!(pap.stats.health, hp_before);
    assert_eq!(
        AbstractDaddyController::new_with_subtype(21, Vec3::ZERO, 0.0, 5, DifficultyLevel::Normal)
            .state,
        PapState::Dying
    );

    let oni_dead = TwinPyramidHeadController::new_with_subtype(
        30,
        Vec3::ZERO,
        0.0,
        0,
        0x0d,
        DifficultyLevel::Normal,
    );
    assert_eq!(oni_dead.state, OniState::Dead);
    assert_eq!(oni_dead.stats.health, 0.0);
    let oni_lab = TwinPyramidHeadController::new_with_subtype(
        31,
        Vec3::ZERO,
        0.0,
        0,
        0,
        DifficultyLevel::Normal,
    );
    assert_eq!(oni_lab.state, OniState::Wander);
    assert_eq!(oni_lab.stats.health, 1_000_000.0);

    let nse_tough = NurseController::new_for_stage_with_subtype(
        40,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
        true,
        Default::default(),
        1,
    );
    assert!((nse_tough.stats.health - 800.0 * 1.2 * 1.2).abs() < 1e-3);
    assert_eq!(
        NurseController::new_for_stage_with_subtype(
            41,
            Vec3::ZERO,
            0.0,
            DifficultyLevel::Normal,
            false,
            Default::default(),
            3
        )
        .state,
        NseState::Down
    );

    let scu_bfaw = LyingFigureController::new_for_stage_with_subtype(
        50,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
        Default::default(),
        18,
    );
    assert_eq!(scu_bfaw.state, ScuState::Crawl);
    assert!(scu_bfaw.is_crawling);
}

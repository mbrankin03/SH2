//! SH2-448 integration tests: `enCheckPath` (`SLUS_202.28` `0x00145350` / `sh2pc.exe` `0x004aac90`),
//! `clCheckHitEyes(..., AllNoThru)` (`0x001398e0`) BG column & raw plane parity, and live-pipeline
//! wall-avoidance steering across all 7 species (`scu`, `mkn`, `nse`, `red`, `pap`, `oni`, `ike`).

use std::path::PathBuf;

use glam::Vec3;
use sh2_assets::formats::cld::{parse_cld, HitPolyColumn, HitPolyPlane, WallSegment};
use sh2_core::ai::creatures::abstract_daddy::{AbstractDaddyController, PapState};
use sh2_core::ai::creatures::flesh_lips::{FleshLipsController, IkeState};
use sh2_core::ai::creatures::lying_figure::{LyingFigureController, ScuAmbushEntry, ScuState};
use sh2_core::ai::creatures::mannequin::{MannequinController, MknState};
use sh2_core::ai::creatures::nurse::{NseState, NurseController};
use sh2_core::ai::creatures::pyramid_head::{PyramidHeadController, RedState};
use sh2_core::ai::creatures::twin_pyramid_head::{OniState, TwinPyramidHeadController};
use sh2_core::ai::pathfinding::{
    check_path_ray_for_enemy, path_ray_y_offset_mm, PathEnemyType, PATH_RAY_GROUNDED_Y_OFFSET_MM,
    PATH_RAY_HANGING_Y_OFFSET_MM,
};
use sh2_core::ai::sensory::{AiWallSource, DifficultyLevel, PerceivableTarget, RoomLighting};
use sh2_core::ai::{ActiveEnemy, AiSubsystem, EnemyActor, EnemyUpdateContext};
use sh2_core::collision::CollisionWorld;

const DT_60HZ: f32 = 1.0 / 60.0;

fn retail_ps125_cld_path() -> Option<PathBuf> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
        "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/bg/ps/ps125.cld",
    );
    p.exists().then_some(p)
}

fn build_corridor_with_pillar_world() -> CollisionWorld {
    // Corridor along +Z centered at x = 0, walls at x = ±1200, end wall at z = 4000,
    // plus a vertical BG column (`HitPolyColumn`) directly ahead at (0, z = 1200, r = 250).
    let mut world = CollisionWorld::new();
    let add_wall = |w: &mut CollisionWorld, s: [f32; 2], e: [f32; 2]| {
        let seg = WallSegment {
            start: s,
            end: e,
            y_top: -2000.0,
            y_bottom: 100.0,
            group: 1,
            material: 0,
        };
        w.raw_walls.push(HitPolyPlane::from_wall_segment(&seg));
        w.walls.push(seg);
    };
    // Normals point right of `start -> end` in XZ (`(+dz, 0, -dx)`), so all 4 walls face inward.
    add_wall(&mut world, [-1200.0, -2000.0], [-1200.0, 4000.0]); // left wall, normal +X
    add_wall(&mut world, [1200.0, 4000.0], [1200.0, -2000.0]); // right wall, normal -X
    add_wall(&mut world, [1200.0, -2000.0], [-1200.0, -2000.0]); // back wall, normal +Z
    add_wall(&mut world, [-1200.0, 4000.0], [1200.0, 4000.0]); // front wall, normal -Z
    world.columns.push(HitPolyColumn {
        kind: 1,
        shape: 3,
        wall_id: 77,
        weight: 0,
        material: 0,
        flg: 0,
        center_x: 0.0,
        y_bottom: 100.0,
        center_z: 1200.0,
        y_top: -2000.0,
        radius: 250.0,
    });
    world
}

fn build_ceiling_wall_world() -> CollisionWorld {
    // Wall spanning only ceiling band [-1700, -1400] for Flesh Lips (`y = -1640`, ray `y = -1590`).
    let mut world = CollisionWorld::new();
    let seg = WallSegment {
        start: [-1200.0, 600.0],
        end: [1200.0, 600.0],
        y_top: -1700.0,
        y_bottom: -1400.0,
        group: 1,
        material: 0,
    };
    world.raw_walls.push(HitPolyPlane::from_wall_segment(&seg));
    world.walls.push(seg);
    world
}

fn step_enemy(
    enemy: &mut ActiveEnemy,
    target: &PerceivableTarget,
    world: &CollisionWorld,
    ticks: usize,
    mut trace: Option<&mut String>,
    name: &str,
) {
    let ctx = EnemyUpdateContext {
        collision: Some(world),
        other_flesh_lips_alive: 1,
        ..EnemyUpdateContext::default()
    };
    for t in 0..ticks {
        match enemy {
            ActiveEnemy::AbstractDaddy(e) => e.root_motion_mm = 6.0,
            ActiveEnemy::TwinPyramidHead(e) => e.root_motion_mm = 6.0,
            _ => {}
        }
        enemy.update_with_context(
            target,
            RoomLighting::NightLightOff,
            DifficultyLevel::Normal,
            ctx,
            DT_60HZ,
        );
        if let Some(buf) = trace.as_deref_mut() {
            let (yaw, ta) = match enemy {
                ActiveEnemy::LyingFigure(e) => (e.yaw, e.path_state.target_angle),
                ActiveEnemy::Mannequin(e) => (e.yaw, e.path_state.target_angle),
                ActiveEnemy::Nurse(e) => (e.yaw, e.path_state.target_angle),
                ActiveEnemy::PyramidHead(e) => (e.yaw, e.path_state.target_angle),
                ActiveEnemy::AbstractDaddy(e) => (e.yaw, e.path.target_angle),
                ActiveEnemy::TwinPyramidHead(e) => (e.yaw, e.path.target_angle),
                ActiveEnemy::FleshLips(e) => (e.path_yaw, e.path.target_angle),
                _ => (enemy.yaw(), enemy.yaw()),
            };
            let pos = enemy.position();
            buf.push_str(&format!(
                "{name},{t},{:.2},{:.2},{yaw:.4},{ta:.4}\n",
                pos.x, pos.z
            ));
        }
    }
}

#[test]
fn sh2_448_en_check_path_y_offset_and_all_no_thru_columns() {
    assert_eq!(PATH_RAY_GROUNDED_Y_OFFSET_MM, -50.0);
    assert_eq!(PATH_RAY_HANGING_Y_OFFSET_MM, 50.0);
    for ty in [
        PathEnemyType::LyingFigure,
        PathEnemyType::Mannequin,
        PathEnemyType::Nurse,
        PathEnemyType::PyramidHead,
        PathEnemyType::AbstractDaddy,
        PathEnemyType::TwinPyramidHead,
    ] {
        assert_eq!(path_ray_y_offset_mm(ty), -50.0);
    }
    assert_eq!(path_ray_y_offset_mm(PathEnemyType::FleshLips), 50.0);
    assert_eq!(path_ray_y_offset_mm(PathEnemyType::Mandarin), 50.0);

    // 1. Static BG column-only world must NOT be skipped by `check_path_ray_for_enemy`.
    let mut col_world = CollisionWorld::new();
    col_world.columns.push(HitPolyColumn {
        kind: 1,
        shape: 3,
        wall_id: 1,
        weight: 0,
        material: 0,
        flg: 0,
        center_x: 0.0,
        y_bottom: 100.0,
        center_z: 1000.0,
        y_top: -2000.0,
        radius: 200.0,
    });
    let hit = check_path_ray_for_enemy(
        PathEnemyType::LyingFigure,
        Vec3::ZERO,
        Vec3::new(0.0, 0.0, 2000.0),
        150.0,
        AiWallSource::World(&col_world),
        None,
    );
    assert!(
        (hit - 800.0).abs() < 1.0,
        "column at z=1000 r=200 must block ray at +800 mm, got {hit}"
    );

    // 2. Side wall (`raw_side_walls` / `swd`, material 12) blocks `AllNoThru` (`0x001398e0`).
    let mut swd_world = CollisionWorld::new();
    let swd_seg = WallSegment {
        start: [-500.0, 700.0],
        end: [500.0, 700.0],
        y_top: -1000.0,
        y_bottom: 0.0,
        group: 3,
        material: 12,
    };
    swd_world
        .raw_side_walls
        .push(HitPolyPlane::from_wall_segment(&swd_seg));
    let swd_hit = check_path_ray_for_enemy(
        PathEnemyType::Nurse,
        Vec3::ZERO,
        Vec3::new(0.0, 0.0, 1500.0),
        150.0,
        AiWallSource::World(&swd_world),
        None,
    );
    assert!(
        (swd_hit - 700.0).abs() < 1.0,
        "swd plane (material 12) must block AllNoThru at +700 mm, got {swd_hit}"
    );

    // 3. Elevation split: grounded ray checks `y = -50`, hanging ray checks `y = +50`.
    let mut band_world = CollisionWorld::new();
    let high_wall = WallSegment {
        start: [-500.0, 500.0],
        end: [500.0, 500.0],
        y_top: -100.0,
        y_bottom: -10.0,
        group: 1,
        material: 0,
    };
    band_world
        .raw_walls
        .push(HitPolyPlane::from_wall_segment(&high_wall));
    let grounded_d = check_path_ray_for_enemy(
        PathEnemyType::LyingFigure,
        Vec3::ZERO,
        Vec3::new(0.0, 0.0, 1000.0),
        150.0,
        AiWallSource::World(&band_world),
        None,
    );
    let hanging_d = check_path_ray_for_enemy(
        PathEnemyType::FleshLips,
        Vec3::ZERO,
        Vec3::new(0.0, 0.0, 1000.0),
        150.0,
        AiWallSource::World(&band_world),
        None,
    );
    assert!((grounded_d - 500.0).abs() < 1.0, "got {grounded_d}");
    assert!(hanging_d < 0.0, "got {hanging_d}");
}

#[test]
fn sh2_448_ps125_lying_figure_wander_steers_cleanly_for_600_ticks() {
    let Some(cld_path) = retail_ps125_cld_path() else {
        return; // Retail assets absent in CI
    };
    let cld = parse_cld(&std::fs::read(&cld_path).expect("read ps125.cld")).expect("parse ps125");
    let world = CollisionWorld::from_cld(&cld);

    // Place James at the south end of the `ps125` N-S corridor (beyond `SCU_FEEL_RANGE_MM = 1000`)
    // so the Lying Figure stays in `Wander` for the full 600-tick corridor/corner stress test.
    let player_pos = Vec3::new(62_250.29, 0.0, 106_800.0);
    // Lying Figure starts in the east side corridor facing straight at the east wall (`x = 65150`),
    // right near the junction referenced in `note_20261229_132712` (`62250, 0, 103603`).
    let start_pos = Vec3::new(63_200.0, 0.0, 103_800.0);
    let mut ai = AiSubsystem::default();
    ai.difficulty = DifficultyLevel::Normal;
    ai.lighting = RoomLighting::NightLightOff;
    ai.enemies.push(EnemyActor::new(ActiveEnemy::LyingFigure(
        LyingFigureController::new(
            1,
            start_pos,
            std::f32::consts::FRAC_PI_2,
            DifficultyLevel::Normal,
        ),
    )));

    let emit_trace = std::env::var_os("SH2_448_TRACE_OUT").is_some();
    let mut trace = String::from("tick,x,z,yaw,state,target_angle\n");
    let mut max_yaw_delta = 0.0f32;
    let mut pinned_ticks = 0u32;
    let mut prev_pos = start_pos;
    for tick in 0..600 {
        ai.update_filtered_with_collision(
            player_pos,
            94.2_f32.to_radians(),
            false,
            false,
            false,
            None,
            Some(&world),
            DT_60HZ,
        );
        let enemy = &ai.enemies[0];
        let pos = enemy.position();
        let yaw = enemy.yaw();
        let ActiveEnemy::LyingFigure(scu) = &enemy.controller else {
            unreachable!();
        };
        max_yaw_delta = max_yaw_delta.max((yaw - std::f32::consts::FRAC_PI_2).abs());
        if tick > 15 && pos.distance(prev_pos) < 0.5 {
            pinned_ticks += 1;
        }
        prev_pos = pos;
        if emit_trace {
            trace.push_str(&format!(
                "{tick},{:.2},{:.2},{yaw:.4},{:?},{:.4}\n",
                pos.x, pos.z, scu.state, scu.path_state.target_angle
            ));
        }
        assert!(
            pos.x <= 65_010.0,
            "Lying Figure clipped past ps125 east wall at tick {tick}: x={}",
            pos.x
        );
    }

    if let Some(dir) = std::env::var_os("SH2_448_TRACE_OUT") {
        let out_dir = PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&out_dir);
        let _ = std::fs::write(out_dir.join("ps125_scu_wander.csv"), trace);
    }
    assert!(
        max_yaw_delta > 0.4,
        "SCU must steer away from ps125 wall, max |dyaw|={max_yaw_delta}"
    );
    assert!(
        pinned_ticks < 60,
        "SCU must not remain wall-pinned in ps125 (pinned_ticks={pinned_ticks})"
    );
}

#[test]
fn sh2_448_all_seven_species_steer_around_corridor_walls_and_pillars() {
    let world = build_corridor_with_pillar_world();
    let ceil_world = build_ceiling_wall_world();
    let behind = PerceivableTarget::new(Vec3::new(0.0, 0.0, -3000.0), 0.0, false, false);
    let far_ahead = PerceivableTarget::new(Vec3::new(0.0, 0.0, 3500.0), 0.0, false, false);
    let emit = std::env::var_os("SH2_448_TRACE_OUT").is_some();
    let mut trace = String::from("species,tick,x,z,yaw,target_angle\n");

    // 1. Lying Figure (`Wander` + `Ambush`, `en_scu.c:461, 744`)
    let mut scu = ActiveEnemy::LyingFigure(LyingFigureController::new(
        1,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
    ));
    step_enemy(
        &mut scu,
        &behind,
        &world,
        180,
        emit.then_some(&mut trace),
        "scu_wander",
    );
    let ActiveEnemy::LyingFigure(ref e) = scu else {
        unreachable!();
    };
    assert_eq!(e.state, ScuState::Wander);
    assert!(e.yaw.abs() > 0.25 && e.wander_target.x.abs() > 10.0);

    let mut scu_amb = LyingFigureController::new(10, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    scu_amb.state = ScuState::Ambush;
    scu_amb.active_ambush = Some(ScuAmbushEntry {
        min_x: -500.0,
        min_z: -500.0,
        max_x: 500.0,
        max_z: 500.0,
        pos_x: 0.0,
        pos_z: 3000.0,
        angle_rad: 0.0,
    });
    let mut scu_amb = ActiveEnemy::LyingFigure(scu_amb);
    step_enemy(&mut scu_amb, &behind, &world, 60, None, "scu_ambush");
    assert!(scu_amb.yaw().abs() > 0.2);

    // 2. Mannequin (`Wander` + `Circle`/`Around`, `en_mkn.c:828, 1012`)
    let mut mkn_c = MannequinController::new(2, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    mkn_c.state = MknState::Wander;
    let mut mkn = ActiveEnemy::Mannequin(mkn_c);
    step_enemy(
        &mut mkn,
        &behind,
        &world,
        180,
        emit.then_some(&mut trace),
        "mkn_wander",
    );
    let ActiveEnemy::Mannequin(ref e) = mkn else {
        unreachable!();
    };
    assert_eq!(e.state, MknState::Wander);
    assert!(e.yaw.abs() > 0.25 && e.wander_target.x.abs() > 10.0);

    let mut mkn_circ =
        MannequinController::new(20, Vec3::new(0.0, 0.0, 800.0), 0.0, DifficultyLevel::Normal);
    mkn_circ.state = MknState::Circle;
    let mut mkn_circ = ActiveEnemy::Mannequin(mkn_circ);
    let circle_target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 2600.0), 0.0, false, false);
    step_enemy(&mut mkn_circ, &circle_target, &world, 1, None, "mkn_circle");
    assert!(matches!(
        mkn_circ,
        ActiveEnemy::Mannequin(ref e) if e.state == MknState::Chase
    ));

    // 3. Nurse (`Wander`, `en_nse.c:298`)
    let mut nse = ActiveEnemy::Nurse(NurseController::new(
        3,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
    ));
    step_enemy(
        &mut nse,
        &behind,
        &world,
        180,
        emit.then_some(&mut trace),
        "nse_wander",
    );
    let ActiveEnemy::Nurse(ref e) = nse else {
        unreachable!();
    };
    assert_eq!(e.state, NseState::Wander);
    assert!(e.yaw.abs() > 0.25 && e.path_state.lock_timer == 0);

    // 4. Pyramid Head (`Wander` + `Hunt`, `en_red.c:316, 482`)
    let mut red = ActiveEnemy::PyramidHead(PyramidHeadController::new_with_difficulty(
        4,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
        false,
    ));
    step_enemy(
        &mut red,
        &behind,
        &world,
        180,
        emit.then_some(&mut trace),
        "red_wander",
    );
    assert!(
        matches!(red, ActiveEnemy::PyramidHead(ref e) if e.state == RedState::Wander && e.yaw.abs() > 0.25)
    );

    let mut red_h = PyramidHeadController::new_with_difficulty(
        40,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
        false,
    );
    red_h.state = RedState::Hunt;
    let mut red_h = ActiveEnemy::PyramidHead(red_h);
    step_enemy(&mut red_h, &far_ahead, &world, 60, None, "red_hunt");
    assert!(red_h.yaw().abs() > 0.2);

    // 5. Abstract Daddy (`Wander` + `Straight`, `en_pap.c:309, 395`)
    let mut pap_c =
        AbstractDaddyController::new(5, Vec3::ZERO, 0.0, false, DifficultyLevel::Normal);
    pap_c.state = PapState::Wander;
    let mut pap = ActiveEnemy::AbstractDaddy(pap_c);
    step_enemy(
        &mut pap,
        &behind,
        &world,
        180,
        emit.then_some(&mut trace),
        "pap_wander",
    );
    let ActiveEnemy::AbstractDaddy(ref e) = pap else {
        unreachable!();
    };
    assert_eq!(e.state, PapState::Wander);
    assert!(e.yaw.abs() > 0.25 && e.path.lock_timer == 0);

    let mut pap_s =
        AbstractDaddyController::new(50, Vec3::ZERO, 0.0, false, DifficultyLevel::Normal);
    pap_s.state = PapState::Straight;
    let mut pap_s = ActiveEnemy::AbstractDaddy(pap_s);
    step_enemy(&mut pap_s, &behind, &world, 60, None, "pap_straight");
    assert!(pap_s.yaw().abs() > 0.2);

    // 6. Twin Pyramid Head (`Wander`, `Chase`, `BothAttack`, `Berserk`, `en_oni.c:385,440,581,616,771`)
    let mut oni_c = TwinPyramidHeadController::new_with_subtype(
        6,
        Vec3::ZERO,
        0.0,
        0,
        0,
        DifficultyLevel::Normal,
    );
    oni_c.state = OniState::Chase;
    let mut oni = ActiveEnemy::TwinPyramidHead(oni_c);
    step_enemy(
        &mut oni,
        &far_ahead,
        &world,
        180,
        emit.then_some(&mut trace),
        "oni_chase",
    );
    assert!(
        oni.position().x.abs() > 100.0 || oni.yaw().abs() > 0.2,
        "ONI Chase must steer laterally around pillar: pos={:?} yaw={}",
        oni.position(),
        oni.yaw()
    );

    for st in [OniState::Wander, OniState::BothAttack, OniState::Berserk] {
        let mut tph_c = TwinPyramidHeadController::new_with_subtype(
            61,
            Vec3::ZERO,
            0.0,
            0,
            0,
            DifficultyLevel::Normal,
        );
        tph_c.state = st;
        let mut tph = ActiveEnemy::TwinPyramidHead(tph_c);
        step_enemy(&mut tph, &far_ahead, &world, 60, None, "oni_sub");
        let ActiveEnemy::TwinPyramidHead(ref e) = tph else {
            unreachable!();
        };
        assert!(
            e.path.target_angle.abs() > 0.1 || e.yaw.abs() > 0.1,
            "ONI {st:?}"
        );
    }

    // 7. Flesh Lips (`Move` & `Chase` at `pos.y + 50.0` mm, `en_ike.c:341, 461`)
    let far_ike = PerceivableTarget::new(Vec3::new(0.0, -1640.0, 2000.0), 0.0, false, false);
    let mut ike_c = FleshLipsController::new(
        7,
        Vec3::new(0.0, -1640.0, 0.0),
        0.0,
        DifficultyLevel::Normal,
    );
    ike_c.state = IkeState::Move;
    let mut ike = ActiveEnemy::FleshLips(ike_c);
    step_enemy(
        &mut ike,
        &far_ike,
        &ceil_world,
        180,
        emit.then_some(&mut trace),
        "ike_move",
    );
    assert!(matches!(ike, ActiveEnemy::FleshLips(ref e) if e.path_yaw.abs() > 0.15));

    let mut ike_ch = FleshLipsController::new(
        70,
        Vec3::new(0.0, -1640.0, 0.0),
        0.0,
        DifficultyLevel::Normal,
    );
    ike_ch.state = IkeState::Chase;
    let mut ike_ch = ActiveEnemy::FleshLips(ike_ch);
    step_enemy(&mut ike_ch, &far_ike, &ceil_world, 60, None, "ike_chase");
    assert!(
        matches!(
            ike_ch,
            ActiveEnemy::FleshLips(ref e)
                if e.path_yaw.abs() > 0.15 || e.path.target_angle.abs() > 0.5
        ),
        "ike_ch={ike_ch:?}"
    );

    if let Some(dir) = std::env::var_os("SH2_448_TRACE_OUT") {
        let out_dir = PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&out_dir);
        let _ = std::fs::write(out_dir.join("multi_species_pillar.csv"), trace);
    }
}

//! Retail `.cld` multi-room Vision (`EyeRayMode::Thru`) vs. Pathing (`EyeRayMode::AllNoThru`)
//! parity suite for `SH2-459`:
//! - Final retail `sh2pc.exe` `enCheckPath2` (`0x004a9d20`) -> `enCheckHitEyes2` (`FUN_004a7550`
//!   `0x004a7550` -> `FUN_00527c00(..., 1)`, `EyeRayMode::Thru`): skips `swd` and `Thru` materials
//!   `9` (chainlink fences/railings), `11` (bars/grates), and `12` (invisible walk boundaries).
//! - Physical pathing `enCheckPath` (`0x00145350` / `0x004aac90`) -> `enCheckHitEyes` (`0x00145540`
//!   / `0x004aa920`, `EyeRayMode::AllNoThru`): still blocks on `mat = 9 | 11 | 12` and `swd`.
//! - `enCheckPlayerHitEyes` (`0x00145920` / `0x004a7630`, `EyeRayMode::NoThru`): still blocks on
//!   `mat = 9 | 11` and skips only `mat = 12` and `swd`.
//! - `EddieController::can_see_player_with_walls` (`enEDBCanSeePlayer` `0x0014ce50` / `0x004b1ca0`):
//!   uses `check_path2_ray(PathEnemyType::Eddie, ...)` instead of `AllNoThru` + forbidden rects.

use glam::Vec3;
use sh2_assets::formats::cld::parse_cld;
use sh2_core::ai::creatures::eddie::EddieController;
use sh2_core::ai::pathfinding::{
    check_path2_ray, check_path_ray_for_enemy, EnemyPathState, ForbiddenAreaFlags, ForbiddenRect,
    PathEnemyType, RoomForbiddenAreas,
};
use sh2_core::ai::sensory::{
    evaluate_sensory_with_wall_source, AiWallSource, DifficultyLevel, PerceivableTarget,
    RoomLighting, SensoryNotice, SensoryProfile,
};
use sh2_core::collision::{CollisionWorld, EyeRayMode};
use std::fs;
use std::path::{Path, PathBuf};

fn retail_cld_path(rel: &str) -> Option<PathBuf> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/bg")
        .join(rel);
    if p.exists() {
        return Some(p);
    }
    assert!(
        std::env::var_os("SH2_REQUIRE_RETAIL").is_none(),
        "SH2_REQUIRE_RETAIL is set but retail asset is missing: {}",
        p.display()
    );
    None
}

fn load_cld_world(rel: &str) -> Option<CollisionWorld> {
    let path = retail_cld_path(rel)?;
    let bytes = fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let cld = parse_cld(&bytes).unwrap_or_else(|e| panic!("parse {}: {e}", path.display()));
    Some(CollisionWorld::from_cld(&cld))
}

#[test]
fn ap50_wood_side_bars_mat11_vision_sees_through_pathing_blocks() {
    let Some(world) = load_cld_world("ap/ap50.cld") else {
        eprintln!("skipping ap50.cld test: retail assets missing");
        return;
    };

    // Pyramid Head behind Wood Side 2F iron bars (`wld[22..23]`, `mat = 11`,
    // `Z = 28954.6..29067.4`, `Y = [-1600..0]`).
    let ph_pos = Vec3::new(-99400.0, 0.0, 31650.0);
    let james_pos = Vec3::new(-99356.0, -5.0, 28769.0);
    let src = AiWallSource::World(&world);

    let vision = check_path2_ray(PathEnemyType::PyramidHead, ph_pos, james_pos, src);
    assert!(
        vision < 0.0,
        "ap50.cld: check_path2_ray (Thru) must see through mat=11 bars, got {vision}"
    );

    let pathing = check_path_ray_for_enemy(
        PathEnemyType::PyramidHead,
        ph_pos,
        james_pos,
        300.0,
        src,
        None,
    );
    assert!(
        pathing >= 0.0,
        "ap50.cld: check_path_ray_for_enemy (AllNoThru) must block on mat=11 bars, got {pathing}"
    );
}

#[test]
fn ps25_toluca_prison_bars_mat11_thru_vs_allnothru_vs_nothru() {
    let Some(world) = load_cld_world("ps/ps25.cld") else {
        eprintln!("skipping ps25.cld test: retail assets missing");
        return;
    };

    // Toluca Prison cell block iron bars (`wld[8..9]`, `mat = 11`, `X = -100050..-99900`,
    // `Y = [-2800..0]`, `Z = [14950..25050]`; `Z = 19400` passes cleanly through the open cell
    // doorway between solid cell dividers at `Z = 19125` and `Z = 19900`).
    let from = Vec3::new(-101000.0, 0.0, 19400.0);
    let to = Vec3::new(-99000.0, 0.0, 19400.0);
    let src = AiWallSource::World(&world);

    // 1. Retail `enCheckPath2` (`Thru`): sees through `mat = 11` bars.
    let vision = check_path2_ray(PathEnemyType::LyingFigure, from, to, src);
    assert!(
        vision < 0.0,
        "ps25.cld: check_path2_ray (Thru) must see through mat=11 cell bars, got {vision}"
    );

    // 2. Physical pathing `enCheckPath` (`AllNoThru`): blocked by `mat = 11` bars.
    let pathing = check_path_ray_for_enemy(PathEnemyType::LyingFigure, from, to, 250.0, src, None);
    assert!(
        pathing >= 0.0,
        "ps25.cld: check_path_ray_for_enemy (AllNoThru) must block on mat=11 bars, got {pathing}"
    );

    // 3. `enCheckPlayerHitEyes` (`NoThru`): still blocked by `mat = 11` bars.
    let no_thru = world.check_ai_los_with_mode(
        Vec3::new(from.x, -750.0, from.z),
        Vec3::new(to.x, -750.0, to.z),
        EyeRayMode::NoThru,
    );
    assert!(
        no_thru >= 0.0,
        "ps25.cld: EyeRayMode::NoThru must block on mat=11 cell bars, got {no_thru}"
    );
}

#[test]
fn cc35_south_vale_fence_mat9_sensory_spots_while_en_set_path_steers() {
    let Some(world) = load_cld_world("cc/cc35.cld") else {
        eprintln!("skipping cc35.cld test: retail assets missing");
        return;
    };

    // Nighttime South Vale chainlink fence (`wld[5]`, `mat = 9`, `X = [-49720..-47786.1]`,
    // `Y = [-1511.2..153.8]`, `Z = [68590..69027]`, one-sided normal facing `-Z` toward `Z = 68000`).
    let enemy_pos = Vec3::new(-48750.0, 0.0, 68000.0);
    let james_pos = Vec3::new(-48750.0, 0.0, 69600.0);
    let facing_james_yaw = (james_pos.x - enemy_pos.x).atan2(james_pos.z - enemy_pos.z);
    let src = AiWallSource::World(&world);

    // 1. `evaluate_sensory_with_wall_source` (`Thru`) spots James through the chainlink fence.
    let target = PerceivableTarget::new(james_pos, 0.0, false, false);
    let notice = evaluate_sensory_with_wall_source(
        &SensoryProfile::lying_figure(),
        enemy_pos,
        facing_james_yaw,
        &target,
        RoomLighting::Lit,
        DifficultyLevel::Normal,
        src,
    );
    assert_eq!(
        notice,
        SensoryNotice::VisualContact,
        "cc35.cld: sensory vision (Thru) must spot James across mat=9 chainlink fence"
    );

    // 2. Physical pathing (`AllNoThru`) blocks on the fence and `en_set_path` steers around it.
    let direct_path = check_path_ray_for_enemy(
        PathEnemyType::LyingFigure,
        enemy_pos,
        james_pos,
        250.0,
        src,
        None,
    );
    assert!(
        direct_path >= 0.0,
        "cc35.cld: check_path_ray_for_enemy (AllNoThru) must block on mat=9 fence, got {direct_path}"
    );

    let mut path_state = EnemyPathState::new(facing_james_yaw);
    let blocked = path_state.set_path(
        PathEnemyType::LyingFigure,
        enemy_pos,
        james_pos,
        0.0,
        1,
        |a, b| check_path_ray_for_enemy(PathEnemyType::LyingFigure, a, b, 250.0, src, None),
    );
    assert!(
        blocked,
        "cc35.cld: enSetPath must detect mat=9 fence obstacle and steer around it"
    );
}

#[test]
fn hp137_hospital_rooftop_ced_mat9_skipped_while_solid_blocks() {
    let Some(world) = load_cld_world("hp/hp137.cld") else {
        eprintln!("skipping hp137.cld test: retail assets missing");
        return;
    };

    let src = AiWallSource::World(&world);

    // 1. Rooftop chainlink fence `ced[1]` (`mat = 9`, `X = 14700`, `Y = [-1050..0]`,
    // `Z = [-27550..-23300]`): skipped by `check_path2_ray` (`Thru`), blocked by `AllNoThru` and
    // `NoThru`.
    let fence_from = Vec3::new(15300.0, 0.0, -25000.0);
    let fence_to = Vec3::new(14100.0, 0.0, -25000.0);
    let fence_thru = check_path2_ray(PathEnemyType::PyramidHead, fence_from, fence_to, src);
    assert!(
        fence_thru < 0.0,
        "hp137.cld: check_path2_ray (Thru) must skip ced[1] mat=9, got {fence_thru}"
    );
    let fence_all_no_thru = check_path_ray_for_enemy(
        PathEnemyType::PyramidHead,
        fence_from,
        fence_to,
        300.0,
        src,
        None,
    );
    assert!(
        fence_all_no_thru >= 0.0,
        "hp137.cld: AllNoThru must block on ced[1] mat=9, got {fence_all_no_thru}"
    );

    // 2. Solid `ced[21]` (`mat = 5`, `X = 18275`, `Y = [-300..0]`, `Z = [-22550..-22200]`) and
    // solid `wld[0]` (`mat = 0`, `X = 16850`, `Y = [-1600..0]`, `Z = [-22850..-21200]`) still
    // block `check_path2_ray` (`Thru`).
    let solid_ced_hit = check_path2_ray(
        PathEnemyType::Creeper,
        Vec3::new(17800.0, 0.0, -22375.0),
        Vec3::new(18600.0, 0.0, -22375.0),
        src,
    );
    assert!(
        solid_ced_hit >= 0.0,
        "hp137.cld: solid ced[21] (mat=5) must still block check_path2_ray, got {solid_ced_hit}"
    );

    let solid_wld_hit = check_path2_ray(
        PathEnemyType::PyramidHead,
        Vec3::new(17500.0, 0.0, -22000.0),
        Vec3::new(16200.0, 0.0, -22000.0),
        src,
    );
    assert!(
        solid_wld_hit >= 0.0,
        "hp137.cld: solid wld[0] (mat=0) must still block check_path2_ray, got {solid_wld_hit}"
    );
}

#[test]
fn ps193_eddie_meat_locker_can_see_player_uses_check_path2_ray() {
    let Some(world) = load_cld_world("ps/ps193.cld") else {
        eprintln!("skipping ps193.cld test: retail assets missing");
        return;
    };

    let src = AiWallSource::World(&world);

    // 1. `wld[34]` (`mat = 9`, `X = 137850`, `Y = [-2200..-600]`, `Z = [-103000..-98200]`):
    // Eddie sees James across `mat = 9` even when a forbidden rect sits between them
    // (`enCheckPath2` does not run `enCheckForbiddenArea`), while `AllNoThru` blocks.
    let eddie_pos = Vec3::new(138500.0, 0.0, -100500.0);
    let james_across_mat9 = Vec3::new(137200.0, 0.0, -100500.0);
    let yaw_to_james = (james_across_mat9.x - eddie_pos.x).atan2(james_across_mat9.z - eddie_pos.z);
    let mut eddie = EddieController::new(1, eddie_pos, yaw_to_james, true, DifficultyLevel::Normal);
    // Keep phase = 0 for the pure `.cld` wall test so meat pendulums don't interfere.
    eddie.phase = 0;

    let forbidden = RoomForbiddenAreas {
        rects: vec![ForbiddenRect::new(137500.0, -101000.0, 138200.0, -100000.0)],
        flags: ForbiddenAreaFlags::default(),
    };
    assert!(
        check_path_ray_for_enemy(
            PathEnemyType::Eddie,
            eddie_pos,
            james_across_mat9,
            200.0,
            src,
            Some(&forbidden),
        ) >= 0.0,
        "ps193.cld: AllNoThru pathing must block on wld[34] mat=9 / forbidden rect"
    );
    assert!(
        eddie.can_see_player_with_walls(james_across_mat9, src, Some(&forbidden)) > 0,
        "ps193.cld: Eddie can_see_player_with_walls (check_path2_ray Thru) must see across mat=9"
    );

    // 2. `swd[0]` (`mat = 12`, `X = [142650..142700]`, `Y = [-780..0]`, `Z = [-98762.5..-98456]`):
    // skipped by `check_path2_ray` (`Thru` excludes `swd` and `mat = 12`), stopping before outer
    // solid wall `wld[19]` at `X = 142850`.
    let eddie_swd_pos = Vec3::new(142000.0, 0.0, -98600.0);
    let james_across_swd = Vec3::new(142800.0, 0.0, -98600.0);
    let yaw_swd =
        (james_across_swd.x - eddie_swd_pos.x).atan2(james_across_swd.z - eddie_swd_pos.z);
    let mut eddie_swd =
        EddieController::new(2, eddie_swd_pos, yaw_swd, true, DifficultyLevel::Normal);
    eddie_swd.phase = 0;
    assert!(
        check_path_ray_for_enemy(
            PathEnemyType::Eddie,
            eddie_swd_pos,
            james_across_swd,
            200.0,
            src,
            None,
        ) >= 0.0,
        "ps193.cld: AllNoThru pathing must block on swd[0] mat=12"
    );
    assert!(
        eddie_swd.can_see_player_with_walls(james_across_swd, src, None) > 0,
        "ps193.cld: Eddie can_see_player_with_walls must see across swd[0] mat=12"
    );

    // 3. Solid wall `wld[0]` (`mat = 0`, `X = [140220..140585]`, `Y = [-2200..-600]`,
    // `Z = -104050`): still blocks Eddie's vision (`returns 0`).
    let eddie_solid_pos = Vec3::new(140400.0, 0.0, -103400.0);
    let james_behind_solid = Vec3::new(140400.0, 0.0, -104700.0);
    let yaw_solid =
        (james_behind_solid.x - eddie_solid_pos.x).atan2(james_behind_solid.z - eddie_solid_pos.z);
    let mut eddie_solid =
        EddieController::new(3, eddie_solid_pos, yaw_solid, true, DifficultyLevel::Normal);
    eddie_solid.phase = 0;
    assert_eq!(
        eddie_solid.can_see_player_with_walls(james_behind_solid, src, None),
        0,
        "ps193.cld: solid wld[0] (mat=0) must block Eddie can_see_player_with_walls"
    );
}

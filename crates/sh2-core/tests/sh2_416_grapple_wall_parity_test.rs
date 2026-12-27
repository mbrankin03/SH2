//! End-to-end live-pipeline 1:1 PS2/PC parity tests for `SH2-416` (grapples & `.cld` walls):
//! 1. Programmatic verification of ALL boss grapple `_AnimeInfo` tables against raw `sh2pc.exe`
//!    (`0x008d6c78`, `0x008debcc`, `0x008cf51c`, `0x007afcb0`, `0x007afce0`).
//! 2. Flesh Lips (`hp37`) live `CombatArena` grapple: `Latching` plays `GRAB` (`230..=244`),
//!    `Holding` slews at `500 mm/s` and plays `LOOP` (`245..=268`), `BreakingOut` plays
//!    `RELEASE` (`299..=328`) and immediately grounds James via `PlayerSetHeight` (`y == 0.0`)
//!    with zero 250 mm enemy teleport.
//! 3. Retail `ps97.cld` Abstract Daddy corner-push containment via 5-iteration `cl_collect_chara_all`
//!    with interleaved `.cld` `check_bg_to_chara` (0 wall breaches).

use glam::Vec3;
use sh2_assets::formats::cld::parse_cld;
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::sensory::DifficultyLevel;
use sh2_core::ai::ActiveEnemy;
use sh2_core::animation::JamesStageClips;
use sh2_core::collision::CollisionWorld;
use sh2_core::combat::grapple::anchor::{compute_grapple_is_rear, hugged_slew_spec_pc};
use sh2_core::combat::grapple::{
    BestiaryId, GrapplePhase, SPEC_ABSTRACT_DADDY, SPEC_FLESH_LIPS, SPEC_MARY_BOSS,
    SPEC_MARY_MOTH_SWARM, SPEC_PYRAMID_HEAD,
};
use sh2_core::combat::{CombatArena, CombatInputSnapshot};

const DT_60HZ: f32 = 1.0 / 60.0;

fn retail_file_bytes(rel: &str) -> Option<Vec<u8>> {
    let resolved = sh2_assets::AssetPathResolver::resolve().game_root.join(rel);
    if resolved.exists() {
        return std::fs::read(&resolved).ok();
    }
    let fallback = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2")
        .join(rel);
    fallback.exists().then(|| std::fs::read(&fallback).unwrap())
}

fn read_pe_va_bytes(pe: &[u8], va: u32, len: usize) -> &[u8] {
    let pe_off = u32::from_le_bytes(pe[0x3c..0x40].try_into().unwrap()) as usize;
    let num_sec = u16::from_le_bytes(pe[pe_off + 6..pe_off + 8].try_into().unwrap()) as usize;
    let opt_sz = u16::from_le_bytes(pe[pe_off + 20..pe_off + 22].try_into().unwrap()) as usize;
    let image_base = u32::from_le_bytes(pe[pe_off + 24 + 28..pe_off + 24 + 32].try_into().unwrap());
    let rva = va - image_base;
    let sec_off = pe_off + 24 + opt_sz;
    for i in 0..num_sec {
        let s = &pe[sec_off + i * 40..sec_off + (i + 1) * 40];
        let sva = u32::from_le_bytes(s[12..16].try_into().unwrap());
        let rsz = u32::from_le_bytes(s[16..20].try_into().unwrap());
        let rptr = u32::from_le_bytes(s[20..24].try_into().unwrap());
        if sva <= rva && rva < sva + rsz {
            let off = (rptr + (rva - sva)) as usize;
            return &pe[off..off + len];
        }
    }
    panic!("VA {va:#x} not mapped in sh2pc.exe");
}

fn load_retail_cld(rel: &str) -> Option<CollisionWorld> {
    let bytes = retail_file_bytes(rel)?;
    let cld = parse_cld(&bytes).expect("parse retail .cld");
    Some(CollisionWorld::from_cld(&cld))
}

#[test]
fn sh2_416_all_boss_grapple_clips_match_raw_sh2pc_anime_info() {
    let Some(pe) = retail_file_bytes("sh2pc.exe") else {
        eprintln!("Skipping raw sh2pc.exe _AnimeInfo check (retail binary not present)");
        return;
    };

    const BASE_FRAME: u32 = 1024; // `aid 20001` start in all 4 stage tables
    let checks = [
        // (VA, expected_aid, clip)
        (0x008d_6c78, 20038, JamesStageClips::FLESH_LIPS_CHOKE_GRAB),
        (0x008d_6c84, 20039, JamesStageClips::FLESH_LIPS_CHOKE_LOOP),
        (0x008d_6c90, 20040, JamesStageClips::FLESH_LIPS_CHOKE_DEATH),
        (
            0x008d_6c9c,
            20041,
            JamesStageClips::FLESH_LIPS_CHOKE_RELEASE,
        ),
        (
            0x008d_ebcc,
            20029,
            JamesStageClips::PYRAMID_HEAD_STAIR_CHOKE_GRAB,
        ),
        (
            0x008d_ebd8,
            20030,
            JamesStageClips::PYRAMID_HEAD_STAIR_CHOKE_LOOP,
        ),
        (
            0x008d_ebe4,
            20031,
            JamesStageClips::PYRAMID_HEAD_STAIR_CHOKE_DEATH,
        ),
        (
            0x008d_ebf0,
            20032,
            JamesStageClips::PYRAMID_HEAD_STAIR_CHOKE_RELEASE,
        ),
        (
            0x008c_f51c,
            20042,
            JamesStageClips::ABSTRACT_DADDY_FRONT_GRAB,
        ),
        (
            0x008c_f528,
            20043,
            JamesStageClips::ABSTRACT_DADDY_STRUGGLE_LIFT,
        ),
        (
            0x008c_f534,
            20044,
            JamesStageClips::ABSTRACT_DADDY_FRONT_RELEASE,
        ),
        (
            0x008c_f540,
            20045,
            JamesStageClips::ABSTRACT_DADDY_FRONT_DEATH,
        ),
        (
            0x008c_f54c,
            20046,
            JamesStageClips::ABSTRACT_DADDY_BACK_GRAB,
        ),
        (
            0x008c_f558,
            20047,
            JamesStageClips::ABSTRACT_DADDY_BACK_LOOP,
        ),
        (
            0x008c_f564,
            20048,
            JamesStageClips::ABSTRACT_DADDY_BACK_RELEASE,
        ),
        (
            0x008c_f570,
            20049,
            JamesStageClips::ABSTRACT_DADDY_BACK_DEATH,
        ),
        (0x007a_fcb0, 20050, JamesStageClips::MARY_MOTH_GRAB),
        (0x007a_fcbc, 20051, JamesStageClips::MARY_MOTH_RELEASE),
        (0x007a_fcc8, 20052, JamesStageClips::MARY_MOTH_LOOP),
        (0x007a_fcd4, 20053, JamesStageClips::MARY_MOTH_LOOP_B),
        (
            0x007a_fce0,
            20054,
            JamesStageClips::MARY_TENTACLE_CHOKE_LOOP,
        ),
        (
            0x007a_fcec,
            20055,
            JamesStageClips::MARY_TENTACLE_CHOKE_DEATH,
        ),
        (
            0x007a_fcf8,
            20056,
            JamesStageClips::MARY_TENTACLE_CHOKE_GRAB,
        ),
        (
            0x007a_fd04,
            20057,
            JamesStageClips::MARY_TENTACLE_CHOKE_RELEASE,
        ),
    ];

    for (va, expected_aid, clip) in checks {
        let raw = read_pe_va_bytes(&pe, va, 12);
        let aid = i16::from_le_bytes(raw[0..2].try_into().unwrap());
        let spd = i16::from_le_bytes(raw[4..6].try_into().unwrap());
        let start = i16::from_le_bytes(raw[6..8].try_into().unwrap()) as u32;
        let end = i16::from_le_bytes(raw[8..10].try_into().unwrap()) as u32;
        let looping = i16::from_le_bytes(raw[10..12].try_into().unwrap()) != 0;
        let expected_fps = (spd as f32 / 2048.0) * 30.0;

        assert_eq!(aid, expected_aid, "aid mismatch at {va:#x}");
        assert_eq!(
            clip.start_frame,
            start - BASE_FRAME,
            "start mismatch at {va:#x}"
        );
        assert_eq!(clip.end_frame, end - BASE_FRAME, "end mismatch at {va:#x}");
        assert!(
            (clip.fps - expected_fps).abs() < 1e-4,
            "fps mismatch at {va:#x}"
        );
        assert_eq!(clip.looping, looping, "loop flag mismatch at {va:#x}");
    }

    // Also verify `SPEC_*` wiring and per-boss PC slew rates (`sh2pc_00550000.c:5004-5033`).
    assert_eq!(
        SPEC_FLESH_LIPS.james_breakout_clip,
        JamesStageClips::FLESH_LIPS_CHOKE_RELEASE
    );
    assert_eq!(
        SPEC_PYRAMID_HEAD.james_breakout_clip,
        JamesStageClips::PYRAMID_HEAD_STAIR_CHOKE_RELEASE
    );
    assert_eq!(
        SPEC_ABSTRACT_DADDY.james_grab_clip,
        JamesStageClips::ABSTRACT_DADDY_FRONT_GRAB
    );
    assert_eq!(
        SPEC_MARY_BOSS.james_breakout_clip,
        JamesStageClips::MARY_TENTACLE_CHOKE_RELEASE
    );
    assert_eq!(
        SPEC_MARY_MOTH_SWARM.james_grab_clip,
        JamesStageClips::MARY_MOTH_GRAB
    );
    assert_eq!(
        SPEC_MARY_MOTH_SWARM.james_struggle_clip,
        JamesStageClips::MARY_MOTH_LOOP
    );
    assert_eq!(
        SPEC_MARY_MOTH_SWARM.james_breakout_clip,
        JamesStageClips::MARY_MOTH_RELEASE
    );

    assert_eq!(
        hugged_slew_spec_pc(BestiaryId::FleshLips, 61, false)
            .unwrap()
            .1,
        500.0
    );
    assert_eq!(
        hugged_slew_spec_pc(BestiaryId::PyramidHead, 54, false)
            .unwrap()
            .1,
        100.0
    );
    assert_eq!(
        hugged_slew_spec_pc(BestiaryId::AbstractDaddy, 64, false)
            .unwrap()
            .1,
        250.0
    );
    assert!(
        !hugged_slew_spec_pc(BestiaryId::AbstractDaddy, 64, true)
            .unwrap()
            .2
    );
    assert_eq!(
        hugged_slew_spec_pc(BestiaryId::MaryBoss, 66, false)
            .unwrap()
            .1,
        750.0
    );
    assert!(hugged_slew_spec_pc(BestiaryId::MaryBoss, 69, false).is_none());
}

#[test]
fn sh2_416_flesh_lips_live_grapple_latch_and_grounded_breakout_no_teleport() {
    let cld = load_retail_cld("data/bg/hp/hp37.cld");
    let mut arena = CombatArena::new();
    arena.ai.enemies.clear();
    arena.ai.difficulty = DifficultyLevel::Normal;
    arena.player_position = Vec3::new(-140_000.0, 0.0, -20_000.0);
    let fl_pos = Vec3::new(-140_000.0, -1640.0, -20_000.0);
    arena
        .ai
        .spawn_enemy(EnemySpecies::FleshLips, 1, fl_pos, 0.0);
    arena.ai.enemies[0].set_attacking(true);

    assert!(arena.initiate_grapple_from_hit(0));
    assert_eq!(
        arena.grapple_session.as_ref().unwrap().phase,
        GrapplePhase::Latching
    );
    assert_eq!(
        arena.active_grapple_player_clip(),
        Some(JamesStageClips::FLESH_LIPS_CHOKE_GRAB),
        "Latching must play aid 20038 GRAB clip"
    );

    // Advance 30 ticks (~0.5s): still Latching (1.0s clip), James lifted upward toward -89.1mm.
    for _ in 0..30 {
        arena.process_grapple_lifecycle(cld.as_ref(), DT_60HZ);
    }
    assert_eq!(
        arena.grapple_session.as_ref().unwrap().phase,
        GrapplePhase::Latching
    );
    assert!(
        arena.player_position.y < -50.0,
        "Expected James slewed upward during Latching, got y={}",
        arena.player_position.y
    );

    // Advance another 35 ticks (~1.08s total): transitions to Holding (aid 20039 LOOP).
    for _ in 0..35 {
        arena.process_grapple_lifecycle(cld.as_ref(), DT_60HZ);
    }
    assert_eq!(
        arena.grapple_session.as_ref().unwrap().phase,
        GrapplePhase::Holding
    );
    assert_eq!(
        arena.active_grapple_player_clip(),
        Some(JamesStageClips::FLESH_LIPS_CHOKE_LOOP)
    );

    // Drain struggle gauge to trigger BreakingOut: must play aid 20041 RELEASE, ground James
    // immediately (`y == 0.0`), and NOT teleport Flesh Lips by 250 mm.
    let fl_before = arena.ai.enemies[0].position();
    arena.register_grapple_struggle_input_dt(120, DT_60HZ, false);
    arena.process_grapple_lifecycle(cld.as_ref(), DT_60HZ);
    assert_eq!(
        arena.grapple_session.as_ref().unwrap().phase,
        GrapplePhase::BreakingOut
    );
    assert_eq!(
        arena.active_grapple_player_clip(),
        Some(JamesStageClips::FLESH_LIPS_CHOKE_RELEASE)
    );
    assert!(
        arena.player_position.y.abs() < 1e-2,
        "PlayerSetHeight must immediately ground James on BreakingOut, got y={}",
        arena.player_position.y
    );
    let fl_after = arena.ai.enemies[0].position();
    assert!(
        (fl_after - fl_before).length() < 1e-3,
        "BreakingOut must NOT teleport enemy by 250 mm: before={fl_before:?} after={fl_after:?}"
    );
}

#[test]
fn sh2_416_ps97_abstract_daddy_corner_push_keeps_james_inside_walls() {
    let Some(world) = load_retail_cld("data/bg/ps/ps97.cld") else {
        eprintln!("Skipping retail ps97.cld corner-push test (retail assets not present)");
        return;
    };
    let mut arena = CombatArena::new();
    arena.ai.enemies.clear();
    arena.ai.difficulty = DifficultyLevel::Normal;
    // Playtest report coordinates: `note_20261227_190025_abstract_daddy_is_able_to_push_james_out_of_the`.
    arena.player_position = Vec3::new(19_578.62, -5.0, 58_684.97);
    arena.player_yaw = (-106.627_49_f32).to_radians();
    arena.ai.spawn_enemy(
        EnemySpecies::AbstractDaddy,
        1,
        Vec3::new(19_800.0, -5.0, 58_850.0),
        0.0,
    );
    if let ActiveEnemy::AbstractDaddy(ref mut pap) = arena.ai.enemies[0].controller {
        pap.is_boss = true;
    }

    let initial_floor = world.sample_floor_height(
        arena.player_position.x,
        arena.player_position.z,
        arena.player_position.y,
        250.0,
        1000.0,
    );
    assert!(
        initial_floor.is_some(),
        "start position must stand on ps97 floor"
    );

    for tick in 0..120 {
        // Drive Abstract Daddy directly into James toward the corner wall every tick.
        let p = arena.player_position;
        arena.ai.enemies[0].set_position(Vec3::new(p.x + 120.0, p.y, p.z + 120.0));
        arena.tick_with_collision_input(CombatInputSnapshot::default(), Some(&world), DT_60HZ);
        let floor = world.sample_floor_height(
            arena.player_position.x,
            arena.player_position.z,
            arena.player_position.y,
            250.0,
            1000.0,
        );
        assert!(
            floor.is_some(),
            "tick {tick}: Abstract Daddy pushed James outside ps97.cld room at {:?}",
            arena.player_position
        );
    }
}

#[test]
fn sh2_416_abstract_daddy_rear_grapple_slew_facing_and_clips() {
    use std::f32::consts::{FRAC_PI_2, PI};

    // 1. Exact `DAT_003c8414` / `DAT_01fb811b` angle boundary check (`m3_play.c:785-802` /
    //    `sh2pc_00530000.c:2208-2232`): rear iff `-PI/2 <= wrap_pi(enemy_yaw - player_yaw) < PI/2`.
    assert!(compute_grapple_is_rear(BestiaryId::AbstractDaddy, 0.0, 0.0));
    assert!(compute_grapple_is_rear(
        BestiaryId::AbstractDaddy,
        -FRAC_PI_2,
        0.0
    ));
    assert!(!compute_grapple_is_rear(
        BestiaryId::AbstractDaddy,
        FRAC_PI_2,
        0.0
    ));
    assert!(!compute_grapple_is_rear(BestiaryId::AbstractDaddy, PI, 0.0));
    assert!(!compute_grapple_is_rear(BestiaryId::PyramidHead, 0.0, 0.0));

    // 2. Live `CombatArena` rear AD grab: same-facing, 250 mm/s slew toward `PS2_HUGGING_POS[3]`
    //    (`z = -300.0 + 176.7915 = -123.2085`), and rear clip sequence `20046 -> 20047 -> 20048`.
    let mut arena = CombatArena::new();
    arena.ai.enemies.clear();
    arena.ai.difficulty = DifficultyLevel::Normal;
    arena.player_position = Vec3::ZERO;
    arena.player_yaw = 0.0;
    arena.ai.spawn_enemy(
        EnemySpecies::AbstractDaddy,
        1,
        Vec3::new(0.0, 0.0, -300.0),
        0.0,
    );
    arena.ai.enemies[0].set_attacking(true);

    assert!(arena.initiate_grapple_from_hit(0));
    let session = arena.grapple_session.as_ref().unwrap();
    assert!(session.is_rear, "expected rear Abstract Daddy grab");
    assert_eq!(session.phase, GrapplePhase::Latching);
    assert_eq!(
        arena.active_grapple_player_clip(),
        Some(JamesStageClips::ABSTRACT_DADDY_BACK_GRAB)
    );
    assert!(arena.player_yaw.abs() < 1e-4, "must keep same facing");

    // 10 ticks @ 60 Hz = 0.1667s @ 250 mm/s = 41.67 mm slew toward `-123.2085` mm.
    for _ in 0..10 {
        arena.process_grapple_lifecycle(None, DT_60HZ);
    }
    assert!(
        (arena.player_position.z - (-41.6667)).abs() < 0.2,
        "expected 250 mm/s rear slew toward -123.2085, got z={}",
        arena.player_position.z
    );

    // Advance into `Holding` (`aid 20047`) until settled at `PS2_HUGGING_POS[3]` (`-123.2085`).
    for _ in 0..35 {
        arena.process_grapple_lifecycle(None, DT_60HZ);
    }
    assert_eq!(
        arena.grapple_session.as_ref().unwrap().phase,
        GrapplePhase::Holding
    );
    assert_eq!(
        arena.active_grapple_player_clip(),
        Some(JamesStageClips::ABSTRACT_DADDY_BACK_LOOP)
    );
    assert!(
        (arena.player_position.z - (-123.2085)).abs() < 0.05,
        "expected settled PS2_HUGGING_POS[3] z=-123.2085, got z={}",
        arena.player_position.z
    );
    assert!(arena.player_yaw.abs() < 1e-4, "must stay same facing");

    // Drain struggle gauge -> `BreakingOut` plays `ABSTRACT_DADDY_BACK_RELEASE` (`aid 20048`).
    arena.register_grapple_struggle_input_dt(120, DT_60HZ, false);
    arena.process_grapple_lifecycle(None, DT_60HZ);
    assert_eq!(
        arena.grapple_session.as_ref().unwrap().phase,
        GrapplePhase::BreakingOut
    );
    assert_eq!(
        arena.active_grapple_player_clip(),
        Some(JamesStageClips::ABSTRACT_DADDY_BACK_RELEASE)
    );
}

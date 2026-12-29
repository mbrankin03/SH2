//! End-to-end live-pipeline 1:1 PS2/PC parity tests for `SH2-447` (Eddie boss AI `ps189`/`ps193`).
//!
//! Split by concern (`revolver_and_clips`, `wall_and_corner`) to keep every file well under the
//! 600 LOC ceiling.

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{compute_bind_locals, evaluate_pose, parse_anm};
use sh2_assets::formats::cld::parse_cld;
use sh2_assets::formats::mdls::parse_mdl;
use sh2_core::ai::creatures::eddie::EddieController;
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::sensory::DifficultyLevel;
use sh2_core::ai::spawn::EnemySpawnVariant;
use sh2_core::ai::ActiveEnemy;
use sh2_core::collision::CollisionWorld;
use sh2_core::combat::attack_list::WeaponGrip;
use sh2_core::combat::enemy_attack_origin::compute_enemy_attack_start_pos;
use sh2_core::combat::CombatArena;
use std::fs;
use std::path::{Path, PathBuf};

mod revolver_and_clips;
mod wall_and_corner;

pub(crate) const DT_60HZ: f32 = 1.0 / 60.0;

fn retail_data_path(rel: &str) -> Option<PathBuf> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data")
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

pub(crate) fn load_eddie_col_mats(frame: usize) -> Option<Vec<Mat4>> {
    let mdl_path = retail_data_path("chr/edi/lll_edi.mdl")?;
    let anm_path = retail_data_path("chr/edi/lll_edi.anm")?;
    let mdl = parse_mdl(&fs::read(mdl_path).unwrap()).unwrap();
    let anm = parse_anm(&fs::read(anm_path).unwrap(), mdl.bone_count, &mdl.parents).unwrap();
    let bind = compute_bind_locals(&mdl.parents, &mdl.initial_matrices);
    let pose = evaluate_pose(&mdl.parents, &bind, &anm.frames[frame]);
    Some(
        pose.iter()
            .map(|r| Mat4::from_cols_array_2d(r).transpose())
            .collect(),
    )
}

pub(crate) fn load_room_world(room: &str) -> Option<CollisionWorld> {
    let cld_path = retail_data_path(&format!("bg/ps/{room}.cld"))?;
    let cld = parse_cld(&fs::read(cld_path).unwrap()).unwrap();
    Some(CollisionWorld::from_cld(&cld))
}

pub(crate) fn maybe_write_proof(filename: &str, body: &str) {
    if let Ok(dir) = std::env::var("SH2_447_PROOF_DIR") {
        let path = Path::new(&dir).join(filename);
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(path, body).expect("write proof trace");
    }
}

pub(crate) fn eddie_mut(arena: &mut CombatArena) -> &mut EddieController {
    match &mut arena.ai.enemies[0].controller {
        ActiveEnemy::Eddie(e) => e,
        _ => panic!("expected Eddie"),
    }
}

pub(crate) fn make_eddie_arena(
    eddie_pos: Vec3,
    eddie_yaw: f32,
    james_pos: Vec3,
    is_room2: bool,
) -> CombatArena {
    let mut arena = CombatArena::default();
    arena.ai.enemies.clear();
    arena.ai.difficulty = DifficultyLevel::Normal;
    arena.player_position = james_pos;
    arena.player_yaw = (eddie_pos.x - james_pos.x).atan2(eddie_pos.z - james_pos.z);
    arena.player.weapon = WeaponGrip::Handgun;
    arena.player.health = 100.0;
    arena.ai.spawn_enemy_with_variant(
        EnemySpecies::Eddie,
        1,
        eddie_pos,
        eddie_yaw,
        EnemySpawnVariant {
            sub_type: if is_room2 { 6 } else { 0 },
            ..Default::default()
        },
    );
    arena
}

pub(crate) fn pitch_deg_for_frame(mats: &[Mat4]) -> (f32, f32, Vec3, Vec3) {
    let ray = compute_enemy_attack_start_pos(
        EnemySpecies::Eddie,
        58,
        0,
        Vec3::ZERO,
        0.0,
        Vec3::new(0.0, 0.0, 2000.0),
        |idx| mats.get(idx).copied(),
    )
    .expect("bone 31 ray");
    let horiz = ray.dir.x.hypot(ray.dir.z).max(1e-5);
    let pitch_deg = (-ray.dir.y).atan2(horiz).to_degrees();
    let y_at_1500 = ray.origin.y + ray.dir.y * (1500.0 / horiz);
    (pitch_deg, y_at_1500, ray.origin, ray.dir)
}

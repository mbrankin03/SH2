//! End-to-end live-pipeline 1:1 PS2/PC parity tests for `SH2-449`:
//! - `mary_combat`: Mary/Maria Final Boss (`ru73`, `en_bos.c`) `enCheckPlayerHitEyes` steering at
//!   James's head bone `0x14` (`JAMES_HEAD_OFFSET_Y = -844.6 mm`) with `EyeRayMode::NoThru`,
//!   `enCheckNoDamageHuman` attack gating, `1.0 * dt` strangle lunge, `SPEC_MARY_BOSS.grab_range = 300.0`
//!   with real retail `bos.mdl`/`bos.anm` bone `0x2c` `world_bone_matrices` dispatch (`10.0` AP initial
//!   strike, behind-back non-latch, guard block), and bone `0x2c` reach audit.
//! - `rooftop_triggers`: Rooftop Ending stairwell collapse triggers (`Flags 503`/`504`, `sh2pc.exe`
//!   `0x0043f6b8..0x0043f752`), `lsi.mdl` bone drops (`0x0043f460..0x0043f6b5`), and
//!   `W_END_F503`/`W_END_F504` dynamic walls.

mod mary_combat;
mod rooftop_triggers;

use glam::Mat4;
use sh2_assets::formats::anm::{compute_bind_locals, evaluate_pose, parse_anm, AnimationFile};
use sh2_assets::formats::cld::parse_cld;
use sh2_assets::formats::mdls::{parse_mdl, ModelFile};
use sh2_core::collision::CollisionWorld;
use sh2_core::combat::CombatArena;

pub(crate) const DT_60HZ: f32 = 1.0 / 60.0;

pub(crate) fn retail_file_bytes(rel: &str) -> Option<Vec<u8>> {
    let resolved = sh2_assets::AssetPathResolver::resolve().data_dir.join(rel);
    if resolved.exists() {
        return std::fs::read(&resolved).ok();
    }
    let fallback = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data")
        .join(rel);
    fallback.exists().then(|| std::fs::read(&fallback).unwrap())
}

pub(crate) fn load_ru73_world() -> Option<CollisionWorld> {
    let bytes = retail_file_bytes("bg/ru/ru73.cld")?;
    let cld = parse_cld(&bytes).expect("parse ru73.cld");
    Some(CollisionWorld::from_cld(&cld))
}

pub(crate) type BosRig = (ModelFile, Vec<[[f32; 4]; 4]>, AnimationFile);

pub(crate) fn load_bos_rig() -> Option<BosRig> {
    let mdl = parse_mdl(&retail_file_bytes("chr/bos/bos.mdl")?).expect("parse bos.mdl");
    let anm = parse_anm(
        &retail_file_bytes("chr/bos/bos.anm")?,
        mdl.bone_count,
        &mdl.parents,
    )
    .expect("parse bos.anm");
    let bind_locals = compute_bind_locals(&mdl.parents, &mdl.initial_matrices);
    Some((mdl, bind_locals, anm))
}

pub(crate) fn populate_world_bones(
    arena: &mut CombatArena,
    mdl: &ModelFile,
    bind_locals: &[[[f32; 4]; 4]],
    anm: &AnimationFile,
) {
    let actor = &mut arena.ai.enemies[0];
    let clip = actor.anim().current_clip();
    let rel = (actor.anim().clip_time() * clip.fps) as usize;
    let abs = (clip.start_frame as usize + rel)
        .min(clip.end_frame as usize)
        .min(anm.frames.len() - 1);
    let pose = evaluate_pose(&mdl.parents, bind_locals, &anm.frames[abs]);
    let pos = actor.position();
    let (es, ec) = actor.yaw().sin_cos();
    let world_row = [
        [ec, 0.0, es, pos.x],
        [0.0, 1.0, 0.0, pos.y],
        [-es, 0.0, ec, pos.z],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let world_col = Mat4::from_cols_array_2d(&world_row).transpose();
    actor.world_bone_matrices.clear();
    actor.world_bone_matrices.extend(
        pose.iter()
            .map(|r| world_col * Mat4::from_cols_array_2d(r).transpose()),
    );
}

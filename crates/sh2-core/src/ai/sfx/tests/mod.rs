//! Deterministic golden-vector tests for SH2-418 split across focused submodules:
//! - `kick_and_water`: kick/stomp grunt `0x2b0d`, pipe lunge `11027`, `enCheckWater`, top-2 3D priority.
//! - `species_part1`: Mannequin, Creeper, Lying Figure, Nurse, Abstract Daddy, Mandarin.
//! - `species_part2`: Pyramid Head (+ wall clang `0x3eeb`), Twin PH, Flesh Lips, Eddie, Mary, Room Insects.

use crate::ai::creatures::anim::CreatureAnimStateKind;
use crate::ai::enemy_actor::EnemyActor;

mod kick_and_water;
mod species_part1;
mod species_part2;

pub(super) fn set_actor_clip_frame(
    actor: &mut EnemyActor,
    clip: crate::animation::AnimationClip,
    rel: u32,
) {
    let t = (rel as f32 + 0.1) / clip.fps;
    actor.anim_mut().restart_transition_to(
        CreatureAnimStateKind::Locomotion,
        clip,
        0.0,
        None,
        None,
    );
    actor.anim_mut().cut_to_relative_frame(0);
    actor.anim_mut().update(t, 0.0);
}

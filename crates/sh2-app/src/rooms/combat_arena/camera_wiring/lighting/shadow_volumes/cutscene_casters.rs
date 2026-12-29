//! Cutscene (`DramaDemoNumber() > 0`) multi-actor `.kg1` stencil & drop-shadow extrusion
//! (`sh2pc.exe` `FUN_005a7560:2228-2252`, `FUN_005a69f0:1892-1908, 2033-2044`).

use glam::Vec3;
use sh2_renderer::shadow::is_pc_demo_char_shadow_suppressed;

use crate::state::AppState;

use super::casters::{
    append_character_caster_with_parent, build_world_bone_matrices_from_row_major,
    is_secondary_caster_allowed, sample_ground_surface, CasterFrameParams, InheritedJmsShadow,
    MAX_PS2_SHADOW_CHAR_CASTERS,
};

/// Extrudes `.kg1` stencil & drop shadows for every visible DramaDemo actor in the active
/// cutscene session using a two-pass order (characters first so James `0x100..=0x103` records
/// his floor plane, alpha fade, and resolved `DAT_01dbbd00` light before held weapons
/// `0x800..=0x80a` inherit them).
pub(super) fn append_cutscene_character_shadows(
    state: &mut AppState,
    params: &CasterFrameParams,
    initial_caster_count: usize,
) -> usize {
    let mut casters = initial_caster_count;
    let mut bone_buf = std::mem::take(&mut state.shadow_pass.bone_matrices_scratch);
    let mut shadow_off = std::mem::take(&mut state.shadow_pass.shadow_off);
    let mut scratch = std::mem::take(&mut state.shadow_pass.scratch);
    let mut stencil_buf = std::mem::take(&mut state.shadow_pass.stencil_verts_scratch);
    let mut drop_buf = std::mem::take(&mut state.shadow_pass.drop_verts_scratch);

    if let Some(ref session) = state.drama_demo_session {
        let mut parent_jms: Option<InheritedJmsShadow> = None;
        for weapon_pass in [false, true] {
            for (actor, asset_opt) in session
                .player
                .actors
                .iter()
                .zip(session.actor_assets.iter())
            {
                if casters >= MAX_PS2_SHADOW_CHAR_CASTERS {
                    break;
                }
                if !actor.visible {
                    continue;
                }
                let Some(asset) = asset_opt.as_ref() else {
                    continue;
                };
                let Some(ref kg1) = asset.kg1 else {
                    continue;
                };
                if asset.pose_scratch.is_empty() {
                    continue;
                }
                let chara_id = actor.anim_info.map_or(0x0103, |info| info.kind_id);
                let is_weapon = (0x800..=0x80a).contains(&chara_id);
                if is_weapon != weapon_pass {
                    continue;
                }
                if is_pc_demo_char_shadow_suppressed(params.demo_id, chara_id, params.demo_frame) {
                    continue;
                }
                if !is_secondary_caster_allowed(params, chara_id) {
                    continue;
                }
                if is_weapon && parent_jms.is_none() {
                    continue;
                }
                let world_row = actor.world_matrix_row_major();
                let actor_pos = Vec3::new(world_row[0][3], world_row[1][3], world_row[2][3]);
                let (ground_y, ground_normal) = if is_weapon {
                    parent_jms.map_or((actor_pos.y, Vec3::NEG_Y), |j| {
                        (j.ground_y_mm, j.ground_normal)
                    })
                } else {
                    sample_ground_surface(state, actor_pos)
                };
                build_world_bone_matrices_from_row_major(
                    &world_row,
                    &asset.pose_scratch,
                    &mut bone_buf,
                );
                let (_, maybe_jms) = append_character_caster_with_parent(
                    kg1,
                    &bone_buf,
                    chara_id,
                    0,
                    actor_pos,
                    ground_y,
                    ground_normal,
                    if is_weapon { parent_jms } else { None },
                    params,
                    &mut shadow_off,
                    &mut scratch,
                    &mut stencil_buf,
                    &mut drop_buf,
                );
                if maybe_jms.is_some() {
                    parent_jms = maybe_jms;
                }
                casters += 1;
            }
        }
    }

    state.shadow_pass.bone_matrices_scratch = bone_buf;
    state.shadow_pass.shadow_off = shadow_off;
    state.shadow_pass.scratch = scratch;
    state.shadow_pass.stencil_verts_scratch = stencil_buf;
    state.shadow_pass.drop_verts_scratch = drop_buf;
    casters
}

use crate::light::{
    CharacterLightPool, CharacterLightType, SpotlightUniforms, CHARACTER_POOL_LINEAR_SCALE,
    MODEL3_LIGHT_ENV_RADIUS_MM,
};
use crate::skeletal::{SortedTransparentRun, TransparentSortScratch};
use crate::SkeletalDrawItem;

/// Per-frame CPU scratch & per-draw-item sorted run tables backing `RenderContext`'s shared
/// transparent skeletal index buffers (`SH2-228`, `SH2-294`).
///
/// Owns the single shared [`TransparentSortScratch`] + `active_prims_scratch` reused across all
/// skeletal draw items so individual [`crate::skeletal::GpuSkeletalMesh`] instances allocate zero
/// bytes of sort scratch.
#[derive(Debug, Default)]
pub(crate) struct SkeletalTransparentSortPool {
    pub(crate) main_indices: Vec<u32>,
    pub(crate) main_item_runs: Vec<Vec<SortedTransparentRun>>,
    pub(crate) reflection_indices: Vec<u32>,
    pub(crate) reflection_item_runs: Vec<Vec<SortedTransparentRun>>,
    pub(super) sort_scratch: TransparentSortScratch,
    pub(super) active_prims_scratch: Vec<bool>,
}

impl SkeletalTransparentSortPool {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn prepare_pass(
        indices: &mut Vec<u32>,
        item_runs: &mut Vec<Vec<SortedTransparentRun>>,
        sort_scratch: &mut TransparentSortScratch,
        active_prims_scratch: &mut Vec<bool>,
        skeletal_meshes: &[SkeletalDrawItem<'_>],
        view_proj: &glam::Mat4,
        force_all_full_body: bool,
        max_indices: usize,
    ) -> bool {
        indices.clear();
        if item_runs.len() < skeletal_meshes.len() {
            item_runs.resize_with(skeletal_meshes.len(), Vec::new);
        }
        for runs in item_runs.iter_mut() {
            runs.clear();
        }
        for (i, (mesh, matrices, _)) in skeletal_meshes.iter().enumerate() {
            let force_full = force_all_full_body || is_reflected_skin_matrices(matrices);
            let prev_len = indices.len();
            if mesh.sort_transparent_into(
                matrices,
                view_proj,
                force_full,
                sort_scratch,
                active_prims_scratch,
                indices,
                &mut item_runs[i],
            ) && indices.len() > max_indices
            {
                // Exceeded shared pool capacity; truncate this item so draw falls through cleanly to `mesh.index_buffer`.
                indices.truncate(prev_len);
                item_runs[i].clear();
            }
        }
        !indices.is_empty()
    }
}

/// Returns `true` when the first bone's 3x3 linear basis has a negative determinant
/// (e.g. a planar mirror reflection across `X = -20000.0` in `er01.map`), which flips
/// triangle winding and requires front-face culling (`CullFront`).
///
/// Replaces the legacy pointer-equality `is_mirror_duplicate` heuristic (`SH2-228`), which
/// misclassified 2nd+ enemies sharing the same `GpuSkeletalMesh` (e.g. multiple Lying Figures
/// in Stage 5 Town East) as mirror reflections and rendered them inside-out.
#[must_use]
pub(crate) fn is_reflected_skin_matrices(matrices: &[[[f32; 4]; 4]]) -> bool {
    let Some(m) = matrices.first() else {
        return false;
    };
    let a = m[0][0];
    let b = m[0][1];
    let c = m[0][2];
    let d = m[1][0];
    let e = m[1][1];
    let f = m[1][2];
    let g = m[2][0];
    let h = m[2][1];
    let i = m[2][2];
    let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    det < 0.0
}

/// Evaluates `Model3UpdateLightEnv` (`SLUS_202.28` `0x00128e00`) for a single skeletal character
/// against `base_pool`, returning per-character [`SpotlightUniforms`] without double-counting
/// parallel slot 0 (`skeletal/shader.rs:202-210` already applies `spotlight.color_outer` for
/// slot 0; auxiliary parallel slots `1..p_count` match `camera_wiring.rs:410` and `cutscene.rs:202`).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn apply_character_light_pool_to_uniforms(
    base_uniforms: SpotlightUniforms,
    base_pool: &CharacterLightPool,
    char_pos: glam::Vec3,
    is_night: bool,
    is_cutscene: bool,
) -> SpotlightUniforms {
    let mut scratch = base_pool.clone();
    apply_character_light_pool_to_uniforms_with_scratch(
        base_uniforms,
        base_pool,
        &mut scratch,
        char_pos,
        is_night,
        is_cutscene,
        false,
    )
}

/// Evaluates `Model3UpdateLightEnv` (`SLUS_202.28` `0x00128e00`) using a caller-owned
/// `scratch_pool` so multi-character passes reuse a single [`CharacterLightPool`] (`SH2-296`).
///
/// When `clustered_lighting_enabled` is `true` and `is_cutscene` is `false`, `u.point_positions`
/// and `u.point_colors` are left zeroed because `sync_clustered_lights` already uploads room
/// `DrawEnvData::point_lights` into the Clustered Forward+ light buffer (`SH2-356`, preventing 2x
/// double-lighting on skeletal characters in `NativeEnhanced` gameplay).
pub(crate) fn apply_character_light_pool_to_uniforms_with_scratch(
    base_uniforms: SpotlightUniforms,
    base_pool: &CharacterLightPool,
    scratch_pool: &mut CharacterLightPool,
    char_pos: glam::Vec3,
    is_night: bool,
    is_cutscene: bool,
    clustered_lighting_enabled: bool,
) -> SpotlightUniforms {
    scratch_pool.clone_from(base_pool);
    scratch_pool.update_fake_lights(char_pos);
    scratch_pool.update_parallels();
    scratch_pool.update_extras_with_context(
        MODEL3_LIGHT_ENV_RADIUS_MM,
        char_pos,
        is_night,
        is_cutscene,
        false,
    );
    let pool = &*scratch_pool;

    let mut u = base_uniforms;
    // Reset all parallel slots so stale auxiliary slots never leak when `p_count` shrinks,
    // and keep `parallel_dirs[0][3] == 0.0` so slot 0 is never double-counted with `color_outer`.
    u.parallel_dirs = [[0.0, 0.0, 1.0, 0.0]; 3];
    u.parallel_colors = [[0.0; 4]; 3];
    if let (Some(nlm), Some(lcm)) = (pool.nth_parallel_nlm(0), pool.nth_parallel_lcm(0)) {
        let nlm_cols = nlm.to_cols_array_2d();
        let lcm_cols = lcm.to_cols_array_2d();
        let p_count = pool.valid_parallel_count().min(3);
        for slot in 1..p_count {
            u.parallel_dirs[slot] = [nlm_cols[0][slot], nlm_cols[1][slot], nlm_cols[2][slot], 1.0];
            u.parallel_colors[slot] = [
                lcm_cols[slot][0] * CHARACTER_POOL_LINEAR_SCALE,
                lcm_cols[slot][1] * CHARACTER_POOL_LINEAR_SCALE,
                lcm_cols[slot][2] * CHARACTER_POOL_LINEAR_SCALE,
                0.0,
            ];
        }
    }
    // Apply top-3 per-character point lights (`UpdateExtras` `0x00127360`).
    // During normal gameplay (`!is_cutscene`) with Clustered Forward+ enabled, `sync_clustered_lights`
    // already uploads room `DrawEnvData::point_lights` into `cluster_lights`, so leave
    // `u.point_positions`/`u.point_colors` zeroed to prevent 2x double-lighting in `skinning.wgsl`
    // (`SH2-356`). During cutscenes (`is_cutscene == true`), `sync_clustered_lights` excludes `.dds`
    // `DemoLightKind::Point` and skips `draw_env`, so `u.point_positions` carries character-only points.
    u.point_positions = [[0.0; 4]; 3];
    u.point_colors = [[0.0; 4]; 3];
    if !clustered_lighting_enabled || is_cutscene {
        let mut pt_out = 0usize;
        for ei in 0..pool.valid_extra_count() {
            if pt_out >= 3 {
                break;
            }
            if let Some(entry) = pool.nth_valid_extra(ei) {
                if entry.kind == CharacterLightType::Point {
                    u.point_positions[pt_out] = [
                        entry.world_pos.x,
                        entry.world_pos.y,
                        entry.world_pos.z,
                        entry.falloff_near_mm,
                    ];
                    u.point_colors[pt_out] = [
                        entry.color.x * CHARACTER_POOL_LINEAR_SCALE,
                        entry.color.y * CHARACTER_POOL_LINEAR_SCALE,
                        entry.color.z * CHARACTER_POOL_LINEAR_SCALE,
                        entry.falloff_far_mm,
                    ];
                    pt_out += 1;
                }
            }
        }
    }
    // Apply `UpdateExtras` night reflection dimming (`0.2` when no extra lights active).
    let refl = pool.reflection_color();
    u.reflection_color[0] = refl.x;
    u.reflection_color[1] = refl.y;
    u.reflection_color[2] = refl.z;
    u
}

/// Applies James-only gun muzzle flash intensity (`sh2gfw_Get_JmsGunLight` `0x0028e240`,
/// `gun_light + 0.075` base floor) to a per-character [`SpotlightUniforms`] when `is_james` is
/// `true` and `jms_gun_light > 0.0`, keeping world `.map` and all non-James characters on
/// `sh2gfw_Get_GunLight` (`0x0028e290`).
#[must_use]
#[inline]
pub(crate) fn apply_jms_gun_light_override(
    mut u: SpotlightUniforms,
    is_james: bool,
    jms_gun_light: f32,
) -> SpotlightUniforms {
    if is_james && jms_gun_light > 0.0 {
        u.gun_and_dark_trim[0] =
            jms_gun_light * crate::light::GUN_LIGHT_NORMALIZED_AMBIENT_MULTIPLIER;
    }
    u
}

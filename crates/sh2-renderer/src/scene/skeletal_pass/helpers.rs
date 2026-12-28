use crate::light::jms_spot::{
    GUN_LIGHT_DIRECTIONAL_COLOR, GUN_LIGHT_JMS_BASE_OFFSET, ITEM_0516_PARALLEL_COLOR,
    ITEM_0516_PARALLEL_DIR, JMS_BOUNCE_LIGHT_SCALE, REVERSE_LIGHT_ROOM_Z_MIRROR,
};
use crate::light::{
    CharacterLightPool, CharacterLightType, SpotlightUniforms, CHARACTER_POOL_LINEAR_SCALE,
    MODEL3_LIGHT_ENV_RADIUS_MM, PS2_DEFAULT_FLASHLIGHT_FAR_MM, PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
};
use crate::skeletal::{SortedTransparentRun, TransparentSortScratch};
use crate::SkeletalDrawItem;

/// Actor class for 1:1 `sh2gfw_check_LightChr` (`SLUS_202.28` `0x00130ae0`, `sh2pc.exe`
/// `FUN_00508d50` `0x00508d50`) and Wood Side Rm 205 item `0x516` (`mne.mdl`) lighting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CharacterLightActorKind {
    /// James (`0x100..=0x103`, `0x120..=0x123`, `0x800..=0x82c`) or Born From a Wish Maria
    /// (`0x10e` / `0x12e`): receives `sh2gfw_set_JmsLIGHT` (`0x00130050`).
    FlashlightCarrier,
    /// Wood Side Apartments Rm 205 uncollected flashlight / mannequin dress (`0x516`, `mne.mdl`):
    /// receives fixed directional light `(0, -0.1788, -0.9839)` color `(1, 1, 1)` when
    /// `!has_flashlight` (`0x001303b0` / `0x00130710`).
    UncollectedFlashlightProp,
    /// All other NPCs, enemies, and props: receives `sh2gfw_set_OtherLIGHT` (`0x00130710`).
    Other,
}

/// Classifies a skeletal mesh into its `sh2gfw_check_LightChr` (`0x00130ae0` / `0x00508d50`) role.
#[must_use]
pub(crate) fn classify_character_light_actor(
    is_james: bool,
    model_name: &str,
    is_bfw_maria: bool,
) -> CharacterLightActorKind {
    if is_james {
        return CharacterLightActorKind::FlashlightCarrier;
    }
    let lower = model_name.to_ascii_lowercase();
    if is_bfw_maria
        && (lower.contains("_mar")
            || lower.contains("/mar/")
            || lower.contains("\\mar\\")
            || lower.starts_with("maria")
            || lower.contains("xmar"))
    {
        return CharacterLightActorKind::FlashlightCarrier;
    }
    if lower.contains("mne.mdl")
        || lower.ends_with("/mne")
        || lower.ends_with("\\mne")
        || lower == "mne"
        || lower.contains("0516")
    {
        return CharacterLightActorKind::UncollectedFlashlightProp;
    }
    CharacterLightActorKind::Other
}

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
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn apply_character_light_pool_to_uniforms_with_scratch(
    base_uniforms: SpotlightUniforms,
    base_pool: &CharacterLightPool,
    scratch_pool: &mut CharacterLightPool,
    char_pos: glam::Vec3,
    is_night: bool,
    is_cutscene: bool,
    _clustered_lighting_enabled: bool,
) -> SpotlightUniforms {
    apply_character_light_pool_for_actor(
        base_uniforms,
        base_pool,
        scratch_pool,
        char_pos,
        is_night,
        is_cutscene,
        CharacterLightActorKind::Other,
        false,
        0.0,
    )
}

/// Full 1:1 PS2 per-character light evaluation (`SLUS_202.28` `sh2gfw_change_lights` `0x00130c00`,
/// `sh2gfw_set_JmsLIGHT` `0x00130050`, `sh2gfw_set_OtherLIGHT` `0x00130710`,
/// `sh2gfw_set_OtherOtherLIGHT` `0x001303b0`, `Reverse_Light` `0x0012ff30`,
/// `UpdateFake_DirandColor` `0x0012f450`, `UpdateParallels` `0x00126d30`,
/// `UpdateExtras` `0x00127360`, `SH2-439`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_character_light_pool_for_actor(
    base_uniforms: SpotlightUniforms,
    base_pool: &CharacterLightPool,
    scratch_pool: &mut CharacterLightPool,
    char_pos: glam::Vec3,
    is_night: bool,
    is_cutscene: bool,
    actor_kind: CharacterLightActorKind,
    is_reflected: bool,
    jms_gun_light: f32,
) -> SpotlightUniforms {
    scratch_pool.clone_from(base_pool);
    let ctx = scratch_pool.frame_ctx;
    let real_gun = (jms_gun_light - GUN_LIGHT_JMS_BASE_OFFSET).max(0.0);
    let gun_active = real_gun > GUN_LIGHT_ACTIVE_EPSILON;
    let gun_rgb = glam::Vec3::from_array(GUN_LIGHT_DIRECTIONAL_COLOR) * real_gun;

    if ctx.active {
        if !is_night {
            // Daytime (`DAT_002ada80 == 1`): only non-James actors accept a `.dds` demo spotlight
            // (`sh2gfw_set_OtherLIGHT` `0x00130710:854-859`). Slot 1 (`dir[0]`) is already gated on
            // `BgIsOut()` by `populate_common_character_lights`.
            if actor_kind != CharacterLightActorKind::FlashlightCarrier {
                if let Some(demo) = ctx.demo_spot {
                    scratch_pool.set_spot(
                        0,
                        demo.position,
                        demo.direction,
                        demo.color,
                        demo.outer_cos,
                        (demo.near_mm, demo.far_mm),
                    );
                } else {
                    scratch_pool.delete(0);
                }
            } else {
                scratch_pool.delete(0);
            }
        } else {
            // Night / dark mode (`DAT_002ada80 == 2`).
            match actor_kind {
                CharacterLightActorKind::FlashlightCarrier => {
                    // `sh2gfw_set_JmsLIGHT` (`SLUS_202.28` `0x00130050`, `sh2pc.exe` `0x00508410`):
                    // suppress James's own forward pocket spotlight (`LightDelete(0)`), and inject
                    // Slot 1 reversed parallel bounce (`dir = -fl_dir`, `color = raw_fl * 0.075`
                    // + `[7, 7, 7] * (gun_light - 0.075)`).
                    scratch_pool.delete(0);
                    if ctx.bg_spot.is_none() {
                        if let Some(fl) = ctx.james_flashlight {
                            let bounce_col = fl.color * JMS_BOUNCE_LIGHT_SCALE
                                + if gun_active {
                                    gun_rgb
                                } else {
                                    glam::Vec3::ZERO
                                };
                            scratch_pool.set_parallel(1, -fl.direction, bounce_col);
                        } else if gun_active {
                            let fl_dir = glam::Vec3::new(
                                base_uniforms.direction_inner[0],
                                base_uniforms.direction_inner[1],
                                base_uniforms.direction_inner[2],
                            )
                            .normalize_or(glam::Vec3::Z);
                            scratch_pool.set_parallel(1, -fl_dir, gun_rgb);
                        } else {
                            scratch_pool.delete(1);
                        }
                        if ctx.james_flashlight.is_none() {
                            if let Some(demo) = ctx.demo_spot {
                                scratch_pool.set_spot(
                                    0,
                                    demo.position,
                                    demo.direction,
                                    demo.color,
                                    demo.outer_cos,
                                    (demo.near_mm, demo.far_mm),
                                );
                            }
                        }
                    } else {
                        if gun_active {
                            let fl_dir = ctx
                                .james_flashlight
                                .map(|fl| fl.direction)
                                .unwrap_or(glam::Vec3::Z);
                            let fl_col = ctx
                                .james_flashlight
                                .map(|fl| fl.color * JMS_BOUNCE_LIGHT_SCALE)
                                .unwrap_or(glam::Vec3::ZERO);
                            scratch_pool.set_parallel(1, -fl_dir, fl_col + gun_rgb);
                        } else {
                            scratch_pool.delete(1);
                        }
                        if let Some(bg) = ctx.bg_spot {
                            scratch_pool.set_spot(
                                0,
                                bg.position,
                                bg.direction,
                                bg.color,
                                bg.outer_cos,
                                (bg.near_mm, bg.far_mm),
                            );
                        }
                    }
                }
                CharacterLightActorKind::UncollectedFlashlightProp
                | CharacterLightActorKind::Other => {
                    // `sh2gfw_set_OtherLIGHT` (`0x00130710`) / `sh2gfw_set_OtherOtherLIGHT`
                    // (`0x001303b0`): Wood Side Rm 205 item `0x516` (`mne.mdl`) receives fixed
                    // parallel light `(0, -0.1788, -0.9839)` color `(1, 1, 1)` before pickup.
                    if actor_kind == CharacterLightActorKind::UncollectedFlashlightProp
                        && !ctx.has_flashlight
                    {
                        scratch_pool.set_parallel(
                            1,
                            glam::Vec3::from_array(ITEM_0516_PARALLEL_DIR),
                            glam::Vec3::from_array(ITEM_0516_PARALLEL_COLOR),
                        );
                    } else {
                        scratch_pool.delete(1);
                    }

                    // Slot 0 spotlight: BG spot > raw pocket flashlight (+ directional gun flash) > `.dds` demo spot.
                    if let Some(bg) = ctx.bg_spot {
                        scratch_pool.set_spot(
                            0,
                            bg.position,
                            bg.direction,
                            bg.color,
                            bg.outer_cos,
                            (bg.near_mm, bg.far_mm),
                        );
                    } else if let Some(fl) = ctx.james_flashlight {
                        if gun_active || ctx.fake_spot_num >= 0 {
                            let col = fl.color
                                + if gun_active {
                                    gun_rgb
                                } else {
                                    glam::Vec3::ZERO
                                };
                            scratch_pool.set_spot(
                                0,
                                fl.position,
                                fl.direction,
                                col,
                                fl.outer_cos,
                                (fl.near_mm, fl.far_mm),
                            );
                        } else if let Some(demo) = ctx.demo_spot {
                            scratch_pool.set_spot(
                                0,
                                demo.position,
                                demo.direction,
                                demo.color,
                                demo.outer_cos,
                                (demo.near_mm, demo.far_mm),
                            );
                        } else {
                            scratch_pool.delete(0);
                        }
                    } else if gun_active {
                        let pos = glam::Vec3::new(
                            base_uniforms.position[0],
                            base_uniforms.position[1],
                            base_uniforms.position[2],
                        );
                        let dir = glam::Vec3::new(
                            base_uniforms.direction_inner[0],
                            base_uniforms.direction_inner[1],
                            base_uniforms.direction_inner[2],
                        )
                        .normalize_or(glam::Vec3::Z);
                        scratch_pool.set_spot(
                            0,
                            pos,
                            dir,
                            gun_rgb,
                            base_uniforms.color_outer[3],
                            (
                                PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
                                base_uniforms.fill_and_range[1].max(PS2_DEFAULT_FLASHLIGHT_FAR_MM),
                            ),
                        );
                    } else if let Some(demo) = ctx.demo_spot {
                        scratch_pool.set_spot(
                            0,
                            demo.position,
                            demo.direction,
                            demo.color,
                            demo.outer_cos,
                            (demo.near_mm, demo.far_mm),
                        );
                    } else {
                        scratch_pool.delete(0);
                    }
                }
            }
        }
    }

    // Mirror light positions and directions for reflected characters (`Reverse_Light` `0x0012ff30`).
    if is_reflected {
        scratch_pool.reverse_lights(ctx.room_name_id);
    }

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
    // Remove non-PS2 omnidirectional `gun_boost` on characters (`SLUS_202.28` `0x00130050` / `0x00130710`
    // inject gun muzzle flash directionally into Slot 1 on James and Slot 0 on non-James, `SH2-439`).
    u.gun_and_dark_trim[0] = 0.0;

    u.parallel_dirs = [[0.0, 0.0, 1.0, 0.0]; 3];
    u.parallel_colors = [[0.0; 4]; 3];
    if ctx.active {
        // Populate primary Slot 0 spotlight strictly from `CharacterLightPool` Slot 0 (never leaking
        // BG `dir[0]` onto indoor daytime or dark-room cutscene characters).
        if let Some(s0) = pool.slot(0).filter(|s| s.kind == CharacterLightType::Spot) {
            u.position = [s0.world_pos.x, s0.world_pos.y, s0.world_pos.z, 1.0];
            u.direction_inner = [
                s0.world_dir.x,
                s0.world_dir.y,
                s0.world_dir.z,
                s0.spread_inner,
            ];
            u.color_outer = [s0.color.x, s0.color.y, s0.color.z, s0.spread_outer];
            u.set_ps2_falloff(s0.falloff_near_mm, s0.falloff_far_mm, false);
        } else {
            u.position[3] = 0.0;
            u.direction_inner[3] = -1.0;
            u.color_outer = [0.0, 0.0, 0.0, -1.0];
        }
        // Pack ALL active character parallels (up to 3: Slot 1 + Slot 2 + Slot 3) into `parallel_dirs[0..3]`.
        if let (Some(nlm), Some(lcm)) = (pool.nth_parallel_nlm(0), pool.nth_parallel_lcm(0)) {
            let nlm_cols = nlm.to_cols_array_2d();
            let lcm_cols = lcm.to_cols_array_2d();
            let p_count = pool.valid_parallel_count().min(3);
            for slot in 0..p_count {
                u.parallel_dirs[slot] =
                    [nlm_cols[0][slot], nlm_cols[1][slot], nlm_cols[2][slot], 1.0];
                u.parallel_colors[slot] = [
                    lcm_cols[slot][0] * CHARACTER_POOL_LINEAR_SCALE,
                    lcm_cols[slot][1] * CHARACTER_POOL_LINEAR_SCALE,
                    lcm_cols[slot][2] * CHARACTER_POOL_LINEAR_SCALE,
                    0.0,
                ];
            }
        }
    } else if let (Some(nlm), Some(lcm)) = (pool.nth_parallel_nlm(0), pool.nth_parallel_lcm(0)) {
        // Legacy synthetic unit-test pool (`frame_ctx.active == false`): preserve slot-0 skip,
        // and still inject 1:1 directional gun flash into slot 0 for James when firing.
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
        if actor_kind == CharacterLightActorKind::FlashlightCarrier && gun_active {
            let fl_dir = glam::Vec3::new(
                base_uniforms.direction_inner[0],
                base_uniforms.direction_inner[1],
                base_uniforms.direction_inner[2],
            )
            .normalize_or(glam::Vec3::Z);
            u.parallel_dirs[0] = [-fl_dir.x, -fl_dir.y, -fl_dir.z, 1.0];
            u.parallel_colors[0] = [gun_rgb.x, gun_rgb.y, gun_rgb.z, 0.0];
        }
    }
    // Forward Matrix 1 (`SLUS_202.28` `UpdateParallels` `0x00126d30`, `MakeLambertShadingPacket`
    // `0x00129a50`: up to 4 additional parallel lights, overall indices `3..7`) into dedicated
    // `parallel_matrix1[0..4]` + `char_light_flags[0]` (`SH2-443`), completely decoupled from
    // `SH2-439`'s 6-extra-lights packing below.
    super::matrix1::pack_parallel_matrix1(pool, &mut u);

    // Forward up to 5 secondary `UpdateExtras` (`0x00127360`) Point/Spot lights (+ Slot 0 = 6 total):
    // slots 0..3 -> `point_positions`/`point_colors`, slots 3..5 -> unused `.map` `map_ambient_c19..c22`
    // gated on `char_global_ambient[3] = 2.0` (`SH2-439`).
    u.point_positions = [[0.0; 4]; 3];
    u.point_colors = [[0.0; 4]; 3];
    let pack_overflow_extras = u.char_global_ambient[3] > 0.5;
    if pack_overflow_extras {
        u.char_global_ambient[3] = 2.0;
        u.map_ambient_c19 = [0.0; 4];
        u.map_base_color_c20 = [0.0; 4];
        u.map_base_ambient_c21 = [0.0; 4];
        u.map_vertex_ambient_c22 = [0.0; 4];
    }
    let max_secondary = if pack_overflow_extras { 5 } else { 3 };
    let mut pt_out = 0usize;
    for ei in 0..pool.valid_extra_count() {
        if pt_out >= max_secondary {
            break;
        }
        if let Some((slot_idx, entry)) = pool.nth_valid_extra_with_slot(ei) {
            if slot_idx == 0 && ctx.active {
                continue;
            }
            if matches!(
                entry.kind,
                CharacterLightType::Point | CharacterLightType::Spot
            ) {
                let pos_near = [
                    entry.world_pos.x,
                    entry.world_pos.y,
                    entry.world_pos.z,
                    entry.falloff_near_mm,
                ];
                let col_far = [
                    entry.color.x * CHARACTER_POOL_LINEAR_SCALE,
                    entry.color.y * CHARACTER_POOL_LINEAR_SCALE,
                    entry.color.z * CHARACTER_POOL_LINEAR_SCALE,
                    entry.falloff_far_mm,
                ];
                match pt_out {
                    0..=2 => {
                        u.point_positions[pt_out] = pos_near;
                        u.point_colors[pt_out] = col_far;
                    }
                    3 => {
                        u.map_ambient_c19 = pos_near;
                        u.map_base_color_c20 = col_far;
                    }
                    4 => {
                        u.map_base_ambient_c21 = pos_near;
                        u.map_vertex_ambient_c22 = col_far;
                    }
                    _ => {}
                }
                pt_out += 1;
            }
        }
    }

    // Apply `UpdateExtras` night reflection dimming (`0.2` when no extra lights active) and
    // mirror `reflection_dir` for reflected characters (`Reverse_Light` `0x0012ff30`).
    let refl = pool.reflection_color();
    u.reflection_color[0] = refl.x;
    u.reflection_color[1] = refl.y;
    u.reflection_color[2] = refl.z;
    if is_reflected {
        if ctx.room_name_id == REVERSE_LIGHT_ROOM_Z_MIRROR {
            u.reflection_dir[2] = -u.reflection_dir[2];
        } else {
            u.reflection_dir[0] = -u.reflection_dir[0];
        }
    }
    u
}

/// Minimum post-offset gun muzzle flash intensity (`0.001f`) required before applying
/// `sh2gfw_Get_JmsGunLight - 0.075` (`SLUS_202.28` `sh2gfw_set_JmsLIGHT` `0x00130050`
/// `sh2gfw_model_light.c:575`, `sh2gfw_set_OtherOtherLIGHT` `0x001303b0:702`,
/// `sh2gfw_set_OtherLIGHT` `0x00130710:824`; `sh2pc.exe` `FUN_00508410:5539-5541`,
/// `FUN_005087a0:5689-5690`, `FUN_00508a40:5823-5824`).
pub(crate) const GUN_LIGHT_ACTIVE_EPSILON: f32 = 0.001;

/// Applies 1:1 directional gun muzzle flash (`SLUS_202.28` `sh2gfw_set_JmsLIGHT` `0x00130050`)
/// when no `CharacterLightPool` is installed on `RenderContext` (e.g. standalone model tests where
/// `u.direction_inner` points from the camera/light toward the character).
#[must_use]
pub(crate) fn apply_directional_gun_flash_without_pool(
    mut u: SpotlightUniforms,
    is_james: bool,
    jms_gun_light: f32,
) -> SpotlightUniforms {
    let real_gun = (jms_gun_light - GUN_LIGHT_JMS_BASE_OFFSET).max(0.0);
    if is_james && real_gun > GUN_LIGHT_ACTIVE_EPSILON {
        let light_dir = glam::Vec3::new(
            u.direction_inner[0],
            u.direction_inner[1],
            u.direction_inner[2],
        )
        .normalize_or(glam::Vec3::NEG_Z);
        let gun_rgb = glam::Vec3::from_array(GUN_LIGHT_DIRECTIONAL_COLOR) * real_gun;
        u.parallel_dirs[0] = [light_dir.x, light_dir.y, light_dir.z, 1.0];
        u.parallel_colors[0] = [gun_rgb.x, gun_rgb.y, gun_rgb.z, 0.0];
    }
    u
}

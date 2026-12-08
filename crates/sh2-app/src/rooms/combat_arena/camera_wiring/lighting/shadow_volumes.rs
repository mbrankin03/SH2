//! Runtime PS2 `.kg1` stencil & drop-shadow pass dispatch (`sh2shd_shadow_env.c` +
//! `sh2shd_shadow_model.c`, `SH2-268`).
//!
//! Keeps `sh2-app` thin by delegating all PS2 room/cutscene shadow environment queries,
//! suppression worklists, self-shadow light calculations, and `.kg1` extrusion/flattening to
//! `sh2_renderer::shadow`.

use glam::{Mat4, Vec3};
use sh2_assets::formats::kg::KgFile;
use sh2_core::config::ShadowQualityMode;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::shadow::{
    build_character_shadow_volumes, sh2shd_get_demo_drop_shadow_env,
    sh2shd_get_demo_jms_shadow_env, sh2shd_get_drop_shadow_env, sh2shd_get_shadow_env_bg,
    CharacterShadowBuildInput, CharacterShadowBuildResult, ShadowEnvEntry, ShadowOffWork,
    ShadowVolumeScratch, ShadowVolumeVertex, DEFAULT_ENV_BG,
};

use crate::state::AppState;

/// Reusable per-frame CPU state & scratch buffers for PS2 `.kg1` shadow-pass dispatch (`SH2-268`).
pub(crate) struct RuntimeShadowPassState {
    pub shadow_off: ShadowOffWork,
    pub scratch: ShadowVolumeScratch,
    pub bone_matrices_scratch: Vec<[[f32; 4]; 4]>,
    pub stencil_verts_scratch: Vec<ShadowVolumeVertex>,
    pub drop_verts_scratch: Vec<ShadowVolumeVertex>,
    /// Most recently evaluated `sh2shd_get_shadow_env_bg` (`0x0027e310`) entry for the active room.
    pub last_bg_env: ShadowEnvEntry,
    /// Most recently evaluated [`CharacterShadowBuildResult`] for the active player character.
    pub last_character_result: Option<CharacterShadowBuildResult>,
}

impl Default for RuntimeShadowPassState {
    fn default() -> Self {
        Self {
            shadow_off: ShadowOffWork::default(),
            scratch: ShadowVolumeScratch::default(),
            bone_matrices_scratch: Vec::with_capacity(64),
            stencil_verts_scratch: Vec::with_capacity(2048),
            drop_verts_scratch: Vec::with_capacity(1024),
            last_bg_env: DEFAULT_ENV_BG,
            last_character_result: None,
        }
    }
}

/// Inputs required by [`sync_runtime_shadow_volumes`] for the current frame.
pub(super) struct ShadowPassContext<'a> {
    pub effective_room_code: &'a str,
    pub packed_map_id: Option<u32>,
    pub sh2ee_room_id: u32,
    pub sh2ee_shadow_fixes_enabled: bool,
    pub effective_shadow_mode: ShadowQualityMode,
    pub opacity: f32,
    pub has_active_spotlight_cone: bool,
    pub jms_spot_on: bool,
    pub demo_id: u32,
    pub demo_frame: f32,
    pub angela_z_mm: f32,
    pub cam_eye: Vec3,
    pub spot_uniforms: &'a SpotlightUniforms,
}

/// Converts row-major `(world_mat, pose_scratch[i])` into column-major world bone transforms
/// matching `extrude_kg1_stencil_volume_filtered_into` & `compute_drop_shadow_height_range`.
fn build_world_bone_matrices_col_major(
    player_pos: Vec3,
    player_yaw: f32,
    pose_scratch: &[[[f32; 4]; 4]],
    out: &mut Vec<[[f32; 4]; 4]>,
) {
    out.clear();
    let (s, c_yaw) = player_yaw.sin_cos();
    let world_row = [
        [c_yaw, 0.0, s, player_pos.x],
        [0.0, 1.0, 0.0, player_pos.y],
        [-s, 0.0, c_yaw, player_pos.z],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let world_col = Mat4::from_cols_array_2d(&world_row).transpose();
    out.reserve(pose_scratch.len());
    for local_row in pose_scratch {
        let local_col = Mat4::from_cols_array_2d(local_row).transpose();
        out.push((world_col * local_col).to_cols_array_2d());
    }
}

/// Evaluates `ShadowOffWork`, `sh2shd_get_shadow_env_bg`, `sh2shd_get_drop_shadow_env`, and
/// `build_character_shadow_volumes` for the active frame, populating `shadow_pass`'s vertex
/// scratch buffers and returning `(drop_enabled, bg_env)`.
#[allow(clippy::too_many_arguments)]
fn evaluate_runtime_shadow_pass(
    shadow_pass: &mut RuntimeShadowPassState,
    kg: Option<&KgFile>,
    chara_id: u16,
    stage_id: i16,
    room_id: i16,
    demo_id: u32,
    demo_frame: f32,
    angela_z_mm: f32,
    event_progress: i32,
    jms_spot_on: bool,
    has_active_spotlight_cone: bool,
    chara_pos_mm: Vec3,
    ground_y_mm: f32,
    view_pos_mm: Vec3,
    light_pos_mm: Vec3,
    drop_light_dir: Vec3,
) -> (bool, ShadowEnvEntry) {
    shadow_pass.shadow_off.reset();
    if demo_id > 0 {
        shadow_pass
            .shadow_off
            .apply_demo_rules(demo_id as i32, demo_frame, angela_z_mm);
    } else {
        shadow_pass
            .shadow_off
            .apply_gameplay_rules(stage_id, room_id, view_pos_mm, chara_pos_mm.z);
    }

    let bg_env = sh2shd_get_shadow_env_bg(
        stage_id,
        room_id,
        event_progress,
        jms_spot_on,
        chara_pos_mm.z,
        view_pos_mm.y,
    );
    shadow_pass.last_bg_env = bg_env;

    let drop_env = if demo_id > 0 {
        sh2shd_get_demo_drop_shadow_env(demo_id as i32)
    } else {
        sh2shd_get_drop_shadow_env(stage_id, room_id, chara_pos_mm.x, chara_pos_mm.z)
    };
    let drop_enabled = drop_env.enable != 0;

    shadow_pass.stencil_verts_scratch.clear();
    shadow_pass.drop_verts_scratch.clear();
    shadow_pass.last_character_result = None;

    let Some(kg) = kg else {
        return (drop_enabled, bg_env);
    };
    if shadow_pass.bone_matrices_scratch.is_empty() {
        return (drop_enabled, bg_env);
    }

    let is_james = (0x100..=0x103).contains(&chara_id);
    let base_caller_type = if has_active_spotlight_cone { 0 } else { 4 };
    let caller_shadow_type = if demo_id > 0 && is_james {
        let demo_env = sh2shd_get_demo_jms_shadow_env(demo_id as i32, demo_frame, angela_z_mm);
        if demo_env.shadow_type != -1 {
            demo_env.shadow_type
        } else {
            base_caller_type
        }
    } else {
        base_caller_type
    };

    let input = CharacterShadowBuildInput {
        kg,
        bone_matrices: &shadow_pass.bone_matrices_scratch,
        chara_id,
        sub_id: 0,
        stage_id,
        room_id,
        caller_shadow_type,
        drama_demo_number: demo_id,
        event_progress,
        jms_spot_on,
        chara_pos_mm,
        ground_y_mm,
        view_pos_mm,
        light_pos_mm,
        drop_light_dir,
    };
    let result = build_character_shadow_volumes(
        &input,
        &mut shadow_pass.shadow_off,
        &mut shadow_pass.scratch,
        &mut shadow_pass.stencil_verts_scratch,
        &mut shadow_pass.drop_verts_scratch,
    );
    shadow_pass.last_character_result = Some(result);
    (drop_enabled, bg_env)
}

/// Evaluates SH2:EE room- and cutscene-level shadow suppression fixes (`Room312Shadow.cpp:32-53`,
/// `AtticShadowFixes.cpp:73-83`, and `DisableShadowCutscene.cpp:44-46`) gated on
/// `sh2ee_shadow_fixes_enabled` so strict 1:1 Vanilla PS2 mode is never affected (`SH2-284`,
/// `SH2-285`).
#[must_use]
pub(super) fn should_suppress_sh2ee_room_shadow(
    effective_room_code: &str,
    sh2ee_room_id: u32,
    demo_id: u32,
    cam_eye_x: f32,
    cam_eye_y: f32,
    sh2ee_shadow_fixes_enabled: bool,
) -> bool {
    if !sh2ee_shadow_fixes_enabled {
        return false;
    }
    if demo_id > 0 && sh2_core::lighting::should_disable_cutscene_shadows(demo_id, cam_eye_x) {
        return true;
    }
    if sh2_core::lighting::should_suppress_room312_balcony_shadow(
        effective_room_code,
        sh2ee_room_id,
    ) {
        return true;
    }
    sh2_core::lighting::bfaw_attic_shadow_cutoff_y_gated(
        sh2ee_room_id,
        cam_eye_y,
        sh2ee_shadow_fixes_enabled,
    ) < 0.0
}

/// Evaluates the PS2 `sh2shd` shadow environment & suppression rules for the current frame and
/// uploads active `.kg1` stencil/drop shadow vertices into `RenderContext` (`SH2-268`).
pub(super) fn sync_runtime_shadow_volumes(state: &mut AppState, ctx: ShadowPassContext<'_>) {
    let packed = ctx
        .packed_map_id
        .or_else(|| sh2_core::fog::packed_map_id_from_stage_code(ctx.effective_room_code))
        .unwrap_or(0);
    let stage_id = ((packed >> 16) & 0xFFFF) as i16;
    let room_id = (packed & 0xFFFF) as i16;

    if ctx.effective_shadow_mode == ShadowQualityMode::NativePcss {
        // Native PCSS renders directional shadows directly from the spotlight depth map; still
        // keep `shadow_off` & `last_bg_env` current while clearing classic stencil/drop buffers.
        let player_pos = state.sim_core.scenario.player_position;
        state.shadow_pass.shadow_off.reset();
        if ctx.demo_id > 0 {
            state.shadow_pass.shadow_off.apply_demo_rules(
                ctx.demo_id as i32,
                ctx.demo_frame,
                ctx.angela_z_mm,
            );
        } else {
            state.shadow_pass.shadow_off.apply_gameplay_rules(
                stage_id,
                room_id,
                ctx.cam_eye,
                player_pos.z,
            );
        }
        state.shadow_pass.last_bg_env = sh2shd_get_shadow_env_bg(
            stage_id,
            room_id,
            0,
            ctx.jms_spot_on,
            player_pos.z,
            ctx.cam_eye.y,
        );
        state.shadow_pass.last_character_result = None;
        state
            .render_ctx
            .update_shadow_volumes(&[], &[], ctx.opacity);
        return;
    }

    let player_pos = state.sim_core.scenario.player_position;
    let player_yaw = state.sim_core.scenario.player_yaw;
    let ground_y_mm = state
        .sim_core
        .collision
        .sample_floor_surface(
            player_pos.x,
            player_pos.z,
            player_pos.y - 300.0,
            2000.0,
            1.0,
        )
        .map_or(player_pos.y, |s| s.height_y);

    let active_char = if state.active_maria {
        state.maria.as_ref().or(state.character.as_ref())
    } else {
        state.character.as_ref().or(state.maria.as_ref())
    };
    let (kg_opt, has_pose) = match active_char {
        Some(c) if c.kg1.is_some() && !c.pose_scratch.is_empty() => {
            build_world_bone_matrices_col_major(
                player_pos,
                player_yaw,
                &c.pose_scratch,
                &mut state.shadow_pass.bone_matrices_scratch,
            );
            (c.kg1.as_ref(), true)
        }
        _ => {
            state.shadow_pass.bone_matrices_scratch.clear();
            (None, false)
        }
    };

    let chara_id: u16 = if state.active_maria {
        0x105
    } else if ctx.demo_id > 0 {
        0x103
    } else {
        0x100
    };
    let light_pos_mm = Vec3::new(
        ctx.spot_uniforms.position[0],
        ctx.spot_uniforms.position[1],
        ctx.spot_uniforms.position[2],
    );
    let drop_light_dir = Vec3::new(
        ctx.spot_uniforms.direction_inner[0],
        ctx.spot_uniforms.direction_inner[1],
        ctx.spot_uniforms.direction_inner[2],
    )
    .normalize_or(Vec3::Y);

    let (drop_enabled, _bg_env) = evaluate_runtime_shadow_pass(
        &mut state.shadow_pass,
        if has_pose { kg_opt } else { None },
        chara_id,
        stage_id,
        room_id,
        ctx.demo_id,
        ctx.demo_frame,
        ctx.angela_z_mm,
        0,
        ctx.jms_spot_on,
        ctx.has_active_spotlight_cone,
        player_pos,
        ground_y_mm,
        ctx.cam_eye,
        light_pos_mm,
        drop_light_dir,
    );

    let suppress_sh2ee = should_suppress_sh2ee_room_shadow(
        ctx.effective_room_code,
        ctx.sh2ee_room_id,
        ctx.demo_id,
        ctx.cam_eye.x,
        ctx.cam_eye.y,
        ctx.sh2ee_shadow_fixes_enabled,
    );
    let stencil_slice: &[ShadowVolumeVertex] = if suppress_sh2ee {
        &[]
    } else {
        &state.shadow_pass.stencil_verts_scratch
    };
    let drop_slice: &[ShadowVolumeVertex] = if drop_enabled && !suppress_sh2ee {
        &state.shadow_pass.drop_verts_scratch
    } else {
        &[]
    };
    state
        .render_ctx
        .update_shadow_volumes(stencil_slice, drop_slice, ctx.opacity);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_assets::formats::kg::{KgBoundingSphere, KgPart, KgStrip, KgStripGeometry};

    fn synthetic_james_kg1() -> KgFile {
        let quad = |part_id: u16| KgPart {
            bone_or_object_id: part_id,
            bounding_sphere: KgBoundingSphere::default(),
            world_matrix: Mat4::IDENTITY.to_cols_array_2d(),
            strips: vec![KgStrip {
                vertex_count: 4,
                strip_type: 4,
                bounding_sphere: KgBoundingSphere::default(),
                geometry: KgStripGeometry::PlanarPolygon {
                    normal: [0.0, -1.0, 0.0],
                    vertices: vec![
                        [-100, -500, -100],
                        [100, -500, -100],
                        [100, -500, 100],
                        [-100, -500, 100],
                    ],
                },
            }],
        };
        KgFile {
            header_flags: 0,
            header_type: 0,
            parts: vec![quad(0x00), quad(0x28)],
        }
    }

    #[test]
    fn runtime_shadow_pass_applies_bg_env_and_shadow_off_rules() {
        let mut shadow_pass = RuntimeShadowPassState::default();
        let kg = synthetic_james_kg1();
        let pos = Vec3::new(0.0, 0.0, -220_000.0);
        let identity_pose = vec![
            [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ];
            64
        ];
        build_world_bone_matrices_col_major(
            pos,
            0.0,
            &identity_pose,
            &mut shadow_pass.bone_matrices_scratch,
        );

        // Stage 10 (Hospital), Room 0x96 with jms_z > -222_800.0:
        // - `sh2shd_get_shadow_env_bg` sets `flag = 999`
        // - `sh2shd_shadow_off` suppresses static object 8 in room 0x96
        let (drop_enabled, bg_env) = evaluate_runtime_shadow_pass(
            &mut shadow_pass,
            Some(&kg),
            0x100,
            10,
            0x96,
            0,
            0.0,
            0.0,
            0,
            true,
            true,
            pos,
            0.0,
            Vec3::new(0.0, -1500.0, -218_000.0),
            Vec3::new(500.0, -2000.0, -219_000.0),
            Vec3::Y,
        );
        assert!(drop_enabled);
        assert_eq!(bg_env.flag, 999);
        assert!(shadow_pass.shadow_off.is_map_obj_off(0x96, 8));
        assert!(!shadow_pass.stencil_verts_scratch.is_empty());
        assert!(!shadow_pass.drop_verts_scratch.is_empty());

        // Cutscene demo 0x0d (`sh2shd_demo_shadow_off` `0x0027fd60`): suppresses all parts of James `0x103`
        let _ = evaluate_runtime_shadow_pass(
            &mut shadow_pass,
            Some(&kg),
            0x103,
            9,
            0x01,
            0x0d,
            100.0,
            0.0,
            0,
            true,
            true,
            pos,
            0.0,
            Vec3::new(0.0, -1500.0, -218_000.0),
            Vec3::new(500.0, -2000.0, -219_000.0),
            Vec3::Y,
        );
        let res = shadow_pass
            .last_character_result
            .as_ref()
            .expect("character result");
        assert!(res.all_parts_suppressed);
        assert!(shadow_pass.stencil_verts_scratch.is_empty());
        assert!(shadow_pass.drop_verts_scratch.is_empty());
    }

    #[test]
    fn sh2ee_room312_and_attic_shadow_suppression_respects_vanilla_gate() {
        assert!(!should_suppress_sh2ee_room_shadow(
            "hp161", 0xA2, 0, 0.0, -1450.0, false
        ));
        assert!(!should_suppress_sh2ee_room_shadow(
            "ma08", 0xC7, 0, 0.0, -1450.0, false
        ));
        assert!(should_suppress_sh2ee_room_shadow(
            "hp161", 0xA2, 0, 0.0, 0.0, true
        ));
        assert!(should_suppress_sh2ee_room_shadow(
            "rr91", 0xA2, 0, 0.0, 0.0, true
        ));
        assert!(should_suppress_sh2ee_room_shadow(
            "ma08", 0xC7, 0, 0.0, -1450.0, true
        ));
        assert!(!should_suppress_sh2ee_room_shadow(
            "ma08", 0xC7, 0, 0.0, -1200.0, true
        ));
        assert!(!should_suppress_sh2ee_room_shadow(
            "er01", 0x01, 0, 0.0, -1450.0, true
        ));

        // `DisableShadowCutscene.cpp` (`SH2-285`): gated on `sh2ee_shadow_fixes_enabled && demo_id > 0`
        assert!(!should_suppress_sh2ee_room_shadow(
            "ca01", 0x03, 0x03, 0.0, 0.0, false
        ));
        assert!(should_suppress_sh2ee_room_shadow(
            "ca01", 0x03, 0x03, 0.0, 0.0, true
        ));
        assert!(should_suppress_sh2ee_room_shadow(
            "ap18",
            0x13,
            0x0E,
            -20_133.998,
            0.0,
            true
        ));
        assert!(!should_suppress_sh2ee_room_shadow(
            "ap18", 0x13, 0x0E, 0.0, 0.0, true
        ));
    }
}

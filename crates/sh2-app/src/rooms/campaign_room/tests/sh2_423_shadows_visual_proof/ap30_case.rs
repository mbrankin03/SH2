//! Wood Side Room 205 (`ap30`) dress spotlight & single-hit shadow proof (`SH2-423`).

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{compute_skin_matrices_with_inv_into, evaluate_pose_into};
use sh2_core::campaign::evaluate_room_fake_spot;
use sh2_core::config::{FogQuality, LightingProfile, ShadowQualityMode, WorldTextureQuality};
use sh2_core::fog::{evaluate_stage_fog_with_fixes, room_id_from_stage_code, RoomFogContext};
use sh2_core::lighting::{
    darkness_room_id_from_code, is_bg_spot_active_for_room, lookup_draw_env,
    resolve_room_shadow_opacity, ShadowChapter,
};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::shadow::{
    build_bg_kg2_shadow_volumes, build_character_shadow_volumes_with_demo_env,
    check_bg_light_exist, resolve_character_shadow_light, sh2shd_drop_shadow_light_dir,
    BgShadowBuildInput, CharacterShadowBuildInput, CharacterShadowLightInput, ShadowCompositeMode,
    ShadowOffWork, ShadowVolumeScratch, PC_DROP_SHADOW_FLOOR_BIAS_MM,
};
use sh2_renderer::{MapDrawItem, RenderContext};

use super::super::harness::{readback_ldr, save_preview_png_in_env_dir};
use super::{build_world_bones, load_collision, load_kg2};
use crate::assets::{
    load_character_asset, load_map_for_quality_from_roots_with_fixes, MapTierAssets,
};

pub(super) fn render_ap30_case(ctx: &RenderContext, tag: &str, enhanced: bool) {
    let quality = if enhanced {
        WorldTextureQuality::Ai4kMaster
    } else {
        WorldTextureQuality::OriginalPs2
    };
    let profile = if enhanced {
        LightingProfile::NativeEnhanced
    } else {
        LightingProfile::Ps2Authentic
    };
    let shadow_mode = if enhanced {
        ShadowQualityMode::EnhancedEditionSoft
    } else {
        ShadowQualityMode::ClassicPs2Stencil
    };
    let map =
        load_map_for_quality_from_roots_with_fixes("bg/ap/ap30.map", "ap30", quality, enhanced)
            .expect("load ap30.map");
    let map_assets = MapTierAssets::from_map(ctx, map);
    let collision = load_collision("ap", "ap30");
    let kg2_opt = load_kg2("ap", "ap30");
    let mut james = load_character_asset(
        ctx,
        "James Sunderland",
        &["data/chr/jms/hhh_jms.mdl"],
        &["data/chr/jms/jms_basic1.anm"],
        quality,
    )
    .expect("load hhh_jms");

    let player_pos = Vec3::new(-19_487.285, 0.0, 19_814.22);
    let player_yaw = (-131.79907_f32).to_radians();
    let eye = Vec3::new(-19_425.836, -1_137.5, 20_499.707);
    let target = Vec3::new(-19_650.0, -550.0, 19_650.0);
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 25.0, 10_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);

    let draw_env = *lookup_draw_env("AP", 30).expect("AP[3]");
    let bg_spot_active = is_bg_spot_active_for_room("ap30", false);
    let bg_before = evaluate_room_fake_spot(7, "ap30", 0x17, false).expect("ap30 bg spot");
    let bg_outer = bg_before.cos_outer.clamp(0.45, 0.96);
    let bg_inner = (bg_outer + 0.12).min(0.98);
    let mut spot = SpotlightUniforms {
        position: [
            bg_before.position[0],
            bg_before.position[1],
            bg_before.position[2],
            1.0,
        ],
        direction_inner: [
            bg_before.direction[0],
            bg_before.direction[1],
            bg_before.direction[2],
            bg_inner,
        ],
        color_outer: [
            bg_before.color[0],
            bg_before.color[1],
            bg_before.color[2],
            bg_outer,
        ],
        ambient_tint: [
            1.0,
            1.0,
            1.0,
            (draw_env.ambient[0] * 2.2).clamp(0.25, 2.2) * 0.5,
        ],
        fill_and_range: [0.25, bg_before.far_dist, 0.5, 0.0],
        ..Default::default()
    };
    spot.set_ps2_falloff(bg_before.near_dist, bg_before.far_dist, false);
    ctx.update_spotlight(&spot);
    ctx.set_room_clear_color(
        true,
        Some(draw_env.effective_clear_color_rgba(true, false, false)),
    );
    ctx.set_contact_gtao_enabled(false);
    ctx.set_clustered_lighting_enabled(false);
    ctx.update_post(&sh2_renderer::post::PostUniforms {
        grain_intensity: 0.0,
        exposure: 1.0,
        flags: sh2_renderer::post::POST_FLAG_PS2_LCG_NOISE,
        ..Default::default()
    });
    let fog_eval = evaluate_stage_fog_with_fixes(
        "ap30",
        &RoomFogContext {
            room_id: room_id_from_stage_code("ap30"),
            camera_pos_y_mm: eye.y,
            james_pos_y_mm: player_pos.y,
            ..Default::default()
        },
        enhanced,
    );
    let mut fog_u = FogUniforms::from_room_evaluation(
        &fog_eval,
        if enhanced {
            FogQuality::ModernVolumetric
        } else {
            FogQuality::ClassicPs2
        },
        enhanced,
    );
    fog_u.time = 0.0;
    ctx.update_fog(&fog_u);

    let pose = james.bind_locals.clone();
    let (s, c) = player_yaw.sin_cos();
    let world_row = [
        [c, 0.0, s, player_pos.x],
        [0.0, 1.0, 0.0, player_pos.y],
        [-s, 0.0, c, player_pos.z],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let frame0 = &james.anm.frames[0];
    evaluate_pose_into(&james.model.parents, &pose, frame0, &mut james.pose_scratch);
    let bone_buf = build_world_bones(&world_row, &james.pose_scratch);
    compute_skin_matrices_with_inv_into(
        &james.pose_scratch,
        &james.model.inv_initial_matrices,
        &mut james.skin_scratch,
    );
    for m_skin in &mut james.skin_scratch {
        let orig = *m_skin;
        for r in 0..4 {
            for col in 0..4 {
                m_skin[r][col] = world_row[r][0] * orig[0][col]
                    + world_row[r][1] * orig[1][col]
                    + world_row[r][2] * orig[2][col]
                    + world_row[r][3] * orig[3][col];
            }
        }
    }

    let ground_y = collision
        .sample_floor_surface(player_pos.x, player_pos.z, player_pos.y, 300.0, 2000.0)
        .map_or(player_pos.y, |s| s.height_y);
    let mut shadow_off = ShadowOffWork::default();
    let mut scratch = ShadowVolumeScratch::default();
    let mut stencil_verts = Vec::new();
    let mut drop_verts = Vec::new();
    let light_pos = Vec3::new(spot.position[0], spot.position[1], spot.position[2]);
    let resolved_light = resolve_character_shadow_light(&CharacterShadowLightInput {
        stage_id: 9,
        room_id: 30,
        chara_id: 0x100,
        chara_pos_mm: player_pos,
        demo_id: 0,
        use_stencil_shadow: true,
        draw_env: Some(&draw_env),
        jms_spot_on: false,
        has_active_spotlight_cone: true,
        bg_spot_active,
        spot_light_pos_mm: light_pos,
    });
    if let Some(ref kg1) = james.kg1 {
        let _ = build_character_shadow_volumes_with_demo_env(
            &CharacterShadowBuildInput {
                kg: kg1,
                bone_matrices: &bone_buf,
                chara_id: 0x100,
                sub_id: 0,
                stage_id: 9,
                room_id: 30,
                caller_shadow_type: resolved_light.caller_shadow_type,
                drama_demo_number: 0,
                event_progress: 0,
                jms_spot_on: false,
                chara_pos_mm: player_pos,
                ground_y_mm: ground_y,
                view_pos_mm: eye,
                light_pos_mm: resolved_light.light_pos_mm,
                parallel_light_dir: resolved_light.parallel_light_dir,
                drop_light_dir: sh2shd_drop_shadow_light_dir(0),
                drop_floor_bias_mm: PC_DROP_SHADOW_FLOOR_BIAS_MM,
            },
            None,
            &mut shadow_off,
            &mut scratch,
            &mut stencil_verts,
            &mut drop_verts,
        );
    }
    if check_bg_light_exist(9, 30) == 9 {
        shadow_off.bg_shadow_off();
    }
    let mut bg_extruded = 0;
    if let Some(ref kg2) = kg2_opt {
        let res = build_bg_kg2_shadow_volumes(
            &BgShadowBuildInput {
                kg2_maps: &[kg2],
                stage_id: 9,
                room_id: 30,
                drama_demo_number: 0,
                demo_frame: 0.0,
                event_progress: 0,
                jms_spot_on: false,
                is_spotlight: true,
                jms_x_mm: player_pos.x,
                jms_z_mm: player_pos.z,
                jms_yaw: 0.0,
                view_pos_mm: eye,
                light_pos_mm: light_pos,
                light_dir: Vec3::from_array(bg_before.direction).normalize_or(Vec3::Z),
                spot_outer_cos: bg_outer,
            },
            &shadow_off,
            &mut scratch,
            &mut stencil_verts,
        );
        bg_extruded = res.parts_extruded;
    }
    let opacity = resolve_room_shadow_opacity(
        Some(&draw_env),
        false,
        ShadowChapter::MainScenario,
        darkness_room_id_from_code("ap30").unwrap_or(0),
        profile,
        shadow_mode,
    );
    if !enhanced {
        println!(
            "=== DIAG ap30 bg_spot_active={bg_spot_active} jms_shadow_type={} kg2_extruded={bg_extruded} stencil_verts={} opacity={opacity:.4} ===",
            resolved_light.caller_shadow_type,
            stencil_verts.len()
        );
    }
    ctx.update_shadow_config(
        shadow_mode,
        opacity,
        if profile == LightingProfile::Ps2Authentic {
            1.0
        } else {
            0.5
        },
    );
    ctx.set_soft_shadow_blur_enabled(true);
    ctx.set_shadow_composite_mode(ShadowCompositeMode::Multiplicative);
    ctx.set_shadow_blur_opacity(opacity);
    ctx.update_shadow_volumes(&stencil_verts, &[], opacity);

    ctx.render_scene_multi_map(
        &[MapDrawItem {
            gpu_map: &map_assets.gpu_map,
            texture_bind_groups: Some(&map_assets.texture_bind_groups),
        }],
        &[(
            &james.gpu_mesh,
            james.skin_scratch.as_slice(),
            Some(james.texture_bind_groups.as_slice()),
        )],
    );
    let suffix = if enhanced { "enhanced" } else { "vanilla" };
    let fname = format!("ap30_{tag}_{suffix}.png");
    let rgba = readback_ldr(ctx, &fname);
    save_preview_png_in_env_dir("SH2_PREVIEW_OUT", &fname, &rgba, 640, 360);
}

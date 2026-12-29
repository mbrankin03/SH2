//! `ps21` (`edi_korosu_a.dds` frame `433.1`) and all-7-`.dds` `i_j_light_pos` verification for
//! `SH2-425` (`SLUS_202.28` `shGetJamesLightPos_Calc_Hand` `0x0010f840`, `sh2pc.exe` `FUN_00536b90`,
//! `DemoJamesCheckModelParts` `0x001044d0`).

use std::path::Path;

use glam::Vec3;
use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into, mat4_mul,
};
use sh2_assets::formats::demo::parse_demo_dds;
use sh2_core::config::{FogQuality, GameLanguage, LightingProfile, WorldTextureQuality};
use sh2_core::cutscene::{drama_demo_catalog_position_by_id, DramaDemoPlayInfo, DramaDemoPlayer};
use sh2_core::fog::{evaluate_stage_fog_with_fixes, room_id_from_stage_code, RoomFogContext};
use sh2_core::lighting::{
    darkness_room_id_from_code, evaluate_ps2_flashlight_rgb, evaluate_room_darkness,
    packed_map_id_from_draw_env, resolve_room_draw_env_and_night_mode, RoomDarknessInput,
    ShadowChapter, PS2_FLASHLIGHT_INNER_COS,
};
use sh2_core::timing::FlashlightSweepState;
use sh2_core::{CutsceneBorderMode, CutsceneWidescreenMode};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{
    build_cutscene_light_uniforms_with_profile, CharacterLightPool, CutsceneJamesFlashlight,
    CutsceneLightInput, PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
};
use sh2_renderer::post::{PostUniforms, POST_FLAG_ACES_TONEMAP, POST_FLAG_PS2_LCG_NOISE};
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig, SkeletalDrawItem};

use super::super::harness::{count_diff_pixels_gt, readback_ldr, save_preview_png_in_env_dir};
use super::luma_stats;
use crate::assets::{open_drama_demo_session, ActiveDramaDemoSession};

fn skin_demo_session_for_light(
    session: &mut ActiveDramaDemoSession,
    use_hand_light: bool,
) -> ((Vec3, Vec3), bool) {
    let scene_frame = session
        .player
        .scene_frame
        .clamp(0.0, session.player.max_scene_frame());
    let has_hand_fl = use_hand_light
        && session
            .player
            .actors
            .iter()
            .zip(session.actor_assets.iter())
            .any(|(actor, asset_opt)| {
                actor.visible
                    && asset_opt.is_some()
                    && actor.anim_info.is_some_and(|info| {
                        FlashlightSweepState::is_hand_flashlight_kind_id(info.kind_id)
                    })
            });
    let mut chest_light = None;
    let mut hand_0418 = None;
    let mut hand_0705 = None;

    for (actor, asset_opt) in session
        .player
        .actors
        .iter()
        .zip(session.actor_assets.iter_mut())
    {
        let (true, Some(asset)) = (actor.visible, asset_opt) else {
            continue;
        };
        if asset.anm.frames.is_empty() {
            continue;
        }
        let lower = actor.actor_name.to_ascii_lowercase();
        let kind_id = actor.anim_info.map_or(0, |i| i.kind_id);
        let is_james = lower.contains("jms");
        if is_james {
            asset.gpu_mesh.set_pose_visible(0x15, !has_hand_fl);
        }
        let (f0, f1, frac) = asset
            .anm
            .sample_span_at(actor.global_anm_frame(scene_frame));
        interpolate_frames_into(
            &asset.anm.frames[f0],
            &asset.anm.frames[f1],
            frac,
            &mut asset.frame_scratch_a,
        );
        evaluate_pose_into(
            &asset.model.parents,
            &asset.bind_locals,
            &asset.frame_scratch_a,
            &mut asset.pose_scratch,
        );
        compute_skin_matrices_with_inv_into(
            &asset.pose_scratch,
            &asset.model.inv_initial_matrices,
            &mut asset.skin_scratch,
        );
        let world_mat = actor.world_matrix_row_major();
        if is_james {
            if let Some(b3) = asset.pose_scratch.get(3) {
                let wb3 = mat4_mul(world_mat, *b3);
                let pos = Vec3::new(wb3[0][3], wb3[1][3], wb3[2][3]);
                let rot = [
                    [wb3[0][0], wb3[0][1], wb3[0][2]],
                    [wb3[1][0], wb3[1][1], wb3[1][2]],
                    [wb3[2][0], wb3[2][1], wb3[2][2]],
                ];
                chest_light = Some(FlashlightSweepState::compute_chest_bone_light_original(
                    pos, &rot,
                ));
            }
        }
        if FlashlightSweepState::is_hand_flashlight_kind_id(kind_id) {
            if let Some(b0) = asset.pose_scratch.first() {
                let wb0 = mat4_mul(world_mat, *b0);
                let ray = FlashlightSweepState::compute_hand_light_ray(&wb0);
                if kind_id == FlashlightSweepState::HAND_FLASHLIGHT_CHARA_ID {
                    hand_0418 = Some(ray);
                } else {
                    hand_0705 = Some(ray);
                }
            }
        }
        for m_skin in &mut asset.skin_scratch {
            *m_skin = mat4_mul(world_mat, *m_skin);
        }
    }
    let resolved = if use_hand_light {
        hand_0418.or(hand_0705).or(chest_light)
    } else {
        chest_light
    };
    (resolved.expect("James flashlight ray"), has_hand_fl)
}

#[test]
fn sh2_425_all_retail_i_j_light_dds_cutscenes_resolve_kind_0418() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let dds_list = [
        "data/demo/edi_korosu/edi_korosu_a.dds",
        "data/demo/edi_korosu/edi_korosu_c.dds",
        "data/demo/edi_korosu/edi_korosu_e.dds",
        "data/demo/lau_damasu2/lau_damasu_2.dds",
        "data/demo/mar_hagureru/hagureru.dds",
        "data/demo/ana/ana.dds",
        "data/demo/ana_c/ana_c.dds",
    ];
    let mut checked = 0usize;
    for rel in dds_list {
        let full = resolver.game_root.join(rel);
        if !Path::new(&full).exists() {
            continue;
        }
        checked += 1;
        let bytes = std::fs::read(&full).expect("read .dds");
        let dds = parse_demo_dds(&bytes).expect("parse .dds");
        let info = DramaDemoPlayInfo {
            demo_no: 0,
            id: "audit",
            title: rel,
            dds_path: rel,
            stage_map_path: "bg/ps/ps21.map",
            stage_name: "ps21",
            mes_path: "",
            msg_start: 0,
            subtitle_windows: &[],
            stream_no: 0,
            stream_start: 0,
            stream_seek_frames: 0,
            anm_frame_offset: 0,
            offset_x: 0.0,
            offset_z: 0.0,
            sequence_chain: &[],
        };
        let player = DramaDemoPlayer::new(info, dds, false);
        let light_actor = player
            .actors
            .iter()
            .find(|a| a.actor_name.eq_ignore_ascii_case("i_j_light_pos"))
            .unwrap_or_else(|| panic!("{rel} missing i_j_light_pos actor"));
        let kind_id = light_actor
            .anim_info
            .unwrap_or_else(|| panic!("{rel} i_j_light_pos missing anim_info"))
            .kind_id;
        assert_eq!(
            kind_id,
            FlashlightSweepState::HAND_FLASHLIGHT_CHARA_ID,
            "{rel} i_j_light_pos must resolve to 0x0418"
        );
        assert!(FlashlightSweepState::is_hand_flashlight_kind_id(kind_id));
    }
    if checked == 0 {
        return;
    }
    assert_eq!(checked, dds_list.len());
}

#[test]
fn sh2_425_ps21_edi_korosu_hand_flashlight_visual_proof() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let edi_path = resolver
        .game_root
        .join("data/demo/edi_korosu/edi_korosu_a.dds");
    if !Path::new(&edi_path).exists() {
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 1280,
        height: 720,
        enable_fog: true,
        enable_post: true,
        ..Default::default()
    }) else {
        return;
    };

    for (mode_tag, profile, quality, enhanced) in [
        (
            "vanilla",
            LightingProfile::Ps2Authentic,
            WorldTextureQuality::OriginalPs2,
            false,
        ),
        (
            "enhanced",
            LightingProfile::NativeEnhanced,
            WorldTextureQuality::Ai4kMaster,
            true,
        ),
    ] {
        let idx = drama_demo_catalog_position_by_id("edi_korosu").expect("edi_korosu");
        let mut session = open_drama_demo_session(
            &ctx,
            idx,
            1280.0 / 720.0,
            CutsceneWidescreenMode::default(),
            CutsceneBorderMode::default(),
            quality,
            enhanced,
            sh2_core::AudioPackSource::Ps2Original,
            GameLanguage::English,
        )
        .expect("open edi_korosu_a");
        session.player.seek_to_frame(433.1, false);
        let (ps_env, ps_dark) = resolve_room_draw_env_and_night_mode(
            "ps",
            21,
            "ps21",
            false,
            sh2_core::scenario::ScenarioKind::LetterFromSilentHeaven,
            profile,
        );
        let ps_packed = ps_env.as_ref().and_then(packed_map_id_from_draw_env);
        let ps_darkness = evaluate_room_darkness(&RoomDarknessInput {
            packed_map_id: ps_packed,
            room_id: darkness_room_id_from_code("ps21"),
            chapter: ShadowChapter::MainScenario,
            is_dark_room: ps_dark,
            has_flashlight: true,
            flashlight_on: true,
            flag_625_set: false,
            world_color_rgb: ps_env.as_ref().map(|e| e.effective_fog_color_rgb(ps_dark)),
            lighting_profile: profile,
        });
        let ps_fl_rgb = evaluate_ps2_flashlight_rgb(ps_env.as_ref(), 1.0, profile);
        let ps_outer = ps_env
            .as_ref()
            .map_or(std::f32::consts::FRAC_PI_4.cos(), |e| {
                e.flashlight_outer_rad.cos()
            });
        ctx.set_contact_gtao_enabled(false);
        ctx.set_clustered_lighting_enabled(enhanced);
        ctx.update_clustered_lights(&[]);
        ctx.update_post(&PostUniforms {
            grain_intensity: 0.0,
            exposure: 1.0,
            flags: POST_FLAG_PS2_LCG_NOISE | if enhanced { POST_FLAG_ACES_TONEMAP } else { 0 },
            ..Default::default()
        });
        ctx.set_room_clear_color(
            ps_dark,
            ps_env
                .as_ref()
                .map(|e| e.effective_clear_color_rgba(ps_dark, false, false)),
        );
        ctx.update_shadow_volumes(&[], &[], 170.0 / 255.0);
        let fog_eval = evaluate_stage_fog_with_fixes(
            "ps21",
            &RoomFogContext {
                room_id: room_id_from_stage_code("ps21"),
                ..Default::default()
            },
            enhanced,
        );
        ctx.update_fog(&FogUniforms::from_room_evaluation(
            &fog_eval,
            if enhanced {
                FogQuality::ModernVolumetric
            } else {
                FogQuality::ClassicPs2
            },
            enhanced,
        ));

        let mut frames = Vec::new();
        for (stage_tag, use_hand) in [("before_chest", false), ("after_hand", true)] {
            let ((fl_pos, fl_dir), hand_active) =
                skin_demo_session_for_light(&mut session, use_hand);
            if use_hand {
                assert!(hand_active, "edi_korosu_a must activate hand flashlight");
            }
            let cam = &session.player.camera;
            let view = cam.view_matrix();
            let (proj, inv_proj) = ctx.perspective_projection(cam.fov_y_radians, 50.0, 30_000.0);
            ctx.update_camera(proj * view, inv_proj, cam.eye);
            let mut pool = CharacterLightPool::new();
            let u = build_cutscene_light_uniforms_with_profile(
                &mut pool,
                &CutsceneLightInput {
                    draw_env: ps_env.as_ref(),
                    demo_lights: session.player.dds_lights(),
                    ambient_tint: session.player.atmosphere.ambient_tint_rgba,
                    base_amb_scale: ps_darkness.ambient_scale,
                    is_dark_room: ps_dark,
                    cam_eye: cam.eye,
                    actor_pos: cam.interest,
                    flashlight_suppressed: false,
                    dark_trim: ps_darkness.flash_level,
                },
                Some(&CutsceneJamesFlashlight {
                    position: fl_pos,
                    direction: fl_dir,
                    color_rgb: ps_fl_rgb,
                    inner_cos: PS2_FLASHLIGHT_INNER_COS,
                    outer_cos: ps_outer,
                    near_mm: PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
                    far_mm: ps_darkness.flashlight_reach_mm,
                }),
                0.0,
                profile,
            );
            ctx.update_gameplay_character_light_pool(Some((pool, ps_dark, true)));
            ctx.update_spotlight(&u);
            let mut maps = Vec::new();
            if let Some(ref gpu_map) = session.stage_gpu_map {
                maps.push(MapDrawItem::new(
                    gpu_map.as_ref(),
                    session.stage_texture_bind_groups.as_deref(),
                ));
            }
            let mut actors: Vec<SkeletalDrawItem<'_>> = Vec::new();
            for (actor, asset_opt) in session
                .player
                .actors
                .iter()
                .zip(session.actor_assets.iter())
            {
                if let (true, Some(asset)) = (actor.visible, asset_opt) {
                    if !asset.skin_scratch.is_empty() {
                        actors.push((
                            &asset.gpu_mesh,
                            asset.skin_scratch.as_slice(),
                            Some(asset.texture_bind_groups.as_slice()),
                        ));
                    }
                }
            }
            ctx.render_scene_multi_map(&maps, &actors);
            let rgba = readback_ldr(&ctx, stage_tag);
            eprintln!(
                "ps21 edi_korosu_a [{mode_tag}_{stage_tag}] pos={fl_pos:?} dir={fl_dir:?} luma={:?}",
                luma_stats(&rgba)
            );
            save_preview_png_in_env_dir(
                "SH2_425_PROOF_DIR",
                &format!("sh2_425_ps21_edi_{mode_tag}_{stage_tag}.png"),
                &rgba,
                1280,
                720,
            );
            frames.push((fl_dir, rgba));
        }
        let dir_dot = frames[0].0.dot(frames[1].0);
        assert!(
            dir_dot < 0.5,
            "edi_korosu_a {mode_tag}: hand light dir must differ sharply from chest bone 3 (dot={dir_dot:.3})"
        );
        let diff_px = count_diff_pixels_gt(&frames[0].1, &frames[1].1, 4);
        assert!(
            diff_px > 5_000,
            "edi_korosu_a {mode_tag}: hand light switch must visibly re-light frame 433.1 (diff={diff_px})"
        );
    }
}

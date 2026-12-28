//! Layer 4 headless GPU visual & motion proof tests for `SH2-414`:
//! 1. `ru21` Burning Staircase (`bg/ru/ru21.map`) with ALL 16 `_post_info_normal` entries
//!    (`1,390` additive `fire01.tbn2` + `156` alpha `Smoke_00` `playable0.tbn2` = `1,546` quads):
//!    - Vanilla PS2 mode (`Ps2Authentic`), zero heat mirage, both walls blazing
//!    - Enhanced mode (`NativeEnhanced` + `Ai4kMaster` textures), zero heat mirage/embers/fake light
//!    - Playtest #34 top-down camera pose (`[-100000, -2236.5, -76900]`)
//!    - `demo_id == 0x53` `StagePostDrawFilter::Ru21FireGlow` (`sh2pc.exe 0x005755c0`)
//! 2. `ap92` Blue Creek Apartments 1F (`bg/ap/ap92.map`) puddle splashes at peak height (`t = 0.12 s`,
//!    `58.4 mm` above spawn) + `4×` `Water_Pool_00` ripples with flashlight ON vs OFF.
//! 3. `ru21` fire-wall knockback 30 fps frame sequence (`ev_prog[2]` `0x00575580`, `JamesBasicClips::HURT`
//!    + `-250 mm` Z pushback, encoded externally to GIF via `ffmpeg` when `SH2_414_PROOF_DIR` is set).

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv, evaluate_pose, parse_anm,
};
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::formats::texture::decode_texture_bytes;
use sh2_assets::{AssetPathResolver, TextureLoader};
use sh2_core::animation::JamesBasicClips;
use sh2_core::campaign::ScriptedPlayerDamage;
use sh2_core::collision::{CollisionConfig, CollisionWorld};
use sh2_core::combat::CombatController;
use sh2_core::config::{FogQuality, LightingProfile, WorldTextureQuality};
use sh2_core::effects::{
    FirePhenomenon, FxRng, WaterPoolSystem, WaterSplashSystem, WATER_FOOTSTEP_SPLASH_VEL_MM_S,
};
use sh2_core::endings::PlayingInfo;
use sh2_core::fog::{
    evaluate_stage_fog_for_scenario, is_fog_room_stage_code, room_id_from_stage_code,
    RoomFogContext,
};
use sh2_core::lighting::stage_draw_hooks::{
    evaluate_stage_predraw_hooks, StageDrawHookState, StagePostDrawFilter, StagePreDrawInput,
    DEMO_ID_RU21_ANGELA_FIRE, MAP_ID_RU21,
};
use sh2_core::lighting::{resolve_room_draw_env_and_night_mode, DustSpotlightParams};
use sh2_core::scenario::ScenarioKind;
use sh2_renderer::effects::{
    append_fire_phenomenon_quads, append_water_pool_quads, append_water_splash_quads,
    FxTextureSlot, FIRE_FX_ATLAS_PATH, GUN_FX_ATLAS_PATH, GUN_FX_TEXTURE_SLOT,
    WATER_POOL_FX_ATLAS_PATH, WATER_SPLASH_FX_ATLAS_PATH,
};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::{ParallelLightParams, SpotlightUniforms};
use sh2_renderer::post::{PostUniforms, POST_FLAG_PS2_LCG_NOISE};
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig, SkeletalDrawItem};

use super::super::player_damage::apply_scripted_player_damage_core;
use super::harness::{readback_ldr, save_preview_png_in_env_dir};
use crate::assets::{load_map_for_quality_from_roots, MapTierAssets};

fn upload_fx_sheets(ctx: &mut RenderContext, data_dir: &std::path::Path) {
    for (slot, rel) in [
        (FxTextureSlot::Fire, FIRE_FX_ATLAS_PATH),
        (GUN_FX_TEXTURE_SLOT, GUN_FX_ATLAS_PATH),
        (FxTextureSlot::Water, WATER_POOL_FX_ATLAS_PATH),
        (FxTextureSlot::Splash, WATER_SPLASH_FX_ATLAS_PATH),
    ] {
        let path = data_dir.join(rel);
        if let Ok(bytes) = std::fs::read(&path) {
            if let Ok(tex) = decode_texture_bytes(&bytes, &path) {
                ctx.upload_billboard_fx_texture(
                    slot,
                    &tex.rgba,
                    tex.width as u32,
                    tex.height as u32,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn configure_room_env(
    ctx: &RenderContext,
    room_code: &str,
    stage_prefix: &str,
    room_no: u16,
    eye: Vec3,
    target: Vec3,
    profile: LightingProfile,
    fog_quality: FogQuality,
    flashlight_on: bool,
    demo_id: u32,
    hook_state: &mut StageDrawHookState,
) -> (SpotlightUniforms, StagePostDrawFilter) {
    let (draw_env, is_night) = resolve_room_draw_env_and_night_mode(
        stage_prefix,
        room_no,
        room_code,
        false,
        ScenarioKind::LetterFromSilentHeaven,
        profile,
    );
    let mut draw_env = draw_env.expect("retail DrawEnvData");
    let predraw = evaluate_stage_predraw_hooks(
        hook_state,
        &StagePreDrawInput {
            packed_map_id: if room_code.eq_ignore_ascii_case("ru21") {
                MAP_ID_RU21
            } else {
                0
            },
            demo_id,
            ticks_30hz: 12,
            ..Default::default()
        },
    );
    predraw.apply_to_draw_env(&mut draw_env);
    let mut clear_rgba =
        draw_env.effective_clear_color_rgba(is_night, false, is_fog_room_stage_code(room_code));
    if let Some([r, g, b]) = predraw.clear_color_rgb_override {
        clear_rgba[0] = r;
        clear_rgba[1] = g;
        clear_rgba[2] = b;
    }
    ctx.set_room_clear_color(is_night, Some(clear_rgba));

    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let far_clip = draw_env.effective_far_clip_mm(false).max(15_000.0);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, far_clip);
    ctx.update_camera(proj * view, inv_proj, eye);

    let mut spot = SpotlightUniforms::default();
    let parallels: [ParallelLightParams; 3] = std::array::from_fn(|i| {
        let dl = draw_env.directional_lights[i];
        ParallelLightParams {
            direction: dl.direction,
            color: dl.color,
            enabled: dl.color[0] > 1e-4 || dl.color[1] > 1e-4 || dl.color[2] > 1e-4,
        }
    });
    spot.set_parallel_lights(&parallels);
    spot.set_draw_env_constants(&draw_env, 0.0, 0.0, is_night, profile);
    if flashlight_on {
        let fwd = (target - eye).normalize_or(Vec3::Z);
        spot.position = [eye.x, eye.y, eye.z, 1.0];
        spot.direction_inner = [fwd.x, fwd.y, fwd.z, 0.90];
        spot.color_outer = [1.15, 1.15, 1.10, 0.707];
        spot.fill_and_range = [0.05, 8_000.0, 1.0, 0.0];
    }
    ctx.update_spotlight(&spot);

    let fog_eval = evaluate_stage_fog_for_scenario(
        room_code,
        &RoomFogContext {
            room_id: room_id_from_stage_code(room_code),
            james_pos_y_mm: target.y,
            camera_pos_y_mm: eye.y,
            flashlight_on,
            extended_observation_deck_range: false,
            is_night_time_of_day: is_night,
        },
        ScenarioKind::LetterFromSilentHeaven,
        false,
    );
    let fog_u = FogUniforms::from_room_evaluation(&fog_eval, fog_quality, false);
    ctx.update_fog(&fog_u);
    ctx.update_fog_particles(&[]);
    (spot, predraw.post_filter)
}

fn load_james_assets(
    ctx: &RenderContext,
    data_dir: &std::path::Path,
) -> Option<(
    sh2_renderer::GpuSkeletalMesh,
    Vec<std::sync::Arc<wgpu::BindGroup>>,
    sh2_assets::formats::mdls::ModelFile,
    sh2_assets::formats::anm::AnimationFile,
)> {
    let mdl_bytes = std::fs::read(data_dir.join("chr/jms/hhh_jms.mdl")).ok()?;
    let anm_bytes = std::fs::read(data_dir.join("chr/jms/jms_basic1.anm")).ok()?;
    let mut model = parse_mdl(&mdl_bytes).ok()?;
    let anm = parse_anm(&anm_bytes, model.bone_count, &model.parents).ok()?;
    let mut tids: Vec<u32> = model.textures.keys().copied().collect();
    tids.sort_unstable();
    let mut tid_to_slot = std::collections::HashMap::new();
    let mut bgs = Vec::new();
    for tid in tids {
        let tex = &model.textures[&tid];
        if let Ok(rgba) = tex.to_rgba() {
            let slot = bgs.len() as u16;
            bgs.push(ctx.create_texture_bind_group(
                tex.width as u32,
                tex.height as u32,
                &rgba,
                Some("James Tex"),
            ));
            tid_to_slot.insert(tid, slot);
        }
    }
    for pr in &mut model.primitives {
        if let Some(&slot) = tid_to_slot.get(&(u32::from(pr.texture_index))) {
            pr.texture_index = slot;
        }
    }
    let gpu = ctx.compile_skeletal_mesh(&model);
    Some((gpu, bgs, model, anm))
}

#[test]
fn sh2_414_layer4_ru21_fire_smoke_ap92_splash_and_knockback_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ru/ru21.map").exists()
        || !resolver.data_dir.join("bg/ap/ap92.map").exists()
    {
        return;
    }
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };
    upload_fx_sheets(&mut ctx, &resolver.data_dir);
    let _tex_loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());

    let ru21_ps2 = MapTierAssets::from_map(
        &ctx,
        load_map_for_quality_from_roots("bg/ru/ru21.map", "ru21", WorldTextureQuality::OriginalPs2)
            .expect("ru21 ps2"),
    );
    let ru21_4k = MapTierAssets::from_map(
        &ctx,
        load_map_for_quality_from_roots("bg/ru/ru21.map", "ru21", WorldTextureQuality::Ai4kMaster)
            .expect("ru21 4k"),
    );
    let mut fire = FirePhenomenon::new_hotel_staircase(0x5348_3247);
    for _ in 0..24 {
        fire.step(1.0 / 30.0);
    }
    let (mut fire_q, mut smoke_q) = (Vec::new(), Vec::new());
    append_fire_phenomenon_quads(&fire, &mut fire_q, &mut smoke_q);
    assert!(fire_q.len() <= 1390 && !fire_q.is_empty());
    assert!(smoke_q.len() <= 156 && !smoke_q.is_empty());

    let stair_eye = Vec3::new(-100_000.0, -900.0, -79_600.0);
    let stair_tgt = Vec3::new(-100_000.0, -2_500.0, -74_900.0);
    let mut hooks = StageDrawHookState::default();

    ctx.update_billboard_fx_batches(
        &[(FxTextureSlot::Fire, &fire_q)],
        &[(FxTextureSlot::Smoke, &smoke_q)],
    );

    // 1a. `ru21` Vanilla PS2 (both walls on fire + Smoke_00, zero heat mirage).
    let (_, pf_play) = configure_room_env(
        &ctx,
        "ru21",
        "RU",
        21,
        stair_eye,
        stair_tgt,
        LightingProfile::Ps2Authentic,
        FogQuality::ClassicPs2,
        false,
        0,
        &mut hooks,
    );
    assert_eq!(pf_play, StagePostDrawFilter::None);
    ctx.update_post(&PostUniforms {
        time: 0.8,
        flags: POST_FLAG_PS2_LCG_NOISE,
        ..Default::default()
    });
    ctx.render_scene_multi_map(
        &[MapDrawItem {
            gpu_map: &ru21_ps2.gpu_map,
            texture_bind_groups: Some(&ru21_ps2.texture_bind_groups),
        }],
        &[],
    );
    let ru21_vanilla = readback_ldr(&ctx, "sh2_414_ru21_vanilla.png");
    save_preview_png_in_env_dir(
        "SH2_414_PROOF_DIR",
        "sh2_414_ru21_vanilla.png",
        &ru21_vanilla,
        640,
        360,
    );

    // 1b. `ru21` Enhanced (`Ai4kMaster` + `ModernVolumetric`, zero heat mirage / embers / fake light).
    configure_room_env(
        &ctx,
        "ru21",
        "RU",
        21,
        stair_eye,
        stair_tgt,
        LightingProfile::NativeEnhanced,
        FogQuality::ModernVolumetric,
        false,
        0,
        &mut hooks,
    );
    ctx.update_post(&PostUniforms {
        time: 0.8,
        flags: POST_FLAG_PS2_LCG_NOISE,
        ..Default::default()
    });
    ctx.render_scene_multi_map(
        &[MapDrawItem {
            gpu_map: &ru21_4k.gpu_map,
            texture_bind_groups: Some(&ru21_4k.texture_bind_groups),
        }],
        &[],
    );
    let ru21_enhanced = readback_ldr(&ctx, "sh2_414_ru21_enhanced.png");
    save_preview_png_in_env_dir(
        "SH2_414_PROOF_DIR",
        "sh2_414_ru21_enhanced.png",
        &ru21_enhanced,
        640,
        360,
    );

    // 1c. `ru21` `demo_id == 0x53` glow (`sh2pc.exe 0x005755c0`).
    let (_, pf_demo) = configure_room_env(
        &ctx,
        "ru21",
        "RU",
        21,
        stair_eye,
        stair_tgt,
        LightingProfile::Ps2Authentic,
        FogQuality::ClassicPs2,
        false,
        DEMO_ID_RU21_ANGELA_FIRE,
        &mut hooks,
    );
    let (gt, gs) = match pf_demo {
        StagePostDrawFilter::Ru21FireGlow { aref, blend_alpha } => {
            (f32::from(aref) / 255.0, f32::from(blend_alpha) / 128.0)
        }
        other => panic!("expected Ru21FireGlow, got {other:?}"),
    };
    ctx.update_post(&PostUniforms {
        time: 0.8,
        flags: POST_FLAG_PS2_LCG_NOISE,
        glow_threshold: gt,
        glow_strength: gs,
        glow_step_px: 1.0,
        ..Default::default()
    });
    ctx.render_scene_multi_map(
        &[MapDrawItem {
            gpu_map: &ru21_ps2.gpu_map,
            texture_bind_groups: Some(&ru21_ps2.texture_bind_groups),
        }],
        &[],
    );
    let ru21_glow = readback_ldr(&ctx, "sh2_414_ru21_demo53_glow.png");
    save_preview_png_in_env_dir(
        "SH2_414_PROOF_DIR",
        "sh2_414_ru21_demo53_glow.png",
        &ru21_glow,
        640,
        360,
    );

    // 1d. Playtest #34 top-down camera (`[-100000, -2236.5, -76900]`).
    configure_room_env(
        &ctx,
        "ru21",
        "RU",
        21,
        Vec3::new(-100_000.0, -2_236.5, -76_900.0),
        Vec3::new(-100_000.0, -400.0, -78_600.0),
        LightingProfile::Ps2Authentic,
        FogQuality::ClassicPs2,
        false,
        0,
        &mut hooks,
    );
    ctx.update_post(&PostUniforms {
        time: 0.8,
        flags: POST_FLAG_PS2_LCG_NOISE,
        ..Default::default()
    });
    ctx.render_scene_multi_map(
        &[MapDrawItem {
            gpu_map: &ru21_ps2.gpu_map,
            texture_bind_groups: Some(&ru21_ps2.texture_bind_groups),
        }],
        &[],
    );
    let topdown = readback_ldr(&ctx, "sh2_414_ru21_playtest_topdown.png");
    save_preview_png_in_env_dir(
        "SH2_414_PROOF_DIR",
        "sh2_414_ru21_playtest_topdown.png",
        &topdown,
        640,
        360,
    );

    // 2. `ap92` puddle splashes at peak height (`t = 0.12 s`) flashlight ON vs OFF.
    let ap92_ps2 = MapTierAssets::from_map(
        &ctx,
        load_map_for_quality_from_roots("bg/ap/ap92.map", "ap92", WorldTextureQuality::OriginalPs2)
            .expect("ap92 ps2"),
    );
    let ap_pos = Vec3::new(100_080.0, -10.0, -60_458.0);
    let ap_eye = Vec3::new(100_238.0, -820.0, -59_433.0);
    let ap_tgt = Vec3::new(100_080.0, -60.0, -60_458.0);
    let mut rng = FxRng::new(16);
    let mut pools = WaterPoolSystem::default();
    let mut splashes = WaterSplashSystem::default();
    let splash_origin = ap_pos + Vec3::new(0.0, -50.0, 0.0);
    for _ in 0..4 {
        pools.spawn_ripple(splash_origin, &mut rng);
    }
    splashes.spawn_footstep_splash(
        splash_origin,
        Vec3::from_array(WATER_FOOTSTEP_SPLASH_VEL_MM_S),
        &mut rng,
    );
    pools.step(0.12);
    splashes.step(0.12);

    for (lit, out_name) in [
        (true, "sh2_414_ap92_splash_spot_on.png"),
        (false, "sh2_414_ap92_splash_spot_off.png"),
    ] {
        configure_room_env(
            &ctx,
            "ap92",
            "AP",
            92,
            ap_eye,
            ap_tgt,
            LightingProfile::Ps2Authentic,
            FogQuality::ClassicPs2,
            lit,
            0,
            &mut hooks,
        );
        let spot_params = DustSpotlightParams {
            enabled: lit,
            position_mm: ap_eye,
            direction: (ap_tgt - ap_eye).normalize_or(Vec3::NEG_Z),
            outer_cos: 0.707,
            range_mm: 8_000.0,
        };
        let (mut pq, mut sq) = (Vec::new(), Vec::new());
        append_water_pool_quads(&pools, &spot_params, &mut pq);
        append_water_splash_quads(&splashes, &spot_params, &mut sq);
        assert_eq!(sq.len(), 6);
        ctx.update_billboard_fx_batches(
            &[(FxTextureSlot::Splash, &sq)],
            &[(FxTextureSlot::Water, &pq)],
        );
        ctx.update_post(&PostUniforms {
            time: 0.12,
            flags: POST_FLAG_PS2_LCG_NOISE,
            ..Default::default()
        });
        ctx.render_scene_multi_map(
            &[MapDrawItem {
                gpu_map: &ap92_ps2.gpu_map,
                texture_bind_groups: Some(&ap92_ps2.texture_bind_groups),
            }],
            &[],
        );
        let px = readback_ldr(&ctx, out_name);
        save_preview_png_in_env_dir("SH2_414_PROOF_DIR", out_name, &px, 640, 360);
    }

    // 3. 30 fps `ru21` fire-wall knockback sequence (only dump frames when `SH2_414_PROOF_DIR` set).
    if std::env::var_os("SH2_414_PROOF_DIR").is_some() {
        if let Some((j_gpu, j_bgs, j_model, j_anm)) = load_james_assets(&ctx, &resolver.data_dir) {
            let bind_locals = compute_bind_locals(&j_model.parents, &j_model.initial_matrices);
            let kb_eye = Vec3::new(-100_000.0, -2_236.5, -76_900.0);
            let mut pos = Vec3::new(-100_000.0, -5.0, -78_680.0);
            let mut arena_pos = pos;
            let mut hp = 100.0;
            let mut player = CombatController::new(false, false);
            player.health = 100.0;
            player.max_health = 100.0;
            let mut info = PlayingInfo::default();
            let col =
                CollisionWorld::create_synthetic_room(400_000.0, 400_000.0, 20_000.0, 0.0, 0.0);
            let cfg = CollisionConfig::default();

            for frame in 0..30usize {
                if frame == 8 {
                    apply_scripted_player_damage_core(
                        &mut player,
                        &mut hp,
                        &mut pos,
                        &mut arena_pos,
                        &mut info,
                        &col,
                        &cfg,
                        frame as u32,
                        ScriptedPlayerDamage {
                            attack_kind: 0x3e,
                            hp_ratio: 0.05,
                            knockback_mm: [0.0, 0.0, -250.0],
                        },
                    );
                }
                fire.step(1.0 / 30.0);
                fire_q.clear();
                smoke_q.clear();
                append_fire_phenomenon_quads(&fire, &mut fire_q, &mut smoke_q);
                ctx.update_billboard_fx_batches(
                    &[(FxTextureSlot::Fire, &fire_q)],
                    &[(FxTextureSlot::Smoke, &smoke_q)],
                );
                let anm_idx = if frame >= 8 {
                    (JamesBasicClips::HURT.start_frame as usize + (frame - 8).min(17))
                        .min(j_anm.frames.len() - 1)
                } else {
                    (JamesBasicClips::WALK.start_frame as usize + frame * 2)
                        .min(j_anm.frames.len() - 1)
                };
                if frame < 8 {
                    pos.z += 22.0;
                    arena_pos = pos;
                }
                let pose = evaluate_pose(&j_model.parents, &bind_locals, &j_anm.frames[anm_idx]);
                let mut skin = compute_skin_matrices_with_inv(&pose, &j_model.inv_initial_matrices);
                for m in &mut skin {
                    m[0][3] += pos.x;
                    m[1][3] += pos.y;
                    m[2][3] += pos.z;
                }
                configure_room_env(
                    &ctx,
                    "ru21",
                    "RU",
                    21,
                    kb_eye,
                    Vec3::new(-100_000.0, -500.0, -78_600.0),
                    LightingProfile::Ps2Authentic,
                    FogQuality::ClassicPs2,
                    false,
                    0,
                    &mut hooks,
                );
                ctx.update_post(&PostUniforms {
                    time: frame as f32 / 30.0,
                    flags: POST_FLAG_PS2_LCG_NOISE,
                    ..Default::default()
                });
                let items: [SkeletalDrawItem<'_>; 1] =
                    [(&j_gpu, skin.as_slice(), Some(j_bgs.as_slice()))];
                ctx.render_scene_multi_map(
                    &[MapDrawItem {
                        gpu_map: &ru21_ps2.gpu_map,
                        texture_bind_groups: Some(&ru21_ps2.texture_bind_groups),
                    }],
                    &items,
                );
                let fname = format!("kb_frame_{frame:02}.png");
                let px = readback_ldr(&ctx, &fname);
                save_preview_png_in_env_dir("SH2_414_PROOF_DIR", &fname, &px, 640, 360);
            }
        }
    }
}

//! Retail-asset unit tests and Layer 4 offscreen visual proof tests for `SH2-306`:
//! 1. `sh2pc.exe` `FUN_004ffde0` (`0x004ffde0`) alpha-test-disabled models (`0x0403` `i_radio`,
//!    `0x0426` `b_do4`, `0x0712` `x_ringcopper`, `0x0722` `x_keygate`) stay opaque (`pass_mode = 0`)
//!    and preserve `alpha == 0` RGB during texture prep.
//! 2. `cb54` `saisho.dds` frame 834.5 renders `i_radio.mdl` solidly in James's hands (Vanilla PS2 + 4K).
//! 3. `cb18` with `flag(43)` renders `x_keygate.mdl` solidly on the floor next to `dhv.mdl` (Vanilla PS2 + 4K).
//! 4. `ap54` dark hallway renders spent handgun shell casings (`Effect/ef_cartridge.c` `0x002230e0` /
//!    `0x002237b0`, `sh2pc.exe` `FUN_004f0910` / `FUN_004f0440`) as 8-sided 3D brass cylinders lit by
//!    ambient + flashlight spotlight + PS2 distance fog (dark outside beam, warm brass inside beam).

use glam::Vec3;
use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into,
};
use sh2_assets::formats::demo::{CutsceneBorderMode, CutsceneWidescreenMode};
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::AssetPathResolver;
use sh2_core::campaign::evaluate_stage_model_props;
use sh2_core::config::{GameLanguage, WorldTextureQuality};
use sh2_core::effects::{ShellCasing, ShellCasingSystem, ShellWeaponKind};
use sh2_core::events::EventFlags;
use sh2_core::lighting::{resolve_room_night_or_day, DustSpotlightParams};
use sh2_renderer::effects::{
    append_shell_casing_quads, solid_white_fx_slot, GpuFxQuad, ShellCasingLighting,
};
use sh2_renderer::skeletal::{
    pack_aligned_material_buffer_for_model_named, SkeletalMaterialUniforms,
};
use sh2_renderer::{
    is_alpha_test_disabled_chara, MapDrawItem, RenderContext, RendererConfig, SkeletalDrawItem,
};

use super::harness::{
    count_diff_pixels_gt, readback_ldr, save_preview_png_in_env_dir, setup_classic_ps2_fog,
    setup_daytime_draw_env_lighting,
};
use crate::assets::{
    load_map_for_quality_from_roots, open_drama_demo_session, prepare_character_textures_cpu,
    ActiveDramaDemoSession, MapTierAssets, PreparedCharacterTextureSlot,
};
use crate::rooms::campaign_room::props::CampaignStagePropCache;

#[test]
fn test_sh2_306_alpha_test_disabled_models_and_texture_prep() {
    let resolver = AssetPathResolver::resolve();
    let cases: &[(&str, u32, u32)] = &[
        ("chr/item/i_radio.mdl", 0x0403, 1363),
        ("chr/item/x_keygate.mdl", 0x0722, 1686),
        ("chr/bg/b_do4.mdl", 0x0426, 1502),
        ("chr/item/x_ringcopper.mdl", 0x0712, 1670),
    ];

    for &(rel_path, expected_chara_id, expected_tid) in cases {
        let full = resolver.data_dir.join(rel_path);
        if !full.exists() {
            return;
        }
        let bytes = std::fs::read(&full).expect("read retail mdl");
        let model = parse_mdl(&bytes).expect("parse retail mdl");
        assert_eq!(
            model.chara_id, expected_chara_id,
            "{rel_path} must parse chara_id = 0x{expected_chara_id:04x}"
        );
        assert!(is_alpha_test_disabled_chara(model.chara_id));

        let (mat_bytes, mat_offsets) =
            pack_aligned_material_buffer_for_model_named(&model, rel_path, 256);
        let elem_size = std::mem::size_of::<SkeletalMaterialUniforms>();
        for (prim_idx, prim) in model.primitives.iter().enumerate() {
            if !prim.is_transparent {
                let off = mat_offsets[prim_idx] as usize;
                let mat: &SkeletalMaterialUniforms =
                    bytemuck::from_bytes(&mat_bytes[off..off + elem_size]);
                assert_eq!(
                    mat._reserved[3], 0.0,
                    "{rel_path} prim[{prim_idx}] must set opaque alpha-test flag = 0.0 (`sh2pc.exe` `FUN_004ffde0`)"
                );
            }
        }

        if let Some(van_tex) = model.textures.get(&expected_tid) {
            let raw_rgba = van_tex.to_rgba().expect("decode vanilla texture");
            let slots = prepare_character_textures_cpu(
                "SH2-306 Prop",
                model.chara_id,
                &resolver.game_root,
                &format!("data/{rel_path}"),
                &[expected_tid as u16],
                &model.textures,
                WorldTextureQuality::OriginalPs2,
                false,
            );
            let PreparedCharacterTextureSlot::Raw2d { rgba, .. } = &slots[0] else {
                panic!("{rel_path} OriginalPs2 must produce Raw2d slot");
            };
            assert_eq!(
                rgba, &raw_rgba,
                "{rel_path} tid={expected_tid} must preserve alpha==0 RGB bit-identically"
            );
        }
    }
}

fn skin_drama_session(session: &mut ActiveDramaDemoSession) {
    let scene_frame = session
        .player
        .scene_frame
        .clamp(0.0, session.player.max_scene_frame());
    for (actor, asset_opt) in session
        .player
        .actors
        .iter()
        .zip(session.actor_assets.iter_mut())
    {
        let Some(ref mut asset) = asset_opt else {
            continue;
        };
        if !actor.visible || asset.anm.frames.is_empty() {
            continue;
        }
        let actor_frame = actor.global_anm_frame(scene_frame);
        let (f0, f1, frac) = asset.anm.sample_span_at(actor_frame);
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
        for m_skin in &mut asset.skin_scratch {
            let orig = *m_skin;
            for r in 0..4 {
                for col in 0..4 {
                    m_skin[r][col] = world_mat[r][0] * orig[0][col]
                        + world_mat[r][1] * orig[1][col]
                        + world_mat[r][2] * orig[2][col]
                        + world_mat[r][3] * orig[3][col];
                }
            }
        }
    }
}

#[test]
fn test_sh2_306_layer4_cb54_radio_in_hands_offscreen_png() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("demo/saisho/saisho.dds").exists()
        || !resolver.data_dir.join("chr/item/i_radio.mdl").exists()
    {
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 1280,
        height: 720,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    // `demo_no == 8` (`saisho_d.dds`, Tunnel Exit / Mary's Radio Voice) at frame 834.5 matches
    // playtest report #6 (`camera_eye_mm = [48476.56, -518.72, 48278.38]`) where James holds
    // `i_radio.mdl` (`0x0403`) in his hands in front of the barrels & barbed wire.
    let saisho_idx = sh2_core::DRAMA_DEMO_CATALOG
        .iter()
        .position(|d| d.demo_no == 8)
        .expect("saisho_d demo_no = 8 in DRAMA_DEMO_CATALOG");

    for (quality, filename) in [
        (
            WorldTextureQuality::OriginalPs2,
            "sh2_306_cb54_radio_ps2.png",
        ),
        (WorldTextureQuality::Ai4kMaster, "sh2_306_cb54_radio_4k.png"),
    ] {
        let mut session = open_drama_demo_session(
            &ctx,
            saisho_idx,
            1280.0 / 720.0,
            CutsceneWidescreenMode::default(),
            CutsceneBorderMode::default(),
            quality,
            false,
            sh2_core::AudioPackSource::Ps2Original,
            GameLanguage::English,
        )
        .expect("open saisho.dds session");
        session.player.seek_to_frame(834.5, false);
        skin_drama_session(&mut session);

        let cam = &session.player.camera;
        let view = cam.view_matrix();
        let (proj, inv_proj) = ctx.perspective_projection(cam.fov_y_radians, 50.0, 30_000.0);
        ctx.update_camera(proj * view, inv_proj, cam.eye);

        let mut light_pool = sh2_renderer::light::CharacterLightPool::new();
        let draw_env = sh2_core::lighting::lookup_draw_env("CB", 54);
        let light = sh2_renderer::light::build_cutscene_light_uniforms(
            &mut light_pool,
            &sh2_renderer::light::CutsceneLightInput {
                draw_env,
                demo_lights: &session.player.current_state.lights,
                ambient_tint: [1.0, 1.0, 1.0, 1.0],
                base_amb_scale: 1.5,
                is_dark_room: false,
                cam_eye: cam.eye,
                actor_pos: cam.interest,
                flashlight_suppressed: true,
                dark_trim: 0.0,
            },
        );
        ctx.update_spotlight(&light);
        setup_classic_ps2_fog(&ctx, sh2_core::fog::R_TOWN_EAST_ID);

        let mut map_items = Vec::new();
        if let Some(ref gpu_map) = session.stage_gpu_map {
            map_items.push(MapDrawItem::new(
                gpu_map.as_ref(),
                session.stage_texture_bind_groups.as_deref(),
            ));
        }
        let mut all_actors: Vec<SkeletalDrawItem<'_>> = Vec::new();
        let mut without_radio: Vec<SkeletalDrawItem<'_>> = Vec::new();
        let mut found_radio = false;
        for (actor, asset_opt) in session
            .player
            .actors
            .iter()
            .zip(session.actor_assets.iter())
        {
            let (true, Some(asset)) = (actor.visible, asset_opt) else {
                continue;
            };
            let item: SkeletalDrawItem<'_> = (
                &asset.gpu_mesh,
                asset.skin_scratch.as_slice(),
                Some(asset.texture_bind_groups.as_slice()),
            );
            all_actors.push(item);
            if asset.model.chara_id == 0x0403 {
                found_radio = true;
                assert!(
                    asset.gpu_mesh.primitives.iter().all(|p| !p.is_transparent),
                    "i_radio.mdl (0x0403) primitives must all render in opaque pass_mode=0"
                );
            } else {
                without_radio.push(item);
            }
        }
        assert!(
            found_radio,
            "saisho_d frame 834.5 must have visible i_radio (0x0403)"
        );

        ctx.render_scene_multi_map(&map_items, &all_actors);
        let with_radio_img = readback_ldr(&ctx, "SH2-306 Radio With");
        ctx.render_scene_multi_map(&map_items, &without_radio);
        let without_radio_img = readback_ldr(&ctx, "SH2-306 Radio Without");

        let diff = count_diff_pixels_gt(&with_radio_img, &without_radio_img, 4);
        save_preview_png_in_env_dir("SH2_PREVIEW_OUT", filename, &with_radio_img, 1280, 720);
        assert!(
            diff > 180,
            "cb54 saisho_d frame 834.5 i_radio.mdl must render solidly in James's hands under {quality:?} (diff={diff})"
        );
    }
}

#[test]
fn test_sh2_306_layer4_cb18_gate_key_on_floor_offscreen_png() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/cb/cb18.map").exists()
        || !resolver.data_dir.join("chr/item/x_keygate.mdl").exists()
    {
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 1280,
        height: 720,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    // `ACT1_TOWN_EAST_MODEL_LIST`: `0x0722` `x_keygate.mdl` spawns at `(-34200.0, -12.20, 38650.22)`
    // when `flag(43)` is set and `flag(47)` is clear.
    let mut flags = EventFlags::new();
    flags.set(43, true);
    let props = evaluate_stage_model_props(5, &flags);
    assert!(
        props.iter().any(|p| p.kind == 0x0722),
        "Stage 5 with flag(43) must spawn x_keygate (0x0722)"
    );

    let key_pos = Vec3::new(-34_200.0, -12.20, 38_650.22);
    let eye = Vec3::new(-34_090.0, -180.0, 38_520.0);

    for (quality, filename) in [
        (
            WorldTextureQuality::OriginalPs2,
            "sh2_306_cb18_gate_key_ps2.png",
        ),
        (
            WorldTextureQuality::Ai4kMaster,
            "sh2_306_cb18_gate_key_4k.png",
        ),
    ] {
        let mut prop_cache = CampaignStagePropCache::new();
        prop_cache.sync_active_props(&ctx, &props, quality);
        prop_cache.evaluate_transforms();

        let map = load_map_for_quality_from_roots("bg/cb/cb18.map", "cb18", quality)
            .expect("load cb18.map");
        let map_assets = MapTierAssets::from_map(&ctx, map);
        let map_items = [MapDrawItem::new(
            map_assets.gpu_map.as_ref(),
            Some(&map_assets.texture_bind_groups),
        )];

        let view = glam::Mat4::look_at_rh(eye, key_pos, Vec3::NEG_Y);
        let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 50.0, 30_000.0);
        ctx.update_camera(proj * view, inv_proj, eye);
        setup_daytime_draw_env_lighting(&ctx, "CB", 18, eye, key_pos);
        setup_classic_ps2_fog(&ctx, sh2_core::fog::R_TOWN_EAST_ID);

        let mut all_props = Vec::new();
        prop_cache.collect_draw_items(&mut all_props);
        ctx.render_scene_multi_map(&map_items, &all_props);
        let with_key = readback_ldr(&ctx, "SH2-306 Gate Key With");

        // Render without `0x0722` key to isolate exact key pixel coverage.
        let props_no_key: Vec<_> = props.iter().copied().filter(|p| p.kind != 0x0722).collect();
        let mut cache_no_key = CampaignStagePropCache::new();
        cache_no_key.sync_active_props(&ctx, &props_no_key, quality);
        cache_no_key.evaluate_transforms();
        let mut no_key_items = Vec::new();
        cache_no_key.collect_draw_items(&mut no_key_items);
        ctx.render_scene_multi_map(&map_items, &no_key_items);
        let without_key = readback_ldr(&ctx, "SH2-306 Gate Key Without");

        let diff = count_diff_pixels_gt(&with_key, &without_key, 4);
        save_preview_png_in_env_dir("SH2_PREVIEW_OUT", filename, &with_key, 1280, 720);
        assert!(
            diff > 500,
            "cb18 x_keygate.mdl must render solidly on the floor under {quality:?} (diff={diff})"
        );
    }
}

#[test]
fn test_sh2_306_layer4_ap54_lit_shell_casings_offscreen_png() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ap/ap54.map").exists() {
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 1280,
        height: 720,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    let map =
        load_map_for_quality_from_roots("bg/ap/ap54.map", "ap54", WorldTextureQuality::OriginalPs2)
            .expect("load ap54.map");
    let map_assets = MapTierAssets::from_map(&ctx, map);
    let map_items = [MapDrawItem::new(
        map_assets.gpu_map.as_ref(),
        Some(&map_assets.texture_bind_groups),
    )];

    // Report #24 coordinates in `ap54`: James at `(20558, -10, 19524)`, looking down at resting
    // handgun shell casings on the dark floor — left group inside the flashlight cone, right group
    // outside the cone.
    let floor_y = -12.0;
    let lit_center = Vec3::new(20_520.0, floor_y, 19_520.0);
    let unlit_center = Vec3::new(20_740.0, floor_y, 19_520.0);
    let view_target = Vec3::new(20_580.0, floor_y, 19_520.0);
    let eye = Vec3::new(20_580.0, -240.0, 19_300.0);

    let view = glam::Mat4::look_at_rh(eye, view_target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 10.0, 15_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);

    let (draw_env, is_night) = resolve_room_night_or_day(7, "ap54", true);
    let env = draw_env.expect("AP DrawEnvData for ap54");
    let (fog_far, fog_near, fog_max_gs, fog_min_gs) = env.effective_fog_bounds(is_night);

    let spot_pos = Vec3::new(20_500.0, -450.0, 19_320.0);
    let spot_dir = (lit_center - spot_pos).normalize();
    let spot_outer_cos = 20.0_f32.to_radians().cos();
    let mut light_pool = sh2_renderer::light::CharacterLightPool::new();
    let mut light = sh2_renderer::light::build_cutscene_light_uniforms(
        &mut light_pool,
        &sh2_renderer::light::CutsceneLightInput {
            draw_env: Some(env),
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 0.4,
            is_dark_room: true,
            cam_eye: eye,
            actor_pos: lit_center,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );
    light.position = [spot_pos.x, spot_pos.y, spot_pos.z, 1.0];
    light.direction_inner = [
        spot_dir.x,
        spot_dir.y,
        spot_dir.z,
        12.0_f32.to_radians().cos(),
    ];
    light.color_outer = [1.0, 0.96, 0.88, spot_outer_cos];
    ctx.update_spotlight(&light);
    setup_classic_ps2_fog(&ctx, 0);

    let mut shells = ShellCasingSystem::default();
    let resting = [
        (lit_center + Vec3::new(-18.0, 0.0, -8.0), 0.35),
        (lit_center + Vec3::new(0.0, 0.0, 6.0), 1.15),
        (lit_center + Vec3::new(20.0, 0.0, -4.0), -0.60),
        (unlit_center + Vec3::new(-12.0, 0.0, 0.0), 0.50),
        (unlit_center + Vec3::new(12.0, 0.0, 5.0), 1.40),
    ];
    for (pos, yaw) in resting {
        shells.shells.push(ShellCasing {
            pos,
            vel: Vec3::ZERO,
            rot_rad: Vec3::new(0.0, yaw, 0.0),
            ang_vel: Vec3::ZERO,
            weapon: ShellWeaponKind::Handgun,
            life_ticks: 2.0,
            moving: false,
            alive: true,
        });
    }

    let shell_lighting = ShellCasingLighting {
        ambient_rgb: env.ambient,
        is_night,
        spotlight: DustSpotlightParams {
            enabled: true,
            position_mm: spot_pos,
            direction: spot_dir,
            outer_cos: spot_outer_cos,
            range_mm: 4000.0,
        },
        camera_pos: eye,
        fog_near,
        fog_far,
        fog_max_gs,
        fog_min_gs,
        fog_color_rgb: [0.0, 0.0, 0.0],
    };
    let mut shell_quads: Vec<GpuFxQuad> = Vec::new();
    append_shell_casing_quads(&shells, &shell_lighting, &mut shell_quads);
    assert_eq!(shell_quads.len(), resting.len() * 8);

    // Baseline without casings
    ctx.update_billboard_fx_batches(&[], &[]);
    ctx.render_scene_multi_map(&map_items, &[]);
    let empty_floor = readback_ldr(&ctx, "SH2-306 Casings Empty");

    // With 8-sided lit brass cylinders
    ctx.update_billboard_fx_batches(&[], &[(solid_white_fx_slot(), &shell_quads)]);
    ctx.render_scene_multi_map(&map_items, &[]);
    let with_casings = readback_ldr(&ctx, "SH2-306 Casings Lit");

    let lit_diff = count_diff_pixels_gt(&with_casings, &empty_floor, 10);
    assert!(
        lit_diff > 150,
        "ap54 lit 3D brass shell casings inside flashlight beam must render visibly (diff={lit_diff})"
    );
    // Verify no bright unlit yellow pixels appear in the right-hand dark region (outside cone).
    let bright_yellow_outside = with_casings
        .as_chunks::<4>()
        .0
        .as_chunks::<1280>()
        .0
        .iter()
        .flat_map(|row| &row[840..1280])
        .filter(|px| px[0] > 180 && px[1] > 140 && px[2] < 90)
        .count();
    assert_eq!(
        bright_yellow_outside, 0,
        "casings outside flashlight cone must stay dark (no bright flat yellow rectangles)"
    );

    save_preview_png_in_env_dir(
        "SH2_PREVIEW_OUT",
        "sh2_306_ap54_shell_casings_ps2.png",
        &with_casings,
        1280,
        720,
    );
}

#[test]
fn sh2_306_shell_casings_reflect_in_ap84_planar_mirror() {
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 320,
        height: 240,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };
    // `ap84.map` (Blue Creek Room 109, `room_id == 0x24`, `MIRROR_WALL_AP84_Z_MM = -99995.0`;
    // `SLUS_202.28` `efCartridgeDrawCart` `0x002230e0:647-674,781-899`, `sh2pc.exe` `0x004f0910`).
    let mirror_spec = sh2_renderer::mirror::PlanarMirrorSpec::for_room(0x24)
        .expect("room 0x24 (ap84) must have a planar mirror spec");
    ctx.set_planar_mirror(Some(mirror_spec));
    ctx.upload_billboard_fx_texture(solid_white_fx_slot(), &[255, 255, 255, 255], 1, 1);

    // Camera faces the mirror wall (-Z); casings sit behind the camera (+Z) so they are
    // invisible to the direct main pass and can ONLY appear via the planar mirror pass.
    let eye = Vec3::new(59_900.0, -550.0, -99_850.0);
    let target = Vec3::new(59_900.0, -550.0, -99_995.0);
    let view = glam::Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 10.0, 15_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);

    let mut shells = ShellCasingSystem::default();
    for dx in [-18.0_f32, 0.0, 18.0] {
        shells.shells.push(ShellCasing {
            pos: Vec3::new(59_900.0 + dx, -550.0, -99_800.0),
            vel: Vec3::ZERO,
            rot_rad: Vec3::new(0.0, 0.4, 0.0),
            ang_vel: Vec3::ZERO,
            weapon: ShellWeaponKind::Shotgun,
            life_ticks: 2.0,
            moving: false,
            alive: true,
        });
    }
    let lighting = ShellCasingLighting {
        ambient_rgb: [1.0, 1.0, 1.0],
        is_night: false,
        camera_pos: eye,
        ..ShellCasingLighting::default()
    };
    let mut quads = Vec::new();
    append_shell_casing_quads(&shells, &lighting, &mut quads);

    ctx.update_billboard_fx_batches(&[], &[]);
    ctx.render_scene_multi_map(&[], &[]);
    let empty_mirror = readback_ldr(&ctx, "SH2-306 Mirror Empty");

    ctx.update_billboard_fx_batches(&[], &[(solid_white_fx_slot(), &quads)]);
    ctx.render_scene_multi_map(&[], &[]);
    let reflected_mirror = readback_ldr(&ctx, "SH2-306 Mirror Casings");

    let diff = count_diff_pixels_gt(&reflected_mirror, &empty_mirror, 15);
    assert!(
        diff > 20,
        "shell casings behind camera must reflect visibly in ap84 planar mirror (diff={diff})"
    );
}

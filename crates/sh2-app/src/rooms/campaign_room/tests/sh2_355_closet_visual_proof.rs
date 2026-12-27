//! Layer 4 offscreen visual proof for `SH2-355`: Room 307 (`ap18`) Pyramid Head closet cutscene
//! (`sankaku1` / `demo_no == 14`, Stage 9 `stg_apart_e3fe.c`):
//! 1. Pyramid Head unarmed (`shCharacterSetWeaponRED(red_chara, 0)` hiding Great Knife `pose_index == 3`)
//! 2. Wardrobe/closet prop (`b_doo_pos` / `b_doo.mdl`) visible past frame `1695.0`
//! 3. Handgun muzzle flash (`GunFire` + `GunSmoke` + `sh2gfw_Set_JmsGunLight`) + James's chest-bone
//!    flashlight (`shGetJamesLightPosOriginal`) on shot #0 (`1945.84`, `sh2pc.exe` `0x008e0f60`).

use std::path::Path;

use glam::Vec3;
use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into, mat4_mul,
};
use sh2_assets::formats::demo::{CutsceneBorderMode, CutsceneWidescreenMode};
use sh2_core::config::{GameLanguage, LightingProfile, WorldTextureQuality};
use sh2_core::cutscene::{
    compute_demo_handgun_muzzle_ray, demo_pyramid_head_has_great_knife,
    drama_demo_catalog_position_by_id, ClosetGunshotTracker, CLOSET_HANDGUN_SHOT_FRAMES,
    CS_APT_RPT_CLOSET_DEMO_NO,
};
use sh2_core::effects::{FxRng, GunFxSystem, GunFxWeaponKind};
use sh2_core::lighting::{evaluate_ps2_flashlight_rgb, lookup_draw_env, PS2_FLASHLIGHT_INNER_COS};
use sh2_core::timing::FlashlightSweepState;
use sh2_renderer::effects::{
    append_gun_fx_quads, GpuFxQuad, GUN_FX_ATLAS_PATH, GUN_FX_TEXTURE_SLOT,
};
use sh2_renderer::light::{
    build_cutscene_light_uniforms_with_extras, CharacterLightPool, CutsceneJamesFlashlight,
    CutsceneLightInput, JmsSpotManager, PS2_DEFAULT_FLASHLIGHT_FAR_MM,
    PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
};
use sh2_renderer::{MapDrawItem, RenderContext, SkeletalDrawItem};

use super::harness::{count_diff_pixels_gt, readback_ldr, save_preview_png_in_env_dir};
use crate::assets::{open_drama_demo_session, ActiveDramaDemoSession};

fn skin_sankaku_session(session: &mut ActiveDramaDemoSession, ph_armed: bool) {
    let scene_frame = session
        .player
        .scene_frame
        .clamp(0.0, session.player.max_scene_frame());
    session.cached_james_chest_light = None;
    session.cached_handgun_muzzle_ray = None;

    for (actor, asset_opt) in session
        .player
        .actors
        .iter()
        .zip(session.actor_assets.iter_mut())
    {
        let (true, Some(asset)) = (actor.visible, asset_opt) else {
            continue;
        };
        let lower = actor.actor_name.to_ascii_lowercase();
        let is_james = lower.contains("jms");
        let is_red =
            actor.anim_info.is_some_and(|i| i.kind_id == 0x0208) || lower.starts_with("red");
        let is_handgun =
            actor.anim_info.is_some_and(|i| i.kind_id == 0x040d) || lower.contains("handgun");

        if is_james {
            asset.gpu_mesh.set_pose_visible(0x15, true);
            asset
                .gpu_mesh
                .set_right_hand_pose(sh2_core::JAMES_EMPTY_RIGHT_HAND_POSE);
        }
        if is_red {
            sh2_renderer::skeletal::set_enemy_weapon_visible(
                &mut asset.gpu_mesh,
                sh2_renderer::skeletal::EnemyModelKey::Red,
                ph_armed,
            );
        }
        if asset.anm.frames.is_empty() {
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
        if is_james {
            if let Some(b3) = asset.pose_scratch.get(3) {
                let wb3 = mat4_mul(world_mat, *b3);
                let pos = Vec3::new(wb3[0][3], wb3[1][3], wb3[2][3]);
                let rot = [
                    [wb3[0][0], wb3[0][1], wb3[0][2]],
                    [wb3[1][0], wb3[1][1], wb3[1][2]],
                    [wb3[2][0], wb3[2][1], wb3[2][2]],
                ];
                session.cached_james_chest_light = Some(
                    FlashlightSweepState::compute_chest_bone_light_original(pos, &rot),
                );
            }
        }
        if is_handgun {
            if let Some(b0) = asset.pose_scratch.first() {
                let wb0 = mat4_mul(world_mat, *b0);
                session.cached_handgun_muzzle_ray = Some(compute_demo_handgun_muzzle_ray(&wb0));
            }
        }
        for m_skin in &mut asset.skin_scratch {
            *m_skin = mat4_mul(world_mat, *m_skin);
        }
    }
}

fn render_sankaku_frame(
    ctx: &mut RenderContext,
    session: &ActiveDramaDemoSession,
    hide_actor_name: Option<&str>,
    gun_light: f32,
    gun_fx: Option<&GunFxSystem>,
    label: &str,
) -> Vec<u8> {
    let cam = &session.player.camera;
    let view = cam.view_matrix();
    let (proj, inv_proj) = ctx.perspective_projection(cam.fov_y_radians, 50.0, 30_000.0);
    ctx.update_camera(proj * view, inv_proj, cam.eye);

    let ap18_env = lookup_draw_env("ap", 18).expect("ap18 DrawEnvData");
    let fl_rgb = evaluate_ps2_flashlight_rgb(Some(ap18_env), 1.0, LightingProfile::Ps2Authentic);
    let jms_fl = session
        .cached_james_chest_light
        .map(|(position, direction)| CutsceneJamesFlashlight {
            position,
            direction,
            color_rgb: fl_rgb,
            inner_cos: PS2_FLASHLIGHT_INNER_COS,
            outer_cos: ap18_env.flashlight_outer_rad.cos(),
            near_mm: PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
            far_mm: PS2_DEFAULT_FLASHLIGHT_FAR_MM,
        });

    let mut light_pool = CharacterLightPool::new();
    let light = build_cutscene_light_uniforms_with_extras(
        &mut light_pool,
        &CutsceneLightInput {
            draw_env: Some(ap18_env),
            demo_lights: &session.player.current_state.lights,
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 1.0,
            is_dark_room: true,
            cam_eye: cam.eye,
            actor_pos: cam.interest,
            flashlight_suppressed: session.player.closet_fix.flashlight_suppressed,
            dark_trim: 0.0,
        },
        jms_fl.as_ref(),
        gun_light,
    );
    ctx.update_spotlight(&light);
    ctx.update_jms_gun_light(gun_light + sh2_renderer::light::GUN_LIGHT_JMS_BASE_OFFSET);

    let mut gun_quads: Vec<GpuFxQuad> = Vec::new();
    if let Some(gfx) = gun_fx {
        let cam_right =
            Vec3::new(view.x_axis.x, view.y_axis.x, view.z_axis.x).normalize_or(Vec3::X);
        let cam_up =
            Vec3::new(view.x_axis.y, view.y_axis.y, view.z_axis.y).normalize_or(Vec3::NEG_Y);
        append_gun_fx_quads(gfx, cam_right, cam_up, &mut gun_quads);
    }
    if gun_quads.is_empty() {
        ctx.update_billboard_fx_batches(&[], &[]);
    } else {
        ctx.update_billboard_fx_batches(&[(GUN_FX_TEXTURE_SLOT, &gun_quads)], &[]);
    }

    let mut map_items = Vec::new();
    if let Some(ref gpu_map) = session.stage_gpu_map {
        map_items.push(MapDrawItem::new(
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
        if !actor.visible {
            continue;
        }
        if hide_actor_name.is_some_and(|h| actor.actor_name.eq_ignore_ascii_case(h)) {
            continue;
        }
        if let Some(asset) = asset_opt {
            if !asset.skin_scratch.is_empty() {
                actors.push((
                    &asset.gpu_mesh,
                    asset.skin_scratch.as_slice(),
                    Some(asset.texture_bind_groups.as_slice()),
                ));
            }
        }
    }
    ctx.render_scene_multi_map(&map_items, &actors);
    readback_ldr(ctx, label)
}

#[test]
fn sh2_355_closet_cutscene_visual_proof() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let sankaku_dds = resolver.game_root.join("data/demo/sankaku1/sankaku.dds");
    if !Path::new(&sankaku_dds).exists() {
        return;
    }

    let Some(mut ctx) = RenderContext::new_headless(sh2_renderer::RendererConfig {
        width: 1280,
        height: 720,
        ..Default::default()
    }) else {
        return;
    };
    ctx.set_room_clear_color(true, None);
    // Mirror runtime bootstrap (`bootstrap/ui_and_fx.rs:53-70`): upload authentic retail PS2
    // `data/pic/effect/playable0.tbn2` (`EFCTSetAlphaEnvironment` `0x0013d710`,
    // `_TextureInfomeation_Table[0]`) to `GUN_FX_TEXTURE_SLOT` so GunFire & GunSmoke render
    // with the real 8x8 muzzle-flash/smoke atlas instead of white fallback quads.
    let tex_loader =
        sh2_assets::TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let gun_fx_tex = tex_loader
        .load_texture_for_quality(GUN_FX_ATLAS_PATH, false, false)
        .expect("decode retail playable0.tbn2 GunFire/GunSmoke atlas");
    ctx.upload_billboard_fx_texture(
        GUN_FX_TEXTURE_SLOT,
        &gun_fx_tex.rgba,
        gun_fx_tex.width as u32,
        gun_fx_tex.height as u32,
    );
    let idx = drama_demo_catalog_position_by_id("sankaku1").expect("sankaku1 in catalog");
    let mut session = open_drama_demo_session(
        &ctx,
        idx,
        1280.0 / 720.0,
        CutsceneWidescreenMode::default(),
        CutsceneBorderMode::default(),
        WorldTextureQuality::OriginalPs2,
        false,
        sh2_core::AudioPackSource::Ps2Original,
        GameLanguage::English,
    )
    .expect("open sankaku1 session");

    // 1. Frame 434.6 (exact playtest report `113550` frame): Pyramid Head unarmed
    assert!(!demo_pyramid_head_has_great_knife(
        CS_APT_RPT_CLOSET_DEMO_NO
    ));
    session.player.seek_to_frame(434.6, false);
    skin_sankaku_session(&mut session, false);
    assert!(
        session.cached_james_chest_light.is_some(),
        "hhh_jms_pos bone 3 chest flashlight must resolve during sankaku1"
    );
    let ph_unarmed = render_sankaku_frame(&mut ctx, &session, None, 0.0, None, "ph_unarmed");
    skin_sankaku_session(&mut session, true);
    let ph_armed = render_sankaku_frame(&mut ctx, &session, None, 0.0, None, "ph_armed");
    let knife_diff = count_diff_pixels_gt(&ph_unarmed, &ph_armed, 4);
    assert!(
        knife_diff > 20,
        "Hiding Pyramid Head Great Knife (pose_index=3) must visibly change frame 434.6 (diff={knife_diff})"
    );
    save_preview_png_in_env_dir(
        "SH2_355_PROOF_DIR",
        "sh2_355_ph_unarmed.png",
        &ph_unarmed,
        1280,
        720,
    );

    // 2. Frame 1802.1 (exact playtest report `113656` frame, past 1695): Wardrobe (`b_doo_pos`) visible
    session.player.seek_to_frame(1802.1, false);
    assert!(
        session
            .player
            .actors
            .iter()
            .any(|a| a.actor_name.eq_ignore_ascii_case("b_doo_pos") && a.visible),
        "b_doo_pos must remain visible at frame 1802.1"
    );
    skin_sankaku_session(&mut session, false);
    let closet_vis = render_sankaku_frame(&mut ctx, &session, None, 0.0, None, "closet_vis");
    let closet_hidden = render_sankaku_frame(
        &mut ctx,
        &session,
        Some("b_doo_pos"),
        0.0,
        None,
        "closet_hid",
    );
    let closet_diff = count_diff_pixels_gt(&closet_vis, &closet_hidden, 4);
    assert!(
        closet_diff > 100,
        "Visible b_doo_pos wardrobe at frame 1802.1 must visibly differ from hidden (diff={closet_diff})"
    );
    save_preview_png_in_env_dir(
        "SH2_355_PROOF_DIR",
        "sh2_355_closet_visible.png",
        &closet_vis,
        1280,
        720,
    );

    // 3. Frame 1945.90 (just past shot #0 = 1945.84): Muzzle flash + gun light + flashlight
    let shot_frame = CLOSET_HANDGUN_SHOT_FRAMES[0] + 0.06;
    session.player.seek_to_frame(shot_frame, false);
    skin_sankaku_session(&mut session, false);
    let mut tracker = ClosetGunshotTracker::default();
    assert_eq!(tracker.advance(CS_APT_RPT_CLOSET_DEMO_NO, shot_frame), 1);
    let (muzzle_pos, muzzle_dir) = session
        .cached_handgun_muzzle_ray
        .expect("i_handgun_pos bone 0 muzzle ray must resolve");
    let mut gun_fx = GunFxSystem::default();
    let mut rng = FxRng::new(0x5348_3355);
    gun_fx.spawn_gunshot(
        muzzle_pos,
        muzzle_dir,
        GunFxWeaponKind::Handgun,
        false,
        true,
        &mut rng,
    );
    let mut spot_man = JmsSpotManager::new();
    spot_man.trigger_gun_light();
    spot_man.propagate_gun_light(); // clear 1-frame PS2 delay so `gun_light() == 0.75`
    let gun_light = spot_man.gun_light();
    assert!((gun_light - 0.75).abs() < 1e-4);

    let no_flash = render_sankaku_frame(&mut ctx, &session, None, 0.0, None, "no_flash");
    let with_flash = render_sankaku_frame(
        &mut ctx,
        &session,
        None,
        gun_light,
        Some(&gun_fx),
        "with_flash",
    );
    let flash_diff = count_diff_pixels_gt(&no_flash, &with_flash, 4);
    assert!(
        flash_diff > 100,
        "Shot #0 muzzle flash + gun light at frame {shot_frame} must visibly illuminate scene (diff={flash_diff})"
    );
    save_preview_png_in_env_dir(
        "SH2_355_PROOF_DIR",
        "sh2_355_muzzle_flash.png",
        &with_flash,
        1280,
        720,
    );
}

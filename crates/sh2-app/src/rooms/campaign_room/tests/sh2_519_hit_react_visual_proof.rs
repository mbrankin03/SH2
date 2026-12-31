//! Layer 4 30 fps motion proof generator for `SH2-519` (M4):
//! Renders retail `nse.mdl` receiving a **Handgun** hit (`seq = 1`, `sp = 60`, `1.0×` scale)
//! followed by a **Steel Pipe** heavy hit (`seq = 2`, `sp = 100.0`, `1.67×` scale),
//! dumping sequential PNG frames under `$SH2_PREVIEW_OUT/sh2_519_frames/` for `ffmpeg` GIF encoding.

use glam::Vec3;
use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into,
};
use sh2_assets::AssetPathResolver;
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::EnemyHitSnapshot;
use sh2_core::combat::attack_list::{ATK_HANDGUN, ATK_PIPE_SWING};
use sh2_core::config::WorldTextureQuality;
use sh2_core::presentation::HitReactSystem;
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig, SkeletalDrawItem};

use super::harness::{
    count_diff_pixels_gt, readback_ldr, save_preview_png_in_env_dir, setup_classic_ps2_fog,
};
use crate::assets::{load_character_asset, MapTierAssets};

#[test]
fn sh2_519_nurse_hit_reaction_spring_motion_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("chr/nse/nse.mdl").exists() {
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 480,
        height: 480,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    let map = sh2_assets::formats::map::MapFile {
        name: "hp01.map".to_string(),
        ..sh2_assets::formats::map::MapFile::default()
    };
    let map_assets = MapTierAssets::from_map(&ctx, map);
    let mut asset = load_character_asset(
        &ctx,
        "Enemy",
        &["data/chr/nse/nse.mdl"],
        &["data/chr/nse/nse.anm"],
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load nse asset");

    let eye = Vec3::new(-480.0, -680.0, 960.0);
    let target = Vec3::new(0.0, -560.0, 0.0);
    let view = glam::Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(46.0_f32.to_radians(), 50.0, 20_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    ctx.set_room_clear_color(true, Some([28, 32, 38, 255]));
    let mut light_pool = sh2_renderer::light::CharacterLightPool::new();
    let mut light = sh2_renderer::light::build_cutscene_light_uniforms(
        &mut light_pool,
        &sh2_renderer::light::CutsceneLightInput {
            draw_env: sh2_core::lighting::lookup_draw_env("hp", 1),
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 2.8,
            is_dark_room: false,
            cam_eye: eye,
            actor_pos: target,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );
    let dir = (target - eye).normalize_or_zero();
    light.position = [eye.x, eye.y, eye.z, 1.0];
    light.direction_inner = [dir.x, dir.y, dir.z, 0.80];
    light.color_outer = [1.0, 0.96, 0.90, 0.50];
    ctx.update_spotlight(&light);
    setup_classic_ps2_fog(&ctx, 1);

    let frame0 = &asset.anm.frames[0];
    interpolate_frames_into(frame0, frame0, 0.0, &mut asset.frame_scratch_a);
    evaluate_pose_into(
        &asset.model.parents,
        &asset.bind_locals,
        &asset.frame_scratch_a,
        &mut asset.pose_scratch,
    );
    let base_pose = asset.pose_scratch.clone();

    let mut sys = HitReactSystem::new();
    let mut snap: Option<EnemyHitSnapshot> = None;
    let mut first_rgba = Vec::new();
    let mut max_diff = 0usize;
    let mut hg_peak = (0usize, Vec::new());
    let mut pipe_peak = (0usize, Vec::new());

    // 84 ticks @ 60 Hz, capturing every 2nd tick -> 42 frames @ 30 fps (1.4 s loop):
    // - frame 0..=2: idle baseline
    // - tick 6: Handgun frontal hit (`seq=1`, `sp=60`, `1.0×`)
    // - tick 42: Steel Pipe frontal hit (`seq=2`, `sp=100`, `1.67×`, apples-to-apples axis)
    let mut hg_head_disp = 0.0f32;
    let mut pipe_head_disp = 0.0f32;
    for tick in 0..84u32 {
        if tick == 6 {
            snap = Some(EnemyHitSnapshot {
                seq: 1,
                attack_id: ATK_HANDGUN.id,
                dir_xz: [0.0, -1.0],
            });
        } else if tick == 42 {
            snap = Some(EnemyHitSnapshot {
                seq: 2,
                attack_id: ATK_PIPE_SWING.id,
                dir_xz: [0.0, -1.0],
            });
        }
        let mut pose = base_pose.clone();
        sys.apply_if_eligible(
            true,
            1,
            EnemySpecies::Nurse,
            false,
            false,
            snap,
            0.0,
            1.0 / 60.0,
            &asset.model.parents,
            &mut pose,
        );
        let head_disp = Vec3::new(
            pose[14][0][3] - base_pose[14][0][3],
            pose[14][1][3] - base_pose[14][1][3],
            pose[14][2][3] - base_pose[14][2][3],
        )
        .length();
        if (6..42).contains(&tick) {
            hg_head_disp = hg_head_disp.max(head_disp);
        } else if tick >= 42 {
            pipe_head_disp = pipe_head_disp.max(head_disp);
        }
        if tick % 2 == 0 {
            let mut skins = Vec::new();
            compute_skin_matrices_with_inv_into(
                &pose,
                &asset.model.inv_initial_matrices,
                &mut skins,
            );
            let maps = [MapDrawItem::new(
                map_assets.gpu_map.as_ref(),
                Some(map_assets.texture_bind_groups.as_slice()),
            )];
            let actors: [SkeletalDrawItem<'_>; 1] = [(
                &asset.gpu_mesh,
                skins.as_slice(),
                Some(asset.texture_bind_groups.as_slice()),
            )];
            ctx.render_scene_multi_map(&maps, &actors);
            let rgba = readback_ldr(&ctx, "hit_react");
            let out_idx = tick / 2;
            if out_idx == 0 {
                first_rgba = rgba.clone();
                save_preview_png_in_env_dir(
                    "SH2_PREVIEW_OUT",
                    "sh2_519_idle.png",
                    &rgba,
                    ctx.config.width,
                    ctx.config.height,
                );
            } else {
                let d = count_diff_pixels_gt(&first_rgba, &rgba, 8);
                max_diff = max_diff.max(d);
                if (3..21).contains(&out_idx) && d > hg_peak.0 {
                    hg_peak = (d, rgba.clone());
                } else if out_idx >= 21 && d > pipe_peak.0 {
                    pipe_peak = (d, rgba.clone());
                }
            }
            save_preview_png_in_env_dir(
                "SH2_PREVIEW_OUT",
                &format!("sh2_519_frame_{out_idx:03}.png"),
                &rgba,
                ctx.config.width,
                ctx.config.height,
            );
        }
    }
    eprintln!(
        "[SH2-519] hg_head_disp={hg_head_disp:.1}mm pipe_head_disp={pipe_head_disp:.1}mm hg_px={} pipe_px={}",
        hg_peak.0, pipe_peak.0
    );
    if !hg_peak.1.is_empty() {
        save_preview_png_in_env_dir(
            "SH2_PREVIEW_OUT",
            "sh2_519_handgun_peak.png",
            &hg_peak.1,
            ctx.config.width,
            ctx.config.height,
        );
    }
    if !pipe_peak.1.is_empty() {
        save_preview_png_in_env_dir(
            "SH2_PREVIEW_OUT",
            "sh2_519_pipe_peak.png",
            &pipe_peak.1,
            ctx.config.width,
            ctx.config.height,
        );
    }

    assert!(
        max_diff > 200,
        "hit-reaction spring sequence must visibly recoil Nurse upper torso (max_diff={max_diff})"
    );
    assert!(
        pipe_head_disp > hg_head_disp,
        "steel pipe head recoil ({pipe_head_disp:.2}mm) must exceed handgun ({hg_head_disp:.2}mm)"
    );
    assert!(
        pipe_peak.0 > hg_peak.0,
        "steel pipe peak diff ({}) must exceed handgun peak diff ({})",
        pipe_peak.0,
        hg_peak.0
    );
}

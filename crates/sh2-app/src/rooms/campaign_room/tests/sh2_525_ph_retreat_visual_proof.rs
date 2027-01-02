//! Layer 4 offscreen motion proof for `SH2-525`:
//! Renders a 30 fps looping GIF (`sh2_525_ph_retreat.gif`) and 4 keyframe PNGs
//! (`sh2_525_{top_landing,upper_stairs,mid_landing,bottom_submerge}.png`) of Pyramid Head
//! (`chr/red/red.mdl` + `red.anm`) executing his live `AiSubsystem` siren retreat
//! (`RedState::Leave` `sub_state 5..=9`, `sh2pc 0x004c0a70` + `0x004a9680`) down unmodified
//! retail `ap88.map` / `ap88.cld` Blue Creek stairs without snagging on the handrail.

use std::process::Command;

use glam::Vec3;
use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into,
};
use sh2_assets::formats::cld::parse_cld;
use sh2_assets::formats::map::parse_map;
use sh2_assets::AssetPathResolver;
use sh2_core::ai::creatures::anim::PyramidHeadAnimClips;
use sh2_core::ai::creatures::pyramid_head::RedState;
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::sensory::DifficultyLevel;
use sh2_core::ai::{ActiveEnemy, AiSubsystem};
use sh2_core::collision::CollisionWorld;
use sh2_core::config::WorldTextureQuality;
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig, SkeletalDrawItem};

use super::harness::{
    count_diff_pixels_gt, readback_ldr, save_preview_png_in_env_dir, setup_classic_ps2_fog,
};
use crate::assets::{load_character_asset, MapTierAssets};

#[test]
fn sh2_525_retail_ap88_ph_retreat_motion_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ap/ap88.map").exists()
        || (!resolver.data_dir.join("data/chr/red/red.mdl").exists()
            && !resolver.data_dir.join("chr/red/red.mdl").exists())
    {
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 480,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    let map = parse_map(
        &std::fs::read(resolver.data_dir.join("bg/ap/ap88.map")).expect("read ap88.map"),
        "ap88.map",
    )
    .expect("parse ap88.map");
    let cld =
        parse_cld(&std::fs::read(resolver.data_dir.join("bg/ap/ap88.cld")).expect("read ap88.cld"))
            .expect("parse ap88.cld");
    let world = CollisionWorld::from_cld(&cld);
    let map_assets = MapTierAssets::from_map(&ctx, map);

    let mut asset = load_character_asset(
        &ctx,
        "PyramidHead",
        &["data/chr/red/red.mdl"],
        &["data/chr/red/red.anm"],
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load red asset");

    let mut ai = AiSubsystem::default();
    ai.difficulty = DifficultyLevel::Normal;
    // Start PH at the upper landing approaching the handrail (`sub_state 5` -> `6..=9`).
    ai.spawn_enemy(
        EnemySpecies::PyramidHead,
        1,
        Vec3::new(98_850.0, -1705.0, -99_350.0),
        0.0,
    );
    if let ActiveEnemy::PyramidHead(ref mut ph) = ai.enemies[0].controller {
        ph.state = RedState::Leave;
        ph.sub_state = 5;
        ph.battle_end_started = true;
    }

    let safe_player = Vec3::new(99_500.0, -1705.0, -101_000.0);
    let dt = 1.0 / 60.0;
    let walk = PyramidHeadAnimClips::WALK;
    let walk_span = (walk.end_frame - walk.start_frame).max(1) as f32;
    let mut anim_frame = walk.start_frame as f32;
    let mut skins = Vec::new();
    let mut light_pool = sh2_renderer::light::CharacterLightPool::new();
    ctx.set_room_clear_color(true, Some([24, 28, 34, 255]));
    setup_classic_ps2_fog(&ctx, 88);

    let out_dir = std::env::var_os("SH2_PREVIEW_OUT").map(std::path::PathBuf::from);
    let frames_dir = out_dir.as_ref().map(|d| d.join("_sh2_525_frames"));
    if let Some(ref fd) = frames_dir {
        let _ = std::fs::remove_dir_all(fd);
        std::fs::create_dir_all(fd).expect("create frames dir");
    }

    let mut saved_top = false;
    let mut saved_upper = false;
    let mut saved_mid = false;
    let mut saved_bottom = false;
    let mut first_rgba = Vec::new();
    let mut last_rgba = Vec::new();
    let mut frame_idx = 0usize;
    let mut completed = false;
    let mut y_samples: Vec<(u8, Vec3)> = Vec::new();

    for tick in 0..1800usize {
        ai.update_filtered_with_collision(
            safe_player,
            0.0,
            true,
            false,
            false,
            None,
            Some(&world),
            dt,
        );
        let ev = ai.consume_boss_events();
        let pos = ai.enemies[0].position();
        let yaw = ai.enemies[0].yaw();
        let (sub_state, speed_q12) = match &ai.enemies[0].controller {
            ActiveEnemy::PyramidHead(ph) => (ph.sub_state, ph.anim_speed_q12),
            _ => unreachable!(),
        };
        anim_frame = walk.start_frame as f32
            + ((anim_frame - walk.start_frame as f32) + walk.fps * (speed_q12 / 4096.0) * dt)
                % walk_span;

        // Capture every 15 ticks (~4x sped-up 30 fps GIF of the 23s retreat -> ~100 frames)
        // plus keyframe transitions.
        let want_top = !saved_top && sub_state == 5;
        let want_upper = !saved_upper && sub_state == 6 && pos.y > -1350.0;
        let want_mid = !saved_mid && sub_state == 7 && (-900.0..=-800.0).contains(&pos.y);
        let want_bottom = !saved_bottom && sub_state == 9 && pos.y > 150.0;
        let capture_gif = tick % 15 == 0;

        if capture_gif
            || want_top
            || want_upper
            || want_mid
            || want_bottom
            || ev.ph_battle_end_complete
        {
            let f0 = (anim_frame.floor() as usize).min(asset.anm.frames.len() - 1);
            let f1 = if f0 >= walk.end_frame as usize {
                walk.start_frame as usize
            } else {
                (f0 + 1).min(asset.anm.frames.len() - 1)
            };
            interpolate_frames_into(
                &asset.anm.frames[f0],
                &asset.anm.frames[f1],
                anim_frame.fract(),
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
                &mut skins,
            );
            let (sy, cy) = yaw.sin_cos();
            let world_mat = [
                [cy, 0.0, sy, pos.x],
                [0.0, 1.0, 0.0, pos.y],
                [-sy, 0.0, cy, pos.z],
                [0.0, 0.0, 0.0, 1.0],
            ];
            for m in &mut skins {
                let orig = *m;
                for r in 0..4 {
                    for c in 0..4 {
                        m[r][c] = world_mat[r][0] * orig[0][c]
                            + world_mat[r][1] * orig[1][c]
                            + world_mat[r][2] * orig[2][c]
                            + world_mat[r][3] * orig[3][c];
                    }
                }
            }

            // Elevated stairwell overview camera tracking PH down both flights (switches to
            // mid-landing vantage on `sub_state >= 8` so the upper floor never occludes the lower
            // flight or flooded stairwell submerge).
            let cam_eye = if sub_state >= 8 {
                Vec3::new(101_000.0, -1_350.0, -99_750.0)
            } else {
                Vec3::new(98_600.0, -2_550.0, -100_100.0)
            };
            let cam_target = pos + Vec3::new(0.0, -850.0, 0.0);
            let view = glam::Mat4::look_at_rh(cam_eye, cam_target, Vec3::NEG_Y);
            let (proj, inv_proj) =
                ctx.perspective_projection(55.0_f32.to_radians(), 50.0, 20_000.0);
            ctx.update_camera(proj * view, inv_proj, cam_eye);
            let mut light = sh2_renderer::light::build_cutscene_light_uniforms(
                &mut light_pool,
                &sh2_renderer::light::CutsceneLightInput {
                    draw_env: sh2_core::lighting::lookup_draw_env("ap", 88),
                    demo_lights: &[],
                    ambient_tint: [1.0, 1.0, 1.0, 1.0],
                    base_amb_scale: 4.0,
                    is_dark_room: false,
                    cam_eye,
                    actor_pos: pos,
                    flashlight_suppressed: false,
                    dark_trim: 0.0,
                },
            );
            let dir = (cam_target - cam_eye).normalize_or_zero();
            light.position = [cam_eye.x, cam_eye.y, cam_eye.z, 1.0];
            light.direction_inner = [dir.x, dir.y, dir.z, 0.78];
            light.color_outer = [1.0, 0.96, 0.90, 0.45];
            ctx.update_spotlight(&light);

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
            let rgba = readback_ldr(&ctx, &format!("ph{frame_idx:03}"));

            if let Some(ref fd) = frames_dir {
                let path = fd.join(format!("frame_{frame_idx:03}.png"));
                let img =
                    image::RgbaImage::from_raw(ctx.config.width, ctx.config.height, rgba.clone())
                        .expect("rgba image");
                img.save(&path).expect("save frame png");
            }
            if frame_idx == 0 {
                first_rgba = rgba.clone();
            }
            if want_top {
                save_preview_png_in_env_dir(
                    "SH2_PREVIEW_OUT",
                    "sh2_525_top_landing.png",
                    &rgba,
                    ctx.config.width,
                    ctx.config.height,
                );
                y_samples.push((sub_state, pos));
                saved_top = true;
            }
            if want_upper {
                save_preview_png_in_env_dir(
                    "SH2_PREVIEW_OUT",
                    "sh2_525_upper_stairs.png",
                    &rgba,
                    ctx.config.width,
                    ctx.config.height,
                );
                y_samples.push((sub_state, pos));
                saved_upper = true;
            }
            if want_mid {
                save_preview_png_in_env_dir(
                    "SH2_PREVIEW_OUT",
                    "sh2_525_mid_landing.png",
                    &rgba,
                    ctx.config.width,
                    ctx.config.height,
                );
                y_samples.push((sub_state, pos));
                saved_mid = true;
            }
            if want_bottom {
                save_preview_png_in_env_dir(
                    "SH2_PREVIEW_OUT",
                    "sh2_525_bottom_submerge.png",
                    &rgba,
                    ctx.config.width,
                    ctx.config.height,
                );
                y_samples.push((sub_state, pos));
                saved_bottom = true;
            }
            last_rgba = rgba;
            frame_idx += 1;
        }

        if ev.ph_battle_end_complete {
            completed = true;
            break;
        }
    }

    if let (Some(ref dir), Some(ref fd)) = (&out_dir, &frames_dir) {
        let gif_path = dir.join("sh2_525_ph_retreat.gif");
        let status = Command::new("ffmpeg")
            .args([
                "-y",
                "-framerate",
                "30",
                "-i",
                fd.join("frame_%03d.png").to_str().unwrap(),
                "-vf",
                "fps=30,scale=640:-1:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse",
                "-loop",
                "0",
                gif_path.to_str().unwrap(),
            ])
            .status();
        if let Ok(s) = status {
            assert!(s.success(), "ffmpeg failed encoding sh2_525_ph_retreat.gif");
        }
        let _ = std::fs::remove_dir_all(fd);
    }

    eprintln!("[SH2-525] completed={completed} frames={frame_idx} keyframes={y_samples:?}");
    assert!(completed, "Pyramid Head must complete ap88 stair descent");
    assert!(saved_top && saved_upper && saved_mid && saved_bottom);
    assert!(
        count_diff_pixels_gt(&first_rgba, &last_rgba, 8) > 500,
        "Pyramid Head must visibly descend ap88 stairwell across rendered frames"
    );
}

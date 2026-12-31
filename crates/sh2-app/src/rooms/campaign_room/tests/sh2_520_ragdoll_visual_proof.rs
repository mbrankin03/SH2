//! Layer 4 offscreen motion proof for `SH2-520` (M5):
//! Renders a 30 fps looping GIF (`sh2_520_ragdoll.gif`) and keyframe PNGs
//! (`sh2_520_{initial,midfall,settled}.png`) of a dead `scu.mdl` (`DEAD` frame `367`, swapped
//! roots `b00`/`b01`) settling over unmodified retail `ap88.map` / `ap88.cld` Blue Creek stairs
//! with zero torso/leg detachment (`SH2_PREVIEW_OUT`).

use std::process::Command;

use glam::Vec3;
use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into,
};
use sh2_assets::formats::cld::parse_cld;
use sh2_assets::formats::map::parse_map;
use sh2_assets::AssetPathResolver;
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::collision::CollisionWorld;
use sh2_core::config::WorldTextureQuality;
use sh2_core::presentation::{RagdollSystem, StaticMapContactBvh, RAGDOLL_FIXED_DT_SECS};
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig, SkeletalDrawItem};

use super::harness::{
    count_diff_pixels_gt, readback_ldr, save_preview_png_in_env_dir, setup_classic_ps2_fog,
};
use crate::assets::{load_character_asset, MapTierAssets};

#[test]
fn sh2_520_retail_stairwell_ragdoll_motion_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ap/ap88.map").exists()
        || !resolver.data_dir.join("data/chr/scu/scu.mdl").exists()
            && !resolver.data_dir.join("chr/scu/scu.mdl").exists()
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
    let bvh = StaticMapContactBvh::from_map(&map);
    let map_assets = MapTierAssets::from_map(&ctx, map);

    let mut asset = load_character_asset(
        &ctx,
        "Enemy",
        &["data/chr/scu/scu.mdl"],
        &["data/chr/scu/scu.anm"],
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load scu asset");
    let dead_frame = 367;
    let f = &asset.anm.frames[dead_frame];
    interpolate_frames_into(f, f, 0.0, &mut asset.frame_scratch_a);
    evaluate_pose_into(
        &asset.model.parents,
        &asset.bind_locals,
        &asset.frame_scratch_a,
        &mut asset.pose_scratch,
    );
    let base_pose = asset.pose_scratch.clone();

    // Start corpse just above the ap88 stairwell slope so gravity & stair treads drive settling.
    let actor_pos = Vec3::new(99_900.0, -1_400.0, -99_070.0);
    let actor_yaw = std::f32::consts::FRAC_PI_2;
    let cam_target = Vec3::new(99_900.0, -1_360.0, -99_070.0);
    let cam_origin = cam_target + Vec3::new(0.0, -140.0, 0.0);
    let candidates = [
        Vec3::new(99_950.0, -1_720.0, -100_350.0),
        cam_target + Vec3::new(0.0, -520.0, -900.0),
        cam_target + Vec3::new(0.0, -520.0, 900.0),
        cam_target + Vec3::new(-900.0, -520.0, 0.0),
        cam_target + Vec3::new(900.0, -520.0, 0.0),
    ];
    let cam_eye = candidates
        .into_iter()
        .max_by(|&a, &b| {
            let da = bvh
                .raycast_segment(cam_origin, a, None)
                .map_or(cam_origin.distance(a), |h| h.distance - 120.0);
            let db = bvh
                .raycast_segment(cam_origin, b, None)
                .map_or(cam_origin.distance(b), |h| h.distance - 120.0);
            da.total_cmp(&db)
        })
        .unwrap_or(candidates[0]);
    let clamped_eye = match bvh.raycast_segment(cam_origin, cam_eye, None) {
        Some(h) if h.distance > 180.0 => {
            cam_origin + (cam_eye - cam_origin).normalize() * (h.distance - 120.0)
        }
        _ => cam_eye,
    };

    let view = glam::Mat4::look_at_rh(clamped_eye, cam_target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(50.0_f32.to_radians(), 50.0, 20_000.0);
    ctx.update_camera(proj * view, inv_proj, clamped_eye);
    ctx.set_room_clear_color(true, Some([24, 28, 34, 255]));
    let mut light_pool = sh2_renderer::light::CharacterLightPool::new();
    let mut light = sh2_renderer::light::build_cutscene_light_uniforms(
        &mut light_pool,
        &sh2_renderer::light::CutsceneLightInput {
            draw_env: sh2_core::lighting::lookup_draw_env("hp", 1),
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 3.6,
            is_dark_room: false,
            cam_eye: clamped_eye,
            actor_pos,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );
    let dir = (cam_target - clamped_eye).normalize_or_zero();
    light.position = [clamped_eye.x, clamped_eye.y, clamped_eye.z, 1.0];
    light.direction_inner = [dir.x, dir.y, dir.z, 0.78];
    light.color_outer = [1.0, 0.96, 0.90, 0.50];
    ctx.update_spotlight(&light);
    setup_classic_ps2_fog(&ctx, 88);

    let (sy, cy) = actor_yaw.sin_cos();
    let world_mat = [
        [cy, 0.0, sy, actor_pos.x],
        [0.0, 1.0, 0.0, actor_pos.y],
        [-sy, 0.0, cy, actor_pos.z],
        [0.0, 0.0, 0.0, 1.0],
    ];

    let mut sys = RagdollSystem::new();
    let mut pose = base_pose.clone();
    let mut skins = Vec::new();
    let mut out_dir = std::env::var_os("SH2_PREVIEW_OUT").map(std::path::PathBuf::from);
    let frames_dir = out_dir.as_ref().map(|d| d.join("_sh2_520_frames"));
    if let Some(ref fd) = frames_dir {
        let _ = std::fs::remove_dir_all(fd);
        std::fs::create_dir_all(fd).expect("create frames dir");
    }

    let mut initial_rgba = Vec::new();
    let mut settled_rgba = Vec::new();
    let total_ticks = 120usize; // 2.0 s @ 60 Hz, captured every 2 ticks -> 60 frames @ 30 fps
    let mut frame_idx = 0usize;
    for tick in 0..total_ticks {
        pose.clone_from(&base_pose);
        assert!(sys.apply_if_eligible(
            true,
            false,
            false,
            1,
            EnemySpecies::LyingFigure,
            true,
            false,
            true,
            &world,
            Some(&bvh),
            None,
            &asset.model.parents,
            world_mat,
            actor_pos,
            actor_yaw,
            RAGDOLL_FIXED_DT_SECS,
            &mut pose,
        ));
        if tick % 2 != 0 && tick != total_ticks - 1 {
            continue;
        }
        compute_skin_matrices_with_inv_into(&pose, &asset.model.inv_initial_matrices, &mut skins);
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
        let rgba = readback_ldr(&ctx, &format!("f{frame_idx:03}"));
        if let Some(ref fd) = frames_dir {
            let path = fd.join(format!("frame_{frame_idx:03}.png"));
            let img = image::RgbaImage::from_raw(ctx.config.width, ctx.config.height, rgba.clone())
                .expect("rgba image");
            img.save(&path).expect("save frame png");
        }
        if tick == 0 {
            save_preview_png_in_env_dir(
                "SH2_PREVIEW_OUT",
                "sh2_520_initial.png",
                &rgba,
                ctx.config.width,
                ctx.config.height,
            );
            initial_rgba = rgba;
        } else if tick == 12 {
            save_preview_png_in_env_dir(
                "SH2_PREVIEW_OUT",
                "sh2_520_midfall.png",
                &rgba,
                ctx.config.width,
                ctx.config.height,
            );
        } else if tick == total_ticks - 1 {
            save_preview_png_in_env_dir(
                "SH2_PREVIEW_OUT",
                "sh2_520_settled.png",
                &rgba,
                ctx.config.width,
                ctx.config.height,
            );
            settled_rgba = rgba;
        }
        frame_idx += 1;
    }

    if let (Some(ref dir), Some(ref fd)) = (&mut out_dir, &frames_dir) {
        let gif_path = dir.join("sh2_520_ragdoll.gif");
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
            assert!(s.success(), "ffmpeg failed encoding sh2_520_ragdoll.gif");
        }
        let _ = std::fs::remove_dir_all(fd);
    }

    let inst = sys.get(1).expect("ragdoll instance");
    eprintln!(
        "[SH2-520] ap88_scu eye={clamped_eye:?} state={:?} elapsed={:.2}s max_weld_err={:.5}mm",
        inst.state, inst.elapsed_secs, inst.max_weld_error_mm
    );
    assert!(inst.max_weld_error_mm < 1e-3);
    assert!(
        count_diff_pixels_gt(&initial_rgba, &settled_rgba, 8) > 200,
        "scu ragdoll must visibly drop & settle on retail ap88 stairs"
    );
}

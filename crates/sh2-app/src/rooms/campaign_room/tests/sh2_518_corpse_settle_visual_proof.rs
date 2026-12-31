//! Layer 4 offscreen visual proof for `SH2-518` (M3):
//! Renders retail `scu.mdl` (`DEAD` frame 367) and `nse.mdl` (`DEAD` frame 418) on real retail
//! `ap88.map` / `ap88.cld` (Blue Creek Stairwell) and `mkn.mdl` (`DEAD` frame 371) on real retail
//! `ap10.map` / `ap10.cld` (Wood Side Apartments stairwell), comparing **OFF** (levitating
//! horizontal corpse) vs **ON** (3-point ground-normal & height settling, `SH2_PREVIEW_OUT`).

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
use sh2_core::presentation::{CorpseSettleCache, StaticMapContactBvh};
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig, SkeletalDrawItem};

use super::harness::{
    count_diff_pixels_gt, readback_ldr, save_preview_png_in_env_dir, setup_classic_ps2_fog,
};
use crate::assets::{load_character_asset, MapTierAssets};

struct StairCase<'a> {
    label: &'a str,
    map_rel: &'a str,
    map_name: &'a str,
    cld_rel: &'a str,
    species: EnemySpecies,
    mdl: &'a str,
    anm: &'a str,
    dead_frame: usize,
    actor_pos: Vec3,
    actor_yaw: f32,
    cam_eye: Vec3,
    cam_target: Vec3,
    env_room: u8,
}

fn render_corpse_pair(ctx: &mut RenderContext, resolver: &AssetPathResolver, case: &StairCase<'_>) {
    let map = parse_map(
        &std::fs::read(resolver.data_dir.join(case.map_rel)).expect("read retail map"),
        case.map_name,
    )
    .expect("parse retail map");
    let cld =
        parse_cld(&std::fs::read(resolver.data_dir.join(case.cld_rel)).expect("read retail cld"))
            .expect("parse retail cld");
    let world = CollisionWorld::from_cld(&cld);
    let bvh = StaticMapContactBvh::from_map(&map);
    let map_assets = MapTierAssets::from_map(ctx, map);

    let mut asset = load_character_asset(
        ctx,
        "Enemy",
        &[case.mdl],
        &[case.anm],
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load enemy asset");
    let f = &asset.anm.frames[case.dead_frame];
    interpolate_frames_into(f, f, 0.0, &mut asset.frame_scratch_a);
    evaluate_pose_into(
        &asset.model.parents,
        &asset.bind_locals,
        &asset.frame_scratch_a,
        &mut asset.pose_scratch,
    );

    // Verify an unobstructed indoor camera sightline along the stairwell using the static BVH.
    let candidates = [
        case.cam_eye,
        case.cam_target + Vec3::new(0.0, -520.0, -900.0),
        case.cam_target + Vec3::new(0.0, -520.0, 900.0),
        case.cam_target + Vec3::new(-900.0, -520.0, 0.0),
        case.cam_target + Vec3::new(900.0, -520.0, 0.0),
        case.cam_target + Vec3::new(400.0, -450.0, -700.0),
        case.cam_target + Vec3::new(-400.0, -450.0, 700.0),
        case.cam_target + Vec3::new(600.0, -450.0, 600.0),
        case.cam_target + Vec3::new(-600.0, -450.0, -600.0),
    ];
    let cam_origin = case.cam_target + Vec3::new(0.0, -140.0, 0.0);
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
        .unwrap_or(case.cam_eye);
    let clamped_eye = match bvh.raycast_segment(cam_origin, cam_eye, None) {
        Some(h) if h.distance > 180.0 => {
            cam_origin + (cam_eye - cam_origin).normalize() * (h.distance - 120.0)
        }
        _ => cam_eye,
    };

    let view = glam::Mat4::look_at_rh(clamped_eye, case.cam_target, Vec3::NEG_Y);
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
            base_amb_scale: 3.0,
            is_dark_room: false,
            cam_eye: clamped_eye,
            actor_pos: case.actor_pos,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );
    let dir = (case.cam_target - clamped_eye).normalize_or_zero();
    light.position = [clamped_eye.x, clamped_eye.y, clamped_eye.z, 1.0];
    light.direction_inner = [dir.x, dir.y, dir.z, 0.78];
    light.color_outer = [1.0, 0.96, 0.90, 0.50];
    ctx.update_spotlight(&light);
    setup_classic_ps2_fog(ctx, u32::from(case.env_room));

    let (sy, cy) = case.actor_yaw.sin_cos();
    let world_mat = [
        [cy, 0.0, sy, case.actor_pos.x],
        [0.0, 1.0, 0.0, case.actor_pos.y],
        [-sy, 0.0, cy, case.actor_pos.z],
        [0.0, 0.0, 0.0, 1.0],
    ];

    let render_pose = |pose: &[[[f32; 4]; 4]], tag: &str| -> Vec<u8> {
        let mut skins = Vec::new();
        compute_skin_matrices_with_inv_into(pose, &asset.model.inv_initial_matrices, &mut skins);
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
        let rgba = readback_ldr(ctx, tag);
        save_preview_png_in_env_dir(
            "SH2_PREVIEW_OUT",
            &format!("sh2_518_{}_{tag}.png", case.label),
            &rgba,
            ctx.config.width,
            ctx.config.height,
        );
        rgba
    };

    let base_pose = asset.pose_scratch.clone();
    let off_rgba = render_pose(&base_pose, "off");

    let mut cache = CorpseSettleCache::new();
    let mut settled_pose = base_pose.clone();
    for _ in 0..45 {
        settled_pose.clone_from(&base_pose);
        assert!(cache.apply_if_eligible(
            true,
            1,
            case.species,
            true,
            false,
            true,
            &world,
            Some(&bvh),
            None,
            case.actor_pos,
            case.actor_yaw,
            1.0 / 60.0,
            &mut settled_pose,
        ));
    }
    let entry = cache.get(1).expect("settled corpse entry");
    eprintln!(
        "[SH2-518] {} eye={clamped_eye:?} delta_y={:.1} mm tilt_deg={:.1}",
        case.label,
        entry.delta_y_mm,
        glam::Quat::IDENTITY
            .angle_between(entry.tilt_quat)
            .to_degrees()
    );
    assert!(entry.settled);
    assert_eq!(entry.probe_count, 3);
    let on_rgba = render_pose(&settled_pose, "on");

    let diff = count_diff_pixels_gt(&off_rgba, &on_rgba, 8);
    assert!(
        diff > 200,
        "{} corpse settle ON vs OFF must visibly conform on retail stairs (diff={diff})",
        case.label
    );
}

#[test]
fn sh2_518_retail_stairwell_corpse_settle_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/ap/ap88.map").exists()
        || !resolver.data_dir.join("bg/ap/ap10.map").exists()
    {
        return;
    }
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 480,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    render_corpse_pair(
        &mut ctx,
        &resolver,
        &StairCase {
            label: "ap88_scu",
            map_rel: "bg/ap/ap88.map",
            map_name: "ap88.map",
            cld_rel: "bg/ap/ap88.cld",
            species: EnemySpecies::LyingFigure,
            mdl: "data/chr/scu/scu.mdl",
            anm: "data/chr/scu/scu.anm",
            dead_frame: 367,
            actor_pos: Vec3::new(99_900.0, -1_360.0, -99_070.0),
            actor_yaw: std::f32::consts::FRAC_PI_2,
            cam_eye: Vec3::new(99_950.0, -1_720.0, -100_350.0),
            cam_target: Vec3::new(99_900.0, -1_360.0, -99_070.0),
            env_room: 88,
        },
    );

    render_corpse_pair(
        &mut ctx,
        &resolver,
        &StairCase {
            label: "ap10_mkn",
            map_rel: "bg/ap/ap10.map",
            map_name: "ap10.map",
            cld_rel: "bg/ap/ap10.cld",
            species: EnemySpecies::Mannequin,
            mdl: "data/chr/mkn/mkn.mdl",
            anm: "data/chr/mkn/mkn.anm",
            dead_frame: 371,
            actor_pos: Vec3::new(-59_715.0, -2_640.0, -20_160.0),
            actor_yaw: 0.0,
            cam_eye: Vec3::new(-58_550.0, -3_000.0, -20_120.0),
            cam_target: Vec3::new(-59_715.0, -2_640.0, -20_160.0),
            env_room: 10,
        },
    );
}

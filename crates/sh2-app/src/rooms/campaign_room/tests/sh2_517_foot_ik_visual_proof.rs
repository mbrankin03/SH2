//! Layer 4 offscreen visual proof for `SH2-517` (M2):
//! Renders retail `nse.mdl` (3-bone leg) and `mkn.mdl` (5-bone leg, swapped root polarity)
//! standing on a 160 mm stair step (left foot raised `-100 mm`, right foot lowered `+60 mm` in
//! SH2 `+Y`-down coordinates) with `FootIkSolver` **OFF** vs **ON** (`SH2_PREVIEW_OUT`).

use glam::Vec3;
use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into,
};
use sh2_assets::formats::cld::FloorTriangle;
use sh2_assets::formats::map::{BatchGroup, MapBatch, MapFile, MapMaterial};
use sh2_assets::AssetPathResolver;
use sh2_core::collision::CollisionWorld;
use sh2_core::config::WorldTextureQuality;
use sh2_core::{FootIkRigSpec, FootIkSolver};
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig, SkeletalDrawItem};

use super::harness::{
    count_diff_pixels_gt, readback_ldr, save_preview_png_in_env_dir, setup_classic_ps2_fog,
};
use crate::assets::{load_character_asset, MapTierAssets};

fn stair_step_world_and_map() -> (CollisionWorld, MapFile) {
    let mut world = CollisionWorld::default();
    let tris = [
        [
            [-600.0, -100.0, -500.0],
            [0.0, -100.0, -500.0],
            [0.0, -100.0, 500.0],
        ],
        [
            [-600.0, -100.0, -500.0],
            [0.0, -100.0, 500.0],
            [-600.0, -100.0, 500.0],
        ],
        [
            [0.0, 60.0, -500.0],
            [600.0, 60.0, -500.0],
            [600.0, 60.0, 500.0],
        ],
        [
            [0.0, 60.0, -500.0],
            [600.0, 60.0, 500.0],
            [0.0, 60.0, 500.0],
        ],
    ];
    for t in tris {
        world.floors.push(FloorTriangle::new(t, 0));
    }

    let mut map = MapFile {
        name: "ap01.map".to_string(),
        ..MapFile::default()
    };
    map.materials.push(MapMaterial {
        mode: 0,
        texture_id: 0,
        color: 0xff80_8080,
        overlay: 0,
        specularity: 0.0,
    });
    // Raised left step (`y = -100`), lower right step (`y = 60`), vertical riser (`x = 0`).
    map.batches.push(MapBatch {
        group: BatchGroup::Opaque,
        material_index: 0,
        geo_id: 0,
        bounds_min: [-600.0, -100.0, -500.0],
        bounds_max: [600.0, 60.0, 500.0],
        positions: vec![
            [-600.0, -100.0, -500.0],
            [0.0, -100.0, -500.0],
            [0.0, -100.0, 500.0],
            [-600.0, -100.0, 500.0],
            [0.0, 60.0, -500.0],
            [600.0, 60.0, -500.0],
            [600.0, 60.0, 500.0],
            [0.0, 60.0, 500.0],
        ],
        uvs: vec![[0.0, 0.0]; 8],
        colors: vec![
            [110, 120, 130, 255],
            [110, 120, 130, 255],
            [110, 120, 130, 255],
            [110, 120, 130, 255],
            [70, 75, 85, 255],
            [70, 75, 85, 255],
            [70, 75, 85, 255],
            [70, 75, 85, 255],
        ],
        normals: vec![[0.0, -1.0, 0.0]; 8],
        indices: vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7, 1, 4, 7, 1, 7, 2],
    });
    (world, map)
}

fn render_species_pair(
    ctx: &mut RenderContext,
    map_assets: &MapTierAssets,
    world: &CollisionWorld,
    label: &str,
    mdl: &str,
    anm: &str,
    rig: FootIkRigSpec,
) {
    let mut asset = load_character_asset(
        ctx,
        "Enemy",
        &[mdl],
        &[anm],
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load enemy asset");
    let frame = &asset.anm.frames[0];
    interpolate_frames_into(frame, frame, 0.0, &mut asset.frame_scratch_a);
    evaluate_pose_into(
        &asset.model.parents,
        &asset.bind_locals,
        &asset.frame_scratch_a,
        &mut asset.pose_scratch,
    );

    let eye = Vec3::new(140.0, -560.0, 1650.0);
    let target = Vec3::new(0.0, -340.0, 0.0);
    let view = glam::Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(44.0_f32.to_radians(), 50.0, 20_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);
    ctx.set_room_clear_color(true, Some([34, 38, 46, 255]));
    let mut light_pool = sh2_renderer::light::CharacterLightPool::new();
    let light = sh2_renderer::light::build_cutscene_light_uniforms(
        &mut light_pool,
        &sh2_renderer::light::CutsceneLightInput {
            draw_env: sh2_core::lighting::lookup_draw_env("hp", 1),
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 2.2,
            is_dark_room: false,
            cam_eye: eye,
            actor_pos: target,
            flashlight_suppressed: true,
            dark_trim: 0.0,
        },
    );
    ctx.update_spotlight(&light);
    setup_classic_ps2_fog(ctx, 1);

    let render_pose = |pose: &[[[f32; 4]; 4]], tag: &str| -> Vec<u8> {
        let mut skins = Vec::new();
        compute_skin_matrices_with_inv_into(pose, &asset.model.inv_initial_matrices, &mut skins);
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
            &format!("sh2_517_{label}_{tag}.png"),
            &rgba,
            ctx.config.width,
            ctx.config.height,
        );
        rgba
    };

    let base_pose = asset.pose_scratch.clone();
    let off_rgba = render_pose(&base_pose, "off");

    let mut ik_pose = base_pose.clone();
    let mut solver = FootIkSolver::with_rig(rig);
    solver.solve_into_world(
        world,
        Vec3::ZERO,
        0.0,
        1.0,
        &asset.model.parents,
        &mut ik_pose,
    );
    let on_rgba = render_pose(&ik_pose, "on");

    assert_ne!(
        base_pose[rig.left.ankle][1][3],
        ik_pose[rig.left.ankle][1][3]
    );
    assert!(
        count_diff_pixels_gt(&off_rgba, &on_rgba, 8) > 150,
        "{label} Foot IK ON vs OFF must visibly adjust leg placement on the stair"
    );
}

#[test]
fn sh2_517_nse_and_mkn_stair_foot_ik_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("chr/nse/nse.mdl").exists()
        || !resolver.data_dir.join("chr/mkn/mkn.mdl").exists()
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
    let (world, map) = stair_step_world_and_map();
    let map_assets = MapTierAssets::from_map(&ctx, map);
    render_species_pair(
        &mut ctx,
        &map_assets,
        &world,
        "nse",
        "data/chr/nse/nse.mdl",
        "data/chr/nse/nse.anm",
        FootIkRigSpec::NSE,
    );
    render_species_pair(
        &mut ctx,
        &map_assets,
        &world,
        "mkn",
        "data/chr/mkn/mkn.mdl",
        "data/chr/mkn/mkn.anm",
        FootIkRigSpec::MKN,
    );
}

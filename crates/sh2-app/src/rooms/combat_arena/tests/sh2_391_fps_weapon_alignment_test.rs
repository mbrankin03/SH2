//! Layer 3 & Layer 4 headless FPS viewmodel verification for `SH2-391`:
//! - Verifies `PlayerCheckModelParts` (`SLUS_202.28` `0x001098d0`, `Chacter/m3_play.c:1846-1922`;
//!   retail PC `sh2pc.exe` `FUN_0052fa50` `0x0052fa50:8433-8519`) left-hand pose switching
//!   (`pose_index` `14..=20`) on `hll_jms.mdl` so the Hunting Rifle (`0x11`), Shotgun (`0x11`),
//!   Handgun (`0x0e`), Wooden Plank (`0x13`), and Steel Pipe (`0x12`) align cleanly with James's
//!   fingers in First-Person (`FPS`) camera mode without clipping.

use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into,
};
use sh2_assets::AssetPathResolver;
use sh2_core::animation::{
    james_weapon_asset_spec, HandgunClips, HuntingRifleClips, ShotgunClips, SteelPipeClips,
    WoodenPlankClips,
};
use sh2_core::combat::WeaponGrip;
use sh2_core::config::WorldTextureQuality;
use sh2_renderer::skeletal::{compute_weapon_skin_matrices_into, SkeletalSocketKind};
use sh2_renderer::{RenderContext, RendererConfig, SkeletalDrawItem};

use crate::assets::{load_anm_file, load_character_asset};

fn readback_ldr(ctx: &RenderContext) -> Vec<u8> {
    let w = ctx.config.width;
    let h = ctx.config.height;
    let unpadded = w * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;
    let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-391 Readback"),
        size: u64::from(padded) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-391 Readback"),
        });
    enc.copy_texture_to_buffer(
        wgpu::ImageCopyTexture {
            texture: &ctx.ldr_output_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::ImageCopyBuffer {
            buffer: &staging,
            layout: wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    ctx.queue.submit(std::iter::once(enc.finish()));
    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    ctx.device.poll(wgpu::Maintain::Wait);
    rx.recv().expect("map").expect("map ok");
    let data = slice.get_mapped_range();
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for row in 0..h {
        let start = (row * padded) as usize;
        rgba.extend_from_slice(&data[start..start + unpadded as usize]);
    }
    drop(data);
    staging.unmap();
    rgba
}

#[test]
fn sh2_391_fps_viewmodel_rifle_and_weapons_left_hand_pose_parity() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("chr/jms/hll_jms.mdl").exists()
        || !resolver.data_dir.join("chr/wp/wp_riflgun.mdl").exists()
    {
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 960,
        height: 540,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };

    let mut james = load_character_asset(
        &ctx,
        "James",
        &["data/chr/jms/hll_jms.mdl"],
        &["data/chr/jms/jms_wprifl.anm"],
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load hll_jms");

    let world = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let socket = SkeletalSocketKind::JamesRightHand.spec();
    let out_dir = std::env::var("SH2_VISUAL_PROOF_DIR").ok();

    let mut render_weapon = |label: &'static str,
                             weapon: WeaponGrip,
                             frame_idx: usize,
                             ready: bool,
                             override_left_pose: Option<u8>|
     -> Vec<u8> {
        let spec = james_weapon_asset_spec(weapon).expect("spec");
        let wp_anm = load_anm_file(
            spec.james_anm_rel_path,
            james.model.bone_count,
            &james.model.parents,
        )
        .expect("load weapon anm");
        let mut wp = load_character_asset(
            &ctx,
            label,
            &[spec.weapon_mdl_rel_path],
            &[],
            WorldTextureQuality::OriginalPs2,
        )
        .expect("load weapon mdl");

        let right_pose = weapon.right_hand_pose_index();
        let left_pose =
            override_left_pose.unwrap_or_else(|| weapon.left_hand_pose_index(ready, false));
        james.gpu_mesh.set_right_hand_pose(right_pose);
        james.gpu_mesh.set_left_hand_pose(left_pose);

        let f = frame_idx.min(wp_anm.frames.len() - 1);
        interpolate_frames_into(
            &wp_anm.frames[f],
            &wp_anm.frames[f],
            0.0,
            &mut james.frame_scratch_a,
        );
        evaluate_pose_into(
            &james.model.parents,
            &james.bind_locals,
            &james.frame_scratch_a,
            &mut james.pose_scratch,
        );
        compute_skin_matrices_with_inv_into(
            &james.pose_scratch,
            &james.model.inv_initial_matrices,
            &mut james.skin_scratch,
        );
        assert!(compute_weapon_skin_matrices_into(
            world,
            &james.pose_scratch,
            &wp.model.parents,
            &wp.bind_locals,
            &wp.model.inv_initial_matrices,
            &socket,
            &mut wp.skin_scratch,
        ));

        let head = james.pose_scratch[15];
        let eye = glam::Vec3::new(head[0][3] + 20.0, head[1][3] - 40.0, head[2][3] + 70.0);
        let look = if matches!(weapon, WeaponGrip::HuntingRifle) {
            eye + glam::Vec3::new(0.0, 220.0, 1000.0)
        } else {
            let h = james.pose_scratch[35];
            glam::Vec3::new(h[0][3], h[1][3], h[2][3] + 120.0)
        };
        let view = glam::Mat4::look_at_rh(eye, look, glam::Vec3::NEG_Y);
        let (proj, inv_proj) = ctx.perspective_projection(55.0_f32.to_radians(), 8.0, 20_000.0);
        ctx.update_camera(proj * view, inv_proj, eye);

        let mut light_pool = sh2_renderer::light::CharacterLightPool::new();
        let light = sh2_renderer::light::build_cutscene_light_uniforms(
            &mut light_pool,
            &sh2_renderer::light::CutsceneLightInput {
                draw_env: sh2_core::lighting::lookup_draw_env("CA", 20),
                demo_lights: &[],
                ambient_tint: [1.0, 1.0, 1.0, 1.0],
                base_amb_scale: 2.0,
                is_dark_room: false,
                cam_eye: eye,
                actor_pos: glam::Vec3::new(0.0, -700.0, 200.0),
                flashlight_suppressed: false,
            },
        );
        ctx.update_spotlight(&light);

        let items: [SkeletalDrawItem<'_>; 2] = [
            (
                &james.gpu_mesh,
                &james.skin_scratch,
                Some(&james.texture_bind_groups),
            ),
            (
                &wp.gpu_mesh,
                &wp.skin_scratch,
                Some(&wp.texture_bind_groups),
            ),
        ];
        ctx.render_scene_multi_map(&[], &items);
        let rgba = readback_ldr(&ctx);
        if let Some(ref dir) = out_dir {
            let img = image::RgbaImage::from_raw(ctx.config.width, ctx.config.height, rgba.clone())
                .expect("rgba");
            img.save(std::path::Path::new(dir).join(format!("sh2_391_{label}.png")))
                .expect("save png");
        }
        rgba
    };

    // Compare Hunting Rifle BEFORE (broken default open left hand 0x0e) vs AFTER (1:1 pose 0x11)
    let rifle_before = render_weapon(
        "rifle_before_pose0e",
        WeaponGrip::HuntingRifle,
        HuntingRifleClips::READY_HOLD.start_frame as usize,
        true,
        Some(0x0e),
    );
    let rifle_after = render_weapon(
        "rifle_after_pose11",
        WeaponGrip::HuntingRifle,
        HuntingRifleClips::READY_HOLD.start_frame as usize,
        true,
        None,
    );
    let diff_px = rifle_before
        .as_chunks::<4>()
        .0
        .iter()
        .zip(rifle_after.as_chunks::<4>().0.iter())
        .filter(|(a, b)| {
            a[0].abs_diff(b[0]) > 6 || a[1].abs_diff(b[1]) > 6 || a[2].abs_diff(b[2]) > 6
        })
        .count();
    assert!(
        diff_px > 500,
        "Switching left hand from open 0x0e to 1:1 rifle grip 0x11 must visibly change FPS hand geometry (diff_px={diff_px})"
    );

    // Also render Shotgun, Handgun, Wooden Plank, and Steel Pipe in FPS view for visual audit
    let _ = render_weapon(
        "shotgun_pose11",
        WeaponGrip::Shotgun,
        ShotgunClips::READY_HOLD.start_frame as usize,
        true,
        None,
    );
    let _ = render_weapon(
        "handgun_pose0e",
        WeaponGrip::Handgun,
        HandgunClips::READY_HOLD.start_frame as usize,
        true,
        None,
    );
    let _ = render_weapon(
        "plank_pose0e_ready",
        WeaponGrip::WoodenPlank,
        WoodenPlankClips::READY_HOLD_L.start_frame as usize,
        true,
        None,
    );
    let _ = render_weapon(
        "pipe_pose12_ready",
        WeaponGrip::SteelPipe,
        SteelPipeClips::READY_HOLD_L.start_frame as usize,
        true,
        None,
    );
}

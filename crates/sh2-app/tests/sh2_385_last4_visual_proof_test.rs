//! Layer 4 headless GPU & live-pipeline verification proof for the 4 playtest fixes in `SH2-385`
//! (`eb309c8e`):
//! 1. Abstract Daddy lunge root motion & grab-initiating strike (`PAP_ATTACK_ID_GRAB_PC = 63`).
//! 2. Flesh Lips 1:1 `PlayerCheckHuggedPos` (`0x0021bdc0`) grapple lift (`y = -89.1 mm`) + 3D render.
//! 3. Locked-target Shotgun HIGH aim (`pjames_sg_anim` `801`) vs level (`736`) + side-by-side 3D render.
//! 4. GPU Reverse-Z depth occlusion on `LensFlarePipeline` (`shLensFlareLightCenterIsVisible` `0x00187090`).

use std::path::PathBuf;
use std::sync::Arc;

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv, evaluate_pose, parse_anm,
};
use sh2_assets::formats::mdls::{parse_mdl, ModelFile};
use sh2_assets::AssetPathResolver;
use sh2_core::ai::creatures::abstract_daddy::AbstractDaddyController;
use sh2_core::ai::creatures::flesh_lips::{FleshLipsController, IkeState};
use sh2_core::ai::sensory::DifficultyLevel;
use sh2_core::ai::{ActiveEnemy, EnemyActor};
use sh2_core::animation::{
    compute_desired_arm_pitch, head_tracking::ARM_PITCH_TIER_HIGH_RAD, ShotgunClips,
};
use sh2_core::combat::{CombatArena, CombatMode, WeaponGrip, PS2_HUGGING_POS};
use sh2_renderer::effects::{generate_procedural_lens_flare_rgba, GpuLensFlareQuad};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::post::PostUniforms;
use sh2_renderer::skeletal::{
    compute_weapon_skin_matrices_from_hand_pose_into, dilate_transparent_border_rgb,
    GpuSkeletalMesh, SkeletalSocketKind,
};
use sh2_renderer::{perspective_rh_reverse_z, RenderContext, RendererConfig};

fn proof_out_dir() -> Option<PathBuf> {
    std::env::var_os("SH2_385_PROOF_DIR").map(PathBuf::from)
}

fn save_png(path: &std::path::Path, w: u32, h: u32, rgba: &[u8]) {
    let img = image::RgbaImage::from_raw(w, h, rgba.to_vec()).expect("valid rgba buffer");
    img.save(path).expect("save proof png");
}

fn readback_ldr_rgba(ctx: &RenderContext) -> Vec<u8> {
    let w = ctx.config.width;
    let h = ctx.config.height;
    let unpadded = w * 4;
    let padded = unpadded.div_ceil(256) * 256;
    let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-385 Proof Staging"),
        size: u64::from(padded * h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-385 Proof Readback"),
        });
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &ctx.ldr_output_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
            layout: wgpu::TexelCopyBufferLayout {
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
    ctx.queue.submit(Some(enc.finish()));
    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv().unwrap().unwrap();
    let mapped = slice.get_mapped_range().expect("mapped range");
    let mut out = vec![0u8; (unpadded * h) as usize];
    for row in 0..h as usize {
        let s = row * padded as usize;
        let d = row * unpadded as usize;
        out[d..d + unpadded as usize].copy_from_slice(&mapped[s..s + unpadded as usize]);
    }
    drop(mapped);
    staging.unmap();
    out
}

fn compile_gpu_model(
    ctx: &RenderContext,
    model: &ModelFile,
) -> (GpuSkeletalMesh, Vec<Arc<wgpu::BindGroup>>) {
    let mut gpu_mesh = ctx.compile_skeletal_mesh(model);
    let mut unique_tex_ids: Vec<u16> = model.primitives.iter().map(|pr| pr.texture_index).collect();
    unique_tex_ids.sort_unstable();
    unique_tex_ids.dedup();
    let mut tex_bgs = Vec::with_capacity(unique_tex_ids.len());
    for &raw_tid in &unique_tex_ids {
        let tidx = u32::from(raw_tid);
        if let Some(tex) = model.textures.get(&tidx) {
            if let Ok(mut rgba) = tex.to_rgba() {
                dilate_transparent_border_rgb(tex.width as u32, tex.height as u32, &mut rgba, 2);
                tex_bgs.push(ctx.create_texture_bind_group(
                    tex.width as u32,
                    tex.height as u32,
                    &rgba,
                    None,
                ));
                continue;
            }
        }
        tex_bgs.push(Arc::clone(&ctx.default_texture_bind_group));
    }
    for prim in &mut gpu_mesh.primitives {
        if let Ok(slot) = unique_tex_ids.binary_search(&prim.texture_index) {
            prim.texture_index = slot as u16;
        }
    }
    (gpu_mesh, tex_bgs)
}

fn mul_row_major(a: &[[f32; 4]; 4], b: &[[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let mut out = [[0.0f32; 4]; 4];
    for r in 0..4 {
        for c in 0..4 {
            out[r][c] =
                a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c] + a[r][3] * b[3][c];
        }
    }
    out
}

fn world_mat(pos: Vec3, yaw: f32) -> [[f32; 4]; 4] {
    let (s, c) = yaw.sin_cos();
    [
        [c, 0.0, s, pos.x],
        [0.0, 1.0, 0.0, pos.y],
        [-s, 0.0, c, pos.z],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

fn stitch_side_by_side(w: u32, h: u32, left: &[u8], right: &[u8]) -> Vec<u8> {
    let total_w = w * 2;
    let mut out = vec![0u8; (total_w * h * 4) as usize];
    for y in 0..h as usize {
        let rb = (w * 4) as usize;
        let dst = y * (total_w * 4) as usize;
        out[dst..dst + rb].copy_from_slice(&left[y * rb..(y + 1) * rb]);
        out[dst + rb..dst + rb * 2].copy_from_slice(&right[y * rb..(y + 1) * rb]);
        out[dst + rb] = 80;
        out[dst + rb + 1] = 88;
        out[dst + rb + 2] = 96;
        out[dst + rb + 3] = 255;
    }
    out
}

fn configure_studio_lighting(ctx: &RenderContext, eye: Vec3, target: Vec3) {
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let proj = perspective_rh_reverse_z(
        45.0_f32.to_radians(),
        ctx.config.width as f32 / ctx.config.height as f32,
        10.0,
        50_000.0,
    );
    ctx.update_fog(&FogUniforms {
        fog_color: [0.09, 0.10, 0.12, 1.0],
        ..Default::default()
    });
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        motion_blur_strength: 0.0,
        time: 0.0,
        frame_count: 0,
        flags: 0,
        ..Default::default()
    });
    ctx.update_camera_with_mode(proj * view, proj.inverse(), eye, 3.0);
    let dir = (target - eye).normalize_or_zero();
    ctx.update_spotlight(&SpotlightUniforms {
        position: [eye.x, eye.y, eye.z, 1.0],
        direction_inner: [dir.x, dir.y, dir.z, 0.85],
        color_outer: [1.75, 1.70, 1.65, 0.65],
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        ..Default::default()
    });
}

#[test]
fn sh2_385_last4_live_pipeline_and_gpu_visual_proof() {
    // -------------------------------------------------------------------------
    // Proof 1: Abstract Daddy lunge & grab-initiating strike (`PAP_ATTACK_ID_GRAB_PC = 63`)
    // -------------------------------------------------------------------------
    let mut arena = CombatArena::new();
    arena.ai.enemies.clear();
    let mut pap = EnemyActor::new(ActiveEnemy::AbstractDaddy(AbstractDaddyController::new(
        5,
        Vec3::new(0.0, 0.0, 520.0),
        std::f32::consts::PI,
        true,
        DifficultyLevel::Normal,
    )));
    pap.set_yaw(std::f32::consts::PI);
    arena.ai.enemies.push(pap);
    arena.player_position = Vec3::ZERO;
    arena.player_yaw = 0.0;

    let mut grabbed = false;
    for _ in 0..180 {
        arena.tick(false, false, false, 1.0 / 60.0);
        if arena.player.mode == CombatMode::Held && arena.grapple_session.is_some() {
            grabbed = true;
            break;
        }
    }
    assert!(
        grabbed,
        "Abstract Daddy must lunge from 520 mm, connect grab strike 63, and bind GrappleSession"
    );
    assert!(
        arena.player.health < 100.0,
        "Initial grab strike 63 must deal impact AP (10.0) before/during grapple"
    );

    // -------------------------------------------------------------------------
    // Proof 2 & 3 (Simulation): Flesh Lips `PlayerCheckHuggedPos` & Shotgun HIGH aim (`801`)
    // -------------------------------------------------------------------------
    let mut ike_arena = CombatArena::new();
    ike_arena.ai.enemies.clear();
    let mut ike = FleshLipsController::new(
        11,
        Vec3::new(0.0, -1640.0, 1800.0),
        std::f32::consts::PI,
        DifficultyLevel::Normal,
    );
    ike.state = IkeState::Chase;
    ike_arena
        .ai
        .enemies
        .push(EnemyActor::new(ActiveEnemy::FleshLips(ike)));
    ike_arena.player_position = Vec3::ZERO;
    ike_arena.player_yaw = 0.0;
    ike_arena.player.weapon = WeaponGrip::Shotgun;
    ike_arena.player.mode = CombatMode::Ready;
    ike_arena.tick(true, false, false, 1.0 / 60.0);

    let locked = ike_arena
        .locked_target_idx
        .expect("James must auto-aim lock onto ceiling Flesh Lips");
    let target_hb = ike_arena.ai.enemies[locked].hitbox();
    let aim_pos = Vec3::new(
        ike_arena.ai.enemies[locked].position().x,
        0.5 * (target_hb.top_y + target_hb.bottom_y),
        ike_arena.ai.enemies[locked].position().z,
    );
    let pitch = compute_desired_arm_pitch(ike_arena.player_position, aim_pos);
    assert!(
        pitch > ARM_PITCH_TIER_HIGH_RAD,
        "Expected Flesh Lips aim pitch > 0.2 rad, got {pitch}"
    );
    assert_eq!(
        ShotgunClips::clip_for_elevation(CombatMode::Ready, 2),
        Some(ShotgunClips::READY_HOLD_HIGH)
    );

    // Test `PlayerCheckHuggedPos` (`0x0021bdc0`) lift on Flesh Lips grapple
    ike_arena.player.mode = CombatMode::Free;
    ike_arena.ai.enemies[0].snap_pose(Vec3::new(0.0, -1640.0, 0.0), std::f32::consts::PI);
    ike_arena.ai.enemies[0].set_attacking(true);
    assert!(ike_arena.initiate_grapple_from_hit(0));
    for _ in 0..30 {
        ike_arena.process_grapple_lifecycle(None, 1.0 / 30.0);
    }
    let expected_y = -1640.0 + PS2_HUGGING_POS[0][1];
    assert!(
        (ike_arena.player_position.y - expected_y).abs() < 1.0,
        "Expected James lifted to y={expected_y:.2} mm, got {:.2}",
        ike_arena.player_position.y
    );

    // -------------------------------------------------------------------------
    // GPU Visual Proofs (Requires headless Vulkan/DX12/Metal adapter + retail data/)
    // -------------------------------------------------------------------------
    let Some(mut ctx) = RenderContext::new_headless(RendererConfig {
        width: 384,
        height: 384,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };

    // Proof 4: GPU Reverse-Z Lens Flare Depth Occlusion (`shLensFlareLightCenterIsVisible`)
    let flare_rgba = generate_procedural_lens_flare_rgba(128);
    ctx.upload_lens_flare_texture(&flare_rgba, 128, 128);
    configure_studio_lighting(
        &ctx,
        Vec3::new(0.0, -650.0, -2200.0),
        Vec3::new(0.0, -650.0, 0.0),
    );
    let flare_quad = GpuLensFlareQuad::from_rect(
        [0.0, 0.0, 0.45, 0.45],
        [0.0, 0.0, 0.5, 0.5],
        [1.0, 0.95, 0.85, 1.0],
    )
    .with_center_depth([0.5, 0.5], 0.5);
    ctx.update_lens_flares(&[flare_quad]);
    ctx.render_scene(None, None, &[]);
    let flare_unoccluded = readback_ldr_rgba(&ctx);
    let bright_unoccluded = flare_unoccluded
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] > 180 && px[1] > 170)
        .count();
    assert!(
        bright_unoccluded > 100,
        "Unoccluded lens flare must render bright pixels, got {bright_unoccluded}"
    );

    let resolver = AssetPathResolver::resolve();
    let jms_path = resolver.game_root.join("data/chr/jms/lll_jms.mdl");
    if !jms_path.is_file() {
        return;
    }
    let jms_mdl = parse_mdl(&std::fs::read(&jms_path).unwrap()).unwrap();
    let jms_bind = compute_bind_locals(&jms_mdl.parents, &jms_mdl.initial_matrices);
    let (jms_gpu, jms_bgs) = compile_gpu_model(&ctx, &jms_mdl);

    let sg_anm = parse_anm(
        &std::fs::read(resolver.game_root.join("data/chr/jms/jms_wpshot.anm")).unwrap(),
        jms_mdl.bone_count,
        &jms_mdl.parents,
    )
    .unwrap();
    let wp_mdl =
        parse_mdl(&std::fs::read(resolver.game_root.join("data/chr/wp/wp_shotgun.mdl")).unwrap())
            .unwrap();
    let wp_bind = compute_bind_locals(&wp_mdl.parents, &wp_mdl.initial_matrices);
    let (wp_gpu, wp_bgs) = compile_gpu_model(&ctx, &wp_mdl);

    // Occluded flare test: render James centered at origin, then flare behind James (`light_ndc_z = 0.001`).
    let pose_mid = evaluate_pose(&jms_mdl.parents, &jms_bind, &sg_anm.frames[736]);
    let skin_mid = compute_skin_matrices_with_inv(&pose_mid, &jms_mdl.inv_initial_matrices);
    ctx.update_lens_flares(&[]);
    ctx.render_scene(
        None,
        None,
        &[(&jms_gpu, skin_mid.as_slice(), Some(&jms_bgs))],
    );
    let james_only = readback_ldr_rgba(&ctx);

    let occluded_quad = GpuLensFlareQuad::from_rect(
        [0.0, 0.0, 0.45, 0.45],
        [0.0, 0.0, 0.5, 0.5],
        [1.0, 0.95, 0.85, 1.0],
    )
    .with_center_depth([0.5, 0.5], 0.001);
    ctx.update_lens_flares(&[occluded_quad]);
    ctx.render_scene(
        None,
        None,
        &[(&jms_gpu, skin_mid.as_slice(), Some(&jms_bgs))],
    );
    let flare_occluded = readback_ldr_rgba(&ctx);
    let diff_px = james_only
        .as_chunks::<4>()
        .0
        .iter()
        .zip(flare_occluded.as_chunks::<4>().0.iter())
        .filter(|(a, b)| {
            a[0].abs_diff(b[0]) > 4 || a[1].abs_diff(b[1]) > 4 || a[2].abs_diff(b[2]) > 4
        })
        .count();
    let out_dir = proof_out_dir();
    if let Some(ref dir) = out_dir {
        let _ = std::fs::create_dir_all(dir);
        let flare_pair = stitch_side_by_side(384, 384, &flare_unoccluded, &flare_occluded);
        save_png(
            &dir.join("proof_4_lens_flare_occlusion.png"),
            768,
            384,
            &flare_pair,
        );
    }
    assert_eq!(
        diff_px, 0,
        "GPU Reverse-Z depth check must completely discard lens flare occluded behind James (got {diff_px} differing px)"
    );
    ctx.update_lens_flares(&[]);

    let Some(out_dir) = out_dir else {
        return;
    };

    // Proof 3 PNG: Shotgun MID (`736`) vs HIGH (`801`) side-by-side from side-3/4 view
    configure_studio_lighting(
        &ctx,
        Vec3::new(1900.0, -1100.0, 1400.0),
        Vec3::new(0.0, -1050.0, 0.0),
    );
    let socket = SkeletalSocketKind::JamesRightHand.spec();
    let render_shotgun_pose = |frame_idx: usize| -> Vec<u8> {
        let pose = evaluate_pose(&jms_mdl.parents, &jms_bind, &sg_anm.frames[frame_idx]);
        let skin = compute_skin_matrices_with_inv(&pose, &jms_mdl.inv_initial_matrices);
        let mut wp_skin = Vec::new();
        compute_weapon_skin_matrices_from_hand_pose_into(
            world_mat(Vec3::ZERO, 0.0),
            &pose[socket.bone_index],
            &wp_mdl.parents,
            &wp_bind,
            &wp_mdl.inv_initial_matrices,
            &socket,
            &mut wp_skin,
        );
        ctx.render_scene(
            None,
            None,
            &[
                (&jms_gpu, skin.as_slice(), Some(&jms_bgs)),
                (&wp_gpu, wp_skin.as_slice(), Some(&wp_bgs)),
            ],
        );
        readback_ldr_rgba(&ctx)
    };
    let sg_mid_img = render_shotgun_pose(736);
    let sg_high_img = render_shotgun_pose(801);
    let sg_pair = stitch_side_by_side(384, 384, &sg_mid_img, &sg_high_img);
    save_png(
        &out_dir.join("proof_3_shotgun_mid_vs_high.png"),
        768,
        384,
        &sg_pair,
    );

    // Proof 2 PNG: Flesh Lips (`y = -1640`) + James lifted via `PlayerCheckHuggedPos` (`y = -89.1`)
    let ike_mdl =
        parse_mdl(&std::fs::read(resolver.game_root.join("data/chr/ike/ike.mdl")).unwrap())
            .unwrap();
    let ike_bind = compute_bind_locals(&ike_mdl.parents, &ike_mdl.initial_matrices);
    let ike_anm = parse_anm(
        &std::fs::read(resolver.game_root.join("data/chr/ike/ike.anm")).unwrap(),
        ike_mdl.bone_count,
        &ike_mdl.parents,
    )
    .unwrap();
    let (ike_gpu, ike_bgs) = compile_gpu_model(&ctx, &ike_mdl);
    let jms_hosp_anm = parse_anm(
        &std::fs::read(
            resolver
                .game_root
                .join("data/chr/jms/jms_stg_hospital_1fw_b.anm"),
        )
        .unwrap(),
        jms_mdl.bone_count,
        &jms_mdl.parents,
    )
    .unwrap();

    configure_studio_lighting(
        &ctx,
        Vec3::new(2200.0, -1350.0, 2200.0),
        Vec3::new(0.0, -1250.0, 0.0),
    );
    let ike_pose = evaluate_pose(&ike_mdl.parents, &ike_bind, &ike_anm.frames[95]);
    let ike_wm = world_mat(Vec3::new(0.0, -1640.0, 0.0), std::f32::consts::PI);
    let ike_skin: Vec<_> = compute_skin_matrices_with_inv(&ike_pose, &ike_mdl.inv_initial_matrices)
        .iter()
        .map(|m| mul_row_major(&ike_wm, m))
        .collect();
    let jms_pose = evaluate_pose(&jms_mdl.parents, &jms_bind, &jms_hosp_anm.frames[245]);
    let jms_wm = world_mat(ike_arena.player_position, ike_arena.player_yaw);
    let jms_skin: Vec<_> = compute_skin_matrices_with_inv(&jms_pose, &jms_mdl.inv_initial_matrices)
        .iter()
        .map(|m| mul_row_major(&jms_wm, m))
        .collect();
    ctx.render_scene(
        None,
        None,
        &[
            (&ike_gpu, ike_skin.as_slice(), Some(&ike_bgs)),
            (&jms_gpu, jms_skin.as_slice(), Some(&jms_bgs)),
        ],
    );
    let grapple_img = readback_ldr_rgba(&ctx);
    save_png(
        &out_dir.join("proof_2_flesh_lips_grapple.png"),
        384,
        384,
        &grapple_img,
    );
}

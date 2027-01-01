//! Layer 4 headless GPU visual proof for `SH2-399` & `SH2-373`:
//! 1. Mandarin (`chr/arm`) alternating non-looping `CRAWL` (`49..=65`) vs `CRAWL_RIGHT` (`66..=82`).
//! 2. Creeper (`chr/tyu`) post-damage recovered `SCUTTLE` (floor) vs `OnWall` (`rot_x = PI/2`) vs
//!    `OnCeiling` (`rot_z = PI`).
//! 3. Mannequin (`chr/mkn`) `MknState::Fall` progression: `0x1c` (airborne) → `0x1d` (land) → `0x17` (stand-up).

use std::path::PathBuf;
use std::sync::Arc;

use glam::{EulerRot, Mat4, Vec3};
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv, evaluate_pose, parse_anm,
};
use sh2_assets::formats::mdls::{parse_mdl, ModelFile};
use sh2_assets::AssetPathResolver;
use sh2_core::ai::creatures::anim::{CreeperAnimClips, MandarinAnimClips};
use sh2_core::ai::creatures::creeper::{CreeperController, TyuState};
use sh2_core::ai::creatures::mandarin::MandarinController;
use sh2_core::ai::creatures::mannequin::{MannequinController, MknState};
use sh2_core::ai::creatures::reaction_tables::mkn_clip_for_slot;
use sh2_core::ai::sensory::{DifficultyLevel, PerceivableTarget, RoomLighting};
use sh2_core::ai::{ActiveEnemy, AiSubsystem, EnemyActor};
use sh2_core::combat::attack_list::get_attack_spec;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::post::PostUniforms;
use sh2_renderer::skeletal::{dilate_transparent_border_rgb, GpuSkeletalMesh};
use sh2_renderer::{perspective_rh_reverse_z, RenderContext, RendererConfig};

fn proof_out_dir() -> Option<PathBuf> {
    std::env::var_os("SH2_399_PROOF_DIR").map(PathBuf::from)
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
        label: Some("SH2-399 Proof Staging"),
        size: u64::from(padded * h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-399 Proof Readback"),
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

fn world_mat_euler(pos: Vec3, yaw: f32, rot_x: f32, rot_z: f32) -> [[f32; 4]; 4] {
    // `sceVu0RotMatrix` (`SLUS_202.28` `0x002089b0`): `R_x(rot_x) * R_y(yaw) * R_z(rot_z)`.
    let m = Mat4::from_translation(pos) * Mat4::from_euler(EulerRot::XYZ, rot_x, yaw, rot_z);
    m.transpose().to_cols_array_2d()
}

fn stitch_strip(w: u32, h: u32, panels: &[&[u8]]) -> Vec<u8> {
    let total_w = w * panels.len() as u32;
    let mut out = vec![0u8; (total_w * h * 4) as usize];
    let rb = (w * 4) as usize;
    for y in 0..h as usize {
        for (pi, panel) in panels.iter().enumerate() {
            let dst = y * (total_w * 4) as usize + pi * rb;
            out[dst..dst + rb].copy_from_slice(&panel[y * rb..(y + 1) * rb]);
            if pi > 0 {
                out[dst] = 90;
                out[dst + 1] = 100;
                out[dst + 2] = 112;
                out[dst + 3] = 255;
            }
        }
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
        color_outer: [1.85, 1.80, 1.75, 0.65],
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        ..Default::default()
    });
}

fn pixel_diff_count(a: &[u8], b: &[u8]) -> usize {
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0.iter())
        .filter(|(p, q)| {
            p[0].abs_diff(q[0]) > 6 || p[1].abs_diff(q[1]) > 6 || p[2].abs_diff(q[2]) > 6
        })
        .count()
}

#[test]
fn sh2_399_and_sh2_373_gpu_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.game_root.join("data/chr/arm/arm.mdl").is_file() {
        eprintln!("Skipping SH2-399/373 visual proof: retail assets not found");
        return;
    }
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 384,
        height: 384,
        ..Default::default()
    }) else {
        eprintln!("Skipping SH2-399/373 visual proof: no headless GPU adapter");
        return;
    };

    let dt = 1.0 / 60.0;

    // -------------------------------------------------------------------------
    // Proof 1: Mandarin (`chr/arm`) live crawl alternation (`CRAWL` vs `CRAWL_RIGHT`)
    // -------------------------------------------------------------------------
    let mut ai = AiSubsystem::default();
    ai.difficulty = DifficultyLevel::Normal;
    ai.enemies.push(EnemyActor::new(ActiveEnemy::Mandarin(
        MandarinController::new(1, Vec3::ZERO, 0.0, DifficultyLevel::Normal),
    )));
    let mut left_frame = None;
    let mut right_frame = None;
    for _ in 0..80 {
        ai.update(Vec3::new(0.0, 0.0, 3000.0), 0.0, true, false, false, dt);
        let clip = ai.enemies[0].anim().current_clip();
        let fi = ai.enemies[0].anim().current_frame_index() as usize;
        if clip == MandarinAnimClips::CRAWL && fi >= 55 && left_frame.is_none() {
            left_frame = Some(fi);
        }
        if clip == MandarinAnimClips::CRAWL_RIGHT && fi >= 72 && right_frame.is_none() {
            right_frame = Some(fi);
        }
    }
    let left_fi = left_frame.expect("Mandarin must play CRAWL (49..=65)");
    let right_fi = right_frame.expect("Mandarin must advance to CRAWL_RIGHT (66..=82)");

    let arm_mdl =
        parse_mdl(&std::fs::read(resolver.game_root.join("data/chr/arm/arm.mdl")).unwrap())
            .unwrap();
    let arm_anm = parse_anm(
        &std::fs::read(resolver.game_root.join("data/chr/arm/arm.anm")).unwrap(),
        arm_mdl.bone_count,
        &arm_mdl.parents,
    )
    .unwrap();
    let arm_bind = compute_bind_locals(&arm_mdl.parents, &arm_mdl.initial_matrices);
    let (arm_gpu, arm_bgs) = compile_gpu_model(&ctx, &arm_mdl);

    configure_studio_lighting(
        &ctx,
        Vec3::new(1800.0, -300.0, 2600.0),
        Vec3::new(0.0, 650.0, 0.0),
    );
    let render_arm = |fi: usize| -> Vec<u8> {
        let pose = evaluate_pose(&arm_mdl.parents, &arm_bind, &arm_anm.frames[fi]);
        let skin = compute_skin_matrices_with_inv(&pose, &arm_mdl.inv_initial_matrices);
        ctx.render_scene(None, None, &[(&arm_gpu, skin.as_slice(), Some(&arm_bgs))]);
        readback_ldr_rgba(&ctx)
    };
    let arm_l = render_arm(left_fi);
    let arm_r = render_arm(right_fi);
    assert!(
        pixel_diff_count(&arm_l, &arm_r) > 500,
        "Mandarin CRAWL vs CRAWL_RIGHT must produce distinct rendered hand-over-hand poses"
    );

    // -------------------------------------------------------------------------
    // Proof 2: Creeper (`chr/tyu`) post-damage SCUTTLE + OnWall + OnCeiling orientation
    // -------------------------------------------------------------------------
    let mut tyu_actor = EnemyActor::new(ActiveEnemy::Creeper(
        CreeperController::new_with_difficulty(10, Vec3::ZERO, 0.0, DifficultyLevel::Normal),
    ));
    tyu_actor.receive_hit(get_attack_spec(1).unwrap(), [0.0, 1.0]);
    let target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 400.0), 0.0, false, false);
    for _ in 0..50 {
        if let ActiveEnemy::Creeper(ref mut c) = tyu_actor.controller {
            c.update(&target, dt);
        }
    }
    assert_eq!(tyu_actor.anim().current_clip(), CreeperAnimClips::SCUTTLE);
    let tyu_recovered_fi = tyu_actor.anim().current_frame_index() as usize;

    let wall_tyu = EnemyActor::new(ActiveEnemy::Creeper(CreeperController::new_with_subtype(
        11,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
        1,
    )));
    let ceil_tyu = EnemyActor::new(ActiveEnemy::Creeper(CreeperController::new_with_subtype(
        12,
        Vec3::ZERO,
        0.0,
        DifficultyLevel::Normal,
        4,
    )));
    assert_eq!(
        match &wall_tyu.controller {
            ActiveEnemy::Creeper(c) => c.state,
            _ => unreachable!(),
        },
        TyuState::OnWall
    );
    assert_eq!(
        match &ceil_tyu.controller {
            ActiveEnemy::Creeper(c) => c.state,
            _ => unreachable!(),
        },
        TyuState::OnCeiling
    );

    let tyu_mdl =
        parse_mdl(&std::fs::read(resolver.game_root.join("data/chr/tyu/tyu.mdl")).unwrap())
            .unwrap();
    let tyu_anm = parse_anm(
        &std::fs::read(resolver.game_root.join("data/chr/tyu/tyu.anm")).unwrap(),
        tyu_mdl.bone_count,
        &tyu_mdl.parents,
    )
    .unwrap();
    let tyu_bind = compute_bind_locals(&tyu_mdl.parents, &tyu_mdl.initial_matrices);
    let (tyu_gpu, tyu_bgs) = compile_gpu_model(&ctx, &tyu_mdl);

    configure_studio_lighting(
        &ctx,
        Vec3::new(380.0, -260.0, 420.0),
        Vec3::new(0.0, -20.0, 0.0),
    );
    let render_tyu = |fi: usize, (rx, rz): (f32, f32)| -> Vec<u8> {
        let pose = evaluate_pose(&tyu_mdl.parents, &tyu_bind, &tyu_anm.frames[fi]);
        let mut skin = compute_skin_matrices_with_inv(&pose, &tyu_mdl.inv_initial_matrices);
        let wm = world_mat_euler(Vec3::ZERO, 0.35, rx, rz);
        for m in &mut skin {
            *m = mul_row_major(&wm, m);
        }
        ctx.render_scene(None, None, &[(&tyu_gpu, skin.as_slice(), Some(&tyu_bgs))]);
        readback_ldr_rgba(&ctx)
    };
    let tyu_floor = render_tyu(tyu_recovered_fi, tyu_actor.orientation_xz());
    let tyu_wall = render_tyu(3, wall_tyu.orientation_xz());
    let tyu_ceil = render_tyu(5, ceil_tyu.orientation_xz());
    assert!(pixel_diff_count(&tyu_floor, &tyu_wall) > 300);
    assert!(pixel_diff_count(&tyu_floor, &tyu_ceil) > 300);

    // -------------------------------------------------------------------------
    // Proof 3: Mannequin (`chr/mkn`) `MknState::Fall` -> `0x1c` -> `0x1d` -> `0x17`
    // -------------------------------------------------------------------------
    let mut mkn = MannequinController::new(
        7,
        Vec3::new(0.0, -2000.0, 0.0),
        0.0,
        DifficultyLevel::Normal,
    );
    mkn.state = MknState::Fall;
    let close = PerceivableTarget::new(Vec3::new(0.0, 0.0, 1500.0), 0.0, false, false);
    let (mut f_1c, mut f_1d, mut f_17) = (None, None, None);
    for _ in 0..200 {
        mkn.update(&close, RoomLighting::Lit, DifficultyLevel::Normal, dt);
        let c = mkn.anim.current_clip();
        let fi = mkn.anim.current_frame_index() as usize;
        if c == mkn_clip_for_slot(0x1c) && fi >= 700 && f_1c.is_none() {
            f_1c = Some(fi);
        } else if c == mkn_clip_for_slot(0x1d) && fi >= 711 && f_1d.is_none() {
            f_1d = Some(fi);
        } else if c == mkn_clip_for_slot(0x17) && fi >= 490 && f_17.is_none() {
            f_17 = Some(fi);
        }
    }
    let mkn_mdl =
        parse_mdl(&std::fs::read(resolver.game_root.join("data/chr/mkn/mkn.mdl")).unwrap())
            .unwrap();
    let mkn_anm = parse_anm(
        &std::fs::read(resolver.game_root.join("data/chr/mkn/mkn.anm")).unwrap(),
        mkn_mdl.bone_count,
        &mkn_mdl.parents,
    )
    .unwrap();
    let mkn_bind = compute_bind_locals(&mkn_mdl.parents, &mkn_mdl.initial_matrices);
    let (mkn_gpu, mkn_bgs) = compile_gpu_model(&ctx, &mkn_mdl);

    configure_studio_lighting(
        &ctx,
        Vec3::new(1700.0, -1100.0, 2200.0),
        Vec3::new(0.0, -750.0, 0.0),
    );
    let render_mkn = |fi: usize| -> Vec<u8> {
        let pose = evaluate_pose(&mkn_mdl.parents, &mkn_bind, &mkn_anm.frames[fi]);
        let skin = compute_skin_matrices_with_inv(&pose, &mkn_mdl.inv_initial_matrices);
        ctx.render_scene(None, None, &[(&mkn_gpu, skin.as_slice(), Some(&mkn_bgs))]);
        readback_ldr_rgba(&ctx)
    };
    let mkn_fall = render_mkn(f_1c.expect("0x1c airborne fall frame"));
    let mkn_land = render_mkn(f_1d.expect("0x1d landing impact frame"));
    let mkn_stand = render_mkn(f_17.expect("0x17 stand-up frame"));
    assert!(pixel_diff_count(&mkn_fall, &mkn_land) > 500);
    assert!(pixel_diff_count(&mkn_land, &mkn_stand) > 500);

    if let Some(out_dir) = proof_out_dir() {
        let _ = std::fs::create_dir_all(&out_dir);
        save_png(
            &out_dir.join("sh2_399_mandarin_crawl_left_right.png"),
            768,
            384,
            &stitch_strip(384, 384, &[&arm_l, &arm_r]),
        );
        save_png(
            &out_dir.join("sh2_399_373_creeper_floor_wall_ceiling.png"),
            1152,
            384,
            &stitch_strip(384, 384, &[&tyu_floor, &tyu_wall, &tyu_ceil]),
        );
        save_png(
            &out_dir.join("sh2_399_mannequin_fall_land_standup.png"),
            1152,
            384,
            &stitch_strip(384, 384, &[&mkn_fall, &mkn_land, &mkn_stand]),
        );
    }

    if let Some(motion_dir) = std::env::var_os("SH2_399_MOTION_DIR").map(PathBuf::from) {
        let _ = std::fs::create_dir_all(&motion_dir);

        // Motion 1: Mandarin live hand-over-hand crawl (`CRAWL` <-> `CRAWL_RIGHT`, 30 fps)
        let mut arm_ai = AiSubsystem::default();
        arm_ai.difficulty = DifficultyLevel::Normal;
        arm_ai.enemies.push(EnemyActor::new(ActiveEnemy::Mandarin(
            MandarinController::new(100, Vec3::ZERO, 0.0, DifficultyLevel::Normal),
        )));
        for frame in 0..70usize {
            for _ in 0..2 {
                arm_ai.update(Vec3::new(0.0, 0.0, 4000.0), 0.0, true, false, false, dt);
            }
            let e = &arm_ai.enemies[0];
            let pos = e.position();
            let fi = (e.anim().current_frame_index() as usize) % arm_anm.frames.len();
            configure_studio_lighting(
                &ctx,
                Vec3::new(pos.x + 1900.0, -350.0, pos.z + 2400.0),
                Vec3::new(pos.x, 650.0, pos.z),
            );
            let pose = evaluate_pose(&arm_mdl.parents, &arm_bind, &arm_anm.frames[fi]);
            let mut skin = compute_skin_matrices_with_inv(&pose, &arm_mdl.inv_initial_matrices);
            let wm = world_mat_euler(pos, e.yaw(), 0.0, 0.0);
            for m in &mut skin {
                *m = mul_row_major(&wm, m);
            }
            ctx.render_scene(None, None, &[(&arm_gpu, skin.as_slice(), Some(&arm_bgs))]);
            save_png(
                &motion_dir.join(format!("mandarin_{frame:03}.png")),
                384,
                384,
                &readback_ldr_rgba(&ctx),
            );
        }

        // Motion 2: Creeper post-damage hit-stop -> recovered `SCUTTLE` chase (`SH2-373`, 30 fps)
        let mut bug = EnemyActor::new(ActiveEnemy::Creeper(
            CreeperController::new_with_difficulty(101, Vec3::ZERO, 0.0, DifficultyLevel::Normal),
        ));
        bug.receive_hit(get_attack_spec(1).unwrap(), [0.0, 1.0]);
        let bug_target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 500.0), 0.0, false, false);
        for frame in 0..55usize {
            for _ in 0..2 {
                if let ActiveEnemy::Creeper(ref mut c) = bug.controller {
                    c.update(&bug_target, dt);
                }
            }
            let pos = bug.position();
            let fi = (bug.anim().current_frame_index() as usize) % tyu_anm.frames.len();
            configure_studio_lighting(
                &ctx,
                Vec3::new(pos.x + 360.0, -240.0, pos.z + 360.0),
                Vec3::new(pos.x, -20.0, pos.z),
            );
            let pose = evaluate_pose(&tyu_mdl.parents, &tyu_bind, &tyu_anm.frames[fi]);
            let mut skin = compute_skin_matrices_with_inv(&pose, &tyu_mdl.inv_initial_matrices);
            let (rx, rz) = bug.orientation_xz();
            let wm = world_mat_euler(pos, bug.yaw(), rx, rz);
            for m in &mut skin {
                *m = mul_row_major(&wm, m);
            }
            ctx.render_scene(None, None, &[(&tyu_gpu, skin.as_slice(), Some(&tyu_bgs))]);
            save_png(
                &motion_dir.join(format!("creeper_{frame:03}.png")),
                384,
                384,
                &readback_ldr_rgba(&ctx),
            );
        }

        // Motion 3: Mannequin `MknState::Fall` (`0x1c` -> `0x1d` -> `0x17` -> `Chase`, 30 fps)
        let mut fall_mkn = MannequinController::new(
            102,
            Vec3::new(0.0, -1800.0, 0.0),
            0.0,
            DifficultyLevel::Normal,
        );
        fall_mkn.state = MknState::Fall;
        let fall_target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 1400.0), 0.0, false, false);
        for frame in 0..85usize {
            for _ in 0..2 {
                fall_mkn.update(&fall_target, RoomLighting::Lit, DifficultyLevel::Normal, dt);
            }
            let pos = fall_mkn.position;
            let fi = (fall_mkn.anim.current_frame_index() as usize) % mkn_anm.frames.len();
            configure_studio_lighting(
                &ctx,
                Vec3::new(pos.x + 1900.0, -1100.0, pos.z + 2400.0),
                Vec3::new(pos.x, -850.0, pos.z),
            );
            let pose = evaluate_pose(&mkn_mdl.parents, &mkn_bind, &mkn_anm.frames[fi]);
            let mut skin = compute_skin_matrices_with_inv(&pose, &mkn_mdl.inv_initial_matrices);
            let wm = world_mat_euler(pos, fall_mkn.yaw, 0.0, 0.0);
            for m in &mut skin {
                *m = mul_row_major(&wm, m);
            }
            ctx.render_scene(None, None, &[(&mkn_gpu, skin.as_slice(), Some(&mkn_bgs))]);
            save_png(
                &motion_dir.join(format!("mannequin_{frame:03}.png")),
                384,
                384,
                &readback_ldr_rgba(&ctx),
            );
        }
    }
}

//! Layer 4 headless GPU visual & motion proof for `SH2-408`:
//! 1. Abstract Daddy `ps97` `cda.mdl` (`0x051f`) 24-bone wall pistons — old bone-local transform
//!    vs fixed model-space `compose_stage_model_bone_override` (`sh2pc.exe 0x005814a3..0x0058156b`),
//!    plus 30 fps frame sequence for looping motion GIF across all 4 walls (`+X/-X/+Z/-Z`).
//! 2. Flesh Lips `hp37` grapple animation progression (`GRAB_DESCEND` -> `GRAB_LATCH` -> `CHOKE_HOLD`)
//!    with suspended James (`PlayerCheckHuggedPos` `0x0021bdc0`, Foot IK suppressed in `Held`).
//! 3. Pyramid Head `ap88` `OVERHEAD_EXECUTION` frame 167 Great Knife bone-36 (`shGetEnemyREDAttackPos`
//!    `0x0011ccd0`) reaching James at `z = 1520 mm`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::{Mat4, Vec3};
use sh2_app::compose_stage_model_bone_override;
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv, evaluate_pose, mat4_mul, parse_anm,
};
use sh2_assets::formats::mdls::{parse_mdl, ModelFile};
use sh2_assets::AssetPathResolver;
use sh2_core::ai::creatures::anim::{CreatureAnimStateKind, FleshLipsAnimClips};
use sh2_core::ai::creatures::flesh_lips::{IkeState, IKE_ACTIVE_Y_MM};
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::sensory::DifficultyLevel;
use sh2_core::ai::ActiveEnemy;
use sh2_core::combat::{CombatArena, CombatMode};
use sh2_core::events::stagemdl::{
    ABSTRACT_DADDY_PISTON_AMPLITUDE_MM, ABSTRACT_DADDY_PISTON_DIRS, ABSTRACT_DADDY_PISTON_SPEEDS,
    ABSTRACT_DADDY_PISTON_SPEED_SCALE,
};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::post::PostUniforms;
use sh2_renderer::skeletal::{dilate_transparent_border_rgb, GpuSkeletalMesh};
use sh2_renderer::{perspective_rh_reverse_z, RenderContext, RendererConfig};

fn proof_out_dir() -> Option<PathBuf> {
    std::env::var_os("SH2_408_PROOF_DIR").map(PathBuf::from)
}

fn save_png(path: &Path, w: u32, h: u32, rgba: &[u8]) {
    let img = image::RgbaImage::from_raw(w, h, rgba.to_vec()).expect("valid rgba");
    img.save(path).expect("save png");
}

fn readback_rgba(ctx: &RenderContext) -> Vec<u8> {
    let (w, h) = (ctx.config.width, ctx.config.height);
    let unpadded = w * 4;
    let padded = unpadded.div_ceil(256) * 256;
    let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-408 Proof Readback"),
        size: u64::from(padded * h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-408 Proof Enc"),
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
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv().unwrap().unwrap();
    let mapped = slice.get_mapped_range().expect("mapped range");
    let mut out = vec![0u8; (unpadded * h) as usize];
    for row in 0..h as usize {
        out[row * unpadded as usize..(row + 1) * unpadded as usize].copy_from_slice(
            &mapped[row * padded as usize..row * padded as usize + unpadded as usize],
        );
    }
    drop(mapped);
    staging.unmap();
    out
}

fn compile_model(
    ctx: &RenderContext,
    mdl: &ModelFile,
) -> (GpuSkeletalMesh, Vec<Arc<wgpu::BindGroup>>) {
    let mut mesh = ctx.compile_skeletal_mesh(mdl);
    let mut tids: Vec<u16> = mdl.primitives.iter().map(|p| p.texture_index).collect();
    tids.sort_unstable();
    tids.dedup();
    let mut bgs = Vec::with_capacity(tids.len());
    for &raw in &tids {
        if let Some(tex) = mdl.textures.get(&u32::from(raw)) {
            if let Ok(mut rgba) = tex.to_rgba() {
                dilate_transparent_border_rgb(tex.width as u32, tex.height as u32, &mut rgba, 2);
                bgs.push(ctx.create_texture_bind_group(
                    tex.width as u32,
                    tex.height as u32,
                    &rgba,
                    None,
                ));
                continue;
            }
        }
        bgs.push(Arc::clone(&ctx.default_texture_bind_group));
    }
    for pr in &mut mesh.primitives {
        if let Ok(slot) = tids.binary_search(&pr.texture_index) {
            pr.texture_index = slot as u16;
        }
    }
    (mesh, bgs)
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

fn setup_cam(ctx: &RenderContext, eye: Vec3, target: Vec3) {
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let proj = perspective_rh_reverse_z(
        52.0_f32.to_radians(),
        ctx.config.width as f32 / ctx.config.height as f32,
        10.0,
        50_000.0,
    );
    ctx.update_fog(&FogUniforms {
        fog_color: [0.07, 0.08, 0.10, 1.0],
        ..Default::default()
    });
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        motion_blur_strength: 0.0,
        ..Default::default()
    });
    ctx.update_camera_with_mode(proj * view, proj.inverse(), eye, 3.0);
    let dir = (target - eye).normalize_or_zero();
    ctx.update_spotlight(&SpotlightUniforms {
        position: [eye.x, eye.y, eye.z, 1.0],
        direction_inner: [dir.x, dir.y, dir.z, 0.80],
        color_outer: [2.1, 2.0, 1.9, 0.45],
        ambient_tint: [1.1, 1.05, 1.0, 1.0],
        ..Default::default()
    });
}

fn stitch_row(w: u32, h: u32, panels: &[&[u8]]) -> Vec<u8> {
    let total_w = w * panels.len() as u32;
    let mut out = vec![0u8; (total_w * h * 4) as usize];
    let rb = (w * 4) as usize;
    for y in 0..h as usize {
        for (i, panel) in panels.iter().enumerate() {
            let dst = y * (total_w as usize * 4) + i * rb;
            out[dst..dst + rb].copy_from_slice(&panel[y * rb..(y + 1) * rb]);
            if i > 0 {
                out[dst..dst + 4].copy_from_slice(&[90, 98, 108, 255]);
            }
        }
    }
    out
}

#[test]
fn sh2_408_gpu_visual_proof_pistons_flesh_lips_and_ph_cleave() {
    let Some(out_dir) = proof_out_dir() else {
        return;
    };
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 384,
        height: 384,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        return;
    };
    let resolver = AssetPathResolver::resolve();
    if !resolver.game_root.join("data/chr/item/cda.mdl").exists() {
        return;
    }
    let _ = std::fs::create_dir_all(&out_dir);

    // 1. Abstract Daddy `ps97` `cda.mdl` 24-bone pistons: retracted vs extended + 30-frame motion dump.
    let cda_mdl =
        parse_mdl(&std::fs::read(resolver.game_root.join("data/chr/item/cda.mdl")).unwrap())
            .unwrap();
    let (cda_gpu, cda_bgs) = compile_model(&ctx, &cda_mdl);
    setup_cam(
        &ctx,
        Vec3::new(0.0, -3600.0, -3400.0),
        Vec3::new(0.0, -100.0, 200.0),
    );
    ctx.update_spotlight(&SpotlightUniforms {
        position: [0.0, -1200.0, 0.0, 1.0],
        direction_inner: [0.0, 1.0, 0.0, -1.0],
        color_outer: [5.0, 4.5, 4.2, -1.0],
        ambient_tint: [4.5, 4.0, 3.8, 1.0],
        ..Default::default()
    });
    let render_pistons = |t_sec: f32, fixed: bool| -> Vec<u8> {
        let mut skins = Vec::with_capacity(24);
        for i in 0..24 {
            let phase =
                (t_sec * ABSTRACT_DADDY_PISTON_SPEEDS[i] * ABSTRACT_DADDY_PISTON_SPEED_SCALE)
                    .rem_euclid(std::f32::consts::TAU);
            let disp = if t_sec < 0.0 {
                0.0
            } else {
                (phase.sin() + 1.0) * ABSTRACT_DADDY_PISTON_AMPLITUDE_MM
            };
            let tr = match ABSTRACT_DADDY_PISTON_DIRS[i] {
                0 => [disp, 0.0, 0.0],
                1 => [-disp, 0.0, 0.0],
                2 => [0.0, 0.0, disp],
                _ => [0.0, 0.0, -disp],
            };
            let m = if fixed {
                compose_stage_model_bone_override(
                    Some(cda_mdl.initial_matrices[i]),
                    Some(cda_mdl.inv_initial_matrices[i]),
                    [0.0; 3],
                    tr,
                    false,
                )
            } else {
                let local = [
                    [1.0, 0.0, 0.0, tr[0]],
                    [0.0, 1.0, 0.0, tr[1]],
                    [0.0, 0.0, 1.0, tr[2]],
                    [0.0, 0.0, 0.0, 1.0],
                ];
                mat4_mul(
                    mat4_mul(cda_mdl.initial_matrices[i], local),
                    cda_mdl.inv_initial_matrices[i],
                )
            };
            skins.push(m);
        }
        ctx.render_scene(None, None, &[(&cda_gpu, skins.as_slice(), Some(&cda_bgs))]);
        readback_rgba(&ctx)
    };
    let cda_retracted = render_pistons(-1.0, true);
    let cda_broken = render_pistons(1.2, false);
    let cda_fixed = render_pistons(1.2, true);
    save_png(
        &out_dir.join("sh2_408_cda_pistons_retracted_broken_fixed.png"),
        384 * 3,
        384,
        &stitch_row(384, 384, &[&cda_retracted, &cda_broken, &cda_fixed]),
    );
    let piston_frames_dir = out_dir.join("piston_frames");
    let _ = std::fs::create_dir_all(&piston_frames_dir);
    for f in 0..60 {
        let img = render_pistons(f as f32 / 30.0, true);
        save_png(
            &piston_frames_dir.join(format!("f_{f:03}.png")),
            384,
            384,
            &img,
        );
    }

    // 2. Flesh Lips grapple progression (`GRAB_DESCEND` -> `GRAB_LATCH` -> `CHOKE_HOLD`) + James suspended.
    let jms_mdl =
        parse_mdl(&std::fs::read(resolver.game_root.join("data/chr/jms/lll_jms.mdl")).unwrap())
            .unwrap();
    let jms_bind = compute_bind_locals(&jms_mdl.parents, &jms_mdl.initial_matrices);
    let (jms_gpu, jms_bgs) = compile_model(&ctx, &jms_mdl);
    let jms_hosp = parse_anm(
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
    let ike_mdl =
        parse_mdl(&std::fs::read(resolver.game_root.join("data/chr/ike/ike.mdl")).unwrap())
            .unwrap();
    let ike_bind = compute_bind_locals(&ike_mdl.parents, &ike_mdl.initial_matrices);
    let (ike_gpu, ike_bgs) = compile_model(&ctx, &ike_mdl);
    let ike_anm = parse_anm(
        &std::fs::read(resolver.game_root.join("data/chr/ike/ike.anm")).unwrap(),
        ike_mdl.bone_count,
        &ike_mdl.parents,
    )
    .unwrap();

    let mut arena = CombatArena::new();
    arena.ai.enemies.clear();
    arena.ai.difficulty = DifficultyLevel::Normal;
    arena.ai.spawn_enemy(
        EnemySpecies::FleshLips,
        1,
        Vec3::new(0.0, IKE_ACTIVE_Y_MM, 0.0),
        0.0,
    );
    if let ActiveEnemy::FleshLips(ref mut ike) = arena.ai.enemies[0].controller {
        ike.state = IkeState::Attack;
        ike.sub_state = 1;
        ike.active_attack_id = Some(60);
    }
    arena.ai.enemies[0].anim_mut().transition_to(
        CreatureAnimStateKind::AttackPrimary,
        FleshLipsAnimClips::GRAB_DESCEND,
        0.0,
        Some((
            FleshLipsAnimClips::ATTACK_HIT_START,
            FleshLipsAnimClips::ATTACK_HIT_END,
        )),
        None,
    );
    arena.player_position = Vec3::new(0.0, 0.0, 40.0);
    setup_cam(
        &ctx,
        Vec3::new(2300.0, -1100.0, 2200.0),
        Vec3::new(0.0, -1050.0, 0.0),
    );
    let mut panels: Vec<Vec<u8>> = Vec::new();
    let mut captured = [false; 3];
    for tick in 0..170 {
        arena.player.health = 100.0;
        arena.tick(false, false, false, 1.0 / 60.0);
        let start = arena.ai.enemies[0].anim().current_clip().start_frame;
        let idx = if start == FleshLipsAnimClips::GRAB_DESCEND.start_frame && tick == 56 {
            Some(0)
        } else if start == FleshLipsAnimClips::GRAB_LATCH.start_frame && !captured[1] {
            Some(1)
        } else if start == FleshLipsAnimClips::CHOKE_HOLD.start_frame && !captured[2] {
            Some(2)
        } else {
            None
        };
        if let Some(slot) = idx {
            captured[slot] = true;
            let f_ike = arena.ai.enemies[0].anim().current_frame_index() as usize;
            let ike_pose = evaluate_pose(&ike_mdl.parents, &ike_bind, &ike_anm.frames[f_ike]);
            let ike_wm = world_mat(arena.ai.enemies[0].position(), arena.ai.enemies[0].yaw());
            let ike_skin: Vec<_> =
                compute_skin_matrices_with_inv(&ike_pose, &ike_mdl.inv_initial_matrices)
                    .iter()
                    .map(|m| mat4_mul(ike_wm, *m))
                    .collect();
            let jms_f = if arena.player.mode == CombatMode::Held {
                245
            } else {
                0
            };
            let jms_pose = evaluate_pose(&jms_mdl.parents, &jms_bind, &jms_hosp.frames[jms_f]);
            let jms_wm = world_mat(arena.player_position, arena.player_yaw);
            let jms_skin: Vec<_> =
                compute_skin_matrices_with_inv(&jms_pose, &jms_mdl.inv_initial_matrices)
                    .iter()
                    .map(|m| mat4_mul(jms_wm, *m))
                    .collect();
            ctx.render_scene(
                None,
                None,
                &[
                    (&ike_gpu, ike_skin.as_slice(), Some(&ike_bgs)),
                    (&jms_gpu, jms_skin.as_slice(), Some(&jms_bgs)),
                ],
            );
            panels.push(readback_rgba(&ctx));
        }
    }
    assert_eq!(
        panels.len(),
        3,
        "Expected all 3 Flesh Lips grapple phases rendered"
    );
    save_png(
        &out_dir.join("sh2_408_flesh_lips_grapple_progression.png"),
        384 * 3,
        384,
        &stitch_row(384, 384, &[&panels[0], &panels[1], &panels[2]]),
    );

    // 3. Pyramid Head `OVERHEAD_EXECUTION` frame 167 Great Knife bone-36 reaching James at z = 1520 mm.
    let red_mdl =
        parse_mdl(&std::fs::read(resolver.game_root.join("data/chr/red/red.mdl")).unwrap())
            .unwrap();
    let red_bind = compute_bind_locals(&red_mdl.parents, &red_mdl.initial_matrices);
    let (red_gpu, red_bgs) = compile_model(&ctx, &red_mdl);
    let red_anm = parse_anm(
        &std::fs::read(resolver.game_root.join("data/chr/red/red.anm")).unwrap(),
        red_mdl.bone_count,
        &red_mdl.parents,
    )
    .unwrap();
    let jms_basic = parse_anm(
        &std::fs::read(resolver.game_root.join("data/chr/jms/jms_basic1.anm")).unwrap(),
        jms_mdl.bone_count,
        &jms_mdl.parents,
    )
    .unwrap();
    setup_cam(
        &ctx,
        Vec3::new(2600.0, -1100.0, 900.0),
        Vec3::new(0.0, -900.0, 750.0),
    );
    let red_pose = evaluate_pose(&red_mdl.parents, &red_bind, &red_anm.frames[167]);
    let red_skin = compute_skin_matrices_with_inv(&red_pose, &red_mdl.inv_initial_matrices);
    let jms_pose = evaluate_pose(&jms_mdl.parents, &jms_bind, &jms_basic.frames[0]);
    let jms_wm = world_mat(Vec3::new(0.0, 0.0, 1520.0), std::f32::consts::PI);
    let jms_skin: Vec<_> = compute_skin_matrices_with_inv(&jms_pose, &jms_mdl.inv_initial_matrices)
        .iter()
        .map(|m| mat4_mul(jms_wm, *m))
        .collect();
    ctx.render_scene(
        None,
        None,
        &[
            (&red_gpu, red_skin.as_slice(), Some(&red_bgs)),
            (&jms_gpu, jms_skin.as_slice(), Some(&jms_bgs)),
        ],
    );
    save_png(
        &out_dir.join("sh2_408_ph_overhead_bone36_cleave.png"),
        384,
        384,
        &readback_rgba(&ctx),
    );
}

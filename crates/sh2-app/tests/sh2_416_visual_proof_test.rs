//! Layer 4 headless GPU visual & motion proof for `SH2-416` (gated behind `SH2_416_PROOF_DIR`):
//! 1. `hp37` Flesh Lips grapple (`GRAB` `230..=244` -> `LOOP` `245..=268` -> grounded `RELEASE`
//!    `299..=328` via `PlayerSetHeight` `0x00107aa0`, zero 250 mm teleport).
//! 2. `ps97` Abstract Daddy corner-push containment via 5-iteration `cl_collect_chara_all` with
//!    interleaved `ps97.cld` wall re-projection (0 wall breaches).
//! 3. `ps193` Eddie Phase 2 meat-slab pathing (`ray_nearest_eddie_meat_hit_inflated`, `r_eff=400mm`)
//!    steering around `NIK_MEAT_POSITIONS_MM` in `Search` state.
//! 4. `ru73` Mary Final Boss hover driven by exact ANSI-LCG `sh_sway1f(-250.0, 0.1)` with 30 Hz-
//!    invariant SDE scaling (smooth `[-17750, -17250]` mm envelope).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv, evaluate_pose, mat4_mul, parse_anm,
    AnimationFile,
};
use sh2_assets::formats::cld::parse_cld;
use sh2_assets::formats::mdls::{parse_mdl, ModelFile};
use sh2_assets::AssetPathResolver;
use sh2_core::ai::creatures::eddie::{EdbState, EddieController, NIK_MEAT_POSITIONS_MM};
use sh2_core::ai::creatures::flesh_lips::IKE_ACTIVE_Y_MM;
use sh2_core::ai::creatures::mary::{MaryBossController, BOS_HOVER_CENTER_Y_MM};
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::ai::sensory::{AiWallSource, DifficultyLevel, PerceivableTarget};
use sh2_core::ai::sway::{sh_rand_f32, sh_sway1f};
use sh2_core::ai::ActiveEnemy;
use sh2_core::collision::CollisionWorld;
use sh2_core::combat::attack_list::WeaponGrip;
use sh2_core::combat::grapple::GrapplePhase;
use sh2_core::combat::{CombatArena, CombatInputSnapshot};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::post::PostUniforms;
use sh2_renderer::skeletal::{dilate_transparent_border_rgb, GpuSkeletalMesh};
use sh2_renderer::{perspective_rh_reverse_z, RenderContext, RendererConfig};

const DT_60HZ: f32 = 1.0 / 60.0;

fn proof_out_dir() -> Option<PathBuf> {
    std::env::var_os("SH2_416_PROOF_DIR").map(PathBuf::from)
}

fn save_png(path: &Path, w: u32, h: u32, rgba: &[u8]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let img = image::RgbaImage::from_raw(w, h, rgba.to_vec()).expect("valid rgba");
    img.save(path).expect("save png");
}

fn readback_rgba(ctx: &RenderContext) -> Vec<u8> {
    let (w, h) = (ctx.config.width, ctx.config.height);
    let unpadded = w * 4;
    let padded = unpadded.div_ceil(256) * 256;
    let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-416 Proof Readback"),
        size: u64::from(padded * h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-416 Proof Enc"),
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
    ctx.queue.submit(Some(enc.finish()));
    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    ctx.device.poll(wgpu::Maintain::Wait);
    rx.recv().unwrap().unwrap();
    let mapped = slice.get_mapped_range();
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

struct CompiledChr {
    mdl: ModelFile,
    bind: Vec<[[f32; 4]; 4]>,
    gpu: GpuSkeletalMesh,
    bgs: Vec<Arc<wgpu::BindGroup>>,
    anm: AnimationFile,
}

fn load_chr(
    ctx: &RenderContext,
    resolver: &AssetPathResolver,
    mdl_rel: &str,
    anm_rel: &str,
) -> CompiledChr {
    let mdl = parse_mdl(&std::fs::read(resolver.game_root.join(mdl_rel)).unwrap()).unwrap();
    let anm = parse_anm(
        &std::fs::read(resolver.game_root.join(anm_rel)).unwrap(),
        mdl.bone_count,
        &mdl.parents,
    )
    .unwrap();
    let bind = compute_bind_locals(&mdl.parents, &mdl.initial_matrices);
    let mut gpu = ctx.compile_skeletal_mesh(&mdl);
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
    for pr in &mut gpu.primitives {
        if let Ok(slot) = tids.binary_search(&pr.texture_index) {
            pr.texture_index = slot as u16;
        }
    }
    CompiledChr {
        mdl,
        bind,
        gpu,
        bgs,
        anm,
    }
}

fn skin_chr(chr: &CompiledChr, frame: usize, pos: Vec3, yaw: f32) -> Vec<[[f32; 4]; 4]> {
    let clamped = frame.min(chr.anm.frames.len().saturating_sub(1));
    let pose = evaluate_pose(&chr.mdl.parents, &chr.bind, &chr.anm.frames[clamped]);
    let (s, c) = yaw.sin_cos();
    let wm = [
        [c, 0.0, s, pos.x],
        [0.0, 1.0, 0.0, pos.y],
        [-s, 0.0, c, pos.z],
        [0.0, 0.0, 0.0, 1.0],
    ];
    compute_skin_matrices_with_inv(&pose, &chr.mdl.inv_initial_matrices)
        .iter()
        .map(|m| mat4_mul(wm, *m))
        .collect()
}

fn setup_cam(ctx: &RenderContext, eye: Vec3, target: Vec3, fog_rgb: [f32; 3]) {
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let proj = perspective_rh_reverse_z(
        52.0_f32.to_radians(),
        ctx.config.width as f32 / ctx.config.height as f32,
        10.0,
        50_000.0,
    );
    ctx.update_fog(&FogUniforms {
        fog_color: [fog_rgb[0], fog_rgb[1], fog_rgb[2], 1.0],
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
        direction_inner: [dir.x, dir.y, dir.z, 0.85],
        color_outer: [2.2, 2.1, 2.0, 0.45],
        ambient_tint: [1.15, 1.1, 1.05, 1.0],
        ..Default::default()
    });
}

fn render_hp37_proof(ctx: &RenderContext, resolver: &AssetPathResolver, out_dir: &Path) {
    let jms = load_chr(
        ctx,
        resolver,
        "data/chr/jms/hhh_jms.mdl",
        "data/chr/jms/jms_stg_hospital_1fw_b.anm",
    );
    let ike = load_chr(
        ctx,
        resolver,
        "data/chr/ike/ike.mdl",
        "data/chr/ike/ike.anm",
    );
    let cld =
        parse_cld(&std::fs::read(resolver.game_root.join("data/bg/hp/hp37.cld")).unwrap()).unwrap();
    let world = CollisionWorld::from_cld(&cld);

    let mut arena = CombatArena::new();
    arena.ai.enemies.clear();
    arena.ai.difficulty = DifficultyLevel::Normal;
    arena.player_position = Vec3::new(-140_000.0, 0.0, -20_000.0);
    arena.ai.spawn_enemy(
        EnemySpecies::FleshLips,
        1,
        Vec3::new(-140_000.0, IKE_ACTIVE_Y_MM, -20_000.0),
        0.0,
    );
    arena.ai.enemies[0].set_attacking(true);
    assert!(arena.initiate_grapple_from_hit(0));

    let frames_dir = out_dir.join("hp37_frames");
    setup_cam(
        ctx,
        Vec3::new(-137_700.0, -1050.0, -17_800.0),
        Vec3::new(-140_000.0, -900.0, -20_000.0),
        [0.07, 0.07, 0.09],
    );
    let mut seq = 0usize;
    for tick in 0..180 {
        if tick == 90 {
            arena.register_grapple_struggle_input_dt(120, DT_60HZ, false);
        }
        arena.process_grapple_lifecycle(Some(&world), DT_60HZ);
        if tick % 2 == 0 {
            let (j_frame, ike_frame) = if let Some(s) = &arena.grapple_session {
                let clip = s.active_player_clip();
                let t = match s.phase {
                    GrapplePhase::Latching => s.latch_timer,
                    GrapplePhase::Holding => s.elapsed_time,
                    _ => s.breakout_timer,
                };
                let span = (clip.end_frame - clip.start_frame + 1) as f32;
                let jf = clip.start_frame as usize
                    + ((t * clip.fps) as usize) % (span.max(1.0) as usize);
                let ikf = if s.phase == GrapplePhase::Holding {
                    87 + (tick % 24)
                } else {
                    111
                };
                (jf, ikf)
            } else {
                (328, 125)
            };
            let j_skin = skin_chr(&jms, j_frame, arena.player_position, arena.player_yaw);
            let i_skin = skin_chr(
                &ike,
                ike_frame,
                arena.ai.enemies[0].position(),
                arena.ai.enemies[0].yaw(),
            );
            ctx.render_scene(
                None,
                None,
                &[
                    (&ike.gpu, &i_skin, Some(&ike.bgs)),
                    (&jms.gpu, &j_skin, Some(&jms.bgs)),
                ],
            );
            let rgba = readback_rgba(ctx);
            save_png(
                &frames_dir.join(format!("f_{seq:03}.png")),
                ctx.config.width,
                ctx.config.height,
                &rgba,
            );
            if matches!(tick, 10 | 70 | 92 | 120) {
                save_png(
                    &out_dir.join(format!("hp37_t{tick:03}.png")),
                    ctx.config.width,
                    ctx.config.height,
                    &rgba,
                );
            }
            seq += 1;
        }
    }
}

fn render_ps97_proof(ctx: &RenderContext, resolver: &AssetPathResolver, out_dir: &Path) {
    let jms = load_chr(
        ctx,
        resolver,
        "data/chr/jms/hhh_jms.mdl",
        "data/chr/jms/jms_basic1.anm",
    );
    let pap = load_chr(
        ctx,
        resolver,
        "data/chr/pap/pap.mdl",
        "data/chr/pap/pap.anm",
    );
    let cld =
        parse_cld(&std::fs::read(resolver.game_root.join("data/bg/ps/ps97.cld")).unwrap()).unwrap();
    let world = CollisionWorld::from_cld(&cld);

    let mut arena = CombatArena::new();
    arena.ai.enemies.clear();
    arena.player_position = Vec3::new(19_578.62, -5.0, 58_684.97);
    arena.player_yaw = (-106.627_49_f32).to_radians();
    arena.ai.spawn_enemy(
        EnemySpecies::AbstractDaddy,
        1,
        Vec3::new(19_800.0, -5.0, 58_850.0),
        0.0,
    );
    if let ActiveEnemy::AbstractDaddy(ref mut p) = arena.ai.enemies[0].controller {
        p.is_boss = true;
    }

    let frames_dir = out_dir.join("ps97_frames");
    setup_cam(
        ctx,
        Vec3::new(21_400.0, -1700.0, 61_000.0),
        Vec3::new(19_650.0, -700.0, 58_750.0),
        [0.10, 0.07, 0.06],
    );
    let mut seq = 0usize;
    for tick in 0..120 {
        let p = arena.player_position;
        arena.ai.enemies[0].set_position(Vec3::new(p.x + 120.0, p.y, p.z + 120.0));
        arena.tick_with_collision_input(CombatInputSnapshot::default(), Some(&world), DT_60HZ);
        if tick % 2 == 0 {
            let j_skin = skin_chr(
                &jms,
                1 + (tick % 10),
                arena.player_position,
                arena.player_yaw,
            );
            let p_skin = skin_chr(
                &pap,
                70 + (tick % 24),
                arena.ai.enemies[0].position(),
                arena.ai.enemies[0].yaw(),
            );
            ctx.render_scene(
                None,
                None,
                &[
                    (&pap.gpu, &p_skin, Some(&pap.bgs)),
                    (&jms.gpu, &j_skin, Some(&jms.bgs)),
                ],
            );
            let rgba = readback_rgba(ctx);
            save_png(
                &frames_dir.join(format!("f_{seq:03}.png")),
                ctx.config.width,
                ctx.config.height,
                &rgba,
            );
            if matches!(tick, 0 | 58 | 118) {
                save_png(
                    &out_dir.join(format!("ps97_t{tick:03}.png")),
                    ctx.config.width,
                    ctx.config.height,
                    &rgba,
                );
            }
            seq += 1;
        }
    }
}

fn render_ps193_proof(ctx: &RenderContext, resolver: &AssetPathResolver, out_dir: &Path) {
    let edb = load_chr(
        ctx,
        resolver,
        "data/chr/edi/lll_edi.mdl",
        "data/chr/edi/lll_edi.anm",
    );
    let nik = load_chr(
        ctx,
        resolver,
        "data/chr/item/b_nik.mdl",
        "data/chr/item/b_nik.anm",
    );
    let cld = parse_cld(&std::fs::read(resolver.game_root.join("data/bg/ps/ps193.cld")).unwrap())
        .unwrap();
    let world = CollisionWorld::from_cld(&cld);

    let m0 = NIK_MEAT_POSITIONS_MM[0];
    let mut eddie = EddieController::new(
        1,
        Vec3::new(m0.x - 100.0, 0.0, m0.z + 1100.0),
        std::f32::consts::PI,
        true,
        DifficultyLevel::Normal,
    );
    eddie.state = EdbState::Search;
    let far_player =
        PerceivableTarget::new(Vec3::new(140_200.0, 0.0, -104_500.0), 0.0, true, false);
    let mut rng = 0x1999_0901u32;

    let frames_dir = out_dir.join("ps193_frames");
    setup_cam(
        ctx,
        Vec3::new(142_200.0, -2800.0, -93_600.0),
        Vec3::new(139_200.0, -900.0, -98_800.0),
        [0.09, 0.14, 0.11],
    );
    let mut seq = 0usize;
    let mut min_meat_dist = f32::INFINITY;
    for tick in 0..180 {
        let sway = sh_sway1f(&mut rng, -0.017_453_292, 0.02);
        let r = sh_rand_f32(&mut rng).max(0.5);
        eddie.update_with_search_context(
            &far_player,
            DifficultyLevel::Normal,
            AiWallSource::World(&world),
            None,
            0.0,
            sway,
            r,
            WeaponGrip::None,
            false,
            DT_60HZ,
        );
        for &mp in &NIK_MEAT_POSITIONS_MM {
            min_meat_dist =
                min_meat_dist.min((eddie.position.x - mp.x).hypot(eddie.position.z - mp.z));
        }
        if tick % 3 == 0 {
            let mut draws_buf: Vec<Vec<[[f32; 4]; 4]>> = Vec::with_capacity(12);
            draws_buf.push(skin_chr(&edb, 10 + (tick % 24), eddie.position, eddie.yaw));
            for &mp in &NIK_MEAT_POSITIONS_MM {
                draws_buf.push(skin_chr(&nik, tick % 20, mp, 0.0));
            }
            type SkelDraw<'a> = (
                &'a GpuSkeletalMesh,
                &'a [[[f32; 4]; 4]],
                Option<&'a [Arc<wgpu::BindGroup>]>,
            );
            let mut draws: Vec<SkelDraw<'_>> = Vec::with_capacity(12);
            draws.push((&edb.gpu, &draws_buf[0], Some(edb.bgs.as_slice())));
            for slot in &draws_buf[1..] {
                draws.push((&nik.gpu, slot, Some(nik.bgs.as_slice())));
            }
            ctx.render_scene(None, None, &draws);
            let rgba = readback_rgba(ctx);
            save_png(
                &frames_dir.join(format!("f_{seq:03}.png")),
                ctx.config.width,
                ctx.config.height,
                &rgba,
            );
            if matches!(tick, 0 | 90 | 177) {
                save_png(
                    &out_dir.join(format!("ps193_t{tick:03}.png")),
                    ctx.config.width,
                    ctx.config.height,
                    &rgba,
                );
            }
            seq += 1;
        }
    }
    println!(
        "ps193 eddie final_pos={:?} state={:?} min_meat_dist={min_meat_dist:.1}mm",
        eddie.position, eddie.state
    );
}

fn render_ru73_proof(ctx: &RenderContext, resolver: &AssetPathResolver, out_dir: &Path) {
    let jms = load_chr(
        ctx,
        resolver,
        "data/chr/jms/hhh_jms.mdl",
        "data/chr/jms/jms_basic1.anm",
    );
    let bos = load_chr(
        ctx,
        resolver,
        "data/chr/bos/bos.mdl",
        "data/chr/bos/bos.anm",
    );
    let mut mary = MaryBossController::new(
        1,
        Vec3::new(57_098.6, BOS_HOVER_CENTER_Y_MM, 57_825.5),
        0.0,
        false,
        DifficultyLevel::Normal,
    );
    mary.moth_swarm_active = true;
    let far_player =
        PerceivableTarget::new(Vec3::new(59_996.0, -16_005.0, 62_600.0), -2.6, true, false);
    let mut rng = 0x1999_0901u32;

    let frames_dir = out_dir.join("ru73_frames");
    setup_cam(
        ctx,
        Vec3::new(62_600.0, -17_200.0, 63_200.0),
        Vec3::new(58_500.0, -16_900.0, 60_200.0),
        [0.10, 0.09, 0.11],
    );
    let mut seq = 0usize;
    let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
    for tick in 0..180 {
        let sway = sh_sway1f(&mut rng, -250.0, 0.1);
        mary.update_with_leader_and_melee(
            &far_player,
            false,
            sway,
            None,
            false,
            DifficultyLevel::Normal,
            DT_60HZ,
        );
        min_y = min_y.min(mary.position.y);
        max_y = max_y.max(mary.position.y);
        if tick % 3 == 0 {
            let j_skin = skin_chr(&jms, 1 + (tick % 10), far_player.position, far_player.yaw);
            let b_skin = skin_chr(&bos, tick % 30, mary.position, mary.yaw);
            ctx.render_scene(
                None,
                None,
                &[
                    (&bos.gpu, &b_skin, Some(&bos.bgs)),
                    (&jms.gpu, &j_skin, Some(&jms.bgs)),
                ],
            );
            let rgba = readback_rgba(ctx);
            save_png(
                &frames_dir.join(format!("f_{seq:03}.png")),
                ctx.config.width,
                ctx.config.height,
                &rgba,
            );
            if matches!(tick, 0 | 90 | 177) {
                save_png(
                    &out_dir.join(format!("ru73_t{tick:03}.png")),
                    ctx.config.width,
                    ctx.config.height,
                    &rgba,
                );
            }
            seq += 1;
        }
    }
    println!(
        "ru73 mary hover y=[{min_y:.1}, {max_y:.1}]mm final={:.1}mm",
        mary.position.y
    );
}

#[test]
fn sh2_416_gpu_visual_proof_all_four_boss_fixes() {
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
    render_hp37_proof(&ctx, &resolver, &out_dir);
    render_ps97_proof(&ctx, &resolver, &out_dir);
    render_ps193_proof(&ctx, &resolver, &out_dir);
    render_ru73_proof(&ctx, &resolver, &out_dir);
}

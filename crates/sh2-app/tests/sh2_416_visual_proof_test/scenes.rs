//! Per-room Layer 4 proof scenes for `SH2-416` (`hp37`, `ps97`, `ps193`, `ru73`).

use std::path::Path;
use std::sync::Arc;

use glam::Vec3;
use sh2_assets::formats::cld::parse_cld;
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
use sh2_renderer::skeletal::GpuSkeletalMesh;
use sh2_renderer::RenderContext;

use crate::harness::{load_chr, readback_rgba, save_png, setup_cam, skin_chr, DT_60HZ};

pub(crate) fn render_hp37_proof(ctx: &RenderContext, resolver: &AssetPathResolver, out_dir: &Path) {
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

pub(crate) fn render_ps97_proof(ctx: &RenderContext, resolver: &AssetPathResolver, out_dir: &Path) {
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

pub(crate) fn render_ps193_proof(
    ctx: &RenderContext,
    resolver: &AssetPathResolver,
    out_dir: &Path,
) {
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

pub(crate) fn render_ru73_proof(ctx: &RenderContext, resolver: &AssetPathResolver, out_dir: &Path) {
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

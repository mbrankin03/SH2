//! Standalone Layer 4 headless GPU visual proof for `SH2-417`:
//! 1. `ru37` Mandarins (`chr/arm`) live 600 mm cylinder separation + walls-only `.cld` clamping
//!    + alternating crawl/strike animation (`ru37_mandarins_00..59.png` + strip).
//! 2. `red_taiketsu` (`demo_no = 84`) `oni_2_pos` offset `+2441` stabbing motion frames `928..=1227`
//!    (`red_taiketsu_00..59.png`) plus side-by-side BEFORE (`offset=0`) vs AFTER (`offset=+2441`).
//! 3. `red_ceo` (`demo_no = 85`) `oni_2_pos` offset `+170` at frame `85` (`red_ceo_f85.png`).
//! 4. Post-cutscene `ru25` Twin PH bosses (`sub_type=6`) vs dead corpses (`sub_type=13`, frame `358`).
//!
//! Outputs PNG frames only when `SH2_417_PROOF_DIR` is set.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv, evaluate_pose, parse_anm, AnimationFile,
};
use sh2_assets::formats::cld::parse_cld;
use sh2_assets::formats::demo::parse_demo_dds;
use sh2_assets::formats::map::{parse_map, MapFile};
use sh2_assets::formats::mdls::{parse_mdl, ModelFile};
use sh2_core::ai::creatures::mandarin::MandarinController;
use sh2_core::ai::sensory::DifficultyLevel;
use sh2_core::ai::{ActiveEnemy, AiSubsystem, EnemyActor};
use sh2_core::collision::CollisionWorld;
use sh2_core::combat::CombatArena;
use sh2_core::cutscene::{find_drama_demo_by_id, DramaDemoPlayer};
use sh2_core::events::stage_programs::act2_hotel::{
    STG44_TWIN_PH_BOSS_SPAWNS, STG44_TWIN_PH_DEAD_SPAWNS,
};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::post::PostUniforms;
use sh2_renderer::skeletal::{dilate_transparent_border_rgb, GpuSkeletalMesh};
use sh2_renderer::{
    perspective_rh_reverse_z, prepare_map_texture_cpu, GpuMap, RenderContext, RendererConfig,
    SkeletalDrawItem,
};

const W: u32 = 512;
const H: u32 = 384;

fn proof_out_dir() -> Option<PathBuf> {
    std::env::var_os("SH2_417_PROOF_DIR").map(PathBuf::from)
}

fn retail_data_dir() -> Option<PathBuf> {
    [
        PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data"),
        PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data"),
    ]
    .into_iter()
    .find(|p| p.join("bg/ru/ru37.map").is_file() && p.join("bg/ru/ru25.map").is_file())
}

struct LoadedRig {
    mdl: ModelFile,
    anm: AnimationFile,
    bind: Vec<[[f32; 4]; 4]>,
    gpu: GpuSkeletalMesh,
    bgs: Vec<Arc<wgpu::BindGroup>>,
}

fn load_rig(ctx: &RenderContext, data: &Path, mdl_rel: &str, anm_rel: &str) -> LoadedRig {
    let mdl = parse_mdl(&std::fs::read(data.join(mdl_rel)).expect("read mdl")).expect("parse mdl");
    let anm = parse_anm(
        &std::fs::read(data.join(anm_rel)).expect("read anm"),
        mdl.bone_count,
        &mdl.parents,
    )
    .expect("parse anm");
    let bind = compute_bind_locals(&mdl.parents, &mdl.initial_matrices);
    let mut gpu = ctx.compile_skeletal_mesh(&mdl);
    let mut unique_tids: Vec<u16> = mdl.primitives.iter().map(|p| p.texture_index).collect();
    unique_tids.sort_unstable();
    unique_tids.dedup();
    let mut bgs = Vec::with_capacity(unique_tids.len());
    for &raw in &unique_tids {
        let tid = u32::from(raw);
        if let Some(tex) = mdl.textures.get(&tid) {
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
        if let Ok(slot) = unique_tids.binary_search(&pr.texture_index) {
            pr.texture_index = slot as u16;
        }
    }
    LoadedRig {
        mdl,
        anm,
        bind,
        gpu,
        bgs,
    }
}

fn build_map_gpu(
    ctx: &RenderContext,
    data: &Path,
    map_rel: &str,
    name: &str,
) -> (GpuMap, Vec<Arc<wgpu::BindGroup>>) {
    let map: MapFile =
        parse_map(&std::fs::read(data.join(map_rel)).expect("read map"), name).expect("parse map");
    let gpu = GpuMap::from_map(&ctx.device, &map);
    let mut cache: HashMap<u32, Arc<wgpu::BindGroup>> = HashMap::new();
    for mat in &map.materials {
        let tid = u32::from(mat.texture_id);
        if tid != 0 && !cache.contains_key(&tid) {
            if let Some(tex) = map.textures.get(&tid) {
                if let Ok(rgba) = tex.to_rgba() {
                    let (wu, wv) = map.texture_uv_wrap_axes(tid);
                    let prep = prepare_map_texture_cpu(
                        tex.width as u32,
                        tex.height as u32,
                        &rgba,
                        ctx.supports_bc_compression(),
                    );
                    cache.insert(
                        tid,
                        ctx.upload_prepared_texture_bind_group_with_wrap(&prep, wu, wv, None),
                    );
                }
            }
        }
    }
    let bgs = map
        .materials
        .iter()
        .map(|m| {
            cache
                .get(&u32::from(m.texture_id))
                .cloned()
                .unwrap_or_else(|| Arc::clone(&ctx.default_texture_bind_group))
        })
        .collect();
    (gpu, bgs)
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

fn world_mat_yaw(pos: Vec3, yaw: f32) -> [[f32; 4]; 4] {
    (Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw))
        .transpose()
        .to_cols_array_2d()
}

fn skin_rig(rig: &LoadedRig, frame_idx: usize, world_rm: [[f32; 4]; 4]) -> Vec<[[f32; 4]; 4]> {
    let fi = frame_idx.min(rig.anm.frames.len().saturating_sub(1));
    let pose = evaluate_pose(&rig.mdl.parents, &rig.bind, &rig.anm.frames[fi]);
    let mut skin = compute_skin_matrices_with_inv(&pose, &rig.mdl.inv_initial_matrices);
    for m in &mut skin {
        *m = mul_row_major(&world_rm, m);
    }
    skin
}

fn set_cam(ctx: &RenderContext, eye: Vec3, target: Vec3, fov_rad: f32) {
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let proj = perspective_rh_reverse_z(fov_rad, W as f32 / H as f32, 20.0, 40_000.0);
    ctx.update_fog(&FogUniforms {
        fog_color: [0.05, 0.05, 0.06, 1.0],
        ..Default::default()
    });
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        motion_blur_strength: 0.0,
        flags: 0,
        ..Default::default()
    });
    ctx.update_camera_with_mode(proj * view, proj.inverse(), eye, 3.0);
    let dir = (target - eye).normalize_or_zero();
    ctx.update_spotlight(&SpotlightUniforms {
        position: [eye.x, eye.y - 600.0, eye.z, 1.0],
        direction_inner: [dir.x, dir.y, dir.z, 0.65],
        color_outer: [2.4, 2.2, 2.0, 0.25],
        ambient_tint: [1.35, 1.30, 1.25, 1.0],
        ..Default::default()
    });
}

fn readback(ctx: &RenderContext) -> Vec<u8> {
    let unpadded = W * 4;
    let padded = unpadded.div_ceil(256) * 256;
    let buf = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-417 Readback"),
        size: u64::from(padded * H),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-417 Enc"),
        });
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &ctx.ldr_output_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(H),
            },
        },
        wgpu::Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
    );
    ctx.queue.submit(Some(enc.finish()));
    let slice = buf.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv().unwrap().unwrap();
    let mapped = slice.get_mapped_range().expect("mapped range");
    let mut out = vec![0u8; (unpadded * H) as usize];
    for row in 0..H as usize {
        out[row * unpadded as usize..(row + 1) * unpadded as usize].copy_from_slice(
            &mapped[row * padded as usize..row * padded as usize + unpadded as usize],
        );
    }
    drop(mapped);
    buf.unmap();
    out
}

fn save_png(dir: &Path, name: &str, w: u32, h: u32, rgba: &[u8]) {
    std::fs::create_dir_all(dir).expect("create proof dir");
    image::RgbaImage::from_raw(w, h, rgba.to_vec())
        .expect("rgba image")
        .save(dir.join(name))
        .expect("save png");
}

fn stitch_h(panels: &[&[u8]]) -> Vec<u8> {
    let tw = W * panels.len() as u32;
    let mut out = vec![0u8; (tw * H * 4) as usize];
    let rb = (W * 4) as usize;
    for y in 0..H as usize {
        for (i, p) in panels.iter().enumerate() {
            let dst = y * (tw * 4) as usize + i * rb;
            out[dst..dst + rb].copy_from_slice(&p[y * rb..(y + 1) * rb]);
            if i > 0 {
                out[dst..dst + 4].copy_from_slice(&[200, 180, 90, 255]);
            }
        }
    }
    out
}

fn render_demo_frame(
    ctx: &RenderContext,
    map: (&GpuMap, &[Arc<wgpu::BindGroup>]),
    player: &mut DramaDemoPlayer,
    oni_rig: &LoadedRig,
    dmr_rig: Option<&LoadedRig>,
    scene_frame: f32,
    oni2_offset_override: Option<u16>,
) -> Vec<u8> {
    player.seek_to_frame(scene_frame, false);
    let cam = &player.camera;
    set_cam(ctx, cam.eye, cam.interest, cam.fov_y_radians);

    let mut skins = Vec::new();
    let mut items: Vec<SkeletalDrawItem<'_>> = Vec::new();
    for actor in &player.actors {
        if !actor.visible {
            continue;
        }
        let nm = actor.actor_name.trim_matches('\0').trim();
        let is_oni = nm.eq_ignore_ascii_case("oni_1_pos") || nm.eq_ignore_ascii_case("oni_2_pos");
        let is_dmr = nm.eq_ignore_ascii_case("dmr_pos");
        if !is_oni && !(is_dmr && dmr_rig.is_some()) {
            continue;
        }
        let off = if nm.eq_ignore_ascii_case("oni_2_pos") {
            oni2_offset_override.unwrap_or(actor.anm_frame_offset)
        } else {
            actor.anm_frame_offset
        };
        let rig = if is_oni { oni_rig } else { dmr_rig.unwrap() };
        let fi = (scene_frame.max(0.0) + f32::from(off)).floor() as usize;
        skins.push((is_oni, skin_rig(rig, fi, actor.world_matrix_row_major())));
    }
    for (is_oni, skin) in &skins {
        let rig = if *is_oni { oni_rig } else { dmr_rig.unwrap() };
        items.push((&rig.gpu, skin.as_slice(), Some(rig.bgs.as_slice())));
    }
    ctx.render_scene(Some(map.0), Some(map.1), &items);
    readback(ctx)
}

#[test]
fn sh2_417_gpu_visual_proof() {
    let Some(data) = retail_data_dir() else {
        eprintln!("Skipping SH2-417 visual proof: retail data missing");
        return;
    };
    let out_dir = proof_out_dir();
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: W,
        height: H,
        ..Default::default()
    }) else {
        eprintln!("Skipping SH2-417 visual proof: no GPU adapter");
        return;
    };
    ctx.set_room_clear_color(false, Some([8, 8, 10, 255]));

    // 1. ru37 Mandarins live separation + walls-only clamp + alternating animation (60 frames @ 30fps).
    let (ru37_gpu, ru37_bgs) = build_map_gpu(&ctx, &data, "bg/ru/ru37.map", "ru37");
    let cld = parse_cld(&std::fs::read(data.join("bg/ru/ru37.cld")).unwrap()).unwrap();
    let world = CollisionWorld::from_cld(&cld);
    let arm_rig = load_rig(&ctx, &data, "chr/arm/arm.mdl", "chr/arm/arm.anm");

    let mut ai = AiSubsystem::default();
    ai.difficulty = DifficultyLevel::Normal;
    ai.enemies.push(EnemyActor::new(ActiveEnemy::Mandarin(
        MandarinController::new(
            234,
            Vec3::new(-16_000.0, 0.0, 60_800.0),
            0.0,
            DifficultyLevel::Normal,
        ),
    )));
    ai.enemies.push(EnemyActor::new(ActiveEnemy::Mandarin(
        MandarinController::new(
            235,
            Vec3::new(-16_150.0, 0.0, 60_800.0),
            0.0,
            DifficultyLevel::Normal,
        ),
    )));
    let mut arena = CombatArena::new();
    arena.ai = ai;
    arena.player_position = Vec3::new(-15_500.0, 0.0, 60_800.0);

    let mut strip_panels = Vec::new();
    let mut sep_end = 0.0_f32;
    for step in 0..120usize {
        arena.ai.update_filtered_with_collision(
            arena.player_position,
            -std::f32::consts::FRAC_PI_2,
            true,
            false,
            false,
            None,
            Some(&world),
            1.0 / 60.0,
        );
        arena.resolve_character_separations_with_collision(Some(&world));
        let p0 = arena.ai.enemies[0].position();
        let p1 = arena.ai.enemies[1].position();
        sep_end = Vec3::new(p1.x - p0.x, 0.0, p1.z - p0.z).length();
        if step % 2 == 0 {
            let fi_idx = step / 2;
            let eye = Vec3::new(-15_200.0, -1_400.0, 60_800.0);
            let target = Vec3::new(-16_150.0, 800.0, 60_800.0);
            set_cam(&ctx, eye, target, 60.0_f32.to_radians());
            let s0 = skin_rig(
                &arm_rig,
                arena.ai.enemies[0].anim().current_frame_index() as usize,
                world_mat_yaw(p0, arena.ai.enemies[0].yaw()),
            );
            let s1 = skin_rig(
                &arm_rig,
                arena.ai.enemies[1].anim().current_frame_index() as usize,
                world_mat_yaw(p1, arena.ai.enemies[1].yaw()),
            );
            ctx.render_scene(
                Some(&ru37_gpu),
                Some(&ru37_bgs),
                &[
                    (&arm_rig.gpu, s0.as_slice(), Some(arm_rig.bgs.as_slice())),
                    (&arm_rig.gpu, s1.as_slice(), Some(arm_rig.bgs.as_slice())),
                ],
            );
            let rgba = readback(&ctx);
            if fi_idx == 0 {
                let lit = rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|p| p[0] > 30 || p[1] > 30 || p[2] > 30)
                    .count();
                assert!(
                    lit > 1000,
                    "ru37 Mandarin frame 0 must not be blank (lit={lit})"
                );
            }
            if let Some(dir) = &out_dir {
                save_png(dir, &format!("ru37_mandarins_{fi_idx:02}.png"), W, H, &rgba);
            }
            if matches!(fi_idx, 0 | 20 | 40 | 59) {
                strip_panels.push(rgba);
            }
        }
    }
    assert!(
        sep_end >= 595.0,
        "ru37 final separation {sep_end:.2} mm < 595 mm"
    );
    if let Some(dir) = &out_dir {
        let refs: Vec<&[u8]> = strip_panels.iter().map(|v| v.as_slice()).collect();
        save_png(dir, "ru37_mandarins_strip.png", W * 4, H, &stitch_h(&refs));
    }

    // 2. ru25 red_taiketsu (`demo 84`) frames 928..=1227 step 5 + before/after at frame 1050.
    let (ru25_gpu, ru25_bgs) = build_map_gpu(&ctx, &data, "bg/ru/ru25.map", "ru25");
    let oni_tk = load_rig(&ctx, &data, "chr/oni/oni.mdl", "demo/red_taiketsu/oni.anm");
    let dmr_tk = load_rig(&ctx, &data, "chr/item/dmr.mdl", "demo/red_taiketsu/dmr.anm");
    let tk_info = find_drama_demo_by_id("red_taiketsu").unwrap();
    let tk_dds =
        parse_demo_dds(&std::fs::read(data.join("demo/red_taiketsu/red_taiketsu.dds")).unwrap())
            .unwrap();
    let mut tk_player = DramaDemoPlayer::new(*tk_info, tk_dds, false);

    let before = render_demo_frame(
        &ctx,
        (&ru25_gpu, &ru25_bgs),
        &mut tk_player,
        &oni_tk,
        Some(&dmr_tk),
        1050.0,
        Some(0),
    );
    let after = render_demo_frame(
        &ctx,
        (&ru25_gpu, &ru25_bgs),
        &mut tk_player,
        &oni_tk,
        Some(&dmr_tk),
        1050.0,
        None,
    );
    let diff = before
        .as_chunks::<4>()
        .0
        .iter()
        .zip(after.as_chunks::<4>().0.iter())
        .filter(|(a, b)| {
            a[0].abs_diff(b[0]) > 6 || a[1].abs_diff(b[1]) > 6 || a[2].abs_diff(b[2]) > 6
        })
        .count();
    assert!(
        diff > 500,
        "red_taiketsu oni_2_pos offset +2441 must visibly change frame 1050 (diff={diff})"
    );
    if let Some(dir) = &out_dir {
        save_png(
            dir,
            "red_taiketsu_f1050_before_after.png",
            W * 2,
            H,
            &stitch_h(&[&before, &after]),
        );
        for i in 0..60usize {
            let f = 928.0 + (i as f32) * 5.0;
            let rgba = render_demo_frame(
                &ctx,
                (&ru25_gpu, &ru25_bgs),
                &mut tk_player,
                &oni_tk,
                Some(&dmr_tk),
                f,
                None,
            );
            save_png(dir, &format!("red_taiketsu_{i:02}.png"), W, H, &rgba);
        }
    }

    // 3. ru25 red_ceo (`demo 85`) frame 85 (`oni_2_pos` offset +170).
    let oni_ceo = load_rig(&ctx, &data, "chr/oni/oni.mdl", "demo/red_ceo/oni.anm");
    let ceo_info = find_drama_demo_by_id("red_ceo").unwrap();
    let ceo_dds =
        parse_demo_dds(&std::fs::read(data.join("demo/red_ceo/red_ceo.dds")).unwrap()).unwrap();
    let mut ceo_player = DramaDemoPlayer::new(*ceo_info, ceo_dds, false);
    let ceo_img = render_demo_frame(
        &ctx,
        (&ru25_gpu, &ru25_bgs),
        &mut ceo_player,
        &oni_ceo,
        None,
        85.0,
        None,
    );
    if let Some(dir) = &out_dir {
        save_png(dir, "red_ceo_f85.png", W, H, &ceo_img);
    }

    // 4. Post-cutscene ru25 Twin PH boss spawns (`sub_type=6`) vs dead corpses (`sub_type=13`, f=358).
    let oni_game = load_rig(&ctx, &data, "chr/oni/oni.mdl", "chr/oni/oni.anm");
    set_cam(
        &ctx,
        Vec3::new(-20_022.0, -1_200.0, 20_000.0),
        Vec3::new(-20_000.0, -800.0, 22_700.0),
        55.0_f32.to_radians(),
    );
    let b0 = skin_rig(
        &oni_game,
        0,
        world_mat_yaw(
            Vec3::from_array(STG44_TWIN_PH_BOSS_SPAWNS[0].position_mm),
            STG44_TWIN_PH_BOSS_SPAWNS[0].yaw_rad,
        ),
    );
    let b1 = skin_rig(
        &oni_game,
        0,
        world_mat_yaw(
            Vec3::from_array(STG44_TWIN_PH_BOSS_SPAWNS[1].position_mm),
            STG44_TWIN_PH_BOSS_SPAWNS[1].yaw_rad,
        ),
    );
    ctx.render_scene(
        Some(&ru25_gpu),
        Some(&ru25_bgs),
        &[
            (&oni_game.gpu, b0.as_slice(), Some(oni_game.bgs.as_slice())),
            (&oni_game.gpu, b1.as_slice(), Some(oni_game.bgs.as_slice())),
        ],
    );
    let boss_img = readback(&ctx);

    let d0 = skin_rig(
        &oni_game,
        358,
        world_mat_yaw(
            Vec3::from_array(STG44_TWIN_PH_DEAD_SPAWNS[0].position_mm),
            STG44_TWIN_PH_DEAD_SPAWNS[0].yaw_rad,
        ),
    );
    let d1 = skin_rig(
        &oni_game,
        358,
        world_mat_yaw(
            Vec3::from_array(STG44_TWIN_PH_DEAD_SPAWNS[1].position_mm),
            STG44_TWIN_PH_DEAD_SPAWNS[1].yaw_rad,
        ),
    );
    ctx.render_scene(
        Some(&ru25_gpu),
        Some(&ru25_bgs),
        &[
            (&oni_game.gpu, d0.as_slice(), Some(oni_game.bgs.as_slice())),
            (&oni_game.gpu, d1.as_slice(), Some(oni_game.bgs.as_slice())),
        ],
    );
    let corpse_img = readback(&ctx);
    if let Some(dir) = &out_dir {
        save_png(
            dir,
            "ru25_boss_and_corpses.png",
            W * 2,
            H,
            &stitch_h(&[&boss_img, &corpse_img]),
        );
    }
}

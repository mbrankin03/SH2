//! `SH2-524` Layer 4 offscreen visual proof for `hp170` (Stage 22, Room `0x49`, Brookhaven
//! Otherworld 1F Garden) immediately after `go_to_ura_b` (#43):
//! - Authentic retail spawn pose (`0x008d73a4`: `[-68146.0, 0.0, -299992.0625]`, yaw `-PI/2`).
//! - Authentic `hp170.cam` Record 0 camera (`fov_scr_z = 384.0`) & `hp170` fog (`3000..7500`).
//! - Retail 32 rain particles (`sh2pc.exe` `FUN_004ee9a0(0x20, 0)` `0x0058bdc0` / `0x0058c066`).
//!
//! Run with `SH2_524_PROOF_DIR=<dir> cargo test -p sh2-app --test sh2_524_visual_proof -- --nocapture`
//! to save `hp170_post_go_to_ura_b_rain.png`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::{Mat4, Vec3};
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv, evaluate_pose, parse_anm,
};
use sh2_assets::formats::cam::parse_cam;
use sh2_assets::formats::map::parse_map;
use sh2_assets::formats::mdls::parse_mdl;
use sh2_core::camera::kinematics::fov_y_from_ps2_projection_unclamped;
use sh2_core::campaign::cutscene_handoff::{
    STG22_GO_TO_URA_B_POST_POS_MM, STG22_GO_TO_URA_B_POST_YAW_RAD,
};
use sh2_core::effects::{compute_ps2_rain_alpha, FxRng, RainDropSystem, RainSegment};
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;
use sh2_renderer::effects::{GpuRainSegment, RainUniforms};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::post::PostUniforms;
use sh2_renderer::skeletal::dilate_transparent_border_rgb;
use sh2_renderer::{
    perspective_rh_reverse_z, prepare_map_texture_cpu, GpuMap, RenderContext, RendererConfig,
};

const W: u32 = 960;
const H: u32 = 540;
/// Retail Stage 22 `EvInit`/`EvMain` (`0x0058bdd5` / `0x0058c066`): 32 rain particles.
const STG22_RAIN_COUNT: usize = 32;

fn retail_data_dir() -> Option<PathBuf> {
    [
        PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data"),
        PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data"),
    ]
    .into_iter()
    .find(|p| p.join("bg/hp/hp170.map").is_file() && p.join("bg/hp/hp170.cam").is_file())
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

fn build_map(ctx: &RenderContext, data: &Path) -> (GpuMap, Vec<Arc<wgpu::BindGroup>>) {
    let map = parse_map(
        &std::fs::read(data.join("bg/hp/hp170.map")).unwrap(),
        "hp170",
    )
    .unwrap();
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

fn readback_rgba(ctx: &RenderContext) -> Vec<u8> {
    let unpadded = W * 4;
    let padded = unpadded.div_ceil(256) * 256;
    let buf = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-524 Readback"),
        size: u64::from(padded * H),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-524 Enc"),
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
    let mapped = slice.get_mapped_range().expect("map");
    let mut out = Vec::with_capacity((unpadded * H) as usize);
    for row in 0..H as usize {
        let start = row * padded as usize;
        out.extend_from_slice(&mapped[start..start + unpadded as usize]);
    }
    drop(mapped);
    buf.unmap();
    out
}

#[test]
fn sh2_524_hp170_post_transition_rain_and_camera_visual_proof() {
    let Some(data) = retail_data_dir() else {
        eprintln!("Skipping SH2-524 visual proof: retail data dir absent");
        return;
    };
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: W,
        height: H,
        ..Default::default()
    }) else {
        eprintln!("Skipping SH2-524 visual proof: no headless GPU adapter");
        return;
    };

    let (hp170_gpu, hp170_bgs) = build_map(&ctx, &data);

    // Load James (`hll_jms.mdl` + `jms_basic1.anm`).
    let mdl = parse_mdl(&std::fs::read(data.join("chr/jms/hll_jms.mdl")).unwrap()).unwrap();
    let anm = parse_anm(
        &std::fs::read(data.join("chr/jms/jms_basic1.anm")).unwrap(),
        mdl.bone_count,
        &mdl.parents,
    )
    .unwrap();
    let bind = compute_bind_locals(&mdl.parents, &mdl.initial_matrices);
    let mut jms_gpu = ctx.compile_skeletal_mesh(&mdl);
    let mut tids: Vec<u16> = mdl.primitives.iter().map(|p| p.texture_index).collect();
    tids.sort_unstable();
    tids.dedup();
    let mut jms_bgs = Vec::with_capacity(tids.len());
    for &raw in &tids {
        let tid = u32::from(raw);
        if let Some(tex) = mdl.textures.get(&tid) {
            if let Ok(mut rgba) = tex.to_rgba() {
                dilate_transparent_border_rgb(tex.width as u32, tex.height as u32, &mut rgba, 2);
                jms_bgs.push(ctx.create_texture_bind_group(
                    tex.width as u32,
                    tex.height as u32,
                    &rgba,
                    None,
                ));
                continue;
            }
        }
        jms_bgs.push(Arc::clone(&ctx.default_texture_bind_group));
    }
    for pr in &mut jms_gpu.primitives {
        if let Ok(slot) = tids.binary_search(&pr.texture_index) {
            pr.texture_index = slot as u16;
        }
    }

    // Evaluate authentic `hp170.cam` Record 0 at `STG22_GO_TO_URA_B_POST_POS_MM`, yaw `-PI/2`.
    let cam_file = parse_cam(&std::fs::read(data.join("bg/hp/hp170.cam")).unwrap()).unwrap();
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 22;
    sim.scenario.current_room = "hp170".to_string();
    sim.camera.cam_file = Some(cam_file);
    let jpos = Vec3::from_array(STG22_GO_TO_URA_B_POST_POS_MM);
    sim.snap_player_transform(jpos, STG22_GO_TO_URA_B_POST_YAW_RAD);
    sim.ground_player_and_reset_cameras_on_room_load();

    let cam_eye = sim.camera.curr_snapshot.eye;
    let cam_target = sim.camera.curr_snapshot.target;
    let fov_y = fov_y_from_ps2_projection_unclamped(384.0);
    let view = Mat4::look_at_rh(cam_eye, cam_target, Vec3::NEG_Y);
    let proj = perspective_rh_reverse_z(fov_y, W as f32 / H as f32, 20.0, 40_000.0);
    ctx.update_camera_with_mode(proj * view, proj.inverse(), cam_eye, 3.0);

    // Authentic `hp170` Otherworld courtyard fog (`3000..7500`, live retail capture verified).
    ctx.update_fog(&FogUniforms {
        fog_color: [0.06, 0.07, 0.08, 1.0],
        fog_near: 3000.0,
        fog_far: 7500.0,
        ..Default::default()
    });
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        motion_blur_strength: 0.0,
        flags: 0,
        ..Default::default()
    });

    let flash_dir = Vec3::new(
        STG22_GO_TO_URA_B_POST_YAW_RAD.sin(),
        0.05,
        STG22_GO_TO_URA_B_POST_YAW_RAD.cos(),
    )
    .normalize();
    ctx.update_spotlight(&SpotlightUniforms {
        position: [jpos.x, jpos.y - 1200.0, jpos.z, 1.0],
        direction_inner: [flash_dir.x, flash_dir.y, flash_dir.z, 0.65],
        color_outer: [2.2, 2.1, 2.0, 0.25],
        ambient_tint: [0.95, 1.0, 1.1, 1.0],
        ..Default::default()
    });

    // Spawn the retail 32 rain particles (`FUN_004ee9a0(0x20, 0)`) and step 15 frames so streaks
    // and ground splashes populate the `hp170` courtyard view.
    let mut rain = RainDropSystem::default();
    let mut rng = FxRng::new(0x5348_0524);
    let cam_fwd = (cam_target - cam_eye).normalize_or_zero();
    let cam_yaw = cam_fwd.x.atan2(cam_fwd.z);
    rain.spawn_around_yaw(cam_eye, cam_yaw, STG22_RAIN_COUNT, &mut rng);
    for _ in 0..15 {
        rain.step_with_yaw(cam_eye, cam_yaw, jpos.y, 1.0 / 30.0, &mut rng);
    }
    let mut segs: Vec<RainSegment> = Vec::new();
    rain.collect_segments_into(&mut segs);
    assert!(
        segs.len() >= STG22_RAIN_COUNT,
        "expected >= 32 rain segments, got {}",
        segs.len()
    );
    let gpu_segs: Vec<GpuRainSegment> = segs
        .iter()
        .map(|s| {
            let alpha = compute_ps2_rain_alpha(true, 0.85, 0.5, 48.0);
            GpuRainSegment::from_segment(s, alpha)
        })
        .collect();
    let rain_u = RainUniforms::new_with_viewport(jpos, flash_dir, true, true, W as f32, H as f32);
    ctx.update_rain_particles(&rain_u, &gpu_segs);

    // Skin James at `STG22_GO_TO_URA_B_POST_POS_MM` with yaw `-PI/2`.
    let pose = evaluate_pose(&mdl.parents, &bind, &anm.frames[0]);
    let world_rm = (Mat4::from_translation(jpos)
        * Mat4::from_rotation_y(STG22_GO_TO_URA_B_POST_YAW_RAD))
    .transpose()
    .to_cols_array_2d();
    let mut skin = compute_skin_matrices_with_inv(&pose, &mdl.inv_initial_matrices);
    for m in &mut skin {
        *m = mul_row_major(&world_rm, m);
    }

    ctx.render_scene(
        Some(&hp170_gpu),
        Some(&hp170_bgs),
        &[(&jms_gpu, skin.as_slice(), Some(jms_bgs.as_slice()))],
    );
    let rgba = readback_rgba(&ctx);
    let non_black = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] > 4 || p[1] > 4 || p[2] > 4)
        .count();
    assert!(
        non_black > 1000,
        "rendered hp170 frame was unexpectedly black"
    );

    if let Some(out_dir) = std::env::var_os("SH2_524_PROOF_DIR").map(PathBuf::from) {
        std::fs::create_dir_all(&out_dir).expect("mkdir");
        let path = out_dir.join("hp170_post_go_to_ura_b_rain.png");
        image::save_buffer(&path, &rgba, W, H, image::ColorType::Rgba8).expect("save png");
        eprintln!("Saved SH2-524 visual proof: {}", path.display());
    }
}

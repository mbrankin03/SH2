//! Layer 4 offscreen visual proof test for *Born from a Wish* (`Stages 53..=58`, Jira `SH2-252`).
//!
//! Renders real retail BFaW rooms (`th09`, `ma01`, `ma61`, `ma65`, `ap108`) with playable Maria
//! (`data/chr2/mar/lxx_mar.mdl` + `xmar_wpnone.anm`) and composites the real retail Gravestone
//! cutaway (`data/pic/add/p_teien.tex` + `add/teien2.tex`) driven by `WishGravestonePuzzle`.
//! Writes PNG snapshots when `SH2_PREVIEW_OUT` is set.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv_into, evaluate_pose_into, parse_anm,
};
use sh2_assets::formats::cam::parse_cam;
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::formats::texture::TextureLoader;
use sh2_core::cutaway::CutawayOverlayEngine;
use sh2_core::events::stages_act2::{
    BoardRotation, GravestoneBoard, WishGravestonePuzzle, ITEM_BLACK_BOARD, ITEM_RED_BOARD,
    ITEM_WHITE_BOARD,
};
use sh2_core::events::{EventFlags, PuzzleState};
use sh2_core::inventory::InventoryManager;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::{GpuMap, GpuSkeletalMesh, RenderContext, RendererConfig};

use super::harness::{mean_luma, readback_ldr_rgba8, save_png_rgba};

fn game_root() -> Option<PathBuf> {
    let p = PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    p.exists().then_some(p)
}

#[allow(clippy::too_many_arguments)]
fn render_bfw_room_snapshot(
    ctx: &RenderContext,
    root: &Path,
    loader: &TextureLoader,
    map_rel: &str,
    cam_rel: &str,
    stage_name: &str,
    skip_cam_matches: usize,
    maria_mesh: &GpuSkeletalMesh,
    maria_bgs: &[Arc<wgpu::BindGroup>],
    maria_base_skin: &[[[f32; 4]; 4]],
    out_path: Option<&Path>,
) -> f32 {
    let map = loader
        .load_vanilla_map(map_rel, stage_name)
        .unwrap_or_else(|e| panic!("load {map_rel}: {e}"));
    let gpu_map = GpuMap::from_map(&ctx.device, &map);
    let mut map_bgs: Vec<Arc<wgpu::BindGroup>> = Vec::with_capacity(map.materials.len());
    for mat in &map.materials {
        let bg = if let Some(tex) = map.textures.get(&u32::from(mat.texture_id)) {
            if let Ok(rgba) = tex.to_rgba() {
                ctx.create_texture_bind_group(
                    tex.width as u32,
                    tex.height as u32,
                    &rgba,
                    Some(&format!("{stage_name}_mat_{}", map_bgs.len())),
                )
            } else {
                Arc::clone(&ctx.default_texture_bind_group)
            }
        } else {
            Arc::clone(&ctx.default_texture_bind_group)
        };
        map_bgs.push(bg);
    }

    // Compute `.map` bounds so we pick a `.cam` record whose switch & camera areas sit inside this room.
    let (mut min_x, mut max_x, mut min_y, mut max_y, mut min_z, mut max_z) =
        (f32::MAX, f32::MIN, f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for b in &map.batches {
        for pos in &b.positions {
            min_x = min_x.min(pos[0]);
            max_x = max_x.max(pos[0]);
            min_y = min_y.min(pos[1]);
            max_y = max_y.max(pos[1]);
            min_z = min_z.min(pos[2]);
            max_z = max_z.max(pos[2]);
        }
    }
    let _ = min_y;
    // Use authentic retail `.cam` slot bounds from disk so the camera is always inside the room
    // looking at Maria on the walkable floor.
    let cam_bytes = std::fs::read(root.join("data").join(cam_rel))
        .unwrap_or_else(|e| panic!("read {cam_rel}: {e}"));
    let cam_file = parse_cam(&cam_bytes).unwrap_or_else(|e| panic!("parse {cam_rel}: {e}"));
    let in_bounds = |r: &sh2_assets::formats::cam::RoadRecord| {
        let sx = 0.5 * (r.lim_sw.x0 + r.lim_sw.x2);
        let sz = 0.5 * (r.lim_sw.z0 + r.lim_sw.z2);
        let rx = 0.5 * (r.lim_rd.x0 + r.lim_rd.x2);
        let rz = 0.5 * (r.lim_rd.z0 + r.lim_rd.z2);
        let sw_span = (r.lim_sw.x0 - r.lim_sw.x2).hypot(r.lim_sw.z0 - r.lim_sw.z2);
        sw_span > 500.0
            && sx >= min_x
            && sx <= max_x
            && sz >= min_z
            && sz <= max_z
            && rx >= min_x
            && rx <= max_x
            && rz >= min_z
            && rz <= max_z
    };
    let first_cam = cam_file
        .records
        .iter()
        .filter(|r| in_bounds(r))
        .nth(skip_cam_matches)
        .or_else(|| cam_file.records.iter().find(|r| in_bounds(r)))
        .unwrap_or(&cam_file.records[0]);
    let sw = &first_cam.lim_sw;
    let rd = &first_cam.lim_rd;
    let floor_y = if sw.min_hy.abs() < 10_000.0 {
        sw.min_hy.min(0.0)
    } else {
        0.0
    };
    let maria_pos = glam::Vec3::new(0.5 * (sw.x0 + sw.x2), floor_y, 0.5 * (sw.z0 + sw.z2));
    let mut cam_eye = glam::Vec3::new(
        0.5 * (rd.x0 + rd.x2),
        (0.5_f32 * (rd.min_hy + rd.max_hy)).clamp(floor_y - 2400.0, floor_y - 1200.0),
        0.5 * (rd.z0 + rd.z2),
    );
    let horiz_dist = (cam_eye.x - maria_pos.x).hypot(cam_eye.z - maria_pos.z);
    if horiz_dist < 600.0 || horiz_dist > 5500.0 {
        let sw_min_x = sw.x0.min(sw.x2);
        let sw_max_x = sw.x0.max(sw.x2);
        let sw_min_z = sw.z0.min(sw.z2);
        let sw_max_z = sw.z0.max(sw.z2);
        let cx = if (sw_max_x - sw_min_x) >= (sw_max_z - sw_min_z) {
            (maria_pos.x + 1100.0).min(sw_max_x - 150.0)
        } else {
            maria_pos.x
        };
        let cz = if (sw_max_z - sw_min_z) > (sw_max_x - sw_min_x) {
            (maria_pos.z + 1100.0).min(sw_max_z - 150.0)
        } else {
            maria_pos.z
        };
        cam_eye = glam::Vec3::new(cx, (floor_y - 1400.0).max(min_y + 200.0), cz);
    }
    let cam_target = maria_pos + glam::Vec3::new(0.0, -950.0, 0.0);

    let to_cam = cam_eye - maria_pos;
    let yaw = to_cam.x.atan2(to_cam.z);
    let world = glam::Mat4::from_translation(maria_pos) * glam::Mat4::from_rotation_y(yaw);
    let skin: Vec<[[f32; 4]; 4]> = maria_base_skin
        .iter()
        .map(|m| {
            let m4 = world * glam::Mat4::from_cols_array_2d(m).transpose();
            m4.transpose().to_cols_array_2d()
        })
        .collect();

    let view = glam::Mat4::look_at_rh(cam_eye, cam_target, glam::Vec3::NEG_Y);
    let proj = sh2_renderer::perspective_rh_reverse_z(
        48.0_f32.to_radians(),
        640.0 / 360.0,
        25.0,
        80_000.0,
    );
    ctx.update_camera(proj * view, proj.inverse(), cam_eye);

    let look_dir = (cam_target - cam_eye).normalize_or_zero();
    let spot = SpotlightUniforms {
        position: [cam_eye.x, cam_eye.y, cam_eye.z, 1.0],
        direction_inner: [look_dir.x, look_dir.y, look_dir.z, 0.80],
        color_outer: [1.0, 0.96, 0.88, 0.55],
        fill_and_range: [0.35, 12_000.0, 0.0, 0.0],
        map_ambient_c19: [0.32, 0.32, 0.35, 1.0],
        char_global_ambient: [0.55, 0.55, 0.58, 1.0],
        ..SpotlightUniforms::default()
    };
    ctx.update_spotlight(&spot);

    let skeletal_draw = [(maria_mesh, skin.as_slice(), Some(maria_bgs))];
    ctx.render_scene(Some(&gpu_map), Some(&map_bgs), &skeletal_draw);
    let rgba = readback_ldr_rgba8(ctx);
    if let Some(p) = out_path {
        save_png_rgba(p, ctx.config.width, ctx.config.height, &rgba);
    }
    mean_luma(&rgba)
}

#[test]
fn sh2_252_bfw_rooms_and_gravestone_cutaway_visual_proof() {
    let Some(root) = game_root() else {
        return;
    };
    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_fog: false,
        enable_post: true,
        ..Default::default()
    }) else {
        return;
    };
    ctx.set_room_clear_color(false, None);

    // Load retail playable Maria gameplay model (`data/chr2/mar/lxx_mar.mdl` `0x10e` + `xmar_wpnone.anm`).
    let mdl_bytes =
        std::fs::read(root.join("data/chr2/mar/lxx_mar.mdl")).expect("read lxx_mar.mdl");
    let mut model = parse_mdl(&mdl_bytes).expect("parse lxx_mar.mdl");
    let anm_bytes =
        std::fs::read(root.join("data/chr2/mar/xmar_wpnone.anm")).expect("read xmar_wpnone.anm");
    let anm =
        parse_anm(&anm_bytes, model.bone_count, &model.parents).expect("parse xmar_wpnone.anm");

    let mut maria_bgs: Vec<Arc<wgpu::BindGroup>> = Vec::new();
    let mut tid_to_slot = std::collections::HashMap::new();
    let mut tids: Vec<u32> = model.textures.keys().copied().collect();
    tids.sort_unstable();
    for tid in tids {
        let tex = &model.textures[&tid];
        let rgba = tex.to_rgba().expect("decode lxx_mar tex");
        let slot = maria_bgs.len() as u16;
        maria_bgs.push(ctx.create_texture_bind_group(
            tex.width as u32,
            tex.height as u32,
            &rgba,
            Some(&format!("lxx_mar_{tid}")),
        ));
        tid_to_slot.insert(tid, slot);
    }
    for pr in &mut model.primitives {
        if let Some(&slot) = tid_to_slot.get(&(pr.texture_index as u32)) {
            pr.texture_index = slot;
        }
    }
    let maria_mesh = GpuSkeletalMesh::from_model(
        &ctx.device,
        &ctx.skeletal_pipeline.bone_bind_group_layout,
        &ctx.skeletal_pipeline.material_bind_group_layout,
        &model,
    );
    let bind_locals = compute_bind_locals(&model.parents, &model.initial_matrices);
    let mut pose = Vec::new();
    evaluate_pose_into(&model.parents, &bind_locals, &anm.frames[0], &mut pose);
    let mut base_skin = Vec::new();
    compute_skin_matrices_with_inv_into(&pose, &model.inv_initial_matrices, &mut base_skin);

    let out_dir = std::env::var("SH2_PREVIEW_OUT").ok().map(PathBuf::from);
    let rooms = [
        (
            "bg/th/th09.map",
            "bg/th/th09.cam",
            "th09",
            0usize,
            "bfw_th09_heavens_night.png",
        ),
        (
            "bg2/ma/ma01.map",
            "bg2/ma/ma01.cam",
            "ma01",
            0usize,
            "bfw_ma01_mansion_1f.png",
        ),
        (
            "bg2/ma/ma61.map",
            "bg2/ma/ma61.cam",
            "ma61",
            0usize,
            "bfw_ma61_mansion_2f.png",
        ),
        (
            "bg2/ma/ma65.map",
            "bg2/ma/ma65.cam",
            "ma65",
            0usize,
            "bfw_ma65_mansion_bf.png",
        ),
        (
            "bg/ap/ap108.map",
            "bg/ap/ap108.cam",
            "ap108",
            0usize,
            "bfw_ap108_blue_creek.png",
        ),
    ];
    for (map_rel, cam_rel, stage_name, skip_cam_matches, filename) in rooms {
        let out_path = out_dir.as_ref().map(|d| d.join(filename));
        let luma = render_bfw_room_snapshot(
            &ctx,
            &root,
            &loader,
            map_rel,
            cam_rel,
            stage_name,
            skip_cam_matches,
            &maria_mesh,
            &maria_bgs,
            &base_skin,
            out_path.as_deref(),
        );
        assert!(
            luma > 10.0,
            "{stage_name} ({map_rel}) rendered too dark (luma={luma:.2})"
        );
    }

    // Verify Gravestone cutaway (`add_p_teien` + `add/teien2`) with `WishGravestonePuzzle` flags.
    let mut flags = EventFlags::new();
    let mut inv = InventoryManager::new();
    inv.item_get_now(ITEM_WHITE_BOARD);
    inv.item_get_now(ITEM_BLACK_BOARD);
    inv.item_get_now(ITEM_RED_BOARD);
    let mut puzzle = WishGravestonePuzzle::new();
    assert!(puzzle
        .place_board(
            GravestoneBoard::White,
            BoardRotation::Deg0,
            &mut flags,
            &mut inv
        )
        .is_some());
    assert!(puzzle
        .place_board(
            GravestoneBoard::Black,
            BoardRotation::Deg0,
            &mut flags,
            &mut inv
        )
        .is_some());
    let mut overlay = CutawayOverlayEngine::new();
    overlay.set_picture(Some("add_p_teien"), &flags);
    let puzzle_state = PuzzleState::default();
    let sprites = overlay.evaluate_frame(&flags, &puzzle_state, 1, 0);
    assert!(
        sprites.len() >= 3,
        "Expected cover + 2 board quads from flags 672..=703, got {}",
        sprites.len()
    );

    if let Some(dir) = out_dir {
        let mut bg = loader
            .load_texture("pic/add/p_teien.tex")
            .expect("decode pic/add/p_teien.tex");
        let sheet = loader
            .load_texture("pic/add/teien2.tex")
            .expect("decode pic/add/teien2.tex");
        composite_overlay_quads(
            &mut bg.rgba,
            bg.width,
            bg.height,
            &sheet.rgba,
            sheet.width,
            sheet.height,
            sprites,
        );
        save_png_rgba(
            &dir.join("bfw_gravestone_cutaway.png"),
            bg.width as u32,
            bg.height as u32,
            &bg.rgba,
        );
    }
}

/// Software-composites `CutawayOverlayEngine` quads (`-256..256` PC sprite space) over the
/// decoded cutaway backdrop RGBA buffer with alpha blending.
fn composite_overlay_quads(
    dst: &mut [u8],
    dst_w: usize,
    dst_h: usize,
    src: &[u8],
    src_w: usize,
    src_h: usize,
    quads: &[sh2_core::cutaway::OverlaySpriteQuad],
) {
    let tri_edge = |ax: f32, ay: f32, bx: f32, by: f32, px: f32, py: f32| {
        (px - ax) * (by - ay) - (py - ay) * (bx - ax)
    };
    for q in quads {
        let tris = q.to_viewport_triangles(0.0, 0.0, dst_w as f32, dst_h as f32);
        for t in tris.as_chunks::<3>().0 {
            let (x0, y0, u0, v0) = t[0];
            let (x1, y1, u1, v1) = t[1];
            let (x2, y2, u2, v2) = t[2];
            let area = tri_edge(x0, y0, x1, y1, x2, y2);
            if area.abs() < 1e-4 {
                continue;
            }
            let min_x = x0.min(x1).min(x2).floor().max(0.0) as usize;
            let max_x = (x0.max(x1).max(x2).ceil() as usize).min(dst_w.saturating_sub(1));
            let min_y = y0.min(y1).min(y2).floor().max(0.0) as usize;
            let max_y = (y0.max(y1).max(y2).ceil() as usize).min(dst_h.saturating_sub(1));
            for py in min_y..=max_y {
                for px in min_x..=max_x {
                    let fx = px as f32 + 0.5;
                    let fy = py as f32 + 0.5;
                    let w0 = tri_edge(x1, y1, x2, y2, fx, fy) / area;
                    let w1 = tri_edge(x2, y2, x0, y0, fx, fy) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                        continue;
                    }
                    let u = (w0 * u0 + w1 * u1 + w2 * u2).clamp(0.0, 1.0);
                    let v = (w0 * v0 + w1 * v1 + w2 * v2).clamp(0.0, 1.0);
                    let sx = ((u * (src_w as f32 - 1.0)).round() as usize).min(src_w - 1);
                    let sy = ((v * (src_h as f32 - 1.0)).round() as usize).min(src_h - 1);
                    let si = (sy * src_w + sx) * 4;
                    let sa = (src[si + 3] as f32 / 255.0) * q.alpha;
                    if sa <= 0.01 {
                        continue;
                    }
                    let di = (py * dst_w + px) * 4;
                    for c in 0..3 {
                        let out = src[si + c] as f32 * sa + dst[di + c] as f32 * (1.0 - sa);
                        dst[di + c] = out.round().clamp(0.0, 255.0) as u8;
                    }
                    dst[di + 3] = 255;
                }
            }
        }
    }
}

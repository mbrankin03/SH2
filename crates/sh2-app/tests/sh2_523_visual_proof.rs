//! Layer 4 headless GPU visual proof for `SH2-523`:
//! 1. `#73 killer_edi_2` (`ps189`): BEFORE (missing `lll_edi.anm` -> T-pose, `b_d06` at offset 0)
//!    vs AFTER (`killer_edi_d/lll_edi.anm` `+437`, `b_d06.anm` `+2872`).
//! 2. `#75 killer_edi_4` (`ps193`): BEFORE (missing `hhh_jms.anm` -> T-pose, `hhh_edi`/`i_colt`/`b_d10`
//!    at offset 0 playing `#74` standing pose) vs AFTER (`killer_edi_i/hhh_jms.anm` `+0`,
//!    `killer_edi_e/hhh_edi.anm` `+2572`, `i_colt.anm` `+2572`, `b_d10.anm` `+2570`).
//!
//! Renders images only when `SH2_523_PROOF_DIR` is set.

#[path = "sh2_427_visual_proof/harness.rs"]
#[allow(dead_code)]
mod harness;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use sh2_assets::formats::anm::{compute_bind_locals, compute_skin_matrices_with_inv};
use sh2_assets::formats::mdls::{parse_mdl, ModelFile};
use sh2_core::cutscene::DramaDemoPlayer;
use sh2_renderer::skeletal::{dilate_transparent_border_rgb, GpuSkeletalMesh};
use sh2_renderer::{GpuMap, RenderContext, RendererConfig, SkeletalDrawItem};

use harness::{
    build_map_gpu, load_demo, load_rig, readback, retail_data_dir, save_png, set_cam, skin_rig,
    stitch_h, LoadedRig, H, W,
};

struct BindOnlyRig {
    mdl: ModelFile,
    bind: Vec<[[f32; 4]; 4]>,
    gpu: GpuSkeletalMesh,
    bgs: Vec<Arc<wgpu::BindGroup>>,
}

fn load_bind_only_rig(ctx: &RenderContext, data: &Path, mdl_rel: &str) -> BindOnlyRig {
    let mdl = parse_mdl(&std::fs::read(data.join(mdl_rel)).expect("read mdl")).expect("parse mdl");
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
    BindOnlyRig {
        mdl,
        bind,
        gpu,
        bgs,
    }
}

fn mul_rm(a: &[[f32; 4]; 4], b: &[[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let mut out = [[0.0f32; 4]; 4];
    for r in 0..4 {
        for c in 0..4 {
            out[r][c] =
                a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c] + a[r][3] * b[3][c];
        }
    }
    out
}

fn skin_tpose(rig: &BindOnlyRig, world_rm: [[f32; 4]; 4]) -> Vec<[[f32; 4]; 4]> {
    let mut skin =
        compute_skin_matrices_with_inv(&rig.mdl.initial_matrices, &rig.mdl.inv_initial_matrices);
    let _ = &rig.bind;
    for m in &mut skin {
        *m = mul_rm(&world_rm, m);
    }
    skin
}

fn render_frame(
    ctx: &RenderContext,
    map: (&GpuMap, &[Arc<wgpu::BindGroup>]),
    player: &mut DramaDemoPlayer,
    rigs: &HashMap<&str, LoadedRig>,
    tpose_rigs: &HashMap<&str, BindOnlyRig>,
    scene_frame: f32,
    simulate_before: bool,
) -> Vec<u8> {
    player.seek_to_frame(scene_frame, false);
    let cam = &player.camera;
    set_cam(ctx, cam.eye, cam.interest, cam.fov_y_radians);

    enum DrawRef<'a> {
        Animated(&'a LoadedRig),
        TPose(&'a BindOnlyRig),
    }

    let mut skins = Vec::new();
    let mut refs = Vec::new();
    for actor in &player.actors {
        if !actor.visible {
            continue;
        }
        let nm = actor.actor_name.trim_matches('\0').trim();
        if simulate_before {
            if let Some(tp) = tpose_rigs.get(nm) {
                skins.push(skin_tpose(tp, actor.world_matrix_row_major()));
                refs.push(DrawRef::TPose(tp));
                continue;
            }
            if let Some(rig) = rigs.get(nm) {
                let fi = scene_frame.round().max(0.0) as usize;
                skins.push(skin_rig(rig, fi, actor.world_matrix_row_major()));
                refs.push(DrawRef::Animated(rig));
            }
        } else if let Some(rig) = rigs.get(nm) {
            let fi = actor.global_anm_frame(scene_frame).round().max(0.0) as usize;
            skins.push(skin_rig(rig, fi, actor.world_matrix_row_major()));
            refs.push(DrawRef::Animated(rig));
        }
    }

    let items: Vec<SkeletalDrawItem<'_>> = refs
        .iter()
        .zip(skins.iter())
        .map(|(r, skin)| match r {
            DrawRef::Animated(rig) => (&rig.gpu, skin.as_slice(), Some(rig.bgs.as_slice())),
            DrawRef::TPose(tp) => (&tp.gpu, skin.as_slice(), Some(tp.bgs.as_slice())),
        })
        .collect();
    ctx.render_scene(Some(map.0), Some(map.1), &items);
    readback(ctx)
}

#[test]
fn sh2_523_generate_visual_proof() {
    let Some(out_dir) = std::env::var_os("SH2_523_PROOF_DIR").map(std::path::PathBuf::from) else {
        return;
    };
    let Some(data) = retail_data_dir() else {
        return;
    };
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: W,
        height: H,
        ..Default::default()
    }) else {
        return;
    };
    ctx.set_room_clear_color(false, Some([8, 8, 10, 255]));

    // 1. `#73 killer_edi_2` (`ps189`)
    let ps189 = build_map_gpu(&ctx, &data, "bg/ps/ps189.map", "ps189");
    let mut k2_rigs = HashMap::new();
    k2_rigs.insert(
        "b_d06_pos",
        load_rig(
            &ctx,
            &data,
            "chr/item/b_d06.mdl",
            "demo/killer_edi/b_d06.anm",
        ),
    );
    k2_rigs.insert(
        "lll_edi_pos",
        load_rig(
            &ctx,
            &data,
            "chr/edi/lll_edi.mdl",
            "demo/killer_edi_d/lll_edi.anm",
        ),
    );
    let mut k2_tpose = HashMap::new();
    k2_tpose.insert(
        "lll_edi_pos",
        load_bind_only_rig(&ctx, &data, "chr/edi/lll_edi.mdl"),
    );
    let mut k2 = load_demo(&data, "killer_edi_2");
    for f in [15u32, 45u32] {
        let before = render_frame(
            &ctx,
            (&ps189.0, &ps189.1),
            &mut k2,
            &k2_rigs,
            &k2_tpose,
            f as f32,
            true,
        );
        let after = render_frame(
            &ctx,
            (&ps189.0, &ps189.1),
            &mut k2,
            &k2_rigs,
            &k2_tpose,
            f as f32,
            false,
        );
        save_png(
            &out_dir,
            &format!("killer_edi_2_f{f:02}_before_vs_after.png"),
            W * 2,
            H,
            &stitch_h(&[&before, &after]),
        );
    }
    let k2_frames = out_dir.join("killer_edi_2_frames");
    for (idx, f) in (0..=75).step_by(2).enumerate() {
        let before = render_frame(
            &ctx,
            (&ps189.0, &ps189.1),
            &mut k2,
            &k2_rigs,
            &k2_tpose,
            f as f32,
            true,
        );
        let after = render_frame(
            &ctx,
            (&ps189.0, &ps189.1),
            &mut k2,
            &k2_rigs,
            &k2_tpose,
            f as f32,
            false,
        );
        save_png(
            &k2_frames,
            &format!("frame_{idx:03}.png"),
            W * 2,
            H,
            &stitch_h(&[&before, &after]),
        );
    }

    // 2. `#75 killer_edi_4` (`ps193`)
    let ps193 = build_map_gpu(&ctx, &data, "bg/ps/ps193.map", "ps193");
    let mut k4_rigs = HashMap::new();
    k4_rigs.insert(
        "b_d10_pos",
        load_rig(
            &ctx,
            &data,
            "chr/item/b_d10.mdl",
            "demo/killer_edi_e/b_d10.anm",
        ),
    );
    k4_rigs.insert(
        "hhh_edi_pos",
        load_rig(
            &ctx,
            &data,
            "chr/edi/hhh_edi.mdl",
            "demo/killer_edi_e/hhh_edi.anm",
        ),
    );
    k4_rigs.insert(
        "hhh_jms_pos",
        load_rig(
            &ctx,
            &data,
            "chr/jms/hhh_jms.mdl",
            "demo/killer_edi_i/hhh_jms.anm",
        ),
    );
    k4_rigs.insert(
        "i_colt_pos",
        load_rig(
            &ctx,
            &data,
            "chr/item/i_colt.mdl",
            "demo/killer_edi_e/i_colt.anm",
        ),
    );
    let mut k4_tpose = HashMap::new();
    k4_tpose.insert(
        "hhh_jms_pos",
        load_bind_only_rig(&ctx, &data, "chr/jms/hhh_jms.mdl"),
    );
    let mut k4 = load_demo(&data, "killer_edi_4");
    for f in [60u32, 300u32, 900u32] {
        let before = render_frame(
            &ctx,
            (&ps193.0, &ps193.1),
            &mut k4,
            &k4_rigs,
            &k4_tpose,
            f as f32,
            true,
        );
        let after = render_frame(
            &ctx,
            (&ps193.0, &ps193.1),
            &mut k4,
            &k4_rigs,
            &k4_tpose,
            f as f32,
            false,
        );
        save_png(
            &out_dir,
            &format!("killer_edi_4_f{f:03}_before_vs_after.png"),
            W * 2,
            H,
            &stitch_h(&[&before, &after]),
        );
    }
    let k4_frames = out_dir.join("killer_edi_4_frames");
    for (idx, f) in (0..=180).step_by(3).enumerate() {
        let before = render_frame(
            &ctx,
            (&ps193.0, &ps193.1),
            &mut k4,
            &k4_rigs,
            &k4_tpose,
            f as f32,
            true,
        );
        let after = render_frame(
            &ctx,
            (&ps193.0, &ps193.1),
            &mut k4,
            &k4_rigs,
            &k4_tpose,
            f as f32,
            false,
        );
        save_png(
            &k4_frames,
            &format!("frame_{idx:03}.png"),
            W * 2,
            H,
            &stitch_h(&[&before, &after]),
        );
    }
}

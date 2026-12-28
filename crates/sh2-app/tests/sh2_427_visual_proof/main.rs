//! Standalone Layer 4 headless GPU visual proof for `SH2-427`:
//! 1. `killer_edi` Shot 0 (`ps189`, `16:9` `UltrawideHorPlusSmartCull`): BEFORE (old per-frame
//!    cull, Eddie pops in at `f=113`) vs AFTER (`ShotActorVisibility`, visible from `f=0`).
//! 2. `piano_lau_b` (`rr41`, `16:9`): `f=8` unfaded vs held fade-in, `f=241` BEFORE vs AFTER.
//! 3. `papa_agl_a` (`ps97`, `16:9`): `f=12` unfaded vs held fade-in, `f=120` BEFORE vs AFTER,
//!    plus 32 fade-in sequence frames.
//! 4. `go_to_ura_b` end state (`hp170`, Stage 22 `0x008d73a4`, yaw `-PI/2`, NO Maria).
//!
//! Renders images only when `SH2_427_PROOF_DIR` is set.

mod harness;

use std::collections::HashMap;

use glam::{Mat4, Vec3};
use sh2_core::campaign::cutscene_handoff::{
    STG22_GO_TO_URA_B_POST_POS_MM, STG22_GO_TO_URA_B_POST_YAW_RAD,
};
use sh2_core::campaign::PS2_DEFAULT_FADE_SPEED;
use sh2_renderer::{RenderContext, RendererConfig};

use harness::{
    build_map_gpu, load_demo, load_rig, proof_out_dir, readback, render_demo, retail_data_dir,
    save_png, set_cam, skin_rig, stitch_h, H, W,
};

#[test]
fn sh2_427_generate_visual_proof() {
    let Some(out_dir) = proof_out_dir() else {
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

    // 1. `killer_edi` Shot 0 (`ps189`) BEFORE vs AFTER (Eddie pop-in at f=113).
    let ps189 = build_map_gpu(&ctx, &data, "bg/ps/ps189.map", "ps189");
    let mut edi_rigs = HashMap::new();
    edi_rigs.insert(
        "hhh_edi_pos",
        load_rig(
            &ctx,
            &data,
            "chr/edi/hhh_edi.mdl",
            "demo/killer_edi/hhh_edi.anm",
        ),
    );
    edi_rigs.insert(
        "hhl_jms_pos",
        load_rig(
            &ctx,
            &data,
            "chr/jms/hhl_jms.mdl",
            "demo/killer_edi/hhl_jms.anm",
        ),
    );
    edi_rigs.insert(
        "b_d06_pos",
        load_rig(
            &ctx,
            &data,
            "chr/item/b_d06.mdl",
            "demo/killer_edi/b_d06.anm",
        ),
    );
    edi_rigs.insert(
        "i_colt_pos",
        load_rig(
            &ctx,
            &data,
            "chr/item/i_colt.mdl",
            "demo/killer_edi/i_colt.anm",
        ),
    );
    let mut killer = load_demo(&data, "killer_edi");
    let edi_b = render_demo(
        &ctx,
        (&ps189.0, &ps189.1),
        &mut killer,
        &edi_rigs,
        170.0,
        true,
        0.0,
    );
    let edi_a = render_demo(
        &ctx,
        (&ps189.0, &ps189.1),
        &mut killer,
        &edi_rigs,
        170.0,
        false,
        0.0,
    );
    save_png(
        &out_dir,
        "killer_edi_f170_before_vs_after.png",
        W * 2,
        H,
        &stitch_h(&[&edi_b, &edi_a]),
    );
    let edi_frames_dir = out_dir.join("killer_edi_frames");
    for (idx, f) in (70..=190).step_by(2).enumerate() {
        let before = render_demo(
            &ctx,
            (&ps189.0, &ps189.1),
            &mut killer,
            &edi_rigs,
            f as f32,
            true,
            0.0,
        );
        let after = render_demo(
            &ctx,
            (&ps189.0, &ps189.1),
            &mut killer,
            &edi_rigs,
            f as f32,
            false,
            0.0,
        );
        save_png(
            &edi_frames_dir,
            &format!("frame_{idx:03}.png"),
            W * 2,
            H,
            &stitch_h(&[&before, &after]),
        );
    }

    // 2. `piano_lau_b` (`rr41`): f=8 unfaded vs held fade-in, f=241 BEFORE vs AFTER.
    let rr41 = build_map_gpu(&ctx, &data, "bg/rr/rr41.map", "rr41");
    let mut lau_rigs = HashMap::new();
    lau_rigs.insert(
        "lau_pos",
        load_rig(&ctx, &data, "chr/lau/lau.mdl", "demo/piano_lau/lau.anm"),
    );
    lau_rigs.insert(
        "hhh_jms_pos",
        load_rig(
            &ctx,
            &data,
            "chr/jms/hhh_jms.mdl",
            "demo/piano_lau/hhh_jms.anm",
        ),
    );
    let mut piano = load_demo(&data, "piano_lau");
    let lau_fade_8 = (1.0 - (8.0 / 30.0) * PS2_DEFAULT_FADE_SPEED).clamp(0.0, 1.0);
    let lau_8_u = render_demo(
        &ctx,
        (&rr41.0, &rr41.1),
        &mut piano,
        &lau_rigs,
        8.0,
        false,
        0.0,
    );
    let lau_8_f = render_demo(
        &ctx,
        (&rr41.0, &rr41.1),
        &mut piano,
        &lau_rigs,
        8.0,
        false,
        lau_fade_8,
    );
    save_png(
        &out_dir,
        "piano_lau_f008_unfaded_vs_faded.png",
        W * 2,
        H,
        &stitch_h(&[&lau_8_u, &lau_8_f]),
    );
    let lau_241_b = render_demo(
        &ctx,
        (&rr41.0, &rr41.1),
        &mut piano,
        &lau_rigs,
        241.0,
        true,
        0.0,
    );
    let lau_241_a = render_demo(
        &ctx,
        (&rr41.0, &rr41.1),
        &mut piano,
        &lau_rigs,
        241.0,
        false,
        0.0,
    );
    save_png(
        &out_dir,
        "piano_lau_f241_before_vs_after.png",
        W * 2,
        H,
        &stitch_h(&[&lau_241_b, &lau_241_a]),
    );

    // 3. `papa_agl_a` (`ps97`): f=12 unfaded vs held fade-in, f=120 BEFORE vs AFTER, + GIF frames.
    let ps97 = build_map_gpu(&ctx, &data, "bg/ps/ps97.map", "ps97");
    let mut papa_rigs = HashMap::new();
    papa_rigs.insert(
        "agl_pos",
        load_rig(&ctx, &data, "chr/agl/agl.mdl", "demo/papa_agl/agl.anm"),
    );
    papa_rigs.insert(
        "hhh_jms_pos",
        load_rig(
            &ctx,
            &data,
            "chr/jms/hhh_jms.mdl",
            "demo/papa_agl/hhh_jms.anm",
        ),
    );
    papa_rigs.insert(
        "pap_pos",
        load_rig(&ctx, &data, "chr/pap/pap.mdl", "demo/papa_agl/pap.anm"),
    );
    papa_rigs.insert(
        "b_d00_pos",
        load_rig(&ctx, &data, "chr/item/b_d00.mdl", "demo/papa_agl/b_d00.anm"),
    );
    let mut papa = load_demo(&data, "papa_agl_a");
    let papa_fade_12 = (1.0 - (12.0 / 30.0) * PS2_DEFAULT_FADE_SPEED).clamp(0.0, 1.0);
    let p_12_u = render_demo(
        &ctx,
        (&ps97.0, &ps97.1),
        &mut papa,
        &papa_rigs,
        12.0,
        false,
        0.0,
    );
    let p_12_f = render_demo(
        &ctx,
        (&ps97.0, &ps97.1),
        &mut papa,
        &papa_rigs,
        12.0,
        false,
        papa_fade_12,
    );
    save_png(
        &out_dir,
        "papa_agl_a_f012_unfaded_vs_faded.png",
        W * 2,
        H,
        &stitch_h(&[&p_12_u, &p_12_f]),
    );
    let p_120_b = render_demo(
        &ctx,
        (&ps97.0, &ps97.1),
        &mut papa,
        &papa_rigs,
        120.0,
        true,
        0.0,
    );
    let p_120_a = render_demo(
        &ctx,
        (&ps97.0, &ps97.1),
        &mut papa,
        &papa_rigs,
        120.0,
        false,
        0.0,
    );
    save_png(
        &out_dir,
        "papa_agl_a_f120_before_vs_after.png",
        W * 2,
        H,
        &stitch_h(&[&p_120_b, &p_120_a]),
    );
    let p_306_b = render_demo(
        &ctx,
        (&ps97.0, &ps97.1),
        &mut papa,
        &papa_rigs,
        306.0,
        true,
        0.0,
    );
    let p_306_a = render_demo(
        &ctx,
        (&ps97.0, &ps97.1),
        &mut papa,
        &papa_rigs,
        306.0,
        false,
        0.0,
    );
    save_png(
        &out_dir,
        "papa_agl_a_f306_before_vs_after.png",
        W * 2,
        H,
        &stitch_h(&[&p_306_b, &p_306_a]),
    );
    let papa_frames_dir = out_dir.join("papa_agl_a_fadein_frames");
    for f in 0..32u32 {
        let alpha = (1.0 - (f as f32 / 30.0) * PS2_DEFAULT_FADE_SPEED).clamp(0.0, 1.0);
        let un = render_demo(
            &ctx,
            (&ps97.0, &ps97.1),
            &mut papa,
            &papa_rigs,
            f as f32,
            false,
            0.0,
        );
        let fd = render_demo(
            &ctx,
            (&ps97.0, &ps97.1),
            &mut papa,
            &papa_rigs,
            f as f32,
            false,
            alpha,
        );
        save_png(
            &papa_frames_dir,
            &format!("frame_{f:03}.png"),
            W * 2,
            H,
            &stitch_h(&[&un, &fd]),
        );
    }

    // 4. `go_to_ura_b` end state in `hp170` (James at `0x008d73a4`, yaw `-PI/2`, NO Maria).
    let hp170 = build_map_gpu(&ctx, &data, "bg/hp/hp170.map", "hp170");
    let jms = load_rig(&ctx, &data, "chr/jms/hll_jms.mdl", "chr/jms/jms_basic1.anm");
    let jpos = Vec3::from_array(STG22_GO_TO_URA_B_POST_POS_MM);
    let cam_eye = jpos + Vec3::new(-1800.0, -1100.0, 2200.0);
    let target = jpos + Vec3::new(0.0, -900.0, 0.0);
    set_cam(&ctx, cam_eye, target, 0.78);
    let world_rm = (Mat4::from_translation(jpos)
        * Mat4::from_rotation_y(STG22_GO_TO_URA_B_POST_YAW_RAD))
    .transpose()
    .to_cols_array_2d();
    let jskin = skin_rig(&jms, 0, world_rm);
    ctx.render_scene(
        Some(&hp170.0),
        Some(&hp170.1),
        &[(&jms.gpu, jskin.as_slice(), Some(jms.bgs.as_slice()))],
    );
    save_png(&out_dir, "go_to_ura_b_end_hp170.png", W, H, &readback(&ctx));
}

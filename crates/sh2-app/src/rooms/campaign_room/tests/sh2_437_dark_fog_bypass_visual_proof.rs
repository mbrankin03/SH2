//! Layer 4 offscreen FPS visual proof tests (`SH2-437`):
//! - Black-fog `FOG_ROOM`s with `outdoor_layers_enabled == true`: `ps185` (Meat Locker Corridor)
//!   and `ps189` (Eddie Boss Room 1) — before (shifted black fog collapses flashlight visibility)
//!   vs. after (`should_bypass_fog_compensation_for_dark_fog` returns `true`, restoring unshifted
//!   retail `3000..7500 mm` darkness bounds).
//! - Near-black indoor Baldwin Mansion room: `ma69` (`MA[16]`, `FOGCOL = (8, 8, 8)`, `1000..10000`)
//!   — before (shifted near-black veil at `450 mm`) vs. after (bypassed to `NONE`).
//! - Genuine misty outdoor rooms: `cb03` (Daytime Town East `(70, 70, 70)`) and `ob01`
//!   (Observation Deck `(70, 70, 70)`) — verifying `bypass == false` preserves full SH2-339 /
//!   SH2-429 modern-camera depth-fog compensation bit-identically.

use glam::Vec3;
use sh2_assets::{parse_cam, AssetPathResolver};
use sh2_core::config::{FogQuality, LightingProfile, WorldTextureQuality};
use sh2_core::fog::{
    evaluate_stage_fog_for_scenario, is_fog_room_stage_code, room_id_from_stage_code,
    should_bypass_fog_compensation_for_dark_fog, ModernCameraFogCompensation, RoomFogContext,
};
use sh2_core::lighting::resolve_room_draw_env_and_night_mode;
use sh2_core::scenario::ScenarioKind;
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::{RenderContext, RendererConfig};

use super::harness::{readback_ldr, save_preview_png_in_env_dir};

fn mean_luma(rgba: &[u8]) -> f32 {
    let mut sum = 0.0_f64;
    let pixels = rgba.len() / 4;
    for px in rgba.as_chunks::<4>().0 {
        sum += 0.2126 * f64::from(px[0]) + 0.7152 * f64::from(px[1]) + 0.0722 * f64::from(px[2]);
    }
    (sum / pixels.max(1) as f64) as f32
}

/// Derives an authentic interior FPS eye + target pose from the room's retail `.cam` file:
/// places the eye at the first camera rail center (`lim_c`) looking toward its player trigger
/// volume center (`lim_sw`) at head height (`-1300 mm`), guaranteed inside the room sightline.
fn fps_pose_from_cam_file(rel_cam: &str) -> (Vec3, Vec3) {
    let resolver = AssetPathResolver::resolve();
    let bytes = std::fs::read(resolver.data_dir.join(rel_cam)).expect("read .cam");
    let cam = parse_cam(&bytes).expect("parse .cam");
    let rec = cam.records.first().expect("non-empty .cam");
    let eye = Vec3::new(
        (rec.lim_rd.x0 + rec.lim_rd.x2) * 0.5,
        (rec.lim_rd.min_hy + rec.lim_rd.max_hy) * 0.5,
        (rec.lim_rd.z0 + rec.lim_rd.z2) * 0.5,
    );
    let sw_x = (rec.lim_sw.x0 + rec.lim_sw.x2) * 0.5;
    let sw_z = (rec.lim_sw.z0 + rec.lim_sw.z2) * 0.5;
    let target = Vec3::new(sw_x, eye.y + 300.0, sw_z);
    if (target - eye).length_squared() > 100.0 {
        (eye, target)
    } else {
        (eye, eye + Vec3::new(0.0, 200.0, 3000.0))
    }
}

#[allow(clippy::too_many_arguments)]
fn render_fps_fog_pair(
    ctx: &RenderContext,
    rel_map: &str,
    room_code: &str,
    stage_prefix: &str,
    room_no: u16,
    scenario: ScenarioKind,
    custom_pose: Option<(Vec3, Vec3)>,
    comp: ModernCameraFogCompensation,
    out_prefix: &str,
) -> (bool, Vec<u8>, Vec<u8>) {
    use crate::assets::{load_map_for_quality_from_roots, MapTierAssets};

    let (draw_env, is_night) = resolve_room_draw_env_and_night_mode(
        stage_prefix,
        room_no,
        room_code,
        false,
        scenario,
        LightingProfile::Ps2Authentic,
    );
    let draw_env = draw_env.expect("retail DrawEnvData");
    let is_bfw = scenario == ScenarioKind::BornFromAWish;
    let is_fog_room = is_fog_room_stage_code(room_code);
    ctx.set_room_clear_color(
        is_night,
        Some(draw_env.effective_clear_color_rgba(is_night, is_bfw, is_fog_room)),
    );

    let map = load_map_for_quality_from_roots(rel_map, room_code, WorldTextureQuality::OriginalPs2)
        .expect("load map");
    let (eye, target) = custom_pose.unwrap_or_else(|| {
        let rel_cam = rel_map.replace(".map", ".cam");
        fps_pose_from_cam_file(&rel_cam)
    });
    let assets = MapTierAssets::from_map(ctx, map);

    let view = glam::Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let far_clip = draw_env.effective_far_clip_mm(false).max(25_000.0);
    let (proj, inv_proj) = ctx.perspective_projection(60.0_f32.to_radians(), 25.0, far_clip);
    ctx.update_camera(proj * view, inv_proj, eye);

    let mut spot = SpotlightUniforms::default();
    spot.set_draw_env_constants(&draw_env, 0.0, 0.0, is_night, LightingProfile::Ps2Authentic);
    if is_night {
        let fwd = (target - eye).normalize_or(Vec3::Z);
        spot.position = [eye.x, eye.y, eye.z, 1.0];
        spot.direction_inner = [fwd.x, fwd.y, fwd.z, 1.0];
        spot.color_outer = [1.05, 1.05, 1.05, std::f32::consts::FRAC_1_SQRT_2];
        spot.fill_and_range = [0.075, 6000.0, 1.0, 0.0];
    }
    ctx.update_spotlight(&spot);
    ctx.update_fog_particles(&[]);

    let fog_eval = evaluate_stage_fog_for_scenario(
        room_code,
        &RoomFogContext {
            room_id: room_id_from_stage_code(room_code),
            james_pos_y_mm: target.y,
            camera_pos_y_mm: eye.y,
            flashlight_on: is_night,
            extended_observation_deck_range: false,
            is_night_time_of_day: false,
        },
        scenario,
        false,
    );
    let base_fog = FogUniforms::from_room_evaluation(&fog_eval, FogQuality::ClassicPs2, false);
    let bypass = should_bypass_fog_compensation_for_dark_fog([
        base_fog.fog_color[0],
        base_fog.fog_color[1],
        base_fog.fog_color[2],
    ]);

    // 1. Before: un-bypassed modern camera shift (what happened before SH2-437).
    let mut fog_before = base_fog;
    fog_before.apply_modern_camera_compensation(&comp);
    ctx.update_fog(&fog_before);
    ctx.render_scene(
        Some(&assets.gpu_map),
        Some(&assets.texture_bind_groups),
        &[],
    );
    let before_name = format!("{out_prefix}_before_shifted.png");
    let before_rgba = readback_ldr(ctx, &before_name);
    save_preview_png_in_env_dir("SH2_PREVIEW_OUT", &before_name, &before_rgba, 640, 360);

    // 2. After: SH2-437 production atmosphere.rs path (`NONE` when `bypass == true`).
    let mut fog_after = base_fog;
    fog_after.apply_modern_camera_compensation(if bypass {
        &ModernCameraFogCompensation::NONE
    } else {
        &comp
    });
    ctx.update_fog(&fog_after);
    ctx.render_scene(
        Some(&assets.gpu_map),
        Some(&assets.texture_bind_groups),
        &[],
    );
    let after_name = format!("{out_prefix}_after_sh2_437.png");
    let after_rgba = readback_ldr(ctx, &after_name);
    save_preview_png_in_env_dir("SH2_PREVIEW_OUT", &after_name, &after_rgba, 640, 360);

    (bypass, before_rgba, after_rgba)
}

#[test]
fn test_sh2_437_dark_fog_bypass_visual_proof() {
    let resolver = AssetPathResolver::resolve();
    for rel in [
        "bg/ps/ps185.map",
        "bg/ps/ps189.map",
        "bg2/ma/ma69.map",
        "bg/cb/cb03.map",
        "bg/ob/ob01.map",
    ] {
        if !resolver.data_dir.join(rel).exists() {
            eprintln!("[SH2-437] Skipping visual proof: missing {rel}");
            return;
        }
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        eprintln!("[SH2-437] Skipping headless GPU test (no adapter)");
        return;
    };

    let fps_comp = ModernCameraFogCompensation {
        delta_d_mm: 2_550.0,
        min_near_mm: 450.0,
        use_radial_distance: true,
    };

    // 1. `ps185` (Meat Locker Corridor — black-fog `FOG_ROOM` with `outdoor_layers_enabled == true`)
    let (ps185_bypass, ps185_before, ps185_after) = render_fps_fog_pair(
        &ctx,
        "bg/ps/ps185.map",
        "ps185",
        "PS",
        185,
        ScenarioKind::LetterFromSilentHeaven,
        None,
        fps_comp,
        "sh2_437_ps185_fps",
    );
    assert!(ps185_bypass);
    let ps185_l0 = mean_luma(&ps185_before);
    let ps185_l1 = mean_luma(&ps185_after);
    assert!(
        ps185_l1 > ps185_l0,
        "ps185 FPS visibility should recover after bypass: before={ps185_l0:.2}, after={ps185_l1:.2}"
    );

    // 2. `ps189` (Eddie Boss Room 1 — black-fog `FOG_ROOM` with `outdoor_layers_enabled == true`)
    let (ps189_bypass, ps189_before, ps189_after) = render_fps_fog_pair(
        &ctx,
        "bg/ps/ps189.map",
        "ps189",
        "PS",
        189,
        ScenarioKind::LetterFromSilentHeaven,
        Some((
            Vec3::new(99_280.375, -1_125.0, -99_652.875),
            Vec3::new(100_380.805, -600.0, -101_180.85),
        )),
        fps_comp,
        "sh2_437_ps189_fps",
    );
    assert!(ps189_bypass);
    let ps189_l0 = mean_luma(&ps189_before);
    let ps189_l1 = mean_luma(&ps189_after);
    assert!(
        ps189_l1 > ps189_l0,
        "ps189 FPS visibility should recover after bypass: before={ps189_l0:.2}, after={ps189_l1:.2}"
    );

    // 3. `ma69` (`MA[16]` — near-black `(8, 8, 8)` indoor Baldwin Mansion room, `1000..10000`)
    let (ma69_bypass, ma69_before, ma69_after) = render_fps_fog_pair(
        &ctx,
        "bg2/ma/ma69.map",
        "ma69",
        "MA",
        69,
        ScenarioKind::BornFromAWish,
        None,
        fps_comp,
        "sh2_437_ma69_fps",
    );
    assert!(ma69_bypass);
    let ma69_l0 = mean_luma(&ma69_before);
    let ma69_l1 = mean_luma(&ma69_after);
    assert!(
        ma69_l1 > ma69_l0,
        "ma69 FPS visibility should recover after bypass: before={ma69_l0:.2}, after={ma69_l1:.2}"
    );

    // 4. `cb03` (Daytime Town East `(70, 70, 70)`) — misty outdoor compensation MUST be unchanged!
    let (cb03_bypass, cb03_before, cb03_after) = render_fps_fog_pair(
        &ctx,
        "bg/cb/cb03.map",
        "cb03",
        "CB",
        3,
        ScenarioKind::LetterFromSilentHeaven,
        None,
        fps_comp,
        "sh2_437_cb03_fps",
    );
    assert!(!cb03_bypass);
    assert_eq!(
        cb03_before, cb03_after,
        "cb03 misty FPS must stay bit-identical"
    );

    // 5. `ob01` (Observation Deck `(70, 70, 70)`) — misty outdoor compensation MUST be unchanged!
    let (ob01_bypass, ob01_before, ob01_after) = render_fps_fog_pair(
        &ctx,
        "bg/ob/ob01.map",
        "ob01",
        "OB",
        1,
        ScenarioKind::LetterFromSilentHeaven,
        Some((
            Vec3::new(19_350.25, -4_570.0, -16_552.0),
            Vec3::new(19_350.25, -70.0, -525.0),
        )),
        fps_comp,
        "sh2_437_ob01_fps",
    );
    assert!(!ob01_bypass);
    assert_eq!(
        ob01_before, ob01_after,
        "ob01 misty FPS must stay bit-identical"
    );

    eprintln!(
        "[SH2-437] Luma recovery: ps185 {ps185_l0:.2}->{ps185_l1:.2}, ps189 {ps189_l0:.2}->{ps189_l1:.2}, ma69 {ma69_l0:.2}->{ma69_l1:.2}; cb03 & ob01 bit-identical!"
    );
}

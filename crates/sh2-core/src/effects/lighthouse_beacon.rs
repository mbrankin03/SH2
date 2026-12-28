//! Toluca Lake Lighthouse Beacon (`sh2pc.exe` Effect2 Class `56` / `0x38`, `flear.tbn2`).
//!
//! Ported 1:1 from retail PC `sh2pc.exe` (`0x00890bb0[56]`, spawned in Room `0x0E` `R_TOWN_LAKE`
//! via room table `0x008915f8`):
//! - Pre-draw / texture bind (`0x004db8d0`, `0x004dba2b`): `push 0x16; call 0x4c9fb0` ->
//!   `0x006bc0e8[0x16] = 4319` (`data/etc/effect/flear.tbn2`, identical to `data/pic/effect/flear.tbn2`).
//!   D3D8 state: `CULLMODE=NONE`, `LIGHTING=FALSE`, `FOGENABLE=FALSE`, `ZENABLE=TRUE` (screen
//!   `z = 0.01f`), `ZWRITEENABLE=FALSE`, `ALPHABLENDENABLE=TRUE`, `SRCBLEND=SRCALPHA(5)`,
//!   `DESTBLEND=ONE(2)` (additive).
//! - Main update (`0x004dc160`): computes distance fade and scale from player position along the
//!   segment `p0` (pier end, `0x00895be8`) to `p1` (Lakeview Hotel beacon, `0x00895bf8`).
//! - Screen-space draw (`0x004dbb60`): projects `p1` (`clip.w <= 0.0` skips draw), scales a
//!   `20 × 20` reference-pixel (`640 × 480`) quad by `scale`, rotates it by
//!   `shAngleRegulate(1.0 * cam_yaw)` (`0x004dbcd6`, `0x004db7d0`), and draws with RGB
//!   `[64.0, 64.0, 64.0]` (`0x00895bc4..0x00895bcc`) and alpha
//!   `clamp(alpha + 12.0, 0.0, 255.0)` (`0x006bc1c4`).
//!
//! Prototype (`SLUS_202.28`) vs. Retail PC (`sh2pc.exe`) drift note:
//! - Effect2 Class `56` (`0x38`) did NOT exist in the 48-class Jul 13, 2001 `SLUS_202.28`
//!   prototype Effect2 table; it was added later for retail PC/PS2 Toluca Lake (`cd01`).
//! - Note `sh2-retail-bridge` labels class `42` (`0x2a`) using the 48-class SLUS enum
//!   (`Fire_Phenomenon_00`), whereas in retail `sh2pc.exe` `0x00890bb0` class `42` is
//!   `HH_Class_Water_80` (`0x004d56a0`) and class `56` (`0x38`) is this lighthouse beacon.

use glam::{Mat4, Vec3, Vec4};

use crate::camera::kinematics::sh_angle_regulate;

/// Retail Effect2 texture path for the Toluca Lake lighthouse flare (`0x006bc0e8[0x16] = 4319`).
pub const LIGHTHOUSE_BEACON_TEXTURE_PATH: &str = "pic/effect/flear.tbn2";

/// Fallback retail Effect2 texture path (`data/etc/effect/flear.tbn2`, byte-identical to `pic/`).
pub const LIGHTHOUSE_BEACON_TEXTURE_FALLBACK_PATH: &str = "etc/effect/flear.tbn2";

/// South/pier endpoint of the lighthouse beacon fade segment (`sh2pc.exe` `0x00895be8`, PS2 mm).
pub const LIGHTHOUSE_BEACON_P0_MM: [f32; 3] = [-5_426.0, 1_150.0, -114_753.0];

/// North/Lakeview Hotel beacon world position (`sh2pc.exe` `0x00895bf8`, PS2 mm).
pub const LIGHTHOUSE_BEACON_P1_MM: [f32; 3] = [-12_338.0, 1_150.0, -19_510.0];

/// Near fade-in fraction of segment length `L` (`sh2pc.exe` `0x00895be4` = `0.1`).
pub const LIGHTHOUSE_BEACON_INNER_FRAC: f32 = 0.1;

/// Full-brightness plateau span (`sh2pc.exe` `0x00895be0` = `0.8`, so plateau is `0.1..=0.9`).
pub const LIGHTHOUSE_BEACON_MID_SPAN: f32 = 0.8;

/// Far fade-out fraction of segment length `L` (`sh2pc.exe` `0x00895bd8` = `0.1`).
pub const LIGHTHOUSE_BEACON_OUTER_FRAC: f32 = 0.1;

/// Maximum un-biased beacon alpha in `0..=255` units (`sh2pc.exe` `0x00895bd4` = `100.0`).
pub const LIGHTHOUSE_BEACON_MAX_ALPHA: f32 = 100.0;

/// Constant alpha bias added in draw (`sh2pc.exe` `0x006bc1c4` = `12.0`).
pub const LIGHTHOUSE_BEACON_ALPHA_BIAS: f32 = 12.0;

/// Base RGB byte values in draw (`sh2pc.exe` `0x00895bc4..0x00895bcc` = `[64.0, 64.0, 64.0]`).
pub const LIGHTHOUSE_BEACON_BASE_RGB: [f32; 3] = [64.0, 64.0, 64.0];

/// Texture stage `COLOROP` multiplier (`sh2pc.exe` `0x004db992`:
/// `SetTextureStageState(0, D3DTSS_COLOROP, D3DTOP_MODULATE2X(5))` multiplies `tex.rgb * diffuse.rgb * 2.0`,
/// while `ALPHAOP` at `0x004db9ce` is `D3DTOP_MODULATE(4)` = `1.0`).
pub const LIGHTHOUSE_BEACON_COLOR_MODULATE2X: f32 = 2.0;

/// Scale multiplier in `(1.0 - u) * 3.0 + 1.0` (`sh2pc.exe` `0x00895bdc` = `3.0`).
pub const LIGHTHOUSE_BEACON_SCALE_MUL: f32 = 3.0;

/// Initial scale stored by state `0` (`sh2pc.exe` `0x00895bbc` = `2.2`).
pub const LIGHTHOUSE_BEACON_INIT_SCALE: f32 = 2.2;

/// Minimum segment length epsilon guard (`sh2pc.exe` `0x0069db5c`/`0x0069db60` = `±5e-6`).
pub const LIGHTHOUSE_BEACON_LEN_EPS: f32 = 5.0e-6;

/// Half-extent of the base screen-space quad in `640 × 480` reference pixels
/// (`sh2pc.exe` `0x00895b38..0x00895b78`: `(-10, -10)` .. `(10, 10)`).
pub const LIGHTHOUSE_BEACON_BASE_HALF_PX: f32 = 10.0;

/// Rotation multiplier on camera yaw (`sh2pc.exe` `0x00895bc0` = `1.0`).
pub const LIGHTHOUSE_BEACON_ROT_MUL: f32 = 1.0;

/// Evaluated per-frame state for the Toluca Lake lighthouse beacon (`sh2pc.exe` `0x004dc160`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LighthouseBeaconState {
    /// Distance-attenuated alpha in `0..=100` before `LIGHTHOUSE_BEACON_ALPHA_BIAS` (`+12.0`).
    pub raw_alpha: f32,
    /// Normalized final alpha byte `clamp(raw_alpha + 12.0, 0.0, 255.0) / 255.0`.
    pub alpha_norm: f32,
    /// Quad scale factor `(1.0 - u) * 3.0 + 1.0`.
    pub scale: f32,
    /// Normalized distance fraction `u = |player - p1| / |p1 - p0|`.
    pub dist_frac: f32,
    /// World-space anchor `p1` (`[-12338.0, 1150.0, -19510.0]`).
    pub world_pos_mm: [f32; 3],
}

/// Evaluates `sh2pc.exe` Effect2 Class `56` (`0x004dc160`) beacon fade & scale at `player_pos_mm`.
///
/// Returns `None` when `player_pos_mm` lies outside the active fade segment (`u > 1.0`),
/// matching `alpha = 0.0` (hidden state `5`). Note: in retail `sh2pc.exe` `0x004dc2e7..0x004dc30a`,
/// `u > 1.0` falls through to the previous sub-state (`5` on every frame after the first) which
/// explicitly writes `alpha = 0.0`; returning `None` expresses the same hidden state directly.
#[must_use]
pub fn evaluate_lighthouse_beacon(player_pos_mm: [f32; 3]) -> Option<LighthouseBeaconState> {
    let p0 = Vec3::from_array(LIGHTHOUSE_BEACON_P0_MM);
    let p1 = Vec3::from_array(LIGHTHOUSE_BEACON_P1_MM);
    let player = Vec3::from_array(player_pos_mm);

    let seg_len = (p1 - p0).length();
    if seg_len <= LIGHTHOUSE_BEACON_LEN_EPS {
        return None;
    }
    let dist = (player - p1).length();
    let u = dist / seg_len;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }

    let plateau_end = LIGHTHOUSE_BEACON_INNER_FRAC + LIGHTHOUSE_BEACON_MID_SPAN;
    let raw_alpha = if u <= LIGHTHOUSE_BEACON_INNER_FRAC {
        let inner_len = LIGHTHOUSE_BEACON_INNER_FRAC * seg_len;
        let t = if inner_len <= LIGHTHOUSE_BEACON_LEN_EPS {
            1.0
        } else {
            (dist / inner_len).clamp(0.0, 1.0)
        };
        t * LIGHTHOUSE_BEACON_MAX_ALPHA
    } else if u <= plateau_end {
        LIGHTHOUSE_BEACON_MAX_ALPHA
    } else {
        let outer_len = LIGHTHOUSE_BEACON_OUTER_FRAC * seg_len;
        let t = if outer_len <= LIGHTHOUSE_BEACON_LEN_EPS {
            1.0
        } else {
            ((seg_len - dist) / outer_len).clamp(0.0, 1.0)
        };
        t * LIGHTHOUSE_BEACON_MAX_ALPHA
    };

    let scale = (1.0 - u) * LIGHTHOUSE_BEACON_SCALE_MUL + 1.0;
    let alpha_byte = (raw_alpha + LIGHTHOUSE_BEACON_ALPHA_BIAS).clamp(0.0, 255.0);
    Some(LighthouseBeaconState {
        raw_alpha,
        alpha_norm: alpha_byte / 255.0,
        scale,
        dist_frac: u,
        world_pos_mm: LIGHTHOUSE_BEACON_P1_MM,
    })
}

/// Projects [`LighthouseBeaconState`] into an NDC rotated quad matching `sh2pc.exe` `0x004dbb60`
/// for `LensFlarePipeline` (`One, One` additive blending).
///
/// Returns `(corners_top, corners_bot, premultiplied_rgba)` where `corners_top = [tl_x, tl_y, tr_x, tr_y]`
/// and `corners_bot = [bl_x, bl_y, br_x, br_y]`, or `None` if behind the camera (`clip.w <= 0.0`).
#[must_use]
pub fn project_lighthouse_beacon_quad_ndc(
    state: &LighthouseBeaconState,
    view_proj: Mat4,
    cam_yaw_rad: f32,
) -> Option<([f32; 4], [f32; 4], [f32; 4])> {
    let p = Vec4::new(
        state.world_pos_mm[0],
        state.world_pos_mm[1],
        state.world_pos_mm[2],
        1.0,
    );
    let clip = view_proj * p;
    if clip.w <= 0.0 || !clip.w.is_finite() {
        return None;
    }
    let inv_w = 1.0 / clip.w;
    let cx = clip.x * inv_w;
    let cy = clip.y * inv_w;
    if !cx.is_finite() || !cy.is_finite() {
        return None;
    }

    // `0x004dbcd6`: rotate base `(-10,-10)..(10,10)` in 640×480 reference pixels by
    // `shAngleRegulate(1.0 * cam_ang_y)`. Converting 640×480 pixel offsets to NDC (`[-1, 1]`):
    // `dx_ndc = px / 320.0`, `dy_ndc = -py / 240.0` (Y-up NDC vs Y-down D3D8 screen).
    let ang = sh_angle_regulate(LIGHTHOUSE_BEACON_ROT_MUL * cam_yaw_rad);
    let (s, c) = ang.sin_cos();
    let h = LIGHTHOUSE_BEACON_BASE_HALF_PX * state.scale;
    let xform = |lx: f32, ly: f32| -> (f32, f32) {
        let rx = lx * c - ly * s;
        let ry = lx * s + ly * c;
        (cx + rx / 320.0, cy - ry / 240.0)
    };
    let (tl_x, tl_y) = xform(-h, -h);
    let (tr_x, tr_y) = xform(h, -h);
    let (bl_x, bl_y) = xform(-h, h);
    let (br_x, br_y) = xform(h, h);

    // D3D8 uses `D3DTOP_MODULATE2X` (`0x004db992`) on RGB with `SRCBLEND=SRCALPHA, DESTBLEND=ONE`;
    // `LensFlarePipeline` uses `One, One`, so bake `* 2.0 * alpha_norm` on CPU (`128.0 / 255.0 * a`).
    let a = state.alpha_norm;
    let rgb_scale = (LIGHTHOUSE_BEACON_COLOR_MODULATE2X / 255.0) * a;
    let rgba = [
        LIGHTHOUSE_BEACON_BASE_RGB[0] * rgb_scale,
        LIGHTHOUSE_BEACON_BASE_RGB[1] * rgb_scale,
        LIGHTHOUSE_BEACON_BASE_RGB[2] * rgb_scale,
        a,
    ];
    Some(([tl_x, tl_y, tr_x, tr_y], [bl_x, bl_y, br_x, br_y], rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lerp_p(u: f32) -> [f32; 3] {
        let p0 = Vec3::from_array(LIGHTHOUSE_BEACON_P0_MM);
        let p1 = Vec3::from_array(LIGHTHOUSE_BEACON_P1_MM);
        p1.lerp(p0, u).to_array()
    }

    #[test]
    fn lighthouse_beacon_fade_ramp_matches_sh2pc_004dc160() {
        let s0 = evaluate_lighthouse_beacon(lerp_p(0.0)).expect("u=0.0");
        assert!(s0.raw_alpha.abs() < 1e-4);
        assert!((s0.alpha_norm - 12.0 / 255.0).abs() < 1e-5);
        assert!((s0.scale - 4.0).abs() < 1e-4);

        let s05 = evaluate_lighthouse_beacon(lerp_p(0.05)).expect("u=0.05");
        assert!((s05.raw_alpha - 50.0).abs() < 0.05);
        assert!((s05.alpha_norm - 62.0 / 255.0).abs() < 1e-3);
        assert!((s05.scale - 3.85).abs() < 1e-3);

        let s1 = evaluate_lighthouse_beacon(lerp_p(0.1)).expect("u=0.1");
        assert!((s1.raw_alpha - 100.0).abs() < 0.05);

        let s5 = evaluate_lighthouse_beacon(lerp_p(0.5)).expect("u=0.5");
        assert!((s5.raw_alpha - 100.0).abs() < 1e-4);
        assert!((s5.alpha_norm - 112.0 / 255.0).abs() < 1e-5);
        assert!((s5.scale - 2.5).abs() < 1e-3);

        let s9 = evaluate_lighthouse_beacon(lerp_p(0.9)).expect("u=0.9");
        assert!((s9.raw_alpha - 100.0).abs() < 0.05);

        let s95 = evaluate_lighthouse_beacon(lerp_p(0.95)).expect("u=0.95");
        assert!((s95.raw_alpha - 50.0).abs() < 0.05);
        assert!((s95.scale - 1.15).abs() < 1e-3);

        let s100 = evaluate_lighthouse_beacon(lerp_p(1.0)).expect("u=1.0");
        assert!(s100.raw_alpha.abs() < 0.05);
        assert!((s100.scale - 1.0).abs() < 1e-3);

        assert!(evaluate_lighthouse_beacon(lerp_p(1.2)).is_none());
    }

    #[test]
    fn lighthouse_beacon_row_start_is_in_full_plateau() {
        let st = evaluate_lighthouse_beacon([-14_970.1, 3_592.5, -98_254.0]).expect("visible");
        assert!((0.1..=0.9).contains(&st.dist_frac));
        assert!((st.raw_alpha - 100.0).abs() < 1e-4);
        assert!((st.alpha_norm - 112.0 / 255.0).abs() < 1e-5);
    }

    #[test]
    fn lighthouse_beacon_projection_culls_behind_camera_and_premultiplies_rgb() {
        let st = evaluate_lighthouse_beacon(lerp_p(0.5)).expect("plateau");
        let target = Vec3::from_array(LIGHTHOUSE_BEACON_P1_MM);
        let eye_front = target + Vec3::new(0.0, 0.0, -50_000.0);
        let view_front = Mat4::look_at_rh(eye_front, target, Vec3::NEG_Y);
        let proj = Mat4::perspective_rh(59.49_f32.to_radians(), 16.0 / 9.0, 100.0, 100_000.0);
        let (top, bot, rgba) =
            project_lighthouse_beacon_quad_ndc(&st, proj * view_front, 0.0).expect("in front");
        // Centered at screen origin `(0, 0)` with half-width `25 / 320` and half-height `25 / 240`.
        assert!((top[0] + 25.0 / 320.0).abs() < 1e-3);
        assert!((top[2] - 25.0 / 320.0).abs() < 1e-3);
        assert!((top[1] - 25.0 / 240.0).abs() < 1e-3);
        assert!((bot[1] + 25.0 / 240.0).abs() < 1e-3);
        let expected_a = 112.0 / 255.0;
        assert!((rgba[3] - expected_a).abs() < 1e-5);
        assert!((rgba[0] - (128.0 / 255.0) * expected_a).abs() < 1e-5);

        // Looking away from beacon must return `None` (`clip.w <= 0.0`).
        let view_away = Mat4::look_at_rh(
            eye_front,
            eye_front + Vec3::new(0.0, 0.0, -10_000.0),
            Vec3::NEG_Y,
        );
        assert!(project_lighthouse_beacon_quad_ndc(&st, proj * view_away, 0.0).is_none());
    }
}

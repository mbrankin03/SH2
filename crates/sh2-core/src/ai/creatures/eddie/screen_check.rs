//! Camera viewport frustum visibility checks (`enCheckIntoScreen` `SLUS_202.28` `0x001432d0` /
//! retail PC `sh2pc.exe` `FUN_004b0ed0` `0x004b0ed0`, `FUN_004a6cb0` `0x004a6cb0`, `FUN_00448090`
//! `0x00448090`).

use super::EddieController;
use glam::{Mat4, Vec3};

/// Eddie body-height offset (`850.0` mm = `0x44548000`) passed as `enSetSize` `param_3`
/// (`work+0x78` on retail PC `sh2pc.exe` `0x004b2bc3` / `0x004b3092` / `0x004b34a0`, `0x84` on
/// `SLUS_202.28`) and tested as the upper-body second point in `FUN_004a6cb0` (`0x004a6cb0`).
pub const EDB_SCREEN_CHECK_HEIGHT_MM: f32 = 850.0;

/// Active camera viewport frustum used by `enCheckIntoScreen` (`SLUS_202.28` `0x001432d0` /
/// `sh2pc.exe` `FUN_004a6cb0` `0x004a6cb0` + `FUN_00448090` `0x00448090`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenFrustum {
    /// Active PS2 `VbWvsMatrix` (`+X` right, `+Y` down, `+Z` forward; `0x010e59d0` / `0x01f80e00`).
    pub wvs_matrix: Mat4,
    /// Vertical field of view in radians.
    pub fov_y_rad: f32,
    /// Viewport aspect ratio (`width / height`).
    pub aspect: f32,
}

impl ScreenFrustum {
    /// Construct a new [`ScreenFrustum`] from the active PS2 `VbWvsMatrix`, vertical FOV (radians),
    /// and viewport aspect ratio (`width / height`).
    #[must_use]
    pub const fn new(wvs_matrix: Mat4, fov_y_rad: f32, aspect: f32) -> Self {
        Self {
            wvs_matrix,
            fov_y_rad,
            aspect,
        }
    }
}

/// Tests whether a single world-space point projects inside the exact `[0, screen_w] × [0, screen_h]`
/// viewport frustum with positive camera depth (`sh2pc.exe` `FUN_00448090` `0x00448090` /
/// `SLUS_202.28` `shScreenClipF`, zero screen margins).
#[must_use]
pub fn is_point_into_screen(frustum: &ScreenFrustum, world_pos: Vec3) -> bool {
    if !frustum.fov_y_rad.is_finite()
        || frustum.fov_y_rad <= 0.0
        || frustum.fov_y_rad >= std::f32::consts::PI
        || !frustum.aspect.is_finite()
        || frustum.aspect <= 0.0
    {
        return true;
    }
    let view = frustum.wvs_matrix.transform_point3(world_pos);
    if !view.is_finite() || view.z <= 1e-3 {
        return false;
    }
    let tan_half_y = (frustum.fov_y_rad * 0.5).tan();
    let tan_half_x = tan_half_y * frustum.aspect;
    view.x.abs() <= view.z * tan_half_x && view.y.abs() <= view.z * tan_half_y
}

/// Retail PC two-point `enCheckIntoScreen` (`sh2pc.exe` `FUN_004a6cb0` `0x004a6cb0` +
/// `FUN_00448090` `0x00448090`): tests feet `(x, y, z)` and upper body
/// `(x, y ∓ body_height_mm, z)` (`-` for grounded enemies with `(flags & 0x40) == 0`, `+` for
/// ceiling-anchored enemies with `(flags & 0x40) != 0`).
///
/// Returns `true` if **either** point falls inside the viewport frustum, or when `frustum` is
/// `None` (headless simulation without a camera).
#[must_use]
pub fn en_check_into_screen(
    frustum: Option<&ScreenFrustum>,
    pos: Vec3,
    body_height_mm: f32,
    ceiling_anchored: bool,
) -> bool {
    let Some(f) = frustum else {
        return true;
    };
    if is_point_into_screen(f, pos) {
        return true;
    }
    let second_y = if ceiling_anchored {
        pos.y + body_height_mm
    } else {
        pos.y - body_height_mm
    };
    is_point_into_screen(f, Vec3::new(pos.x, second_y, pos.z))
}

/// Eddie's retail PC screen-visibility wrapper (`sh2pc.exe` `FUN_004b0ed0` `0x004b0ed0`):
/// unconditionally returns `true` in Room 1 (`phase == 0`), and delegates to
/// [`en_check_into_screen`] with `EDB_SCREEN_CHECK_HEIGHT_MM` (`850.0` mm) in Room 2 (`phase == 1`).
#[must_use]
pub fn eddie_check_into_screen(phase: u8, frustum: Option<&ScreenFrustum>, pos: Vec3) -> bool {
    if phase == 0 {
        return true;
    }
    en_check_into_screen(frustum, pos, EDB_SCREEN_CHECK_HEIGHT_MM, false)
}

impl EddieController {
    /// Applies the `enCheckIntoScreen` (`sh2pc.exe` `FUN_004b0ed0` `0x004b0ed0`) gate inside
    /// `enEDBCanSeePlayer` (`SLUS_202.28` `0x0014ce50:1862` / `sh2pc.exe` `FUN_004b1ca0`
    /// `0x004b1ca0:753`): sight tier `2` (`dist < 4000 && ang < PI/6`) requires `in_screen`,
    /// otherwise falling through to tier `1` (`ang <= 1.3962635`).
    #[inline]
    #[must_use]
    pub const fn apply_into_screen_to_sight(raw_see: u8, in_screen: bool) -> u8 {
        if raw_see == 2 && !in_screen {
            1
        } else {
            raw_see
        }
    }
}

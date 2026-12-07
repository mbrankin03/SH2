//! Retail PC `sh2pc.exe` footstep trajectory math (`FUN_004c8590..0x004c8bc0`)
//! and PS2 prototype `now_loading.c` (`0x00298fa0..0x00299170`) timing constants.

/// Exact footstep cadence period in seconds (`sh2pc.exe` `FUN_00406be0` `0x0062edf4` = `1.0f`).
pub const FOOTSTEP_CADENCE_SECS: f32 = 1.0;

/// Exact footstep fade-to-black decay duration in seconds (`sh2pc.exe` `FUN_00406ab0` ->
/// `FUN_004783b0(4.0f)` `0x40800000`; also `SLUS_202.28` `NowLoadingCheck` `0x00298fc0` = `4.0f`).
pub const FOOTSTEP_DECAY_SECS: f32 = 4.0;

/// Retail PC activation delay while faded black (`sh2pc.exe` `FUN_00406ab0`, `_DAT_0093268c >= 3.0f`).
pub const LOADING_ACTIVATION_DELAY_SECS: f32 = 3.0;

/// Retail PC minimum display hold timer (`sh2pc.exe` `FUN_00406ab0`, `_DAT_00932694 = 1.0f`).
pub const LOADING_MIN_DISPLAY_SECS: f32 = 1.0;

/// Alternating left/right lateral offset in virtual units (`sh2pc.exe` `FUN_004c8bc0`:
/// `-30.0f` = `0xC1F00000` for `foot_side == 1`, `+30.0f` = `0x41F00000` for `foot_side == 0`).
pub const FOOTSTEP_LATERAL_OFFSET: f32 = 30.0;

/// Horizontal aspect correction applied in `FUN_004c87e0` (`0x004c87e0`: `vx *= 0.75`).
pub const FOOTSTEP_X_ASPECT: f32 = 0.75;

/// Path reset boundary in virtual coordinates (`FUN_004c87e0`: `|x| > 320.0 || |y| > 320.0`).
pub const FOOTSTEP_BOUNDS_LIMIT: f32 = 320.0;

/// Texture UV crop bounds (`sh2pc.exe` `0x00890af0` / `0x00890b10`: `3/64..61/64`).
pub const FOOTSTEP_UV_MIN: f32 = 3.0 / 64.0;
pub const FOOTSTEP_UV_MAX: f32 = 61.0 / 64.0;

/// `"NOW LOADING..."` normalized screen position (`FUN_00406be0`: `480/640`, `424/480`).
pub const NOW_LOADING_NORM_X: f32 = 480.0 / 640.0;
pub const NOW_LOADING_NORM_Y: f32 = 424.0 / 480.0;

/// PS2 prototype `NowLoadingDraw` (`SLUS_202.28` `0x00299170`) redraw mask (`_count_51 & 0x3f == 0`).
pub const PS2_NOW_LOADING_PERIOD_MASK: i32 = 0x3f;

/// PS2 prototype `NowLoadingDraw` (`SLUS_202.28` `0x00299170`) X hash multiplier (`_count_51 * 0xce5fdd`).
pub const PS2_NOW_LOADING_X_MULT: i32 = 0x00ce_5fdd;

/// PS2 prototype `NowLoadingDraw` (`SLUS_202.28` `0x00299170`) Y hash multiplier (`_count_51 * 0x2f6f`).
pub const PS2_NOW_LOADING_Y_MULT: i32 = 0x2f6f;

/// PS2 prototype `NowLoadingDraw` (`SLUS_202.28` `0x00299170`) jitter modulus (`% 5`).
pub const PS2_NOW_LOADING_JITTER_MOD: i32 = 5;

/// PS2 prototype `NowLoadingDraw` (`SLUS_202.28` `0x00299170`) base X/Y virtual coordinate (`0xfe` = `254`).
pub const PS2_NOW_LOADING_BASE_XY: i32 = 0xfe;

/// The 8 edge-entry trajectory directions in `sh2pc.exe` `FUN_004c8590` (`dir = rand() & 7`,
/// jump tables `0x004c87a0` & `0x004c87c0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum LoadingPathPattern {
    /// `dir 0`: `y0 = -230, x0 += 128`, `angle += 135 deg`
    TopEdgeRight = 0,
    /// `dir 1`: `y0 = +230, x0 += 128`, `angle -= 135 deg`
    BottomEdgeRight = 1,
    /// `dir 2`: `x0 = -230, y0 += 128`, `angle -= 45 deg`
    LeftEdgeDown = 2,
    /// `dir 3`: `x0 = +230, y0 += 128`, `angle -= 135 deg`
    RightEdgeDown = 3,
    /// `dir 4`: `y0 = +230, x0 -= 128`, `angle -= 45 deg`
    BottomEdgeLeft = 4,
    /// `dir 5`: `y0 = -230, x0 -= 128`, `angle += 45 deg`
    TopEdgeLeft = 5,
    /// `dir 6`: `x0 = +230, y0 -= 128`, `angle += 135 deg`
    RightEdgeUp = 6,
    /// `dir 7`: `x0 = -230, y0 -= 128`, `angle += 45 deg`
    LeftEdgeUp = 7,
}

impl LoadingPathPattern {
    pub const ALL: [Self; 8] = [
        Self::TopEdgeRight,
        Self::BottomEdgeRight,
        Self::LeftEdgeDown,
        Self::RightEdgeDown,
        Self::BottomEdgeLeft,
        Self::TopEdgeLeft,
        Self::RightEdgeUp,
        Self::LeftEdgeUp,
    ];

    /// Select one of the 8 `FUN_004c8590` directions from an index.
    #[must_use]
    pub const fn from_index(index: usize) -> Self {
        Self::ALL[index & 7]
    }

    /// Human-readable label for debug/preview HUDs.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::TopEdgeRight => "0: TopEdgeRight (y=-230, x+=128, +135 deg)",
            Self::BottomEdgeRight => "1: BottomEdgeRight (y=+230, x+=128, -135 deg)",
            Self::LeftEdgeDown => "2: LeftEdgeDown (x=-230, y+=128, -45 deg)",
            Self::RightEdgeDown => "3: RightEdgeDown (x=+230, y+=128, -135 deg)",
            Self::BottomEdgeLeft => "4: BottomEdgeLeft (y=+230, x-=128, -45 deg)",
            Self::TopEdgeLeft => "5: TopEdgeLeft (y=-230, x-=128, +45 deg)",
            Self::RightEdgeUp => "6: RightEdgeUp (x=+230, y-=128, +135 deg)",
            Self::LeftEdgeUp => "7: LeftEdgeUp (x=-230, y-=128, +45 deg)",
        }
    }
}

/// An individual stamped footstep quad in virtual 512x480 centered space (`FUN_004c87e0`).
#[derive(Debug, Clone, Copy)]
pub struct FootstepPrint {
    /// Center X in virtual 512x480 space (`0..512` top-left equivalent = `cx + 256`).
    pub x: f32,
    /// Center Y in virtual 512x480 space (`0..480` top-left equivalent = `cy + 240`).
    pub y: f32,
    /// Orientation angle in radians (`angle_deg.to_radians()`).
    pub angle: f32,
    /// Half-size scale in virtual 512x480 units (`[30.0, 39.0]`, `FUN_004c8590`).
    pub scale: f32,
    /// Alternating foot side (`true` = `foot_side == 1`, U mirrored `61/64 -> 3/64`).
    pub is_right: bool,
    /// Current alpha opacity `[0.0..1.0]` decaying over `FOOTSTEP_DECAY_SECS = 4.0s`.
    pub alpha: f32,
}

/// Active path parameters generated by `FUN_004c8590` (`0x004c8590`).
#[derive(Debug, Clone, Copy)]
pub(super) struct FootstepPathState {
    pub(super) origin_x: f32,
    pub(super) origin_y: f32,
    pub(super) angle_rad: f32,
    pub(super) scale: f32,
    pub(super) stride_dy: f32,
    pub(super) local_y: f32,
    pub(super) foot_side: u8,
    pub(super) active: bool,
}

impl FootstepPathState {
    pub(super) const fn inactive() -> Self {
        Self {
            origin_x: 0.0,
            origin_y: 0.0,
            angle_rad: 0.0,
            scale: 34.0,
            stride_dy: -90.0,
            local_y: 0.0,
            foot_side: 0,
            active: false,
        }
    }

    /// Initializes a new random footstep path matching `sh2pc.exe` `FUN_004c8590` (`0x004c8590`).
    pub(super) fn init_from_rand(
        next_rand: &mut impl FnMut() -> u32,
        forced_dir: Option<LoadingPathPattern>,
    ) -> (LoadingPathPattern, Self) {
        let mut x0 = ((next_rand() % 384) as f32) - 192.0;
        let mut y0 = ((next_rand() % 384) as f32) - 192.0;
        let mut angle_deg = ((next_rand() % 60) as f32) + 60.0;
        let dir =
            forced_dir.unwrap_or_else(|| LoadingPathPattern::from_index(next_rand() as usize));

        // Angle offset (`FUN_004c8590`)
        match dir {
            LoadingPathPattern::TopEdgeRight | LoadingPathPattern::RightEdgeUp => {
                angle_deg += 135.0;
            }
            LoadingPathPattern::BottomEdgeRight | LoadingPathPattern::RightEdgeDown => {
                angle_deg -= 135.0;
            }
            LoadingPathPattern::LeftEdgeDown | LoadingPathPattern::BottomEdgeLeft => {
                angle_deg -= 45.0;
            }
            LoadingPathPattern::TopEdgeLeft | LoadingPathPattern::LeftEdgeUp => {
                angle_deg += 45.0;
            }
        }

        // Edge snap `+-230.0` + perpendicular shift `+-128.0` (jump tables `0x004c87a0` & `0x004c87c0`)
        match dir {
            LoadingPathPattern::TopEdgeRight => {
                y0 = -230.0;
                x0 += 128.0;
            }
            LoadingPathPattern::BottomEdgeRight => {
                y0 = 230.0;
                x0 += 128.0;
            }
            LoadingPathPattern::LeftEdgeDown => {
                x0 = -230.0;
                y0 += 128.0;
            }
            LoadingPathPattern::RightEdgeDown => {
                x0 = 230.0;
                y0 += 128.0;
            }
            LoadingPathPattern::BottomEdgeLeft => {
                y0 = 230.0;
                x0 -= 128.0;
            }
            LoadingPathPattern::TopEdgeLeft => {
                y0 = -230.0;
                x0 -= 128.0;
            }
            LoadingPathPattern::RightEdgeUp => {
                x0 = 230.0;
                y0 -= 128.0;
            }
            LoadingPathPattern::LeftEdgeUp => {
                x0 = -230.0;
                y0 -= 128.0;
            }
        }

        let scale = ((next_rand() % 10) as f32) + 30.0;
        let stride_dy = (((next_rand() % 50) as f32) + 250.0) * scale * -0.01;

        (
            dir,
            Self {
                origin_x: x0,
                origin_y: y0,
                angle_rad: angle_deg.to_radians(),
                scale,
                stride_dy,
                local_y: 0.0,
                foot_side: 0,
                active: true,
            },
        )
    }

    /// Advances one alternating footprint step along the path (`sh2pc.exe` `FUN_004c8bc0` / `FUN_004c87e0`).
    pub(super) fn advance_step(&mut self) -> FootstepPrint {
        self.local_y += self.stride_dy;
        self.foot_side ^= 1;
        let is_right = self.foot_side == 1;
        let local_x = if is_right {
            -FOOTSTEP_LATERAL_OFFSET
        } else {
            FOOTSTEP_LATERAL_OFFSET
        };

        let cos_a = self.angle_rad.cos();
        let sin_a = self.angle_rad.sin();
        let rx = local_x * cos_a - self.local_y * sin_a;
        let ry = local_x * sin_a + self.local_y * cos_a;
        let vx = (self.origin_x + rx) * FOOTSTEP_X_ASPECT;
        let vy = self.origin_y + ry;

        if vx.abs() > FOOTSTEP_BOUNDS_LIMIT || vy.abs() > FOOTSTEP_BOUNDS_LIMIT {
            self.active = false;
        }

        FootstepPrint {
            x: vx + 256.0,
            y: vy + 240.0,
            angle: self.angle_rad,
            scale: self.scale,
            is_right,
            alpha: 1.0,
        }
    }
}

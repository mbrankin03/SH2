//! Authentic 1:1 PS2 Health Status Snapshot Tint & Glitch Scanlines
//! (`look_hp` in `SLUS_202.28` at `0x001d9660`).
//!
//! # Ground Truth (`SLUS_202.28` `look_hp` @ `0x001d9660..0x001da16c`)
//! In Silent Hill 2, the top-left `Status` box is a **live miniature snapshot of the frozen 3D
//! gameplay frame**, modulated by player health with **no ECG waveform line and no status text**:
//! - Normalized health ratio: `ratio = (hp / max_hp).clamp(0.0, 1.0)` (`0x001d96d0`).
//! - Damage factor: `damage = 1.0 - ratio` (`0x001d96e0`).
//! - Horizontal sweep speed: `(1.4 + damage / 0.7) * 30.0 * dt` (`0x001d96e4..0x001d9724`),
//!   wrapping when `sweep_x > -70.0` (`0xc28c0000`) back to `-210.0` (`0xc3520000`).
//! - Heartbeat pulse cycle: `pulse_timer += dt / 2.0`, resets to `0.0` when
//!   `pulse_timer > 0.2 + ratio` (`0x001d9818..0x001d9840`).
//! - Heartbeat brightness modulation when `hp < 0.8 * max_hp` (`0x3f4ccccd`; retail PC `sh2pc.exe`
//!   `0x0046edeb` raises this threshold slightly to `0.9 * max_hp`):
//!   - `pulse_timer < 0.1`: `brightness = 1.0 - 6.0 * pulse_timer` (`0x001d9890..0x001d98ac`)
//!   - `0.1 <= pulse_timer < 0.2`: `brightness = 6.0 * pulse_timer - 0.2` (`0x001d98bc..0x001d9918`)
//!   - Otherwise: `brightness = 1.0` (`0x001d9924`).
//! - Color modulation (`0x001d9a3c..0x001d9b50`, base intensity `160.0` = `0x43200000`):
//!   - `hp >= 0.5 * max_hp`: neutral monochrome `R = G = B = 160.0 * brightness`, `A = 0xa0`.
//!   - `hp < 0.5 * max_hp`: `R = 160.0 * brightness`, `G = B = 160.0 * brightness * (2.0 * ratio)`,
//!     shifting smoothly to pulsing crimson red as `hp -> 0`.
//! - Randomized 2px glitch scanlines (`0x001d9c10..0x001da160`, identical in `sh2pc.exe` `0x0046f3c0`):
//!   whenever `hp < max_hp`, iterates `i < 10.0 - 10.0 * ratio`, seeding `srand(_DAT_0116e664++)`
//!   and with `1/6` probability (`rand() % 6 < 1`) drawing a 2px-tall glitch strip across the
//!   `140x105` snapshot rect (`x in [26..166]`, `y in [49..154]`).

use crate::font::TextRasterizer;

/// Base horizontal sweep start in PS2 centered coordinates (`0xc3520000` at `0x001d9758`).
pub const ECG_SWEEP_START_X: f32 = -210.0;
/// Base horizontal sweep wrap threshold in PS2 centered coordinates (`0xc28c0000` at `0x001d973c`).
pub const ECG_SWEEP_END_X: f32 = -70.0;
/// Base sweep speed factor (`0x3fb33333` at `0x001d96f8`).
pub const ECG_SWEEP_BASE_SPEED: f32 = 1.4;
/// Damage divisor for sweep acceleration (`0x3f333333` at `0x001d96e4`).
pub const ECG_SWEEP_DAMAGE_DIVISOR: f32 = 0.7;
/// PS2 30 Hz frame-time multiplier used in `look_hp` (`0x41f00000` at `0x001d96ac`).
pub const ECG_FRAME_RATE_SCALE: f32 = 30.0;
/// Health ratio below which heartbeat pulsing activates (`0x3f4ccccd` at `0x001d986c`).
pub const ECG_PULSE_THRESHOLD_RATIO: f32 = 0.8;
/// Health ratio below which color shifts from yellow/amber into red (`0x001d9a48`, `max_hp / 2.0`).
pub const ECG_DANGER_COLOR_RATIO: f32 = 0.5;
/// Critical red static threshold matching `SimulationCore` heartbeat haptics (`25%` HP).
pub const ECG_CRITICAL_DANGER_RATIO: f32 = 0.25;
/// Base RGB channel intensity in `look_hp` (`0x43200000` = `160.0` at `0x001d9a6c`).
pub const ECG_BASE_COLOR_INTENSITY: f32 = 160.0;
/// GS alpha byte emitted by `look_hp` (`0xa0` = `160` at `0x001d9ad0` and `0x001d9b30`).
pub const ECG_GS_ALPHA: u8 = 0xa0;
/// Retail PC `sh2pc.exe` (`0x0046efxx`, `sh2pc_00460000.c:7595`) fine-health green tint overlay
/// drawn over the Status 3D snapshot at `hp == max_hp`: `D3DCOLOR 0x1680FF80` -> `RGBA(128, 255, 128, 22)`.
/// (Prototype-vs-retail drift: `SLUS_202.28` `0x001d9afc` omitted this green tint at 100% HP.)
pub const STATUS_FINE_OVERLAY_RGBA: [u8; 4] = [0x80, 0xff, 0x80, 0x16];
/// Retail PC `sh2pc.exe` `look_hp` (`0x0046f150`, `0x0069f390 = 0.7f`): HP ratio below which the
/// crimson (`0x00B00000`) status overlay begins ramping in.
pub const STATUS_PC_RED_START_RATIO: f32 = 0.7;
/// Retail PC `sh2pc.exe` `look_hp` (`0x0046f16b`, `0x0069f38c = 0.6f`): denominator `(0.7 - 0.1)`
/// normalizing the crimson overlay ramp between 70% and 10% HP.
pub const STATUS_PC_RED_RAMP_SPAN: f32 = 0.6;
/// Retail PC `sh2pc.exe` `look_hp` (`0x0046f11a`, `0x0069e7e8 = 0.1f`): HP ratio below which the
/// crimson overlay reaches peak alpha (`64.0 * pulse_brightness`).
pub const STATUS_PC_RED_PEAK_RATIO: f32 = 0.1;
/// Retail PC `sh2pc.exe` `look_hp` (`0x0046f134`, `0x0069f394 = 64.0f`): maximum alpha for the
/// `0x00B00000` crimson status overlay.
pub const STATUS_PC_RED_MAX_ALPHA: f32 = 64.0;
/// Retail PC `sh2pc.exe` `look_hp` (`0x0046f144`, `or $0xb00000, %edi`): crimson overlay RGB.
pub const STATUS_PC_RED_RGB: [u8; 3] = [0xb0, 0x00, 0x00];

/// A single 2px-tall textured VHS glitch strip inside the `140x105` Status snapshot rect
/// (`SLUS_202.28` `look_hp` `0x001d9c10..0x001da160`, `sh2pc.exe` `0x0046f210..0x0046f400`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StatusGlitchStrip {
    /// Horizontal offset from `STATUS_SNAPSHOT_X_512` in `512`-wide logical pixels (`0..140`).
    pub x_off_512: f32,
    /// Vertical offset from `STATUS_SNAPSHOT_Y_448 + 16` in `480`-tall logical pixels (`0..105`).
    pub y_off_448: f32,
    /// Strip width in `512`-wide logical pixels (`1..=140 - x_off_512`).
    pub width_512: f32,
    /// Strip height in `480`-tall logical pixels (always `2.0`).
    pub height_448: f32,
}

/// Top-left `Status` 3D snapshot X in `512x448` PS2 logical space (`256 + (-230) = 26`,
/// `SLUS_202.28` `look_hp` `0x001d9b6c`, `addiu $4, $zero, -0xe6`).
pub const STATUS_SNAPSHOT_X_512: f32 = 26.0;
/// Top-left `Status` 3D snapshot Y in `512x448` PS2 logical space (`224 + (-175) = 49`,
/// `SLUS_202.28` `look_hp` `0x001d9b80`, `addiu $4, $zero, -0xaf`).
pub const STATUS_SNAPSHOT_Y_448: f32 = 49.0;
/// Width of the `Status` 3D snapshot box in `512x448` PS2 logical space (`-90 - (-230) = 140`,
/// `SLUS_202.28` `look_hp` `0x001d9be8`, `addiu $4, $zero, -0x5a`).
pub const STATUS_SNAPSHOT_W_512: f32 = 140.0;
/// Height of the `Status` 3D snapshot box in `512x448` PS2 logical space (`-70 - (-175) = 105`,
/// `SLUS_202.28` `look_hp` `0x001d9bfc`, `addiu $4, $zero, -0x46`).
pub const STATUS_SNAPSHOT_H_448: f32 = 105.0;

/// Coarse health status band reflected in the `Status` snapshot tint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HealthStatus {
    /// `hp >= 0.8 * max_hp`: steady neutral brightness, no heartbeat pulse (`look_hp` `0x001d986c`).
    Fine,
    /// `0.25 * max_hp <= hp < 0.8 * max_hp`: rhythmic heartbeat pulse (neutral `>= 50%`, crimson shift `< 50%`).
    Caution,
    /// `hp < 0.25 * max_hp`: deep crimson pulsing tint with dense glitch scanlines.
    Danger,
}

impl HealthStatus {
    /// Classifies `(hp, max_hp)` into `Fine`, `Caution`, or `Danger`.
    pub fn from_hp(hp: f32, max_hp: f32) -> Self {
        let ratio = if max_hp > 0.0 {
            (hp / max_hp).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if ratio >= ECG_PULSE_THRESHOLD_RATIO {
            Self::Fine
        } else if ratio >= ECG_CRITICAL_DANGER_RATIO {
            Self::Caution
        } else {
            Self::Danger
        }
    }
}

/// Animated state for the top-left `Status` live-snapshot health tint (`look_hp` @ `0x001d9660`).
#[derive(Debug, Clone, PartialEq)]
pub struct HealthEcgState {
    /// Horizontal sweep cursor in PS2 centered coordinates (`-210.0..=-70.0`, `0x116e604`).
    pub sweep_x: f32,
    /// Heartbeat pulse timer in seconds (`0.0..=(0.2 + ratio)`, `0x116e60c`).
    pub pulse_timer: f32,
    /// Current pulse brightness multiplier (`0.4..=1.0`, `0x116e610`).
    pub pulse_brightness: f32,
    /// Deterministic static noise frame counter for `look_hp` (`_DAT_0116e664`, stepped at 30 Hz).
    pub static_frame: u32,
    /// 30 Hz frame accumulator so `static_frame` advances at authentic PS2/PC cadence regardless
    /// of display refresh rate (60/120/240 Hz).
    pub static_accum: f32,
}

impl Default for HealthEcgState {
    fn default() -> Self {
        Self::new()
    }
}

impl HealthEcgState {
    /// Creates a new `HealthEcgState` initialized at `ECG_SWEEP_START_X`.
    pub fn new() -> Self {
        Self {
            sweep_x: ECG_SWEEP_START_X,
            pulse_timer: 0.0,
            pulse_brightness: 1.0,
            static_frame: 0,
            static_accum: 0.0,
        }
    }

    /// Advances the sweep and heartbeat pulse modulation (`SLUS_202.28` `look_hp` `0x001d96a4..0x001d992c`).
    pub fn tick(&mut self, dt: f32, hp: f32, max_hp: f32) {
        let dt = dt.clamp(0.0, 0.1);
        let ratio = if max_hp > 0.0 {
            (hp / max_hp).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let damage = 1.0 - ratio;

        let speed = ECG_SWEEP_BASE_SPEED + damage / ECG_SWEEP_DAMAGE_DIVISOR;
        self.sweep_x += speed * ECG_FRAME_RATE_SCALE * dt;
        if self.sweep_x > ECG_SWEEP_END_X {
            self.sweep_x = ECG_SWEEP_START_X;
        }

        self.pulse_timer += dt / 2.0;
        if self.pulse_timer > 0.2 + ratio {
            self.pulse_timer = 0.0;
        }

        if ratio < ECG_PULSE_THRESHOLD_RATIO {
            if self.pulse_timer < 0.1 {
                self.pulse_brightness = (1.0 - 6.0 * self.pulse_timer).clamp(0.4, 1.0);
            } else if self.pulse_timer < 0.2 {
                self.pulse_brightness = (6.0 * self.pulse_timer - 0.2).clamp(0.4, 1.0);
            } else {
                self.pulse_brightness = 1.0;
            }
        } else {
            self.pulse_brightness = 1.0;
        }

        // Advance `_DAT_0116e664` (`static_frame`) at authentic PS2/PC 30 Hz cadence rather than
        // display refresh rate (e.g. 240 Hz) so VHS scanline strips don't flicker 8x too fast.
        let glitch_iters = Self::glitch_scanline_iterations(hp, max_hp);
        self.static_accum += dt;
        let step_30hz = 1.0 / ECG_FRAME_RATE_SCALE;
        while self.static_accum >= step_30hz {
            self.static_accum -= step_30hz;
            self.static_frame = self.static_frame.wrapping_add(glitch_iters.max(1));
        }
    }

    /// Returns the exact `SLUS_202.28` `look_hp` (`0x001d9c10`) glitch scanline loop iteration
    /// count: `ceil(10.0 - 10.0 * (hp / max_hp))` (`0` at 100% HP, `1..=10` whenever `hp < max_hp`).
    pub fn glitch_scanline_iterations(hp: f32, max_hp: f32) -> u32 {
        let ratio = if max_hp > 0.0 {
            (hp / max_hp).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let limit = 10.0 - ratio * 10.0;
        if limit <= 0.0 {
            0
        } else {
            limit.ceil().clamp(0.0, 10.0) as u32
        }
    }

    /// Deterministic C-standard LCG matching PS2 `srand`/`rand` used in `look_hp` (`0x001d9c30`).
    #[inline]
    fn lcg_rand(state: &mut u32) -> u32 {
        *state = state.wrapping_mul(1103515245).wrapping_add(12345);
        (*state >> 16) & 0x7fff
    }

    /// Computes the exact `SLUS_202.28` `look_hp` (`0x001d9a3c..0x001d9b50`) GS RGBA vertex color:
    /// - `hp >= 0.5 * max_hp` (`0x001d9afc`): `R = G = B = 160.0 * pulse`, `A = 0xa0`.
    /// - `hp < 0.5 * max_hp` (`0x001d9a64`): `R = 160.0 * pulse`, `G = B = 160.0 * pulse * (2.0 * ratio)`, `A = 0xa0`.
    pub fn status_color_rgba(&self, hp: f32, max_hp: f32) -> [u8; 4] {
        let ratio = if max_hp > 0.0 {
            (hp / max_hp).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let pulse = self.pulse_brightness;
        if ratio >= ECG_DANGER_COLOR_RATIO {
            let c = (ECG_BASE_COLOR_INTENSITY * pulse).round().clamp(0.0, 255.0) as u8;
            [c, c, c, ECG_GS_ALPHA]
        } else {
            let r = (ECG_BASE_COLOR_INTENSITY * pulse).round().clamp(0.0, 255.0) as u8;
            let gb = (ECG_BASE_COLOR_INTENSITY * pulse * (2.0 * ratio))
                .round()
                .clamp(0.0, 255.0) as u8;
            [r, gb, gb, ECG_GS_ALPHA]
        }
    }

    /// Computes the `(x, y, width, height)` viewport pixel rectangle for the live 3D game snapshot
    /// inside a swapchain of `(viewport_w, viewport_h)`, derived 1:1 from `sh2pc.exe` `look_hp`
    /// (`sh2pc_00460000.c:7524-7578`: `X = 26..166 / 512`, `Y = 65..170 / 480` = `(49 + 16) / 480`)
    /// inside the centered 4:3 UI canvas (`ps2_ui_canvas_rect`).
    pub fn snapshot_viewport_rect(viewport_w: f32, viewport_h: f32) -> (f32, f32, f32, f32) {
        Self::snapshot_viewport_rect_with_mode(
            viewport_w,
            viewport_h,
            crate::layout::UiAspectLayoutMode::Authentic4x3Pillarbox,
        )
    }

    /// Anchor-aware variant of [`Self::snapshot_viewport_rect`] honoring [`crate::layout::UiAspectLayoutMode`]
    /// (`UiAnchor::Left`, `SH2-512`).
    #[must_use]
    pub fn snapshot_viewport_rect_with_mode(
        viewport_w: f32,
        viewport_h: f32,
        mode: crate::layout::UiAspectLayoutMode,
    ) -> (f32, f32, f32, f32) {
        let vp = crate::layout::UiViewport::ps2_512x480(viewport_w, viewport_h, mode);
        (
            vp.anchor_x(crate::layout::UiAnchor::Left, STATUS_SNAPSHOT_X_512),
            vp.y(STATUS_SNAPSHOT_Y_448),
            vp.w(STATUS_SNAPSHOT_W_512),
            vp.h(STATUS_SNAPSHOT_H_448),
        )
    }

    /// Computes the exact `SLUS_202.28` (`0x001d9c10..0x001da160`) / `sh2pc.exe`
    /// (`0x0046f210..0x0046f400`) 2px-tall textured VHS glitch strips inside the `140x105` Status
    /// snapshot rect.
    ///
    /// On PS2 and retail PC, these strips are **textured slices of the captured 3D framebuffer**
    /// shifted vertically by `+2px` (never untextured solid grey rectangles), so the GPU blitter
    /// renders them directly onto the 3D snapshot viewport via scissor rects.
    pub fn glitch_strips(&self, hp: f32, max_hp: f32) -> Vec<StatusGlitchStrip> {
        let iters = Self::glitch_scanline_iterations(hp, max_hp);
        let mut strips = Vec::with_capacity(iters as usize);
        for i in 0..iters {
            let mut rng = self.static_frame.wrapping_add(i);
            let x_off = (Self::lcg_rand(&mut rng) % 0x8c) as f32;
            let y_off = (Self::lcg_rand(&mut rng) % 0x69) as f32;
            let mut strip_w_512 = (Self::lcg_rand(&mut rng) % 0x69) as f32;
            let prob = Self::lcg_rand(&mut rng) % 6;
            if prob < 1 {
                if x_off + strip_w_512 > STATUS_SNAPSHOT_W_512 {
                    strip_w_512 = STATUS_SNAPSHOT_W_512 - x_off;
                }
                if strip_w_512 > 0.0 {
                    strips.push(StatusGlitchStrip {
                        x_off_512: x_off,
                        y_off_448: y_off,
                        width_512: strip_w_512,
                        height_448: 2.0,
                    });
                }
            }
        }
        strips
    }

    /// Renders the exact retail PC `sh2pc.exe` `look_hp` (`0x0046ee66..0x0046f196`,
    /// `sh2pc_00460000.c:7505-7673`) base brightness dim and second-pass health color overlay over
    /// the live frozen 3D snapshot cutout inside the `512x480` rasterizer canvas:
    /// - Base snapshot brightness modulation: `160.0 * pulse_brightness / 255.0`.
    /// - `hp >= max_hp` (`100%`): `0x1680FF80` -> `RGBA(128, 255, 128, 22)` fine green wash.
    /// - `0.7 * max_hp <= hp < max_hp`: `0x00FF0000` (`A = 0`, transparent — no color tint, e.g.
    ///   `97/100` HP intentionally has no green wash per retail `sh2pc.exe` `0x0046f0e0`,
    ///   `if (fVar20 != fVar1) fVar19 = 0x00FF0000`).
    /// - Prototype drift: `SLUS_202.28` `look_hp` (`0x001d9660`, `Item/otn_itemmain.c:3308-3322`)
    ///   has no green tint at any HP (`hp >= max_hp * 0.5` uses neutral grey `pulse * 160`).
    /// - `0.1 * max_hp <= hp < 0.7 * max_hp`: `RGBA(176, 0, 0, alpha)` where
    ///   `alpha = ((0.7 - ratio) / 0.6) * pulse_brightness * 64.0`.
    /// - `hp < 0.1 * max_hp`: `RGBA(176, 0, 0, pulse_brightness * 64.0)`.
    ///
    /// Textured 2px VHS glitch strips (`0x001d9c10` / `0x0046f210`) are returned by
    /// [`Self::glitch_strips`] and blitted from the 3D snapshot texture on the GPU rather than
    /// painted as solid opaque bars.
    pub fn draw_snapshot_tint(&self, hp: f32, max_hp: f32, rasterizer: &mut TextRasterizer) {
        self.draw_snapshot_tint_with_mode(
            hp,
            max_hp,
            crate::layout::UiAspectLayoutMode::Authentic4x3Pillarbox,
            rasterizer,
        );
    }

    /// Anchor-aware variant of [`Self::draw_snapshot_tint`] honoring [`crate::layout::UiAspectLayoutMode`]
    /// (`UiAnchor::Left`, `SH2-512`).
    pub fn draw_snapshot_tint_with_mode(
        &self,
        hp: f32,
        max_hp: f32,
        mode: crate::layout::UiAspectLayoutMode,
        rasterizer: &mut TextRasterizer,
    ) {
        let (x0, y0, w, h) = if mode.is_responsive_widescreen() {
            let (fx, fy, fw, fh) = Self::snapshot_viewport_rect_with_mode(
                rasterizer.width as f32,
                rasterizer.height as f32,
                mode,
            );
            (
                fx.round().max(0.0) as usize,
                fy.round().max(0.0) as usize,
                fw.round().max(1.0) as usize,
                fh.round().max(1.0) as usize,
            )
        } else {
            let sx = rasterizer.width as f32 / 512.0;
            let sy = rasterizer.height as f32 / 480.0;
            (
                (STATUS_SNAPSHOT_X_512 * sx).round() as usize,
                ((STATUS_SNAPSHOT_Y_448 + 16.0) * sy).round() as usize,
                (STATUS_SNAPSHOT_W_512 * sx).round().max(1.0) as usize,
                (STATUS_SNAPSHOT_H_448 * sy).round().max(1.0) as usize,
            )
        };

        let ratio = if max_hp > 0.0 {
            (hp / max_hp).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let dim_a = (255.0 - ECG_BASE_COLOR_INTENSITY * self.pulse_brightness)
            .round()
            .clamp(0.0, 255.0) as u8;
        if dim_a > 0 {
            rasterizer.fill_rect(x0, y0, w, h, [0, 0, 0, dim_a]);
        }

        if ratio >= 1.0 {
            rasterizer.fill_rect(x0, y0, w, h, STATUS_FINE_OVERLAY_RGBA);
        } else if ratio < STATUS_PC_RED_START_RATIO {
            let red_factor = if ratio < STATUS_PC_RED_PEAK_RATIO {
                1.0
            } else {
                ((STATUS_PC_RED_START_RATIO - ratio) / STATUS_PC_RED_RAMP_SPAN).clamp(0.0, 1.0)
            };
            let tint_a = (red_factor * self.pulse_brightness * STATUS_PC_RED_MAX_ALPHA)
                .round()
                .clamp(0.0, 255.0) as u8;
            if tint_a > 0 {
                rasterizer.fill_rect(
                    x0,
                    y0,
                    w,
                    h,
                    [
                        STATUS_PC_RED_RGB[0],
                        STATUS_PC_RED_RGB[1],
                        STATUS_PC_RED_RGB[2],
                        tint_a,
                    ],
                );
            }
        }
    }
}

mod red_cross;
pub use red_cross::{
    RedCrossIconState, RED_CROSS_ICON_PATH, RED_CROSS_MAX_PULSE, RED_CROSS_MIN_PULSE,
    RED_CROSS_PULSE_STEP,
};

#[cfg(test)]
mod tests;

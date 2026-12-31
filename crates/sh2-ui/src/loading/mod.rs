//! Authentic Retail PC Footstep Loading Screen (`sh2pc.exe` `FUN_00406ab0`, `FUN_00406be0`,
//! `FUN_004c8500..0x004c8bc0`) and PS2 prototype `now_loading.c` (`0x00298fa0..0x00299170`).
//!
//! Prototype (`SLUS_202.28`) vs Retail PC (`sh2pc.exe`) drift:
//! - `SLUS_202.28` `now_loading.c` (`0x00298fa0..0x00299170`) has no footsteps; it triggers
//!   `ScreenEffectFadeStart(4.0f, 1)` (`0x40800000`) and draws jittered `\c\hNow loading` every
//!   64 frames (`_count_51 & 0x3f == 0`) at `((count * 0xce5fdd) % 5 + 0xfe, (count * 0x2f6f) % 5 + 0xfe)`.
//! - Retail PC `sh2pc.exe` loads `data/etc/effect/footmark.tbn2` (`FUN_004c8500`), stamps
//!   alternating footsteps every `1.0f` second (`FUN_00406be0`), decays them over `4.0f` seconds
//!   (`FUN_00406ab0` -> `FUN_004783b0(4.0f)`), and renders `"NOW LOADING..."` (`common_msg_e.mes`
//!   ID `25`) at `(480/640 * W, 424/480 * H)` with `fontWide(16, 24)`.

mod path;
mod render;
mod sprite;

pub use path::{
    FootstepPrint, LoadingPathPattern, FOOTSTEP_BOUNDS_LIMIT, FOOTSTEP_CADENCE_SECS,
    FOOTSTEP_DECAY_SECS, FOOTSTEP_LATERAL_OFFSET, FOOTSTEP_UV_MAX, FOOTSTEP_UV_MIN,
    FOOTSTEP_X_ASPECT, LOADING_ACTIVATION_DELAY_SECS, LOADING_MIN_DISPLAY_SECS, NOW_LOADING_NORM_X,
    NOW_LOADING_NORM_Y, PS2_NOW_LOADING_BASE_XY, PS2_NOW_LOADING_JITTER_MOD,
    PS2_NOW_LOADING_PERIOD_MASK, PS2_NOW_LOADING_X_MULT, PS2_NOW_LOADING_Y_MULT,
};
pub use sprite::{FootstepSprite, FootstepSpriteTier};

use path::FootstepPathState;
use sh2_core::config::{AppConfig, LoadingScreenStyle};

/// Visual presentation mode for [`LoadingScreen`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LoadingScreenMode {
    /// Retail PC `sh2pc.exe` (`FUN_00406ab0` / `FUN_00406be0` / `FUN_004c8500..0x004c8bc0`)
    /// animated `footmark.tbn2` footprints + `"NOW LOADING..."`.
    #[default]
    RetailPcFootsteps,
    /// PS2 prototype `SLUS_202.28` `now_loading.c` (`NowLoadingCheck` `0x00298fc0`,
    /// `NowLoadingDraw` `0x00299170`): jittered `"Now loading"` stamped every 64 frames
    /// (`_count_51 & 0x3f == 0`) with 4.0s fade decay (`ScreenEffectFadeStart(4.0f, 1)`).
    Ps2NowLoadingJitter,
}

impl LoadingScreenMode {
    /// Human-readable label for debug/preview HUDs.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::RetailPcFootsteps => "Retail PC Footsteps (sh2pc.exe FUN_004c8500)",
            Self::Ps2NowLoadingJitter => "PS2 Prototype Text Jitter (SLUS_202.28 NowLoadingDraw)",
        }
    }

    /// Toggles between [`Self::RetailPcFootsteps`] and [`Self::Ps2NowLoadingJitter`].
    #[must_use]
    pub const fn toggle(self) -> Self {
        match self {
            Self::RetailPcFootsteps => Self::Ps2NowLoadingJitter,
            Self::Ps2NowLoadingJitter => Self::RetailPcFootsteps,
        }
    }
}

/// Resolves `(mode, use_hd_footmark, use_4k_footmark)` from `cfg.effective_loading_screen_style()`
/// and `cfg.video.texture_quality`, returning `None` when [`LoadingScreenStyle::Instant`] is active (`SH2-76`).
#[must_use]
pub const fn resolve_loading_screen_presentation(
    cfg: &AppConfig,
) -> Option<(LoadingScreenMode, bool, bool)> {
    match cfg.effective_loading_screen_style() {
        LoadingScreenStyle::RetailFootstepsOriginal => {
            Some((LoadingScreenMode::RetailPcFootsteps, false, false))
        }
        LoadingScreenStyle::RetailFootstepsSh2eeHd => Some((
            LoadingScreenMode::RetailPcFootsteps,
            true,
            cfg.video.texture_quality.uses_4k_albedo(),
        )),
        LoadingScreenStyle::Ps2PrototypeText => {
            Some((LoadingScreenMode::Ps2NowLoadingJitter, false, false))
        }
        LoadingScreenStyle::Instant => None,
    }
}

/// Loading screen state machine porting `sh2pc.exe` `FUN_00406ab0` / `FUN_00406be0` /
/// `FUN_004c8590..0x004c8bc0` and `SLUS_202.28` `NowLoadingDraw` (`0x00299170`).
#[derive(Debug, Clone)]
pub struct LoadingScreen {
    pub elapsed_seconds: f32,
    pub footsteps: Vec<FootstepPrint>,
    pub step_counter: usize,
    pub next_step_timer: f32,
    pub step_cadence: f32,
    pub path_pattern: LoadingPathPattern,
    pub mode: LoadingScreenMode,
    /// Set to `true` during [`Self::tick`] when a new footstep print was stamped this frame.
    pub step_spawned_this_tick: bool,
    /// Foot side (`true` = right, `false` = left) of the most recently stamped footstep (`FUN_004c8bc0`).
    pub last_step_is_right: bool,
    pub load_completed: bool,
    pub transition_ready: bool,
    pub min_duration: f32,
    pub require_press_to_continue: bool,
    pub fade_alpha: f32,
    /// Whether to use the SH2:EE HD `sh2e/effect/footmark.tbn2` (256x256) sprite when installed.
    /// Set to `false` in strict 1:1 Vanilla PS2/PC mode (`LoadingScreenStyle::RetailFootstepsOriginal`).
    pub use_hd_footmark: bool,
    /// Whether to use the 4K AI Master `mods/sh2_4k_textures/effect/footmark.dds` sprite when installed.
    /// Set to `true` only when `RetailFootstepsSh2eeHd` + `Ai4k*` texture tier is active (`SH2-142`, `SH2-76`).
    pub use_4k_footmark: bool,
    pub target_room_label: String,
    /// PS2 prototype `_count_51` 30 Hz frame counter (`SLUS_202.28` `NowLoadingDraw` `0x00299170`).
    pub ps2_frame_counter: i32,
    /// Current jittered X coordinate in 512x480 virtual space (`(count * 0xce5fdd) % 5 + 0xfe`).
    pub ps2_text_x_512: i32,
    /// Current jittered Y coordinate in 512x480 virtual space (`(count * 0x2f6f) % 5 + 0xfe`).
    pub ps2_text_y_480: i32,
    /// Current `"Now loading"` opacity decaying over 4.0s (`ScreenEffectFadeStart(4.0f, 1)`).
    pub ps2_text_alpha: f32,
    /// Active UI aspect-ratio layout mode (`SH2-512`, default `Authentic4x3Pillarbox`).
    pub ui_layout_mode: crate::layout::UiAspectLayoutMode,
    ps2_frame_accum: f32,
    rng_state: u32,
    path_state: FootstepPathState,
}

static TRANSITION_CYCLE_COUNTER: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

impl LoadingScreen {
    /// Creates a new footstep loading screen cycling deterministically through `dir = 0..8`.
    pub fn new(target_label: impl Into<String>, min_duration: f32, require_press: bool) -> Self {
        let cycle = TRANSITION_CYCLE_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Self::new_with_seed(target_label, min_duration, require_press, cycle)
    }

    /// Creates a [`LoadingScreen`] configured from [`AppConfig`] (`SH2-76`), returning `None`
    /// when [`LoadingScreenStyle::Instant`] (or `debug.instant_room_transitions`) is active.
    #[must_use]
    pub fn from_config(target_label: impl Into<String>, cfg: &AppConfig) -> Option<Self> {
        let (mode, use_hd, use_4k) = resolve_loading_screen_presentation(cfg)?;
        let mut ls = Self::new(
            target_label,
            cfg.debug.min_loading_screen_seconds as f32,
            cfg.debug.require_press_to_continue,
        )
        .with_mode(mode);
        ls.use_hd_footmark = use_hd;
        ls.use_4k_footmark = use_4k;
        ls.ui_layout_mode = cfg.effective_ui_aspect_layout_mode();
        Some(ls)
    }

    /// Synchronizes `mode`, `use_hd_footmark`, and `use_4k_footmark` from `cfg` (`SH2-76`).
    pub fn apply_config_style(&mut self, cfg: &AppConfig) {
        if let Some((mode, use_hd, use_4k)) = resolve_loading_screen_presentation(cfg) {
            self.mode = mode;
            self.use_hd_footmark = use_hd;
            self.use_4k_footmark = use_4k;
        }
        self.ui_layout_mode = cfg.effective_ui_aspect_layout_mode();
    }

    /// Creates a new footstep loading screen with an explicit deterministic seed.
    pub fn new_with_seed(
        target_label: impl Into<String>,
        min_duration: f32,
        require_press: bool,
        seed: usize,
    ) -> Self {
        let path_pattern = LoadingPathPattern::from_index(seed);
        let rng_state = (seed as u32)
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        Self {
            elapsed_seconds: 0.0,
            footsteps: Vec::with_capacity(16),
            step_counter: 0,
            next_step_timer: 0.0, // Immediately stamps first footstep on tick (`FUN_00406be0`)
            step_cadence: FOOTSTEP_CADENCE_SECS,
            path_pattern,
            mode: LoadingScreenMode::RetailPcFootsteps,
            step_spawned_this_tick: false,
            last_step_is_right: false,
            load_completed: false,
            transition_ready: false,
            min_duration,
            require_press_to_continue: require_press,
            fade_alpha: 1.0,
            use_hd_footmark: true,
            use_4k_footmark: true,
            target_room_label: target_label.into(),
            ps2_frame_counter: 0,
            ps2_text_x_512: PS2_NOW_LOADING_BASE_XY,
            ps2_text_y_480: PS2_NOW_LOADING_BASE_XY,
            ps2_text_alpha: 1.0,
            ui_layout_mode: crate::layout::UiAspectLayoutMode::Authentic4x3Pillarbox,
            ps2_frame_accum: 0.0,
            rng_state,
            path_state: FootstepPathState::inactive(),
        }
    }

    /// Sets an explicit initial direction (`dir in 0..8`, `FUN_004c8590`).
    pub fn with_pattern(mut self, pattern: LoadingPathPattern) -> Self {
        self.path_pattern = pattern;
        self.path_state.active = false;
        self
    }

    /// Sets the visual mode (`RetailPcFootsteps` vs `Ps2NowLoadingJitter`).
    pub fn with_mode(mut self, mode: LoadingScreenMode) -> Self {
        self.mode = mode;
        self
    }

    /// Marks the background asset load as complete.
    pub fn mark_completed(&mut self) {
        self.load_completed = true;
    }

    /// Returns `Some(is_right)` if a footstep was stamped on the most recent [`Self::tick`].
    #[must_use]
    pub const fn spawned_step_this_tick(&self) -> Option<bool> {
        if self.step_spawned_this_tick {
            Some(self.last_step_is_right)
        } else {
            None
        }
    }

    /// Computes exact PS2 `NowLoadingDraw` (`SLUS_202.28` `0x00299170`) virtual `(x, y)` coordinates
    /// for frame counter `_count_51`.
    #[must_use]
    pub const fn ps2_now_loading_jitter_xy(count: i32) -> (i32, i32) {
        let x = (count.wrapping_mul(PS2_NOW_LOADING_X_MULT) % PS2_NOW_LOADING_JITTER_MOD)
            + PS2_NOW_LOADING_BASE_XY;
        let y = (count.wrapping_mul(PS2_NOW_LOADING_Y_MULT) % PS2_NOW_LOADING_JITTER_MOD)
            + PS2_NOW_LOADING_BASE_XY;
        (x, y)
    }

    /// Advances loading screen timers, footstep cadence (`1.0s`), `4.0s` fade-to-black decay,
    /// and PS2 prototype `NowLoadingDraw` (`0x00299170`) 30 Hz jitter counter.
    pub fn tick(&mut self, dt: f32) {
        let dt = dt.max(0.0);
        self.elapsed_seconds += dt;
        self.step_spawned_this_tick = false;

        match self.mode {
            LoadingScreenMode::RetailPcFootsteps => {
                // Cadence timer (`FUN_00406be0`: decrement by `dt`, when `<= 0` add `1.0f` and stamp)
                self.next_step_timer -= dt;
                if self.next_step_timer <= 0.0 {
                    self.next_step_timer += self.step_cadence.max(0.1);
                    self.spawn_next_footstep();
                }

                // Exact 4.0s linear decay (`FUN_00406ab0` -> `FUN_004783b0(4.0f)`)
                let decay = dt / FOOTSTEP_DECAY_SECS;
                for step in &mut self.footsteps {
                    step.alpha = (step.alpha - decay).max(0.0);
                }
                self.footsteps.retain(|s| s.alpha > 0.01);
            }
            LoadingScreenMode::Ps2NowLoadingJitter => {
                // `SLUS_202.28` `NowLoadingDraw` (`0x00299170`): `_count_51` advances at 30 Hz,
                // redrawing jittered `Now loading` whenever `_count_51 & 0x3f == 0` and decaying
                // continuously over `4.0s` (`ScreenEffectFadeStart(4.0f, 1)` at `0x00298fc0`).
                self.ps2_frame_accum += dt * 30.0;
                let mut did_reset = false;
                let mut frames_after_reset = 0u32;
                while self.ps2_frame_accum >= 1.0 {
                    self.ps2_frame_accum -= 1.0;
                    if (self.ps2_frame_counter & PS2_NOW_LOADING_PERIOD_MASK) == 0 {
                        let (jx, jy) = Self::ps2_now_loading_jitter_xy(self.ps2_frame_counter);
                        self.ps2_text_x_512 = jx;
                        self.ps2_text_y_480 = jy;
                        self.ps2_text_alpha = 1.0;
                        did_reset = true;
                        frames_after_reset = 0;
                    } else if did_reset {
                        frames_after_reset += 1;
                    }
                    self.ps2_frame_counter = self.ps2_frame_counter.wrapping_add(1);
                }
                let decay_dt = if did_reset {
                    (frames_after_reset as f32 + self.ps2_frame_accum) / 30.0
                } else {
                    dt
                };
                self.ps2_text_alpha =
                    (self.ps2_text_alpha - decay_dt / FOOTSTEP_DECAY_SECS).max(0.0);
            }
        }

        if self.load_completed
            && !self.require_press_to_continue
            && self.elapsed_seconds >= self.min_duration
        {
            self.transition_ready = true;
        }
    }

    /// Stamps the next alternating footstep along the active `FUN_004c8590` path (`FUN_004c8bc0`).
    fn spawn_next_footstep(&mut self) {
        if !self.path_state.active {
            let forced = if self.step_counter == 0 {
                Some(self.path_pattern)
            } else {
                None
            };
            let mut rng_state = self.rng_state;
            let (pattern, state) = FootstepPathState::init_from_rand(
                &mut || {
                    // Standard MSVC LCG matching `sh2pc.exe` `rand()` (`0..=32767`).
                    rng_state = rng_state.wrapping_mul(214_013).wrapping_add(2_531_011);
                    (rng_state >> 16) & 0x7fff
                },
                forced,
            );
            self.rng_state = rng_state;
            self.path_pattern = pattern;
            self.path_state = state;
        }

        self.step_counter += 1;
        let print = self.path_state.advance_step();
        self.step_spawned_this_tick = true;
        self.last_step_is_right = print.is_right;
        self.footsteps.push(print);
    }

    /// User pressed confirm / continue button.
    pub fn handle_confirm(&mut self) -> bool {
        if self.load_completed && self.elapsed_seconds >= self.min_duration {
            self.transition_ready = true;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests;

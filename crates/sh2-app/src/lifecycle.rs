//! Pure cross-platform window/surface lifecycle state machine (`SH2-7`).
//!
//! On Android (`NativeActivity` / `winit::platform::android`), the OS destroys the underlying
//! `ANativeWindow` whenever the app enters `Suspended` and supplies a new `ANativeWindow` on
//! subsequent `Resumed` events. Dropping the `wgpu::Surface` on `Suspended` and recreating it on
//! `Resumed` keeps `sh2-core` simulation state and the Vulkan `wgpu::Device` / `wgpu::Queue`
//! intact across background/foreground transitions.

/// Current runtime surface lifecycle phase for [`SurfaceLifecycleController`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SurfaceLifecycleState {
    /// Initial state before the first `ApplicationHandler::resumed` callback.
    #[default]
    Uninitialized,
    /// `AppState` is initialized and a valid `wgpu::Surface` is attached.
    Active,
    /// `AppState` and `wgpu::Device`/`Queue` remain alive, but the `wgpu::Surface` has been
    /// dropped while the app is backgrounded (`ANativeWindow` destroyed).
    Suspended,
}

/// Action the `ApplicationHandler` should execute in response to a lifecycle callback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleAction {
    /// First `resumed`: perform full `bootstrap_app_state` initialization.
    BootstrapApp,
    /// Subsequent `resumed` after `suspended`: recreate `Window` + `wgpu::Surface` while keeping
    /// `sh2-core` state and `wgpu::Device` / `wgpu::Queue` intact.
    RecreateSurface,
    /// `suspended` while active: drop `wgpu::Surface`, clear held input, and pause audio.
    DropSurface,
    /// Duplicate or inapplicable transition; no state mutation required.
    NoOp,
}

/// Deterministic state machine tracking `Resumed` / `Suspended` surface lifecycle transitions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SurfaceLifecycleController {
    state: SurfaceLifecycleState,
    suspend_count: u64,
    resume_count: u64,
}

impl SurfaceLifecycleController {
    /// Creates a new lifecycle controller in [`SurfaceLifecycleState::Uninitialized`].
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: SurfaceLifecycleState::Uninitialized,
            suspend_count: 0,
            resume_count: 0,
        }
    }

    /// Returns the current [`SurfaceLifecycleState`].
    #[must_use]
    pub const fn state(&self) -> SurfaceLifecycleState {
        self.state
    }

    /// Returns how many times the surface transitioned into [`SurfaceLifecycleState::Suspended`].
    #[must_use]
    pub const fn suspend_count(&self) -> u64 {
        self.suspend_count
    }

    /// Returns how many times the app entered [`SurfaceLifecycleState::Active`] via `resumed`.
    #[must_use]
    pub const fn resume_count(&self) -> u64 {
        self.resume_count
    }

    /// Handles `ApplicationHandler::resumed` and returns the required [`LifecycleAction`].
    pub fn on_resumed(&mut self) -> LifecycleAction {
        match self.state {
            SurfaceLifecycleState::Uninitialized => {
                self.state = SurfaceLifecycleState::Active;
                self.resume_count += 1;
                LifecycleAction::BootstrapApp
            }
            SurfaceLifecycleState::Suspended => {
                self.state = SurfaceLifecycleState::Active;
                self.resume_count += 1;
                LifecycleAction::RecreateSurface
            }
            SurfaceLifecycleState::Active => LifecycleAction::NoOp,
        }
    }

    /// Handles `ApplicationHandler::suspended` and returns the required [`LifecycleAction`].
    pub fn on_suspended(&mut self) -> LifecycleAction {
        match self.state {
            SurfaceLifecycleState::Active => {
                self.state = SurfaceLifecycleState::Suspended;
                self.suspend_count += 1;
                LifecycleAction::DropSurface
            }
            SurfaceLifecycleState::Uninitialized | SurfaceLifecycleState::Suspended => {
                LifecycleAction::NoOp
            }
        }
    }

    /// Returns `true` when the surface is active and frame rendering/presentation is safe.
    #[must_use]
    pub const fn should_render(&self) -> bool {
        matches!(self.state, SurfaceLifecycleState::Active)
    }

    /// Returns `true` when `about_to_wait` should schedule the next frame redraw.
    #[must_use]
    pub const fn should_request_redraw(&self) -> bool {
        matches!(self.state, SurfaceLifecycleState::Active)
    }
}

/// Snapshot of audio and FMV pause states captured immediately before entering `Suspended`
/// (`SH2-509`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SuspendAudioSnapshot {
    /// Configured master audio volume (`0.0..=1.0`) to restore on `Resumed`.
    pub master_volume: f32,
    /// `true` if BGM playback was already paused prior to `Suspended`.
    pub bgm_already_paused: bool,
    /// `true` if Pocket Radio static playback was already paused prior to `Suspended`.
    pub radio_already_paused: bool,
    /// `true` if spatial and looping SE handles were already paused prior to `Suspended`.
    pub spatial_se_already_paused: bool,
    /// `true` if a cutscene/dialogue voice handle was actively playing prior to `Suspended`.
    pub voice_was_playing: bool,
    /// `true` if an FMV playback session (`fmv_session`) was active prior to `Suspended`.
    pub fmv_active: bool,
    /// `true` if `FmvPlaybackState::is_paused` itself was already `true` prior to `Suspended`
    /// (independent of transient modal pauses like Pause menu or Dev Console).
    pub fmv_playback_already_paused: bool,
    /// `true` if the active FMV audio/clock was effectively paused prior to `Suspended` (via
    /// `FmvPlaybackState::is_paused`, FMV viewer pause, Pause menu, Bug Reporter, or Dev Console).
    pub fmv_audio_already_paused: bool,
}

/// Concrete audio and FMV restore actions to execute when transitioning from `Suspended` back to
/// `Resumed` (`SH2-509`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SuspendAudioResumePlan {
    /// Master audio volume (`0.0..=1.0`) to restore on `Resumed`.
    pub master_volume: f32,
    /// `true` when BGM should be unpaused (`false` if it was already paused before `Suspended`).
    pub unpause_bgm: bool,
    /// `true` when Pocket Radio static should be unpaused.
    pub unpause_radio: bool,
    /// `true` when spatial and looping SE handles should be unpaused.
    pub unpause_spatial_se: bool,
    /// `true` when cutscene/dialogue voice should be resumed.
    pub resume_voice: bool,
    /// `true` when `FmvPlaybackState::is_paused` should be cleared back to `false` (restoring its
    /// pre-suspend value independently of any open modal pause).
    pub unpause_fmv_playback: bool,
    /// Explicit FMV audio paused state to enforce after BGM restore when an FMV session was active
    /// (`Some(false)` to resume playing FMV audio, `Some(true)` to preserve a user- or
    /// modal-paused FMV even if BGM was unpaused, `None` when no FMV was active).
    pub restore_fmv_audio_paused: Option<bool>,
}

/// Pure, idempotent tracker recording pre-suspend audio and FMV pause states so `Resumed`
/// restores only streams that were actively playing before `Suspended` (`SH2-509`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SuspendAudioTracker {
    saved: Option<SuspendAudioSnapshot>,
}

impl SuspendAudioTracker {
    /// Creates a new tracker with no saved suspend snapshot.
    #[must_use]
    pub const fn new() -> Self {
        Self { saved: None }
    }

    /// Returns `true` when a pre-suspend audio snapshot is currently held.
    #[must_use]
    pub const fn is_suspended(&self) -> bool {
        self.saved.is_some()
    }

    /// Records `snapshot` on the first `Suspended` transition and returns `true`.
    ///
    /// Duplicate calls while already suspended are idempotent no-ops returning `false` so
    /// already-paused streams from the first suspend never overwrite the original pre-suspend
    /// state.
    pub fn on_suspended(&mut self, snapshot: SuspendAudioSnapshot) -> bool {
        if self.saved.is_some() {
            return false;
        }
        self.saved = Some(snapshot);
        true
    }

    /// Consumes the saved pre-suspend snapshot on `Resumed` and returns the
    /// [`SuspendAudioResumePlan`] describing which streams to unpause.
    ///
    /// Returns `None` if no suspend snapshot is active.
    pub fn on_resumed(&mut self) -> Option<SuspendAudioResumePlan> {
        let snap = self.saved.take()?;
        Some(SuspendAudioResumePlan {
            master_volume: snap.master_volume,
            unpause_bgm: !snap.bgm_already_paused,
            unpause_radio: !snap.radio_already_paused,
            unpause_spatial_se: !snap.spatial_se_already_paused,
            resume_voice: snap.voice_was_playing,
            unpause_fmv_playback: snap.fmv_active && !snap.fmv_playback_already_paused,
            restore_fmv_audio_paused: snap.fmv_active.then_some(snap.fmv_audio_already_paused),
        })
    }
}

#[cfg(test)]
#[path = "lifecycle_tests.rs"]
mod tests;

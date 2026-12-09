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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_resume_bootstraps_and_duplicate_resume_is_noop() {
        let mut ctrl = SurfaceLifecycleController::new();
        assert_eq!(ctrl.state(), SurfaceLifecycleState::Uninitialized);
        assert!(!ctrl.should_render());
        assert!(!ctrl.should_request_redraw());

        assert_eq!(ctrl.on_resumed(), LifecycleAction::BootstrapApp);
        assert_eq!(ctrl.state(), SurfaceLifecycleState::Active);
        assert_eq!(ctrl.resume_count(), 1);
        assert_eq!(ctrl.suspend_count(), 0);
        assert!(ctrl.should_render());
        assert!(ctrl.should_request_redraw());

        // Desktop/Android duplicate resumed while already active must not re-bootstrap.
        assert_eq!(ctrl.on_resumed(), LifecycleAction::NoOp);
        assert_eq!(ctrl.state(), SurfaceLifecycleState::Active);
        assert_eq!(ctrl.resume_count(), 1);
    }

    #[test]
    fn suspend_before_bootstrap_is_noop() {
        let mut ctrl = SurfaceLifecycleController::new();
        assert_eq!(ctrl.on_suspended(), LifecycleAction::NoOp);
        assert_eq!(ctrl.state(), SurfaceLifecycleState::Uninitialized);
        assert_eq!(ctrl.suspend_count(), 0);
    }

    #[test]
    fn suspend_drops_surface_and_resume_recreates_without_rebootstrap() {
        let mut ctrl = SurfaceLifecycleController::new();
        assert_eq!(ctrl.on_resumed(), LifecycleAction::BootstrapApp);

        // Backgrounding drops surface and pauses rendering/redraw requests.
        assert_eq!(ctrl.on_suspended(), LifecycleAction::DropSurface);
        assert_eq!(ctrl.state(), SurfaceLifecycleState::Suspended);
        assert_eq!(ctrl.suspend_count(), 1);
        assert!(!ctrl.should_render());
        assert!(!ctrl.should_request_redraw());

        // Duplicate suspend is a no-op.
        assert_eq!(ctrl.on_suspended(), LifecycleAction::NoOp);
        assert_eq!(ctrl.suspend_count(), 1);

        // Foregrounding recreates surface without re-running bootstrap.
        assert_eq!(ctrl.on_resumed(), LifecycleAction::RecreateSurface);
        assert_eq!(ctrl.state(), SurfaceLifecycleState::Active);
        assert_eq!(ctrl.resume_count(), 2);
        assert!(ctrl.should_render());
        assert!(ctrl.should_request_redraw());
    }

    #[test]
    fn repeated_suspend_resume_cycles_preserve_counters() {
        let mut ctrl = SurfaceLifecycleController::new();
        assert_eq!(ctrl.on_resumed(), LifecycleAction::BootstrapApp);
        for cycle in 1..=5 {
            assert_eq!(ctrl.on_suspended(), LifecycleAction::DropSurface);
            assert_eq!(ctrl.suspend_count(), cycle);
            assert_eq!(ctrl.on_resumed(), LifecycleAction::RecreateSurface);
            assert_eq!(ctrl.resume_count(), cycle + 1);
        }
        assert!(ctrl.should_render());
    }
}

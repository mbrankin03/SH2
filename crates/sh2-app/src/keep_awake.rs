//! Cross-platform RAII display/system idle inhibitor (`SH2-311`).
//!
//! Gamepad input does not reset Wayland/X11/Windows/macOS idle timers, which causes
//! monitor sleep and fires `WindowEvent::Focused(false)` mid-gameplay. [`WakeLockGuard`]
//! acquires an OS display + idle wake lock while the window is focused with an active
//! swapchain surface, and releases it automatically on blur, suspend, or drop.

/// Backend abstraction for acquiring an OS sleep/display inhibitor handle.
///
/// Dropping the returned handle releases the inhibitor.
pub(crate) trait WakeLockBackend {
    /// RAII handle whose drop releases the active wake lock.
    type Handle;

    /// Acquires a display + idle wake lock.
    fn acquire(&mut self) -> Result<Self::Handle, String>;
}

/// Platform [`WakeLockBackend`] backed by `keepawake` on desktop targets (Linux, macOS, Windows)
/// and a no-op on other targets (e.g. Android).
#[derive(Debug, Default)]
pub(crate) struct SystemWakeLockBackend;

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
impl WakeLockBackend for SystemWakeLockBackend {
    type Handle = keepawake::KeepAwake;

    fn acquire(&mut self) -> Result<Self::Handle, String> {
        keepawake::Builder::default()
            .display(true)
            .idle(true)
            .reason("Playing Silent Hill 2")
            .app_name("Silent Hill 2")
            .app_reverse_domain("org.silenthill2.openport")
            .create()
            .map_err(|err| err.to_string())
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
impl WakeLockBackend for SystemWakeLockBackend {
    type Handle = ();

    fn acquire(&mut self) -> Result<Self::Handle, String> {
        Ok(())
    }
}

/// RAII wake-lock state controller generic over [`WakeLockBackend`] for deterministic testing.
pub(crate) struct WakeLockController<B: WakeLockBackend> {
    backend: B,
    handle: Option<B::Handle>,
}

impl<B: WakeLockBackend> WakeLockController<B> {
    /// Creates an inactive [`WakeLockController`] without acquiring an OS wake lock yet.
    #[must_use]
    pub(crate) fn new(backend: B) -> Self {
        Self {
            backend,
            handle: None,
        }
    }

    /// Returns `true` if a wake-lock handle is currently held.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn is_active(&self) -> bool {
        self.handle.is_some()
    }

    /// Transitions the wake lock to `active` (idempotent).
    ///
    /// Acquisition failures (e.g., headless CI or unavailable D-Bus session) degrade
    /// gracefully with a warning log rather than panicking.
    pub(crate) fn set_active(&mut self, active: bool) -> bool {
        if active {
            if self.handle.is_some() {
                return true;
            }
            match self.backend.acquire() {
                Ok(handle) => {
                    self.handle = Some(handle);
                    tracing::debug!("[WakeLock] Acquired OS display/idle inhibitor.");
                }
                Err(err) => {
                    tracing::warn!(
                        "[WakeLock] Failed to acquire OS display/idle inhibitor (continuing without wake lock): {err}"
                    );
                }
            }
        } else if self.handle.take().is_some() {
            tracing::debug!("[WakeLock] Released OS display/idle inhibitor.");
        }
        self.handle.is_some()
    }
}

/// Production RAII wake-lock guard stored on [`crate::state::AppState`] (`SH2-311`).
pub(crate) type WakeLockGuard = WakeLockController<SystemWakeLockBackend>;

impl WakeLockGuard {
    /// Creates a new [`WakeLockGuard`] and immediately acquires the OS wake lock when `active` is `true`.
    #[must_use]
    pub(crate) fn new_for_focus(active: bool) -> Self {
        let mut guard = Self::new(SystemWakeLockBackend);
        guard.set_active(active);
        guard
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::{WakeLockBackend, WakeLockController};

    #[derive(Default)]
    struct MockState {
        acquires: Cell<usize>,
        drops: Cell<usize>,
        fail_next: Cell<bool>,
    }

    struct MockHandle {
        state: Rc<MockState>,
    }

    impl Drop for MockHandle {
        fn drop(&mut self) {
            self.state.drops.set(self.state.drops.get() + 1);
        }
    }

    struct MockBackend {
        state: Rc<MockState>,
    }

    impl MockBackend {
        fn new() -> (Self, Rc<MockState>) {
            let state = Rc::new(MockState::default());
            (
                Self {
                    state: Rc::clone(&state),
                },
                state,
            )
        }
    }

    impl WakeLockBackend for MockBackend {
        type Handle = MockHandle;

        fn acquire(&mut self) -> Result<Self::Handle, String> {
            self.state.acquires.set(self.state.acquires.get() + 1);
            if self.state.fail_next.get() {
                Err("D-Bus session unavailable".to_string())
            } else {
                Ok(MockHandle {
                    state: Rc::clone(&self.state),
                })
            }
        }
    }

    #[test]
    fn test_sh2_311_wake_lock_acquire_release_and_idempotency() {
        let (backend, state) = MockBackend::new();
        let mut guard = WakeLockController::new(backend);

        assert!(!guard.is_active());
        assert_eq!(state.acquires.get(), 0);
        assert_eq!(state.drops.get(), 0);

        // Acquire on focus/active surface.
        assert!(guard.set_active(true));
        assert!(guard.is_active());
        assert_eq!(state.acquires.get(), 1);
        assert_eq!(state.drops.get(), 0);

        // Repeated acquire is idempotent.
        assert!(guard.set_active(true));
        assert_eq!(state.acquires.get(), 1);
        assert_eq!(state.drops.get(), 0);

        // Release on blur/suspend drops the handle.
        assert!(!guard.set_active(false));
        assert!(!guard.is_active());
        assert_eq!(state.acquires.get(), 1);
        assert_eq!(state.drops.get(), 1);

        // Repeated release is idempotent.
        assert!(!guard.set_active(false));
        assert_eq!(state.drops.get(), 1);

        // Re-acquire on focus restored / surface recreated.
        assert!(guard.set_active(true));
        assert_eq!(state.acquires.get(), 2);
        assert_eq!(state.drops.get(), 1);
    }

    #[test]
    fn test_sh2_311_wake_lock_releases_on_drop() {
        let (backend, state) = MockBackend::new();
        {
            let mut guard = WakeLockController::new(backend);
            assert!(guard.set_active(true));
            assert_eq!(state.acquires.get(), 1);
            assert_eq!(state.drops.get(), 0);
        }
        assert_eq!(state.drops.get(), 1);
    }

    #[test]
    fn test_sh2_311_wake_lock_degrades_gracefully_on_backend_error() {
        let (backend, state) = MockBackend::new();
        state.fail_next.set(true);
        let mut guard = WakeLockController::new(backend);

        // Acquisition failure does not panic and leaves guard inactive.
        assert!(!guard.set_active(true));
        assert!(!guard.is_active());
        assert_eq!(state.acquires.get(), 1);
        assert_eq!(state.drops.get(), 0);

        // Once the backend recovers, a subsequent focus transition succeeds.
        state.fail_next.set(false);
        assert!(guard.set_active(true));
        assert!(guard.is_active());
        assert_eq!(state.acquires.get(), 2);
    }
}

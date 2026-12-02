//! Free-cam noclip controller for stage inspection and camera debug.
//!
//! # Debug Camera Controls & Cutscene Priority (`SH2-212`)
//! Decouples the active viewport from James Sunderland's camera script rail (`.cam`),
//! allowing arbitrary six-degrees-of-freedom navigation throughout the level geometry.
//!
//! [`FreeCam`] is currently an unwired developer inspection struct (not instantiated in
//! `sh2-app` or `sh2-core`). When wired into a future debug viewport, callers must check
//! [`FreeCam::yields_to_external_camera`] against `SimulationCore::modern_camera.handoff` so
//! scripted stage event cameras (`vcSetEventCamParamRefView` `SLUS_202.28` `0x0019db10` /
//! `sh2pc.exe` `0x0051d280`), `.dds` `DramaDemo` cutscenes (`0x001b0f00` / `0x004a2110`), and
//! 2D puzzle cutaways retain camera authority unless an explicit developer override is enabled.

use glam::Vec3;
use sh2_core::modern_camera::ExternalCameraHandoff;

/// Free-flying debug camera state used by Developer Console Noclip (`F4`).
#[derive(Debug, Clone, Default)]
pub struct FreeCam {
    /// World position $(X, Y, Z)$.
    pub position: Vec3,
    /// Pitch angle in radians (vertical look).
    pub pitch: f32,
    /// Yaw angle in radians (horizontal heading).
    pub yaw: f32,
    /// Translation movement speed in world units per second.
    pub speed: f32,
}

impl FreeCam {
    /// Returns `true` when an active scripted event camera (`vcSetEventCamParamRefView`
    /// `0x0019db10` / `0x0051d280`), `.dds` `DramaDemo` cutscene (`0x001b0f00` / `0x004a2110`),
    /// or 2D puzzle cutaway currently holds camera authority over gameplay cameras (`SH2-212`).
    #[must_use]
    pub const fn yields_to_external_camera(handoff: &ExternalCameraHandoff) -> bool {
        handoff.locks_camera_controls()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_core::camera::CameraSnapshot;
    use sh2_core::cutscene::CutsceneCameraSnapshot;

    #[test]
    fn freecam_yields_to_scripted_event_and_cutscene_locks() {
        assert!(!FreeCam::yields_to_external_camera(
            &ExternalCameraHandoff::GameplayActive
        ));
        assert!(FreeCam::yields_to_external_camera(
            &ExternalCameraHandoff::ScriptedEventLocked {
                current: CameraSnapshot::default(),
                is_hard_cut: true,
            }
        ));
        assert!(FreeCam::yields_to_external_camera(
            &ExternalCameraHandoff::CutsceneLocked {
                current: CutsceneCameraSnapshot {
                    eye: Vec3::ZERO,
                    interest: Vec3::Z,
                    roll_radians: 0.0,
                    plane: 448.0,
                    fov_y_radians: std::f32::consts::FRAC_PI_4,
                    is_hard_cut: false,
                },
            }
        ));
    }
}

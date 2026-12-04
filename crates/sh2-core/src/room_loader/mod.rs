//! Automated Room & Stage `.cam` Trigger Volume Hook (`SH2-50`, `SH2-246`).
//!
//! Maps Silent Hill 2 retail stage IDs (`1..=58`), room identifiers (`"er01"`, `"ob01"`, `"rr01"`,
//! `"ap06"`, `"ma01"`, etc.), and relative map/camera paths into canonical `.cam` room identifiers,
//! resolving SH2:EE widescreen/high-framerate override files (`sh2e/bg/<area>/<room>.cam` and
//! `sh2e/bg2/<area>/<room>.cam`) before falling back to vanilla retail `data/bg/...` (`SH2-50`).
//!
//! Verified 1:1 against retail PC `sh2pc.exe` `StgOverlayGetStageData` (`0x00494ec0`, jump table
//! `0x00495048`) and PS2 prototype `SLUS_202.28` (`0x00228670`).

mod descriptors;
#[cfg(test)]
mod tests;

pub use descriptors::stage_room_descriptor;

use sh2_assets::formats::cam::normalize_room_cam_rel_path;

/// Descriptor for a stage's default entry room and canonical `.cam` path (`SH2-50`, `SH2-246`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StageRoomDescriptor {
    /// Retail stage index (`1..=58`, `sh2pc.exe` `0x00495048` jump table).
    pub stage_id: u16,
    /// Stage display name.
    pub stage_name: &'static str,
    /// Canonical default room identifier (e.g. `"er01"`, `"ob01"`, `"ap06"`, `"th01"`, `"ma01"`).
    pub default_room_id: &'static str,
    /// Canonical relative `.cam` path under `data/` or `sh2e/` (e.g. `"bg/er/er01.cam"`, `"bg2/ma/ma01.cam"`).
    pub default_cam_rel_path: &'static str,
}

/// Returns the canonical default room identifier (`"er01"`, `"ob01"`, `"ap06"`, `"ma01"`, etc.)
/// for a retail `stage_id` (`1..=58`).
#[inline]
#[must_use]
pub const fn default_room_id_for_stage(stage_id: u16) -> Option<&'static str> {
    match stage_room_descriptor(stage_id) {
        Some(desc) => Some(desc.default_room_id),
        None => None,
    }
}

/// Normalizes an explicit room identifier or falls back to the stage's canonical default room.
#[must_use]
pub fn resolve_room_id_for_stage_or_override(
    stage_id: u16,
    room_override: Option<&str>,
) -> Option<String> {
    if let Some(ov) = room_override {
        if let Some((room_id, _)) = normalize_room_cam_rel_path(ov) {
            return Some(room_id);
        }
    }
    default_room_id_for_stage(stage_id).map(str::to_string)
}

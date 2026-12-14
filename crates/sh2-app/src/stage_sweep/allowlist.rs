//! Documented allowlist for intentional horror flicker, cutscene-only rooms lacking `.cld`
//! collision files, and special dark/blackout rooms in the 214-room visual sweep (`SH2-290`).

use super::metrics::AnomalyFlag;

/// Per-room allowlist entry suppressing specific expected anomaly flags with a documented reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AllowlistRule {
    /// Canonical lowercase room ID (e.g. `"qp05"`).
    pub room_id: &'static str,
    /// Allow missing `.cld` floor/wall collision file on the retail disc.
    pub allow_no_cld: bool,
    /// Allow intentional horror lighting flicker (e.g. broken fluorescent corridors).
    pub allow_flicker: bool,
    /// Allow intentionally pitch-black / blackout rooms (e.g. unlit cutscene voids).
    pub allow_pitch_black: bool,
    /// Allow high clear-color ratio (e.g. open sky/void cutscene arenas).
    pub allow_void_clear: bool,
    /// Human-readable justification citing `SLUS_202.28` / retail disc behavior.
    pub reason: &'static str,
}

/// Static allowlist of rooms with documented retail exceptions.
pub const ROOM_ALLOWLIST: &[AllowlistRule] = &[
    AllowlistRule {
        room_id: "qp05",
        allow_no_cld: true,
        allow_flicker: false,
        allow_pitch_black: true,
        allow_void_clear: true,
        reason: "Stage 52 Dog Ending cutscene room (`RoomNameLastStage` 0x001b0780): no `.cld` on retail disc; cutaway diorama.",
    },
    AllowlistRule {
        room_id: "qp01",
        allow_no_cld: true,
        allow_flicker: false,
        allow_pitch_black: false,
        allow_void_clear: true,
        reason: "Stage 51 Final Boss rooftop (`RoomNameLastStage` 0x001b0780): no `.cld` on retail disc; open fog/sky arena.",
    },
    AllowlistRule {
        room_id: "qt01",
        allow_no_cld: true,
        allow_flicker: false,
        allow_pitch_black: true,
        allow_void_clear: true,
        reason: "Stage 53 Born from a Wish opening (`FilesBgStage_qt` 0x00340180): no `.cld` on retail disc; cutscene vignette.",
    },
    AllowlistRule {
        room_id: "hp101",
        allow_no_cld: false,
        allow_flicker: true,
        allow_pitch_black: false,
        allow_void_clear: false,
        reason: "Brookhaven Otherworld corridor (`RoomNameHospital` 0x001af7b0): intentional broken-fluorescent horror flicker.",
    },
    AllowlistRule {
        room_id: "ps135",
        allow_no_cld: false,
        allow_flicker: true,
        allow_pitch_black: false,
        allow_void_clear: false,
        reason: "Labyrinth corridor (`RoomNameDelusion` 0x001afcb0): intentional flickering strobe horror lighting.",
    },
];

/// Looks up the allowlist rule for `room_id` (case-insensitive), if any.
#[must_use]
pub fn lookup_allowlist(room_id: &str) -> Option<&'static AllowlistRule> {
    ROOM_ALLOWLIST
        .iter()
        .find(|r| r.room_id.eq_ignore_ascii_case(room_id))
}

/// Returns `true` if `flag` is explicitly permitted for `room_id` by [`ROOM_ALLOWLIST`].
#[must_use]
pub fn is_anomaly_allowlisted(room_id: &str, flag: AnomalyFlag) -> bool {
    let Some(rule) = lookup_allowlist(room_id) else {
        return false;
    };
    match flag {
        AnomalyFlag::FlickerOscillation => rule.allow_flicker,
        AnomalyFlag::PitchBlack => rule.allow_pitch_black,
        AnomalyFlag::VoidClearColor => rule.allow_void_clear,
        AnomalyFlag::FloorMismatch => rule.allow_no_cld,
        AnomalyFlag::BlownOut
        | AnomalyFlag::CameraInsideWall
        | AnomalyFlag::NonFiniteMatrix
        | AnomalyFlag::AssetLoadError => false,
    }
}

/// Partitions raw anomaly flags into `(unmasked_failures, allowlisted_notes)`.
#[must_use]
pub fn filter_allowlisted_anomalies(
    room_id: &str,
    flags: &[AnomalyFlag],
) -> (Vec<AnomalyFlag>, Vec<AnomalyFlag>) {
    let mut failures = Vec::new();
    let mut allowlisted = Vec::new();
    for &f in flags {
        if is_anomaly_allowlisted(room_id, f) {
            allowlisted.push(f);
        } else {
            failures.push(f);
        }
    }
    (failures, allowlisted)
}

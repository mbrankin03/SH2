//! Documented allowlist for intentional horror flicker, cutscene-only rooms lacking `.cld`
//! collision files, special dark/blackout rooms, and verified `640x352` 1× sub-Nyquist aliasing
//! rooms in the 212-room visual sweep (`SH2-290`, `SH2-484`).

use super::metrics::AnomalyFlag;
use super::report::VisualSweepMode;

/// Mode scope controlling where [`AnomalyFlag::FlickerOscillation`] is explicitly allowlisted
/// (`SH2-484`), keeping the detector strictly armed on every unaffected mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlickerAllowScope {
    /// Never allowlisted in either mode.
    None,
    /// Allowlisted only in [`VisualSweepMode::VanillaPs2`]; `Enhanced` stays strictly checked.
    VanillaOnly,
    /// Allowlisted only in [`VisualSweepMode::Enhanced`]; `VanillaPs2` stays strictly checked.
    EnhancedOnly,
    /// Allowlisted in both `VanillaPs2` and `Enhanced`.
    Both,
}

impl FlickerAllowScope {
    /// Returns `true` when `mode` falls inside this allowlist scope.
    #[must_use]
    pub const fn allows_mode(self, mode: VisualSweepMode) -> bool {
        match self {
            Self::None => false,
            Self::VanillaOnly => matches!(mode, VisualSweepMode::VanillaPs2),
            Self::EnhancedOnly => matches!(mode, VisualSweepMode::Enhanced),
            Self::Both => true,
        }
    }
}

/// Per-room allowlist entry suppressing specific expected anomaly flags with a documented reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AllowlistRule {
    /// Canonical lowercase room ID (e.g. `"qp05"`).
    pub room_id: &'static str,
    /// Allow missing `.cld` floor/wall collision file on the retail disc.
    pub allow_no_cld: bool,
    /// Mode scope allowing [`AnomalyFlag::FlickerOscillation`] (intentional horror flicker or
    /// experimentally proven `640x352` 1× sub-Nyquist texture/geometry aliasing).
    pub allow_flicker: FlickerAllowScope,
    /// Allow intentionally pitch-black / blackout rooms (e.g. unlit cutscene voids).
    pub allow_pitch_black: bool,
    /// Allow high clear-color ratio (e.g. open sky/void cutscene arenas).
    pub allow_void_clear: bool,
    /// Human-readable justification citing `SLUS_202.28`, retail disc behavior, or measured proof.
    pub reason: &'static str,
}

/// Static allowlist of rooms with documented retail or `640x352` 1× sampling exceptions.
pub const ROOM_ALLOWLIST: &[AllowlistRule] = &[
    AllowlistRule {
        room_id: "qp05",
        allow_no_cld: true,
        allow_flicker: FlickerAllowScope::EnhancedOnly,
        allow_pitch_black: true,
        allow_void_clear: true,
        reason: "Stage 52 Dog Ending cutscene room (`RoomNameLastStage` 0x001b0780): no `.cld` on retail disc; Enhanced SMAA 1x amplifies `512`-mip-capped CRT scanline moire (`off=23.84`, `low=37.90`, `high=35.85`, `full_mips=13.46`; Vanilla passes at `22.28`, `SH2-484`).",
    },
    AllowlistRule {
        room_id: "qp01",
        allow_no_cld: true,
        allow_flicker: FlickerAllowScope::None,
        allow_pitch_black: false,
        allow_void_clear: true,
        reason: "Stage 51 Final Boss rooftop (`RoomNameLastStage` 0x001b0780): no `.cld` on retail disc; open fog/sky arena.",
    },
    AllowlistRule {
        room_id: "qt01",
        allow_no_cld: true,
        allow_flicker: FlickerAllowScope::None,
        allow_pitch_black: true,
        allow_void_clear: true,
        reason: "Stage 53 Born from a Wish opening (`FilesBgStage_qt` 0x00340180): no `.cld` on retail disc; cutscene vignette.",
    },
    AllowlistRule {
        room_id: "hp101",
        allow_no_cld: false,
        allow_flicker: FlickerAllowScope::Both,
        allow_pitch_black: false,
        allow_void_clear: false,
        reason: "Brookhaven Otherworld corridor (`RoomNameHospital` 0x001af7b0): intentional broken-fluorescent horror flicker.",
    },
    AllowlistRule {
        room_id: "ps135",
        allow_no_cld: false,
        allow_flicker: FlickerAllowScope::Both,
        allow_pitch_black: false,
        allow_void_clear: false,
        reason: "Labyrinth corridor (`RoomNameDelusion` 0x001afcb0): intentional flickering strobe horror lighting.",
    },
    AllowlistRule {
        room_id: "ps113",
        allow_no_cld: false,
        allow_flicker: FlickerAllowScope::VanillaOnly,
        allow_pitch_black: false,
        allow_void_clear: false,
        reason: "Prison/Labyrinth grated room (`ps113`, `SH2-484`): Vanilla `MXL=0` / `Levels=1` ceiling diamond-mesh grate aliasing (`29.94` -> `18.11` with full mips; Enhanced passes at `23.24`).",
    },
    AllowlistRule {
        room_id: "th09",
        allow_no_cld: false,
        allow_flicker: FlickerAllowScope::VanillaOnly,
        allow_pitch_black: false,
        allow_void_clear: false,
        reason: "Heaven's Night dressing room (`th09`, `SH2-484`): Vanilla 1x no-AA thin wooden louvered blind slat aliasing (`35.96`, `35.64` even with full mips; Enhanced SMAA passes at `11.99`).",
    },
    AllowlistRule {
        room_id: "ps21",
        allow_no_cld: false,
        allow_flicker: FlickerAllowScope::Both,
        allow_pitch_black: false,
        allow_void_clear: false,
        reason: "Toluca Prison cafeteria (`ps21`, `SH2-484`): `MXL=0` / `512`-mip-cap concrete pillar texture aliasing (`Vanilla 32.81 -> 12.34` full mips, `Enhanced 28.03 -> 8.76` full mips; `0.00` static).",
    },
    AllowlistRule {
        room_id: "rr75",
        allow_no_cld: false,
        allow_flicker: FlickerAllowScope::Both,
        allow_pitch_black: false,
        allow_void_clear: false,
        reason: "Lakeview Hotel elevator hall (`rr75`, `SH2-484`): `MXL=0` / `512`-mip-cap oblique elevator floor threshold aliasing (`Vanilla 29.78 -> 7.45` full mips, `Enhanced 30.94 -> 7.66` full mips; `0.00` static).",
    },
    AllowlistRule {
        room_id: "rr91",
        allow_no_cld: false,
        allow_flicker: FlickerAllowScope::EnhancedOnly,
        allow_pitch_black: false,
        allow_void_clear: false,
        reason: "Lakeview Hotel 3F Room 312 (`rr91`, `SH2-484`): SH2:EE replaces the 26-tri balcony card with a 23,074-tri 3D wrought-iron railing (`batch[15]`/`[16]`) behind clearer `sh2e` `tid=5787` glass, causing `640x352` 1x sub-pixel geometric aliasing (`58.61`; `off=55.22`; Vanilla `22.23`, corrupt 4K `5787.dds` excluded).",
    },
];

/// Looks up the allowlist rule for `room_id` (case-insensitive), if any.
#[must_use]
pub fn lookup_allowlist(room_id: &str) -> Option<&'static AllowlistRule> {
    ROOM_ALLOWLIST
        .iter()
        .find(|r| r.room_id.eq_ignore_ascii_case(room_id))
}

/// Returns `true` if `flag` is explicitly permitted for `(room_id, mode)` by [`ROOM_ALLOWLIST`].
#[must_use]
pub fn is_anomaly_allowlisted_for_mode(
    room_id: &str,
    mode: VisualSweepMode,
    flag: AnomalyFlag,
) -> bool {
    let Some(rule) = lookup_allowlist(room_id) else {
        return false;
    };
    match flag {
        AnomalyFlag::FlickerOscillation => rule.allow_flicker.allows_mode(mode),
        AnomalyFlag::PitchBlack => rule.allow_pitch_black,
        AnomalyFlag::VoidClearColor => rule.allow_void_clear,
        AnomalyFlag::FloorMismatch => rule.allow_no_cld,
        AnomalyFlag::BlownOut
        | AnomalyFlag::CameraInsideWall
        | AnomalyFlag::NonFiniteMatrix
        | AnomalyFlag::AssetLoadError => false,
    }
}

/// Returns `true` if `flag` is explicitly permitted for `room_id` in both modes (or for non-mode
/// flags such as `PitchBlack` / `VoidClearColor` / `FloorMismatch`).
#[must_use]
pub fn is_anomaly_allowlisted(room_id: &str, flag: AnomalyFlag) -> bool {
    is_anomaly_allowlisted_for_mode(room_id, VisualSweepMode::VanillaPs2, flag)
        && is_anomaly_allowlisted_for_mode(room_id, VisualSweepMode::Enhanced, flag)
}

/// Partitions raw anomaly flags into `(unmasked_failures, allowlisted_notes)` for `(room_id, mode)`.
#[must_use]
pub fn filter_allowlisted_anomalies_for_mode(
    room_id: &str,
    mode: VisualSweepMode,
    flags: &[AnomalyFlag],
) -> (Vec<AnomalyFlag>, Vec<AnomalyFlag>) {
    let mut failures = Vec::new();
    let mut allowlisted = Vec::new();
    for &f in flags {
        if is_anomaly_allowlisted_for_mode(room_id, mode, f) {
            allowlisted.push(f);
        } else {
            failures.push(f);
        }
    }
    (failures, allowlisted)
}

/// Partitions raw anomaly flags into `(unmasked_failures, allowlisted_notes)` across both modes.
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

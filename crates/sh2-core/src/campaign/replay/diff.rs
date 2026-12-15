//! Per-tick canonical state diffing and double-run determinism verification (`SH2-327`).
//!
//! Compares two [`ReplayStateDump`] traces tick-by-tick and field-by-field in deterministic order,
//! reporting the exact first diverging tick and field path (e.g., `player_pos_mm[0]`,
//! `camera_slot`, `event_flags[42]`, `inventory[item_id=14]`, `enemies[0].hp`).

use std::fmt;

use serde::{Deserialize, Serialize};
use sh2_assets::AssetPathResolver;

use super::runner::{CampaignReplayRunner, ReplayRunConfig};
use super::state_dump::{
    encode_dump_gzip, fnv1a_64_hex, EnemyTickSnapshot, ReplayStateDump, TickStateSnapshot,
};
use super::{ReplayError, ReplayRecording};

/// Exact first field-level divergence discovered between two [`ReplayStateDump`] runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateDivergence {
    /// 60 Hz tick index where divergence first occurred.
    pub tick: u64,
    /// Canonical dot/bracket field path (e.g., `"player_pos_mm[0]"`, `"event_flags[42]"`).
    pub field: String,
    /// Formatted value in the baseline dump.
    pub baseline_value: String,
    /// Formatted value in the candidate dump.
    pub candidate_value: String,
}

impl fmt::Display for StateDivergence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "tick {} field '{}': baseline={} != candidate={}",
            self.tick, self.field, self.baseline_value, self.candidate_value
        )
    }
}

/// Result of comparing two [`ReplayStateDump`] traces via [`compare_dumps`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayCompareReport {
    /// Route name from the baseline dump.
    pub baseline_route: String,
    /// Route name from the candidate dump.
    pub candidate_route: String,
    /// Number of ticks in the baseline dump.
    pub baseline_ticks: usize,
    /// Number of ticks in the candidate dump.
    pub candidate_ticks: usize,
    /// Exact first diverging tick and field, or `None` when the two dumps match 100%.
    pub first_divergence: Option<StateDivergence>,
    /// Total number of ticks exhibiting at least one field difference.
    pub total_diverging_ticks: usize,
}

impl ReplayCompareReport {
    /// Returns `true` when both dumps are completely identical across every tick and field.
    #[must_use]
    pub fn is_identical(&self) -> bool {
        self.first_divergence.is_none() && self.total_diverging_ticks == 0
    }
}

impl fmt::Display for ReplayCompareReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(ref div) = self.first_divergence {
            write!(
                f,
                "DIVERGENCE ({} vs {}, {} diverging ticks): {}",
                self.baseline_route, self.candidate_route, self.total_diverging_ticks, div
            )
        } else {
            write!(
                f,
                "IDENTICAL ({} ticks matched for '{}')",
                self.baseline_ticks, self.baseline_route
            )
        }
    }
}

/// Summary of running the same [`ReplayRecording`] twice and verifying byte-identical gzip dumps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeterminismCheckReport {
    /// Route name.
    pub route_name: String,
    /// Total 60 Hz ticks executed in each run.
    pub ticks_executed: usize,
    /// Compressed gzip (`mtime = 0`) byte length for run A.
    pub gzip_bytes_a: usize,
    /// Compressed gzip (`mtime = 0`) byte length for run B.
    pub gzip_bytes_b: usize,
    /// Deterministic FNV-1a 64-bit hex digest of run A's compressed dump.
    pub digest_a: String,
    /// Deterministic FNV-1a 64-bit hex digest of run B's compressed dump.
    pub digest_b: String,
    /// `true` iff run A and run B produced byte-identical gzip archives AND zero state diff.
    pub byte_identical: bool,
    /// Full state comparison report between run A and run B.
    pub compare_report: ReplayCompareReport,
}

impl DeterminismCheckReport {
    /// Returns `true` when double-run determinism passed cleanly.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.byte_identical && self.compare_report.is_identical()
    }
}

/// Compares `baseline` and `candidate` tick-by-tick and reports the exact first diverging tick & field.
#[must_use]
pub fn compare_dumps(
    baseline: &ReplayStateDump,
    candidate: &ReplayStateDump,
) -> ReplayCompareReport {
    let common_len = baseline.ticks.len().min(candidate.ticks.len());
    let mut first_divergence: Option<StateDivergence> = None;
    let mut total_diverging_ticks = 0usize;

    for idx in 0..common_len {
        if let Some(div) = compare_tick(&baseline.ticks[idx], &candidate.ticks[idx]) {
            total_diverging_ticks += 1;
            if first_divergence.is_none() {
                first_divergence = Some(div);
            }
        }
    }

    if baseline.ticks.len() != candidate.ticks.len() {
        let extra = baseline.ticks.len().abs_diff(candidate.ticks.len());
        total_diverging_ticks += extra;
        if first_divergence.is_none() {
            first_divergence = Some(StateDivergence {
                tick: common_len as u64,
                field: "ticks.len".to_string(),
                baseline_value: baseline.ticks.len().to_string(),
                candidate_value: candidate.ticks.len().to_string(),
            });
        }
    }

    ReplayCompareReport {
        baseline_route: baseline.route_name.clone(),
        candidate_route: candidate.route_name.clone(),
        baseline_ticks: baseline.ticks.len(),
        candidate_ticks: candidate.ticks.len(),
        first_divergence,
        total_diverging_ticks,
    }
}

/// Executes `recording` twice from fresh state and proves both `mtime = 0` gzip dumps are byte-identical.
pub fn verify_double_run_determinism(
    recording: &ReplayRecording,
    resolver: &AssetPathResolver,
    config: &ReplayRunConfig,
) -> Result<DeterminismCheckReport, ReplayError> {
    let run_a = CampaignReplayRunner::run_with_state_dump(recording, resolver, config)?;
    let run_b = CampaignReplayRunner::run_with_state_dump(recording, resolver, config)?;

    let gz_a = encode_dump_gzip(&run_a.dump)?;
    let gz_b = encode_dump_gzip(&run_b.dump)?;
    let compare_report = compare_dumps(&run_a.dump, &run_b.dump);

    Ok(DeterminismCheckReport {
        route_name: recording.name.clone(),
        ticks_executed: run_a.dump.ticks.len(),
        gzip_bytes_a: gz_a.len(),
        gzip_bytes_b: gz_b.len(),
        digest_a: fnv1a_64_hex(&gz_a),
        digest_b: fnv1a_64_hex(&gz_b),
        byte_identical: gz_a == gz_b,
        compare_report,
    })
}

fn compare_tick(a: &TickStateSnapshot, b: &TickStateSnapshot) -> Option<StateDivergence> {
    let tick = a.tick;
    if a.tick != b.tick {
        return Some(div(tick, "tick", a.tick, b.tick));
    }
    if a.stage_id != b.stage_id {
        return Some(div(tick, "stage_id", a.stage_id, b.stage_id));
    }
    if a.room_id != b.room_id {
        return Some(div(tick, "room_id", &a.room_id, &b.room_id));
    }
    if a.phase != b.phase {
        return Some(div(tick, "phase", &a.phase, &b.phase));
    }
    if let Some(d) = compare_vec3(tick, "player_pos_mm", a.player_pos_mm, b.player_pos_mm) {
        return Some(d);
    }
    if a.player_yaw_rad.to_bits() != b.player_yaw_rad.to_bits() {
        return Some(div(
            tick,
            "player_yaw_rad",
            a.player_yaw_rad,
            b.player_yaw_rad,
        ));
    }
    if a.player_hp.to_bits() != b.player_hp.to_bits() {
        return Some(div(tick, "player_hp", a.player_hp, b.player_hp));
    }
    if a.floor_material != b.floor_material {
        return Some(div(
            tick,
            "floor_material",
            &a.floor_material,
            &b.floor_material,
        ));
    }
    if a.camera_slot != b.camera_slot {
        return Some(div_debug(tick, "camera_slot", a.camera_slot, b.camera_slot));
    }
    if let Some(d) = compare_vec3(tick, "camera_eye_mm", a.camera_eye_mm, b.camera_eye_mm) {
        return Some(d);
    }
    if let Some(d) = compare_vec3(
        tick,
        "camera_target_mm",
        a.camera_target_mm,
        b.camera_target_mm,
    ) {
        return Some(d);
    }
    if a.flashlight_on != b.flashlight_on {
        return Some(div(tick, "flashlight_on", a.flashlight_on, b.flashlight_on));
    }
    if a.radio_on != b.radio_on {
        return Some(div(tick, "radio_on", a.radio_on, b.radio_on));
    }
    if let Some(d) = compare_flags(tick, &a.event_flags_set, &b.event_flags_set) {
        return Some(d);
    }
    if let Some(d) = compare_inventory(tick, &a.inventory, &b.inventory) {
        return Some(d);
    }
    compare_enemies(tick, &a.enemies, &b.enemies)
}

fn compare_vec3(tick: u64, prefix: &str, a: [f32; 3], b: [f32; 3]) -> Option<StateDivergence> {
    for axis in 0..3 {
        if a[axis].to_bits() != b[axis].to_bits() {
            return Some(div(tick, &format!("{prefix}[{axis}]"), a[axis], b[axis]));
        }
    }
    None
}

fn compare_flags(tick: u64, a: &[usize], b: &[usize]) -> Option<StateDivergence> {
    if a == b {
        return None;
    }
    let mut i = 0;
    let mut j = 0;
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            i += 1;
            j += 1;
        } else if a[i] < b[j] {
            return Some(div(tick, &format!("event_flags[{}]", a[i]), true, false));
        } else {
            return Some(div(tick, &format!("event_flags[{}]", b[j]), false, true));
        }
    }
    if i < a.len() {
        return Some(div(tick, &format!("event_flags[{}]", a[i]), true, false));
    }
    if j < b.len() {
        return Some(div(tick, &format!("event_flags[{}]", b[j]), false, true));
    }
    None
}

fn compare_inventory(tick: u64, a: &[(u8, u16)], b: &[(u8, u16)]) -> Option<StateDivergence> {
    if a == b {
        return None;
    }
    let mut i = 0;
    let mut j = 0;
    while i < a.len() && j < b.len() {
        let (id_a, qty_a) = a[i];
        let (id_b, qty_b) = b[j];
        if id_a == id_b {
            if qty_a != qty_b {
                return Some(div(
                    tick,
                    &format!("inventory[item_id={id_a}]"),
                    qty_a,
                    qty_b,
                ));
            }
            i += 1;
            j += 1;
        } else if id_a < id_b {
            return Some(div(tick, &format!("inventory[item_id={id_a}]"), qty_a, 0));
        } else {
            return Some(div(tick, &format!("inventory[item_id={id_b}]"), 0, qty_b));
        }
    }
    if i < a.len() {
        let (id_a, qty_a) = a[i];
        return Some(div(tick, &format!("inventory[item_id={id_a}]"), qty_a, 0));
    }
    if j < b.len() {
        let (id_b, qty_b) = b[j];
        return Some(div(tick, &format!("inventory[item_id={id_b}]"), 0, qty_b));
    }
    None
}

fn compare_enemies(
    tick: u64,
    a: &[EnemyTickSnapshot],
    b: &[EnemyTickSnapshot],
) -> Option<StateDivergence> {
    if a.len() != b.len() {
        return Some(div(tick, "enemies.len", a.len(), b.len()));
    }
    for (idx, (ea, eb)) in a.iter().zip(b.iter()).enumerate() {
        let p = format!("enemies[{idx}]");
        if ea.id != eb.id {
            return Some(div(tick, &format!("{p}.id"), ea.id, eb.id));
        }
        if ea.species != eb.species {
            return Some(div(tick, &format!("{p}.species"), &ea.species, &eb.species));
        }
        if ea.hp.to_bits() != eb.hp.to_bits() {
            return Some(div(tick, &format!("{p}.hp"), ea.hp, eb.hp));
        }
        if ea.endurance.to_bits() != eb.endurance.to_bits() {
            return Some(div(
                tick,
                &format!("{p}.endurance"),
                ea.endurance,
                eb.endurance,
            ));
        }
        if let Some(d) = compare_vec3(tick, &format!("{p}.pos_mm"), ea.pos_mm, eb.pos_mm) {
            return Some(d);
        }
        if ea.yaw_rad.to_bits() != eb.yaw_rad.to_bits() {
            return Some(div(tick, &format!("{p}.yaw_rad"), ea.yaw_rad, eb.yaw_rad));
        }
        if ea.is_dead != eb.is_dead {
            return Some(div(tick, &format!("{p}.is_dead"), ea.is_dead, eb.is_dead));
        }
        if ea.is_sleeping != eb.is_sleeping {
            return Some(div(
                tick,
                &format!("{p}.is_sleeping"),
                ea.is_sleeping,
                eb.is_sleeping,
            ));
        }
        if ea.is_grappling != eb.is_grappling {
            return Some(div(
                tick,
                &format!("{p}.is_grappling"),
                ea.is_grappling,
                eb.is_grappling,
            ));
        }
        if ea.state_tag != eb.state_tag {
            return Some(div(
                tick,
                &format!("{p}.state_tag"),
                &ea.state_tag,
                &eb.state_tag,
            ));
        }
    }
    None
}

fn div(tick: u64, field: &str, a: impl fmt::Display, b: impl fmt::Display) -> StateDivergence {
    StateDivergence {
        tick,
        field: field.to_string(),
        baseline_value: a.to_string(),
        candidate_value: b.to_string(),
    }
}

fn div_debug(tick: u64, field: &str, a: impl fmt::Debug, b: impl fmt::Debug) -> StateDivergence {
    StateDivergence {
        tick,
        field: field.to_string(),
        baseline_value: format!("{a:?}"),
        candidate_value: format!("{b:?}"),
    }
}

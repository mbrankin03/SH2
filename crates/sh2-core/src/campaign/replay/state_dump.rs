//! Canonical per-tick simulation state dump and deterministic `mtime = 0` gzip codec (`SH2-327`).
//!
//! Captures every simulation-critical field on each 60 Hz tick:
//! - Player pose (`player_pos_mm`, `player_yaw_rad`), HP (`player_hp`), and `.cld` floor surface
//!   material (`floor_material` from `clCheckHitEyesOnlyFloor` `0x00138f10`).
//! - Active retail stage ID (`1..=58`), canonical room identifier, and [`CampaignPhase`] tag.
//! - Authentic PS2 `.cam` road slot (`active_road_index`), eye, and watch target (`Ps2CameraController`).
//! - Active `AiSubsystem` enemy instances (sorted deterministically by `(id, species)`): species,
//!   HP (`chara + 0x164`), endurance (`work + 0x40`), world pos/yaw, dead/sleeping/grappling flags,
//!   and creature FSM state tag.
//! - Sorted list of all set `EventFlags` (`0..16384`, `0x1f7d5e0`).
//! - Sorted list of all owned inventory `(item_id, quantity)` pairs plus flashlight/radio toggles.
//!
//! Compressed dumps use [`flate2::GzBuilder`] with `mtime = 0` and fixed Unix OS byte (`3`) so
//! two deterministic runs produce byte-for-byte identical `.dump.json.gz` files across hosts.

use std::io::{Read, Write};
use std::path::Path;

use flate2::read::GzDecoder;
use flate2::{Compression, GzBuilder};
use serde::{Deserialize, Serialize};

use crate::ai::active_enemy::ActiveEnemy;
use crate::ai::enemy_actor::EnemyActor;
use crate::ai::AiSubsystem;
use crate::campaign::state::CampaignPhase;
use crate::events::EV_MAX_FLAGS;
use crate::simulation::SimulationCore;

use super::ReplayError;

/// Canonical state-dump schema version (`SH2-327`).
pub const STATE_DUMP_SCHEMA_VERSION: u32 = 1;

/// Fixed gzip header OS byte (`3` = Unix) for cross-platform byte-identical archives (`RFC 1952`).
const GZIP_OS_UNIX: u8 = 3;

/// Gzip magic header bytes (`RFC 1952` §2.3.1).
const GZIP_MAGIC: [u8; 2] = [0x1f, 0x8b];

/// Canonical snapshot of one active enemy instance on a single 60 Hz tick.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnemyTickSnapshot {
    /// Unique enemy instance/slot ID.
    pub id: u32,
    /// Canonical species enum name (e.g., `"Nurse"`, `"LyingFigure"`).
    pub species: String,
    /// Current HP (`chara + 0x164` / `sh2pc +0x13c`).
    pub hp: f32,
    /// Current stagger endurance (`work + 0x40` / `sh2pc +0x44`).
    pub endurance: f32,
    /// World position in PS2 mm `[x, y, z]` (`-0.0` normalized to `+0.0`).
    pub pos_mm: [f32; 3],
    /// Facing yaw in radians (`-0.0` normalized to `+0.0`).
    pub yaw_rad: f32,
    /// `true` once enemy HP reached death state.
    pub is_dead: bool,
    /// `true` while culled by `enCheckSleepIn` (`0x00142950`).
    pub is_sleeping: bool,
    /// `true` while holding the player in a grapple.
    pub is_grappling: bool,
    /// Canonical creature FSM state tag (e.g., `"Chase"`, `"Attack"`, `"Dead"`).
    pub state_tag: String,
}

/// Canonical per-tick simulation snapshot emitted by [`super::CampaignReplayRunner`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TickStateSnapshot {
    /// Zero-based 60 Hz replay tick index.
    pub tick: u64,
    /// Active retail stage ID (`1..=58`).
    pub stage_id: u16,
    /// Active canonical room identifier (e.g., `"er01"`, `"ob01"`, `"ca11"`, `"ap30"`, `"hp01"`).
    pub room_id: String,
    /// Canonical [`CampaignPhase`] variant tag.
    pub phase: String,
    /// Player world position in PS2 mm `[x, y, z]`.
    pub player_pos_mm: [f32; 3],
    /// Player facing yaw in radians.
    pub player_yaw_rad: f32,
    /// Player current health (`ScenarioState::health`).
    pub player_hp: f32,
    /// Active `.cld` floor surface material beneath player's feet (`SurfaceMaterial`).
    pub floor_material: String,
    /// Active `.cam` road record index (`Ps2CameraController::active_road_index`), if any.
    pub camera_slot: Option<usize>,
    /// Active camera eye world position in PS2 mm `[x, y, z]`.
    pub camera_eye_mm: [f32; 3],
    /// Active camera watch target world position in PS2 mm `[x, y, z]`.
    pub camera_target_mm: [f32; 3],
    /// Pocket flashlight toggle state (`ScenarioState::flashlight_on`).
    pub flashlight_on: bool,
    /// Pocket radio toggle state (`ScenarioState::radio_on`).
    pub radio_on: bool,
    /// Active enemies sorted deterministically by `(id, species)`.
    pub enemies: Vec<EnemyTickSnapshot>,
    /// Sorted indices of all set `EventFlags` (`0..16384`).
    pub event_flags_set: Vec<usize>,
    /// Sorted `(item_id, quantity)` pairs for every inventory item with `quantity > 0`.
    pub inventory: Vec<(u8, u16)>,
}

/// Complete deterministic per-tick state dump for a single `.replay` route execution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayStateDump {
    /// Dump format schema version ([`STATE_DUMP_SCHEMA_VERSION`]).
    pub schema_version: u32,
    /// Name of the executed `.replay` route.
    pub route_name: String,
    /// Initial retail stage ID (`1..=58`).
    pub start_stage_id: u16,
    /// Deterministic `Sh2Rng` seed used for the run.
    pub seed: u32,
    /// Ordered per-tick canonical state snapshots (`0..frames.len()`).
    pub ticks: Vec<TickStateSnapshot>,
}

impl TickStateSnapshot {
    /// Returns `true` iff every floating-point field in this snapshot (player pose/HP, camera
    /// eye/target, and every active enemy's HP/endurance/pose) is strictly finite.
    #[must_use]
    pub fn all_floats_finite(&self) -> bool {
        self.player_pos_mm.iter().all(|v| v.is_finite())
            && self.player_yaw_rad.is_finite()
            && self.player_hp.is_finite()
            && self.camera_eye_mm.iter().all(|v| v.is_finite())
            && self.camera_target_mm.iter().all(|v| v.is_finite())
            && self.enemies.iter().all(|e| {
                e.hp.is_finite()
                    && e.endurance.is_finite()
                    && e.pos_mm.iter().all(|v| v.is_finite())
                    && e.yaw_rad.is_finite()
            })
    }

    /// Captures a canonical, deterministic snapshot from the live headless simulation subsystems.
    #[must_use]
    pub fn capture(
        tick: u64,
        sim: &SimulationCore,
        phase: &CampaignPhase,
        ai: &AiSubsystem,
    ) -> Self {
        let mut enemies: Vec<EnemyTickSnapshot> = ai
            .enemies
            .iter()
            .map(EnemyTickSnapshot::from_actor)
            .collect();
        enemies.sort_by(|a, b| a.id.cmp(&b.id).then_with(|| a.species.cmp(&b.species)));

        let mut event_flags_set = Vec::new();
        for flag_idx in 0..EV_MAX_FLAGS {
            if sim.scenario.flags.get(flag_idx) {
                event_flags_set.push(flag_idx);
            }
        }

        let mut inventory = Vec::new();
        for item_id in 0..=u8::MAX {
            let qty = sim.scenario.inventory_mgr.count(item_id);
            if qty > 0 {
                inventory.push((item_id, qty));
            }
        }

        Self {
            tick,
            stage_id: sim.scenario.current_stage,
            room_id: sim.scenario.current_room.clone(),
            phase: canonical_phase_tag(phase),
            player_pos_mm: canon_vec3(sim.scenario.player_position.to_array()),
            player_yaw_rad: canon_f32(sim.scenario.player_yaw),
            player_hp: canon_f32(sim.scenario.health),
            floor_material: format!("{:?}", sim.active_floor_material),
            camera_slot: sim.camera.active_road_index,
            camera_eye_mm: canon_vec3(sim.camera.curr_snapshot.eye.to_array()),
            camera_target_mm: canon_vec3(sim.camera.curr_snapshot.target.to_array()),
            flashlight_on: sim.scenario.flashlight_on,
            radio_on: sim.scenario.radio_on,
            enemies,
            event_flags_set,
            inventory,
        }
    }
}

impl EnemyTickSnapshot {
    /// Extracts a canonical snapshot from an [`EnemyActor`].
    #[must_use]
    pub fn from_actor(actor: &EnemyActor) -> Self {
        let stats = actor.stats();
        Self {
            id: actor.id(),
            species: format!("{:?}", actor.species()),
            hp: canon_f32(stats.health),
            endurance: canon_f32(stats.endurance),
            pos_mm: canon_vec3(actor.position().to_array()),
            yaw_rad: canon_f32(actor.yaw()),
            is_dead: actor.is_dead(),
            is_sleeping: actor.is_sleeping,
            is_grappling: actor.is_grappling_player,
            state_tag: canonical_enemy_state_tag(&actor.controller),
        }
    }
}

/// Normalizes `-0.0` to `+0.0` so JSON float text and gzip bytes are 100% deterministic.
#[inline]
pub(crate) fn canon_f32(v: f32) -> f32 {
    if v == 0.0 {
        0.0
    } else {
        v
    }
}

#[inline]
fn canon_vec3(v: [f32; 3]) -> [f32; 3] {
    [canon_f32(v[0]), canon_f32(v[1]), canon_f32(v[2])]
}

fn canonical_phase_tag(phase: &CampaignPhase) -> String {
    match phase {
        CampaignPhase::Prologue { .. } => "Prologue".to_string(),
        CampaignPhase::RoomLoading {
            target,
            connect_step,
            ..
        } => format!(
            "RoomLoading(stage={},step={connect_step:?})",
            target.stage_id
        ),
        CampaignPhase::ActiveGameplay => "ActiveGameplay".to_string(),
        CampaignPhase::DoorTransition {
            resolved_room,
            connect_step,
            ..
        } => format!("DoorTransition(room={resolved_room},step={connect_step:?})"),
        CampaignPhase::DramaDemo { demo_no, .. } => format!("DramaDemo({demo_no})"),
        CampaignPhase::FmvPlayback { movie_id, .. } => format!("FmvPlayback({movie_id})"),
        CampaignPhase::OverlayMenu(kind) => format!("OverlayMenu({kind:?})"),
        CampaignPhase::SavePointFadeOut { save_point_name_id } => {
            format!("SavePointFadeOut({save_point_name_id})")
        }
        CampaignPhase::SaveMenuFadeOut => "SaveMenuFadeOut".to_string(),
        CampaignPhase::GameOverFadeOut => "GameOverFadeOut".to_string(),
        CampaignPhase::GameOver => "GameOver".to_string(),
        CampaignPhase::EndingCredits { .. } => "EndingCredits".to_string(),
    }
}

fn canonical_enemy_state_tag(controller: &ActiveEnemy) -> String {
    match controller {
        ActiveEnemy::LyingFigure(e) => format!("{:?}", e.state),
        ActiveEnemy::Mannequin(e) => format!("{:?}", e.state),
        ActiveEnemy::Nurse(e) => format!("{:?}", e.state),
        ActiveEnemy::Creeper(e) => format!("{:?}", e.state),
        ActiveEnemy::PyramidHead(e) => format!("{:?}", e.state),
        ActiveEnemy::AbstractDaddy(e) => format!("{:?}", e.state),
        ActiveEnemy::FleshLips(e) => format!("{:?}", e.state),
        ActiveEnemy::Mandarin(e) => format!("{:?}", e.state),
        ActiveEnemy::Eddie(e) => format!("{:?}", e.state),
        ActiveEnemy::TwinPyramidHead(e) => format!("{:?}", e.state),
        ActiveEnemy::MaryBoss(e) => format!("{:?}", e.state),
        ActiveEnemy::RoomInsect(e) => format!("{:?}", e.state),
    }
}

/// Serializes `dump` as canonical JSON and compresses it with deterministic gzip (`mtime = 0`,
/// Unix OS header byte `3`, no filename).
pub fn encode_dump_gzip(dump: &ReplayStateDump) -> Result<Vec<u8>, ReplayError> {
    let json_bytes = serde_json::to_vec(dump)?;
    let mut encoder = GzBuilder::new()
        .mtime(0)
        .operating_system(GZIP_OS_UNIX)
        .write(Vec::new(), Compression::default());
    encoder.write_all(&json_bytes).map_err(ReplayError::Gzip)?;
    encoder.finish().map_err(ReplayError::Gzip)
}

/// Decompresses a gzip-encoded [`ReplayStateDump`] and deserializes it from JSON.
pub fn decode_dump_gzip(bytes: &[u8]) -> Result<ReplayStateDump, ReplayError> {
    let mut decoder = GzDecoder::new(bytes);
    let mut json_bytes = Vec::new();
    decoder
        .read_to_end(&mut json_bytes)
        .map_err(ReplayError::Gzip)?;
    Ok(serde_json::from_slice(&json_bytes)?)
}

/// Writes `dump` to `path` (gzip with `mtime = 0` when `path` ends with `.gz`, otherwise pretty-printed JSON).
pub fn write_dump_file(path: &Path, dump: &ReplayStateDump) -> Result<(), ReplayError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|source| ReplayError::Io {
                path: parent.display().to_string(),
                source,
            })?;
        }
    }
    let is_gz = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("gz"));
    let bytes = if is_gz {
        encode_dump_gzip(dump)?
    } else {
        serde_json::to_vec_pretty(dump)?
    };
    std::fs::write(path, bytes).map_err(|source| ReplayError::Io {
        path: path.display().to_string(),
        source,
    })
}

/// Reads a [`ReplayStateDump`] from `path`, auto-detecting gzip (`0x1f 0x8b`) vs plain JSON.
pub fn read_dump_file(path: &Path) -> Result<ReplayStateDump, ReplayError> {
    let bytes = std::fs::read(path).map_err(|source| ReplayError::Io {
        path: path.display().to_string(),
        source,
    })?;
    if bytes.starts_with(&GZIP_MAGIC) {
        decode_dump_gzip(&bytes)
    } else {
        Ok(serde_json::from_slice(&bytes)?)
    }
}

/// Computes a deterministic 64-bit FNV-1a hex digest (`16` lowercase hex characters) for a byte slice.
#[must_use]
pub fn fnv1a_64_hex(bytes: &[u8]) -> String {
    const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0100_0000_01b3;
    let mut hash = FNV_OFFSET_BASIS;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    format!("{hash:016x}")
}

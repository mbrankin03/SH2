//! Single low-priority background adjacent indoor room preloader (`SH2-456`).
//!
//! Uses [`sh2_core::campaign::adjacent_door_rooms`] to preload the nearest 1–2 adjacent rooms
//! reachable via `Event_List` `Move` / `MovePlusProgram` doors into a byte-budgeted
//! `preloaded_rooms: HashMap<(u16, String), PreparedRoomLoad>` map so door transitions skip
//! `.map` / 4K texture / `.cld` / entity CPU preparation.
//!
//! Guardrails:
//! - Disabled when `handheld_low_ram_mode == true`.
//! - Generation-stamped + `AtomicBool` cancel flag so stale preloads abort cleanly and are never
//!   stored after room changes, Options changes, or Title return.
//! - Uses exclusively abstract `TextureLoader` / `AssetPathResolver` I/O (`.pak` VFS `SH2-94` ready).

mod dispatch;

pub(crate) use dispatch::{dispatch_campaign_room_load, update_adjacent_room_preload};

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, RwLock};
use std::thread::JoinHandle;

use sh2_assets::formats::texture::TextureLoader;
use sh2_core::campaign::RoomLoadManifest;
use sh2_core::config::WorldTextureQuality;
use sh2_renderer::IndoorMapTextureKey;

use crate::assets::EnemyAssetSlot;

use super::room::{prepare_room_load_cpu, PreparedRoomLoad, RoomExtraPrepSpecs};
use super::warm_cache::{warm_cache_budget_bytes, WarmCachePolicy};

/// Maximum number of nearest adjacent indoor rooms retained in the preload cache simultaneously.
pub(crate) const PRELOAD_MAX_ROOMS: usize = 2;

/// Key identifying a preloaded room target `(dest_stage_id, lowercase_room_id)`.
pub(crate) type PreloadRoomKey = (u16, String);

pub(super) struct PreloadJob {
    pub generation: u64,
    pub key: PreloadRoomKey,
    pub manifest: RoomLoadManifest,
    pub quality: WorldTextureQuality,
    pub prefer_sh2ee: bool,
    pub enable_sh2ee_world_fixes: bool,
    pub supports_bc: bool,
    pub needed_enemy_slots: Vec<EnemyAssetSlot>,
    pub missing_enemy_slots: Vec<EnemyAssetSlot>,
    pub extras: RoomExtraPrepSpecs,
    pub player_pos_mm: [f32; 3],
    pub texture_loader: Arc<TextureLoader>,
    pub indoor_tex_keys: Arc<RwLock<HashSet<IndoorMapTextureKey>>>,
    pub cancel: Arc<AtomicBool>,
}

enum PreloadMessage {
    Completed {
        generation: u64,
        key: PreloadRoomKey,
        estimated_bytes: usize,
        prepared: Box<PreparedRoomLoad>,
    },
    Dropped {
        generation: u64,
        key: PreloadRoomKey,
    },
}

pub(super) struct PreloadedEntry {
    pub(super) prepared: PreparedRoomLoad,
    pub(super) estimated_bytes: usize,
    pub(super) last_touch_seq: u64,
}

/// Manages a single low-priority background worker thread preloading adjacent indoor rooms (`SH2-456`).
pub(crate) struct AdjacentRoomPreloader {
    generation: Arc<AtomicU64>,
    pub(super) current_cancel: Arc<AtomicBool>,
    enabled: bool,
    policy: WarmCachePolicy,
    budget_bytes: usize,
    touch_seq: u64,
    pub(super) desired_keys: HashSet<PreloadRoomKey>,
    pub(super) preloaded_rooms: HashMap<PreloadRoomKey, PreloadedEntry>,
    pub(super) in_flight_keys: HashSet<PreloadRoomKey>,
    pub(super) last_query: Option<(u16, String, [u32; 3])>,
    job_tx: Option<Sender<PreloadJob>>,
    result_rx: Receiver<PreloadMessage>,
    worker: Option<JoinHandle<()>>,
}

impl Default for AdjacentRoomPreloader {
    fn default() -> Self {
        Self::new()
    }
}

impl AdjacentRoomPreloader {
    /// Creates an idle preloader; the single worker thread spawns lazily on first desktop preload job.
    #[must_use]
    pub(crate) fn new() -> Self {
        let (_dummy_tx, result_rx) = mpsc::channel();
        Self {
            generation: Arc::new(AtomicU64::new(1)),
            current_cancel: Arc::new(AtomicBool::new(false)),
            enabled: true,
            policy: WarmCachePolicy::default(),
            budget_bytes: warm_cache_budget_bytes(false) / 2,
            touch_seq: 0,
            desired_keys: HashSet::new(),
            preloaded_rooms: HashMap::new(),
            in_flight_keys: HashSet::new(),
            last_query: None,
            job_tx: None,
            result_rx,
            worker: None,
        }
    }

    /// Current generation stamp (monotonically increases on every cancel/invalidation).
    #[inline]
    #[must_use]
    pub(crate) fn current_generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    /// Whether background preloading is enabled (`false` when `handheld_low_ram_mode == true`).
    #[cfg(test)]
    #[inline]
    #[must_use]
    pub(crate) const fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Number of completed rooms currently buffered in `preloaded_rooms`.
    #[cfg(test)]
    #[inline]
    #[must_use]
    pub(crate) fn preloaded_len(&self) -> usize {
        self.preloaded_rooms.len()
    }

    /// Total estimated bytes held by `preloaded_rooms`.
    #[must_use]
    pub(crate) fn preloaded_bytes(&self) -> usize {
        self.preloaded_rooms
            .values()
            .map(|e| e.estimated_bytes)
            .sum()
    }

    /// Updates `(enabled, policy, budget_bytes)`. Cancels and clears all buffered/in-flight
    /// preloads whenever disabled or policy changes; trims oldest entries if budget shrinks.
    pub(crate) fn configure(
        &mut self,
        handheld_low_ram_mode: bool,
        quality: WorldTextureQuality,
        enable_sh2ee_world_fixes: bool,
    ) {
        let new_enabled = !handheld_low_ram_mode;
        let new_policy = WarmCachePolicy::new(quality, enable_sh2ee_world_fixes);
        let new_budget = if new_enabled {
            warm_cache_budget_bytes(false) / 2
        } else {
            0
        };
        let must_clear = !new_enabled || self.policy != new_policy;
        self.enabled = new_enabled;
        self.policy = new_policy;
        self.budget_bytes = new_budget;
        if must_clear {
            self.cancel_and_clear();
        } else {
            self.evict_over_budget();
        }
    }

    /// Bumps generation, signals cancellation to the active job, drains queued results, and drops
    /// all buffered preloaded rooms.
    pub(crate) fn cancel_and_clear(&mut self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
        self.current_cancel.store(true, Ordering::Release);
        self.current_cancel = Arc::new(AtomicBool::new(false));
        self.desired_keys.clear();
        self.in_flight_keys.clear();
        self.preloaded_rooms.clear();
        self.last_query = None;
        while self.result_rx.try_recv().is_ok() {}
    }

    /// Polls finished preload jobs, discarding stale generations, cancelled/dropped jobs, and
    /// late completions no longer in `desired_keys` so dropped rooms can never evict desired ones.
    ///
    /// If the background worker panicked/disconnected while `self.worker.is_some()`, joins the
    /// dead handle and clears `job_tx`, `result_rx`, `in_flight_keys`, and `last_query` so a
    /// subsequent `sync_targets` cleanly respawns the worker instead of staying wedged.
    pub(crate) fn poll_completions(&mut self) {
        let cur_gen = self.current_generation();
        let mut worker_disconnected = false;
        loop {
            match self.result_rx.try_recv() {
                Ok(msg) => match msg {
                    PreloadMessage::Dropped { generation, key } => {
                        if generation == cur_gen {
                            self.in_flight_keys.remove(&key);
                        }
                    }
                    PreloadMessage::Completed {
                        generation,
                        key,
                        estimated_bytes,
                        prepared,
                    } => {
                        if generation != cur_gen || !self.enabled {
                            continue;
                        }
                        if !self.in_flight_keys.remove(&key) {
                            continue;
                        }
                        if !self.desired_keys.contains(&key) {
                            continue;
                        }
                        if estimated_bytes > self.budget_bytes {
                            continue;
                        }
                        self.touch_seq = self.touch_seq.wrapping_add(1);
                        let seq = self.touch_seq;
                        self.preloaded_rooms.insert(
                            key,
                            PreloadedEntry {
                                prepared: *prepared,
                                estimated_bytes,
                                last_touch_seq: seq,
                            },
                        );
                        self.evict_over_budget();
                    }
                },
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    worker_disconnected = self.worker.is_some();
                    break;
                }
            }
        }
        if worker_disconnected {
            self.reset_dead_worker();
        }
    }

    fn reset_dead_worker(&mut self) {
        tracing::warn!(
            "[Preload] Background worker disconnected unexpectedly; resetting for clean respawn"
        );
        self.generation.fetch_add(1, Ordering::AcqRel);
        self.current_cancel.store(true, Ordering::Release);
        self.current_cancel = Arc::new(AtomicBool::new(false));
        self.job_tx = None;
        let (_dummy_tx, dummy_rx) = mpsc::channel();
        self.result_rx = dummy_rx;
        self.in_flight_keys.clear();
        self.last_query = None;
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }

    /// Returns `true` if a preloaded room for `(stage_id, room_id)` is ready at matching policy
    /// without removing it from `preloaded_rooms` (`SH2-515`).
    #[must_use]
    pub(crate) fn has_ready(
        &self,
        stage_id: u16,
        room_id: &str,
        quality: WorldTextureQuality,
        enable_sh2ee_world_fixes: bool,
    ) -> bool {
        let req_policy = WarmCachePolicy::new(quality, enable_sh2ee_world_fixes);
        if req_policy != self.policy {
            return false;
        }
        let key = (stage_id, room_id.to_ascii_lowercase());
        self.preloaded_rooms.contains_key(&key)
    }

    /// Consumes a matching preloaded room for `(stage_id, room_id)` if ready at matching policy.
    pub(crate) fn take_if_ready(
        &mut self,
        stage_id: u16,
        room_id: &str,
        quality: WorldTextureQuality,
        enable_sh2ee_world_fixes: bool,
    ) -> Option<PreparedRoomLoad> {
        self.poll_completions();
        let req_policy = WarmCachePolicy::new(quality, enable_sh2ee_world_fixes);
        if req_policy != self.policy {
            return None;
        }
        let key = (stage_id, room_id.to_ascii_lowercase());
        self.preloaded_rooms.remove(&key).map(|e| e.prepared)
    }

    /// Keeps only `desired_keys` resident/in-flight and queues missing targets on the single
    /// background worker thread (no-op when disabled / low-RAM mode).
    pub(super) fn sync_targets(
        &mut self,
        desired_keys: &[PreloadRoomKey],
        jobs_to_enqueue: Vec<PreloadJob>,
    ) {
        if !self.enabled {
            return;
        }
        self.desired_keys = desired_keys.iter().cloned().collect();
        self.preloaded_rooms
            .retain(|k, _| self.desired_keys.contains(k));
        if jobs_to_enqueue.is_empty() {
            return;
        }
        if !self.ensure_worker_spawned() {
            return;
        }
        let Some(ref tx) = self.job_tx else {
            return;
        };
        for job in jobs_to_enqueue {
            if !self.in_flight_keys.contains(&job.key) {
                let key = job.key.clone();
                if tx.send(job).is_ok() {
                    self.in_flight_keys.insert(key);
                }
            }
        }
    }

    fn ensure_worker_spawned(&mut self) -> bool {
        if self.worker.is_some() {
            return self.job_tx.is_some();
        }
        let (job_tx, job_rx) = mpsc::channel::<PreloadJob>();
        let (result_tx, result_rx) = mpsc::channel::<PreloadMessage>();
        let gen = Arc::clone(&self.generation);
        let Ok(handle) = std::thread::Builder::new()
            .name("sh2-room-preload".to_string())
            .spawn(move || {
                while let Ok(job) = job_rx.recv() {
                    let generation = job.generation;
                    let key = job.key;
                    if generation != gen.load(Ordering::Acquire)
                        || job.cancel.load(Ordering::Acquire)
                    {
                        let _ = result_tx.send(PreloadMessage::Dropped { generation, key });
                        continue;
                    }
                    let Some(prepared) = prepare_room_load_cpu(
                        job.manifest,
                        job.quality,
                        job.prefer_sh2ee,
                        job.enable_sh2ee_world_fixes,
                        job.supports_bc,
                        job.needed_enemy_slots,
                        job.missing_enemy_slots,
                        job.extras,
                        job.player_pos_mm,
                        Some(job.texture_loader),
                        Some(job.indoor_tex_keys),
                        Some(&job.cancel),
                    ) else {
                        let _ = result_tx.send(PreloadMessage::Dropped { generation, key });
                        continue;
                    };
                    if generation != gen.load(Ordering::Acquire)
                        || job.cancel.load(Ordering::Acquire)
                    {
                        let _ = result_tx.send(PreloadMessage::Dropped { generation, key });
                        continue;
                    }
                    let estimated_bytes = prepared.estimated_bytes();
                    if result_tx
                        .send(PreloadMessage::Completed {
                            generation,
                            key,
                            estimated_bytes,
                            prepared: Box::new(prepared),
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
        else {
            tracing::warn!("[Preload] Failed to spawn sh2-room-preload worker thread");
            return false;
        };
        self.job_tx = Some(job_tx);
        self.result_rx = result_rx;
        self.worker = Some(handle);
        true
    }

    fn evict_over_budget(&mut self) {
        while self.preloaded_rooms.len() > PRELOAD_MAX_ROOMS
            || self.preloaded_bytes() > self.budget_bytes
        {
            let Some(oldest_key) = self
                .preloaded_rooms
                .iter()
                .min_by_key(|(_, e)| e.last_touch_seq)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            self.preloaded_rooms.remove(&oldest_key);
        }
    }
}

impl Drop for AdjacentRoomPreloader {
    fn drop(&mut self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
        self.current_cancel.store(true, Ordering::Release);
        self.job_tx.take();
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests;

//! Deterministic unit tests for [`super::AdjacentRoomPreloader`] (`SH2-456`).

use super::*;
use sh2_core::campaign::resolve_stage_manifest;

fn dummy_prepared(stage_id: u16, room_id: &str) -> Box<PreparedRoomLoad> {
    Box::new(PreparedRoomLoad {
        manifest: resolve_stage_manifest(stage_id, Some(room_id), false, false),
        quality: WorldTextureQuality::OriginalPs2,
        prefer_sh2ee: false,
        enable_sh2ee_world_fixes: false,
        prepared_map: None,
        companion_maps: Vec::new(),
        neighbor_outdoor_tiles: Vec::new(),
        fallback_map: None,
        parsed_cld: None,
        needed_enemy_slots: Vec::new(),
        prepared_enemies: Vec::new(),
        prepared_npcs: Vec::new(),
        prepared_props: Vec::new(),
        prepared_stage_models: Vec::new(),
        prepared_pickups: Vec::new(),
        prepared_companion_maria: None,
        prepared_boat: None,
    })
}

#[test]
fn low_ram_mode_disables_preloader_and_clears_buffered_rooms() {
    let mut preloader = AdjacentRoomPreloader::new();
    assert!(preloader.is_enabled());
    let (tx, rx) = mpsc::channel();
    preloader.result_rx = rx;
    let gen = preloader.current_generation();
    let key = (18u16, "hp02".to_string());
    preloader.desired_keys.insert(key.clone());
    preloader.in_flight_keys.insert(key.clone());
    tx.send(PreloadMessage::Completed {
        generation: gen,
        key: key.clone(),
        estimated_bytes: 1024,
        prepared: dummy_prepared(18, "hp02"),
    })
    .unwrap();
    preloader.poll_completions();
    assert_eq!(preloader.preloaded_len(), 1);
    assert_eq!(preloader.preloaded_bytes(), 1024);

    // Enabling handheld_low_ram_mode must disable preloading, bump generation, and drop all entries.
    preloader.configure(true, WorldTextureQuality::OriginalPs2, false);
    assert!(!preloader.is_enabled());
    assert!(preloader.current_generation() > gen);
    assert_eq!(preloader.preloaded_len(), 0);
    assert_eq!(preloader.preloaded_bytes(), 0);
    assert!(preloader
        .take_if_ready(18, "hp02", WorldTextureQuality::OriginalPs2, false)
        .is_none());
}

#[test]
fn generation_stamp_discards_stale_completions_and_consumes_live_room_once() {
    let mut preloader = AdjacentRoomPreloader::new();
    let (tx, rx) = mpsc::channel();
    preloader.result_rx = rx;

    let stale_gen = preloader.current_generation();
    let key_stale = (18u16, "hp03".to_string());
    preloader.in_flight_keys.insert(key_stale.clone());

    // Cancel bumps generation so `stale_gen` completion must be discarded.
    preloader.cancel_and_clear();
    let live_gen = preloader.current_generation();
    assert!(live_gen > stale_gen);

    let key_live = (18u16, "hp02".to_string());
    preloader.desired_keys.insert(key_live.clone());
    preloader.in_flight_keys.insert(key_live.clone());

    tx.send(PreloadMessage::Completed {
        generation: stale_gen,
        key: key_stale,
        estimated_bytes: 512,
        prepared: dummy_prepared(18, "hp03"),
    })
    .unwrap();
    tx.send(PreloadMessage::Completed {
        generation: live_gen,
        key: key_live,
        estimated_bytes: 2048,
        prepared: dummy_prepared(18, "hp02"),
    })
    .unwrap();

    preloader.poll_completions();
    assert_eq!(preloader.preloaded_len(), 1);
    assert!(preloader
        .take_if_ready(18, "hp03", WorldTextureQuality::OriginalPs2, false)
        .is_none());

    // Policy mismatch must refuse to serve wrong-tier preloaded room.
    assert!(preloader
        .take_if_ready(18, "hp02", WorldTextureQuality::Ai4kMaster, false)
        .is_none());

    // Matching policy consumes the preloaded room once.
    let consumed = preloader
        .take_if_ready(18, "hp02", WorldTextureQuality::OriginalPs2, false)
        .expect("live matching preloaded room must be consumed on transition");
    assert_eq!(consumed.manifest.room_id, "hp02");
    assert_eq!(preloader.preloaded_len(), 0);
}

#[test]
fn preloader_caps_buffered_rooms_at_two_and_evicts_oldest() {
    let mut preloader = AdjacentRoomPreloader::new();
    let (tx, rx) = mpsc::channel();
    preloader.result_rx = rx;
    let gen = preloader.current_generation();

    for room in ["hp02", "hp03", "hp04"] {
        let key = (18u16, room.to_string());
        preloader.desired_keys.insert(key.clone());
        preloader.in_flight_keys.insert(key.clone());
        tx.send(PreloadMessage::Completed {
            generation: gen,
            key,
            estimated_bytes: 1024,
            prepared: dummy_prepared(18, room),
        })
        .unwrap();
    }
    preloader.poll_completions();
    assert_eq!(preloader.preloaded_len(), PRELOAD_MAX_ROOMS);
    assert!(preloader
        .take_if_ready(18, "hp02", WorldTextureQuality::OriginalPs2, false)
        .is_none());
    assert!(preloader
        .take_if_ready(18, "hp03", WorldTextureQuality::OriginalPs2, false)
        .is_some());
    assert!(preloader
        .take_if_ready(18, "hp04", WorldTextureQuality::OriginalPs2, false)
        .is_some());
}

#[test]
fn late_completion_outside_desired_keys_cannot_evict_desired_room() {
    let mut preloader = AdjacentRoomPreloader::new();
    let (tx, rx) = mpsc::channel();
    preloader.result_rx = rx;
    let gen = preloader.current_generation();

    let desired_a = (18u16, "hp02".to_string());
    let desired_b = (18u16, "hp03".to_string());
    let dropped_c = (18u16, "hp04".to_string());
    preloader.desired_keys = [desired_a.clone(), desired_b.clone()].into_iter().collect();
    preloader.in_flight_keys = [desired_a.clone(), desired_b.clone(), dropped_c.clone()]
        .into_iter()
        .collect();

    // First populate both still-desired rooms (fills PRELOAD_MAX_ROOMS = 2).
    for (key, room) in [(desired_a.clone(), "hp02"), (desired_b.clone(), "hp03")] {
        tx.send(PreloadMessage::Completed {
            generation: gen,
            key,
            estimated_bytes: 1024,
            prepared: dummy_prepared(18, room),
        })
        .unwrap();
    }
    // Late completion for `hp04` arrives after `hp04` left `desired_keys`.
    tx.send(PreloadMessage::Completed {
        generation: gen,
        key: dropped_c.clone(),
        estimated_bytes: 1024,
        prepared: dummy_prepared(18, "hp04"),
    })
    .unwrap();

    preloader.poll_completions();
    assert!(!preloader.in_flight_keys.contains(&dropped_c));
    assert_eq!(preloader.preloaded_len(), 2);
    assert!(preloader.preloaded_rooms.contains_key(&desired_a));
    assert!(preloader.preloaded_rooms.contains_key(&desired_b));
    assert!(!preloader.preloaded_rooms.contains_key(&dropped_c));
}

#[test]
fn dropped_or_cancelled_job_clears_in_flight_key_for_retry() {
    let mut preloader = AdjacentRoomPreloader::new();
    let (tx, rx) = mpsc::channel();
    preloader.result_rx = rx;
    let gen = preloader.current_generation();

    let key = (18u16, "hp05".to_string());
    preloader.in_flight_keys.insert(key.clone());
    tx.send(PreloadMessage::Dropped {
        generation: gen,
        key: key.clone(),
    })
    .unwrap();
    preloader.poll_completions();
    assert!(
        !preloader.in_flight_keys.contains(&key),
        "dropped/cancelled worker job must release in_flight_keys so future re-entry can retry"
    );
}

#[test]
fn should_preload_adjacent_manifest_skips_outdoor_exits() {
    let indoor = resolve_stage_manifest(18, Some("hp02"), false, false);
    let outdoor = resolve_stage_manifest(5, Some("cb54"), false, false);
    assert!(dispatch::should_preload_adjacent_manifest(&indoor));
    assert!(!dispatch::should_preload_adjacent_manifest(&outdoor));
}

#[test]
fn disconnected_worker_recovers_and_clears_state_for_respawn() {
    let mut preloader = AdjacentRoomPreloader::new();
    let (job_tx, _job_rx) = mpsc::channel();
    let (result_tx, result_rx) = mpsc::channel();
    preloader.job_tx = Some(job_tx);
    preloader.result_rx = result_rx;
    preloader.worker = Some(std::thread::spawn(move || {
        // Simulate worker exit/panic dropping the result sender.
        drop(result_tx);
    }));
    let key = (18u16, "hp06".to_string());
    preloader.desired_keys.insert(key.clone());
    preloader.in_flight_keys.insert(key.clone());
    preloader.last_query = Some((18, "hp01".to_string(), [0, 0, 0]));
    let old_gen = preloader.current_generation();

    // Join occurs inside reset_dead_worker once the sender drops; wait briefly for sender drop.
    while !matches!(
        preloader.result_rx.try_recv(),
        Err(mpsc::TryRecvError::Disconnected)
    ) {
        std::thread::yield_now();
    }
    preloader.poll_completions();

    assert!(
        preloader.worker.is_none(),
        "dead worker must be joined/cleared"
    );
    assert!(preloader.job_tx.is_none(), "dead job_tx must be cleared");
    assert!(
        preloader.in_flight_keys.is_empty(),
        "in_flight_keys must be cleared so subsequent sync_targets retries cleanly"
    );
    assert!(
        preloader.last_query.is_none(),
        "last_query must be reset so the next update respawns the worker"
    );
    assert!(preloader.current_generation() > old_gen);
}

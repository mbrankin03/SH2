//! Deterministic unit tests for [`super::AdjacentRoomPreloader`] (`SH2-456`).

use super::*;
use sh2_core::campaign::resolve_stage_manifest;

fn dummy_prepared(stage_id: u16, room_id: &str) -> PreparedRoomLoad {
    PreparedRoomLoad {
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
    }
}

#[test]
fn low_ram_mode_disables_preloader_and_clears_buffered_rooms() {
    let mut preloader = AdjacentRoomPreloader::new();
    assert!(preloader.is_enabled());
    let (tx, rx) = mpsc::channel();
    preloader.result_rx = rx;
    let gen = preloader.current_generation();
    let key = (18u16, "hp02".to_string());
    preloader.in_flight_keys.insert(key.clone());
    tx.send(PreloadDone {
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
    preloader.in_flight_keys.insert(key_live.clone());

    tx.send(PreloadDone {
        generation: stale_gen,
        key: key_stale,
        estimated_bytes: 512,
        prepared: dummy_prepared(18, "hp03"),
    })
    .unwrap();
    tx.send(PreloadDone {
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
        preloader.in_flight_keys.insert(key.clone());
        tx.send(PreloadDone {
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

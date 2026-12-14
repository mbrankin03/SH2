use super::*;

#[test]
fn test_ps2_2x2_quadrant_and_gb_cam_priority() {
    let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
    // Town East (`cb`, Stage 5): cell (-3, -1) is `cb28`, center (-50000, -10000).
    // Stand slightly south-east of center -> selects 2x2 quadrant of up to 4 tiles.
    let plan = streamer.plan(5, -48_000.0, -8_000.0);
    assert_eq!(plan.area, Some(OutdoorArea::Cb));
    assert_eq!(plan.priority_gb_cam, Some("bg/cb/cbGB.cam"));
    assert!(!plan.desired_blocks.is_empty());
    assert!(plan.desired_blocks.len() <= 4);
    assert_eq!(plan.desired_blocks[0], 28); // cb28 is nearest
}

#[test]
fn test_native_5x5_and_whole_town_residency_modes() {
    let mut s_5x5 = OutdoorTileStreamer::new(OutdoorStreamingMode::Native5x5Grid);
    let plan_5x5 = s_5x5.plan(5, -50_000.0, -10_000.0);
    assert!(plan_5x5.desired_blocks.len() > 4);
    assert!(plan_5x5.desired_blocks.len() <= 25);

    let mut s_whole = OutdoorTileStreamer::new(OutdoorStreamingMode::NativeWholeTown);
    let plan_whole = s_whole.plan(5, -50_000.0, -10_000.0);
    assert_eq!(
        plan_whole.desired_blocks.len(),
        crate::world::CB_OUTDOOR_BLOCKS.len()
    );
    // Nearest tile is still queued first so background streaming prioritizes the player's immediate area.
    assert_eq!(plan_whole.load_queue[0].tile.block_no, 28);
    assert!(plan_whole.evict_blocks.is_empty());
}

#[test]
fn test_ps2_2x2_border_distance_includes_neighbors_from_tile_center() {
    // Standing at the exact center of `ca11` (cell (0, -1), center (10000, -10000))
    // slightly toward (-X, -Z) selects quadrant: ca11 (0,-1), ca14 (-1,-1), ca12 (0,-2).
    // `loadBgAll_PrepareAround` (`0x002715d0`) measures border distance (~10,000 mm < 17,500 mm),
    // NOT center-to-center distance (20,000 mm), so adjacent tiles MUST be included.
    let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
    let plan = streamer.plan(4, 9_900.0, -10_100.0);
    assert_eq!(plan.area, Some(OutdoorArea::Ca));
    assert_eq!(plan.priority_gb_cam, Some("bg/ca/caGB.cam"));
    assert!(
        plan.desired_blocks.contains(&11),
        "current tile ca11 must be desired"
    );
    assert!(
        plan.desired_blocks.contains(&12),
        "south neighbor ca12 must be desired from ca11 center: {:?}",
        plan.desired_blocks
    );
    assert!(
        plan.desired_blocks.contains(&14),
        "west neighbor ca14 must be desired from ca11 center: {:?}",
        plan.desired_blocks
    );
    assert_eq!(plan.load_queue[0].tile.block_no, 11);
    assert!(plan.load_queue[0].distance_mm < 1.0);
    assert!(plan.load_queue[1].distance_mm < 10_000.0);
}

#[test]
fn test_mark_resident_for_area_prevents_requeue_and_enables_eviction() {
    let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
    // Simulate synchronous entry-tile seeding of `ca11` before any `plan()` call
    // (when `active_area` is still `None`).
    streamer.mark_resident_for_area(OutdoorArea::Ca, 11);

    // First plan in `ca11` must NOT re-queue `11` because it is already resident.
    let plan1 = streamer.plan(4, 5_000.0, -15_000.0);
    assert!(plan1.desired_blocks.contains(&11));
    assert!(
        !plan1.load_queue.iter().any(|r| r.tile.block_no == 11),
        "seeded entry tile ca11 must not be re-queued"
    );

    // Walking far down the trail into Graveyard (`ca20`, cell (-4, -1)) must evict `11`.
    let plan2 = streamer.plan(4, -75_000.0, -15_000.0);
    assert!(
        plan2.evict_blocks.contains(&11),
        "seeded entry tile ca11 must be evicted when leaving its 2x2 quadrant, got {:?}",
        plan2.evict_blocks
    );
}

#[test]
fn test_force_replan_at_reemits_all_desired_tiles_while_stationary() {
    let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);
    // Initial streaming in Stage 4 Forest Trail (`ca11`, `ca12`, `ca14`).
    let initial = streamer
        .plan_if_changed(4, 5_000.0, -15_000.0)
        .expect("initial outdoor plan must emit");
    for &b in &initial.desired_blocks {
        streamer.mark_resident(b);
    }
    // Drain the post-residency plan update, then verify stationary ticks return `None`.
    let _ = streamer.plan_if_changed(4, 5_000.0, -15_000.0);
    assert!(
        streamer.plan_if_changed(4, 5_000.0, -15_000.0).is_none(),
        "stationary tick with unchanged residency must not re-emit"
    );

    // Hot-swap texture quality while completely stationary -> `force_replan_at` must
    // immediately re-emit all desired blocks in `load_queue`, nearest tile (`ca11`) first.
    let replan = streamer
        .force_replan_at(4, 5_000.0, -15_000.0)
        .expect("force_replan_at must immediately emit plan for outdoor stage while stationary");
    assert_eq!(replan.area, Some(OutdoorArea::Ca));
    assert_eq!(replan.desired_blocks, initial.desired_blocks);
    let queued_blocks: Vec<u16> = replan.load_queue.iter().map(|r| r.tile.block_no).collect();
    assert_eq!(queued_blocks, initial.desired_blocks);
    assert_eq!(queued_blocks[0], 11);

    // Subsequent stationary tick before uploads finish must not redundantly re-emit.
    assert!(streamer.plan_if_changed(4, 5_000.0, -15_000.0).is_none());

    // Indoor stages (e.g. Stage 2 Restroom `er01`) return `None`.
    assert!(streamer.force_replan_at(2, 0.0, 0.0).is_none());
}

#[test]
fn test_sh2_314_cb29_er09_indoor_roundtrip_requeues_cb37_neighbor() {
    // Playtest report `note_20261209_125042`: Stage 5 `cb29` at `XYZ(-59755.35, 0, -30444.125)`.
    // Quadrant is `cb29` (-3,-2), `cb37` (-4,-2, 244.65 mm west), `cb30` (-3,-3), `cb38` (-4,-3).
    // Entering Neely's Bar (`er09`, Stage 2 indoor, `glb_crd = 6`) and returning to `cb29` must
    // clear stale `cb37` residency (`loadBg2x2_CleanupNonRequest` `0x0026fd90` / `FUN_00513440`
    // `0x00513440`) so `cb37` is re-queued instead of rendering a half-street void.
    let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);

    // 1. Arrive in Town East around `cb29`/`cb37` and upload full 2x2 neighborhood.
    let before = streamer
        .plan_if_changed(5, -59_755.35, -30_444.125)
        .expect("initial cb29 plan must emit");
    assert_eq!(before.desired_blocks, vec![29, 37, 30, 38]);
    for &b in &before.desired_blocks {
        streamer.mark_resident(b);
    }

    // 2. Enter Neely's Bar (`er09`, Stage 2 indoor). `plan_ref` must reset outdoor residency.
    let (indoor_plan, indoor_changed) = streamer.plan_ref(2, 0.0, 0.0);
    assert!(!indoor_changed);
    assert_eq!(indoor_plan.area, None);

    // 3. Exit back to Town East (`cb29`) where `apply_prepared_room_load` seeds only `cb29`.
    streamer.mark_resident_for_area(OutdoorArea::Cb, 29);

    let after = streamer
        .plan_if_changed(5, -59_755.35, -30_444.125)
        .expect("post-indoor return to cb29 must emit plan");
    assert_eq!(after.desired_blocks, vec![29, 37, 30, 38]);
    let queued: Vec<u16> = after.load_queue.iter().map(|r| r.tile.block_no).collect();
    assert_eq!(
        queued,
        vec![37, 30, 38],
        "cb37 must be queued first (nearest neighbor at 245 mm), never skipped as stale resident"
    );
    assert!(after.evict_blocks.is_empty());
}

#[test]
fn test_sh2_314_cb47_er05_motorhome_roundtrip_requeues_cb44_neighbor() {
    // Playtest report `note_20261209_125300`: Stage 5 `cb47` at `XYZ(-94186.56, 0, -60168.35)`.
    // Quadrant is `cb47` (-5,-4) and `cb44` (-5,-3, 168.35 mm north).
    // Entering Motor Home (`er05`, Stage 2 indoor) and exiting back to `cb47` must re-queue `cb44`.
    let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);

    // 1. Arrive outside Motor Home with both `cb47` and `cb44` resident.
    let before = streamer
        .plan_if_changed(5, -94_186.56, -60_168.35)
        .expect("initial cb47 plan must emit");
    assert_eq!(before.desired_blocks, vec![47, 44]);
    for &b in &before.desired_blocks {
        streamer.mark_resident(b);
    }

    // 2. Enter Motor Home (`er05`, Stage 2 indoor).
    assert!(streamer.plan_if_changed(2, 0.0, 0.0).is_none());

    // 3. Exit Motor Home back to `cb47` (only `cb47` is synchronously seeded).
    streamer.mark_resident_for_area(OutdoorArea::Cb, 47);

    let after = streamer
        .plan_if_changed(5, -94_186.56, -60_168.35)
        .expect("post-motorhome return to cb47 must emit plan");
    assert_eq!(after.desired_blocks, vec![47, 44]);
    let queued: Vec<u16> = after.load_queue.iter().map(|r| r.tile.block_no).collect();
    assert_eq!(
        queued,
        vec![44],
        "cb44 must be re-queued after exiting Motor Home back to cb47"
    );
}

#[test]
fn test_sh2_314_outdoor_to_indoor_to_same_and_different_outdoor_areas() {
    let mut streamer = OutdoorTileStreamer::new(OutdoorStreamingMode::ClassicPs2LoadBg2x2);

    // Outdoor Stage 4 (`Ca`, `ca11`/`ca12`/`ca14`) -> all resident.
    let ca_before = streamer
        .plan_if_changed(4, 5_000.0, -15_000.0)
        .expect("initial Ca plan");
    for &b in &ca_before.desired_blocks {
        streamer.mark_resident(b);
    }

    // Indoor Stage 6 (Wood Side Apartments 1F) -> clears Ca residency.
    assert!(streamer.plan_if_changed(6, 0.0, 0.0).is_none());

    // Return to same outdoor area `Ca` without seeding -> all desired blocks must re-queue.
    let ca_after = streamer
        .plan_if_changed(4, 5_000.0, -15_000.0)
        .expect("re-entering Ca after indoor stage must emit fresh plan");
    let ca_queued: Vec<u16> = ca_after
        .load_queue
        .iter()
        .map(|r| r.tile.block_no)
        .collect();
    assert_eq!(ca_queued, ca_before.desired_blocks);
    for &b in &ca_after.desired_blocks {
        streamer.mark_resident(b);
    }

    // Direct transition from `Ca` (Stage 4) to different outdoor area `Cb` (Stage 5) -> clears Ca
    // residency and queues all desired `Cb` blocks with no stale `Ca` evictions.
    let cb_plan = streamer
        .plan_if_changed(5, -50_000.0, -10_000.0)
        .expect("transition Ca -> Cb must emit fresh Cb plan");
    assert_eq!(cb_plan.area, Some(OutdoorArea::Cb));
    let cb_queued: Vec<u16> = cb_plan.load_queue.iter().map(|r| r.tile.block_no).collect();
    assert_eq!(cb_queued, cb_plan.desired_blocks);
    assert!(cb_plan.evict_blocks.is_empty());
}

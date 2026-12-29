//! Pause/Map/Memo overlay phase restoration and VRAM-deduplicated pickup/prop cache tests
//! (`SH2-210`, `SH2-220`, `SH2-225`).

use sh2_assets::AssetPathResolver;

/// Layer 3 regression test (`SH2-210`): pausing or opening any overlay menu (Pause, Map `M`,
/// Inventory, Memo, Save/Load, Options) must skip `CampaignOrchestrator::step` and `apply_effects`
/// so resident NPCs (plus `anim_clocks`) and all 75 Stage 5 Town East `Model_List` 3D props
/// remain resident with zero evictions, and unpausing/closing Map triggers zero `Entry::Vacant`
/// disk reloads (`SLUS_202.28` `PlayableMain` `0x0020b3c0`, `ChizuMain` `0x001c6b90`, `PauseDisp`
/// `0x00298bb0`; retail `sh2pc.exe` `FUN_0049e2e0` / `FUN_00401700`).
#[test]
fn test_sh2_210_pause_and_map_close_preserve_resident_npcs_and_town_east_props() {
    use super::super::npcs::CampaignNpcAssetCache;
    use super::super::props::CampaignStagePropCache;
    use super::super::step_campaign_orchestrator_if_unpaused;
    use sh2_core::campaign::{
        evaluate_stage_model_props, evaluate_stage_room_npcs, CampaignNpcKind,
        CampaignOrchestrator, CampaignPhase, CampaignTickInput,
    };
    use sh2_core::config::{OutdoorStreamingMode, WorldTextureQuality};
    use sh2_core::events::{EventFlags, STG4_FLAG_ANGELA_MET};
    use sh2_core::SimulationCore;
    use sh2_renderer::{RenderContext, RendererConfig};

    let resolver = AssetPathResolver::resolve();
    if !resolver.game_root.join("data/chr/agl/agl.mdl").exists()
        || !resolver
            .game_root
            .join("data/chr/item/x_wp_csaw.mdl")
            .exists()
    {
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 64,
        height: 64,
        ..Default::default()
    }) else {
        return;
    };

    // 1. Seed Angela NPC (`0x0107`, Stage 4) and advance her animation clock to 1.25 s.
    let mut stg4_flags = EventFlags::new();
    stg4_flags.set(STG4_FLAG_ANGELA_MET, true);
    let angela_spawns = evaluate_stage_room_npcs(4, &stg4_flags);
    assert_eq!(angela_spawns.len(), 1);

    let mut npc_cache = CampaignNpcAssetCache::new();
    assert!(
        npc_cache.sync_active_npcs(&ctx, &angela_spawns, WorldTextureQuality::OriginalPs2),
        "first NPC sync must report performed_sync_load == true"
    );
    assert_eq!(npc_cache.resident_asset_count(), 1);
    npc_cache.evaluate_skinning(1.25, false);
    let clock_before_pause = npc_cache
        .anim_clock(CampaignNpcKind::Angela)
        .expect("Angela anim_clock must be initialized");
    assert!((clock_before_pause.1 - 1.25).abs() < 1e-5);
    assert!(
        !npc_cache.sync_active_npcs(&ctx, &angela_spawns, WorldTextureQuality::OriginalPs2),
        "steady-state NPC sync must report performed_sync_load == false"
    );

    // 2. Seed all active Stage 5 Town East `Model_List` 3D props (72 active on fresh first
    //    playthrough out of 75 total `stage_town_east` `Model_List` entries).
    let stg5_flags = EventFlags::new();
    let town_east_props = evaluate_stage_model_props(5, &stg5_flags);
    let expected_prop_count = town_east_props.len();
    assert_eq!(
        expected_prop_count, 72,
        "Stage 5 Town East first-playthrough must expose 72 active Model_List props"
    );
    let expected_unique_kinds = town_east_props
        .iter()
        .map(|p| p.kind)
        .collect::<std::collections::HashSet<_>>()
        .len();
    assert!(
        expected_unique_kinds < expected_prop_count,
        "Town East has repeated prop kinds that must share VRAM assets (SH2-225)"
    );
    let mut prop_cache = CampaignStagePropCache::new();
    assert!(
        prop_cache.sync_active_props(&ctx, &town_east_props, WorldTextureQuality::OriginalPs2),
        "first Town East prop sync must report performed_sync_load == true"
    );
    assert_eq!(prop_cache.resident_asset_count(), expected_unique_kinds);
    let expected_loaded_instances = prop_cache.resident_instance_count();
    assert!(
        expected_loaded_instances > expected_unique_kinds,
        "multiple prop instances must share a single resident chara_kind asset"
    );
    assert!(
        !prop_cache.sync_active_props(&ctx, &town_east_props, WorldTextureQuality::OriginalPs2),
        "steady-state Town East prop sync must report performed_sync_load == false"
    );

    // 3. Simulate opening Pause / Map (`M`) / Inventory (`is_paused = true`) for several frames:
    //    `step_campaign_orchestrator_if_unpaused` must return `None` so `apply_effects` is NOT
    //    invoked with empty `CampaignEffects::default()`.
    let mut orch = CampaignOrchestrator::from_saved_stage(
        5,
        None,
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    orch.phase = CampaignPhase::ActiveGameplay;
    let mut sim_core = SimulationCore::new(sh2_core::ScenarioKind::LetterFromSilentHeaven);
    sim_core.scenario.current_stage = 5;
    let tick_input = CampaignTickInput::default();

    for _ in 0..10 {
        let paused_effects = step_campaign_orchestrator_if_unpaused(
            &mut orch,
            &mut sim_core,
            &tick_input,
            1.0 / 60.0,
            OutdoorStreamingMode::ClassicPs2LoadBg2x2,
            false,
            true,
        );
        assert!(
            paused_effects.is_none(),
            "while paused / overlay open, orchestrator must not emit effects to apply"
        );
        npc_cache.evaluate_skinning(1.0 / 60.0, true);
    }

    // Zero evictions and preserved animation clock while paused.
    assert_eq!(npc_cache.resident_asset_count(), 1);
    assert_eq!(
        npc_cache.anim_clock(CampaignNpcKind::Angela),
        Some(clock_before_pause),
        "NPC anim_clock must neither be wiped nor advance while paused"
    );
    assert_eq!(prop_cache.resident_asset_count(), expected_unique_kinds);
    assert_eq!(
        prop_cache.resident_instance_count(),
        expected_loaded_instances
    );

    // 4. Simulate unpausing / closing Map (`is_paused = false`):
    //    orchestrator resumes stepping, and syncing caches triggers zero `Entry::Vacant` reloads.
    let unpaused_effects = step_campaign_orchestrator_if_unpaused(
        &mut orch,
        &mut sim_core,
        &tick_input,
        1.0 / 60.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
        false,
    )
    .expect("first unpaused frame must step CampaignOrchestrator");
    assert_eq!(
        unpaused_effects.active_stage_props.len(),
        expected_prop_count
    );

    let npc_reloaded =
        npc_cache.sync_active_npcs(&ctx, &angela_spawns, WorldTextureQuality::OriginalPs2);
    let props_reloaded = prop_cache.sync_active_props(
        &ctx,
        &unpaused_effects.active_stage_props,
        WorldTextureQuality::OriginalPs2,
    );
    assert!(
        !npc_reloaded,
        "unpausing / closing Map must not reload resident NPCs"
    );
    assert!(
        !props_reloaded,
        "unpausing / closing Map must not reload any resident Town East props"
    );
    assert_eq!(npc_cache.resident_asset_count(), 1);
    assert_eq!(prop_cache.resident_asset_count(), expected_unique_kinds);
    assert_eq!(
        prop_cache.resident_instance_count(),
        expected_loaded_instances
    );
    assert_eq!(
        npc_cache.anim_clock(CampaignNpcKind::Angela),
        Some(clock_before_pause),
        "NPC anim_clock must remain intact on the first unpaused frame"
    );
}

/// Layer 3 regression test (`SH2-210`): `PaperMapAction::Close` restores
/// [`CampaignPhase::ActiveGameplay`] from [`CampaignPhase::OverlayMenu(OverlayMenuKind::Map)`]
/// and starts the return-to-gameplay fade-in (`SLUS_202.28` `ChizuMain` `case 9` `0x001c6b90`,
/// `Event/chizu.c:150-161`; retail `sh2pc.exe` `FUN_0049e2e0` `case 10` `0x0049e2e0`).
#[test]
fn test_sh2_210_paper_map_close_restores_active_gameplay_phase() {
    use crate::ingame_menus::restore_gameplay_phase_on_map_close;
    use sh2_core::campaign::{CampaignOrchestrator, CampaignPhase, OverlayMenuKind};
    use sh2_core::config::OutdoorStreamingMode;

    let mut orch = CampaignOrchestrator::from_saved_stage(
        5,
        None,
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    orch.phase = CampaignPhase::OverlayMenu(OverlayMenuKind::Map);
    restore_gameplay_phase_on_map_close(&mut orch);
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
    assert!(
        orch.fade.black_alpha() > 0.9,
        "closing Map must initiate fade-in from black (got alpha={})",
        orch.fade.black_alpha()
    );

    // Unrelated overlay phases (e.g. Inventory) must not be clobbered.
    orch.phase = CampaignPhase::OverlayMenu(OverlayMenuKind::Inventory);
    restore_gameplay_phase_on_map_close(&mut orch);
    assert_eq!(
        orch.phase,
        CampaignPhase::OverlayMenu(OverlayMenuKind::Inventory)
    );
}

/// Layer 3 regression test (`SH2-210`): when `open_map_direct` rejects (`TooDark` / `NoMapOwned`)
/// while `orch.phase == CampaignPhase::OverlayMenu(OverlayMenuKind::Map)`,
/// `restore_gameplay_phase_on_map_reject` restores [`CampaignPhase::ActiveGameplay`] without
/// starting a fade-in (since no map overlay ever opened) and preserves unrelated overlay phases.
#[test]
fn test_sh2_210_map_open_reject_restores_active_gameplay_phase() {
    use crate::ingame_menus::restore_gameplay_phase_on_map_reject;
    use sh2_core::campaign::{CampaignOrchestrator, CampaignPhase, OverlayMenuKind};
    use sh2_core::config::OutdoorStreamingMode;

    let mut orch = CampaignOrchestrator::from_saved_stage(
        5,
        None,
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    // Clear initial stage-entry fade so we can assert reject does not trigger a fade-in.
    orch.fade = sh2_core::campaign::ScreenFadeState::new_clear();
    orch.phase = CampaignPhase::OverlayMenu(OverlayMenuKind::Map);
    restore_gameplay_phase_on_map_reject(&mut orch);
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
    assert!(
        orch.fade.black_alpha() < 0.01,
        "rejected Map open must not trigger a black fade-in (got alpha={})",
        orch.fade.black_alpha()
    );

    // Unrelated overlay phases (e.g. Inventory) must not be clobbered.
    orch.phase = CampaignPhase::OverlayMenu(OverlayMenuKind::Inventory);
    restore_gameplay_phase_on_map_reject(&mut orch);
    assert_eq!(
        orch.phase,
        CampaignPhase::OverlayMenu(OverlayMenuKind::Inventory)
    );
}

/// Layer 3 regression test (`SH2-210`): closing a directly-opened Memo Reader
/// (`CampaignPhase::OverlayMenu(OverlayMenuKind::Memo)`) restores [`CampaignPhase::ActiveGameplay`]
/// and starts the return-to-gameplay fade-in, while leaving unrelated overlay phases untouched.
#[test]
fn test_sh2_210_direct_memo_close_restores_active_gameplay_phase() {
    use crate::ingame_menus::restore_gameplay_phase_on_memo_close;
    use sh2_core::campaign::{CampaignOrchestrator, CampaignPhase, OverlayMenuKind};
    use sh2_core::config::OutdoorStreamingMode;

    let mut orch = CampaignOrchestrator::from_saved_stage(
        5,
        None,
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    orch.fade = sh2_core::campaign::ScreenFadeState::new_clear();
    orch.phase = CampaignPhase::OverlayMenu(OverlayMenuKind::Memo);
    restore_gameplay_phase_on_memo_close(&mut orch);
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
    assert!(
        orch.fade.black_alpha() > 0.9,
        "closing a directly-opened Memo must initiate fade-in from black (got alpha={})",
        orch.fade.black_alpha()
    );

    // Unrelated overlay phases (e.g. Inventory) must not be clobbered.
    orch.phase = CampaignPhase::OverlayMenu(OverlayMenuKind::Inventory);
    restore_gameplay_phase_on_memo_close(&mut orch);
    assert_eq!(
        orch.phase,
        CampaignPhase::OverlayMenu(OverlayMenuKind::Inventory)
    );
}

/// Layer 3 VRAM-deduplication & async texture reload test (`SH2-220`): multiple `ActiveRoomPickup`
/// instances sharing the same `chr_id` must share a single resident `CharacterAsset` in VRAM,
/// report a single unique texture-reload task for Options quality switches, and evict cleanly.
#[test]
fn test_sh2_220_campaign_pickup_cache_shares_vram_across_instances() {
    use super::super::pickups::CampaignPickupCache;
    use sh2_core::config::WorldTextureQuality;
    use sh2_core::world::{ActiveRoomPickup, StayObjectState};

    let Some(ctx) = sh2_renderer::RenderContext::new_headless(sh2_renderer::RendererConfig {
        width: 64,
        height: 64,
        ..Default::default()
    }) else {
        return;
    };
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("chr/item/x_drink.mdl").exists() {
        return;
    }
    let make_drink = |flag_id: u16, x: f32| ActiveRoomPickup {
        chr_id: 0x0700,
        flag_id,
        asset_rel_path: "chr/item/x_drink.mdl",
        position_mm: [x, 0.0, 0.0],
        rot_y_rad: 0.0,
        stay_state: StayObjectState::default(),
    };
    let two_drinks = [make_drink(100, 0.0), make_drink(101, 500.0)];

    let mut cache = CampaignPickupCache::new();
    let loaded = cache.sync_active_pickups(&ctx, &two_drinks, WorldTextureQuality::OriginalPs2);
    assert!(
        loaded,
        "CampaignPickupCache must load retail data/chr/item/x_drink.mdl when present on disk (SH2-228)"
    );
    cache.evaluate_transforms();
    let mut draw_items = Vec::new();
    cache.collect_draw_items(&mut draw_items);
    assert_eq!(
        draw_items.len(),
        2,
        "two active Health Drink pickups must emit 2 visible SkeletalDrawItems"
    );
    assert_eq!(
        cache.resident_asset_count(),
        1,
        "two Health Drink pickups must share one resident CharacterAsset in VRAM"
    );
    assert_eq!(
        cache.resident_instance_count(),
        2,
        "each uncollected pickup must have its own lightweight bone-buffer instance"
    );
    assert_eq!(
        cache
            .loaded_texture_sources_needing_quality(WorldTextureQuality::Ai4kMaster)
            .len(),
        1,
        "async texture reload must deduplicate shared pickup chr_id"
    );

    // Collecting one pickup evicts only its instance while keeping the shared asset resident.
    assert!(!cache.sync_active_pickups(&ctx, &two_drinks[..1], WorldTextureQuality::OriginalPs2));
    assert_eq!(cache.resident_asset_count(), 1);
    assert_eq!(cache.resident_instance_count(), 1);

    // Collecting the final pickup evicts both the instance and the shared asset.
    assert!(!cache.sync_active_pickups(&ctx, &[], WorldTextureQuality::OriginalPs2));
    assert_eq!(cache.resident_asset_count(), 0);
    assert_eq!(cache.resident_instance_count(), 0);
    // Universal consumable `x_drink` (`0x0700`, `ITEM_KIND_TABLE[4]`) stays pinned in warm cache.
    assert_eq!(cache.warm_pinned_count(), 1);
    assert_eq!(cache.warm_lru_count(), 0);

    // Re-entering a room with `x_drink` hits the pinned warm cache with zero disk reload.
    assert!(!cache.sync_active_pickups(&ctx, &two_drinks[..1], WorldTextureQuality::OriginalPs2));
    assert_eq!(cache.resident_asset_count(), 1);
    assert_eq!(cache.warm_pinned_count(), 0);

    // Returning to Title (`clear()`) purges active AND session-pinned warm assets.
    cache.clear();
    assert_eq!(cache.resident_asset_count(), 0);
    assert_eq!(cache.warm_pinned_count(), 0);
}

#[test]
fn test_sh2_456_incoming_preloaded_prop_survives_tight_warm_budget_trim() {
    use super::super::pickups::CampaignPickupCache;
    use super::super::props::CampaignStagePropCache;
    use super::super::stage_models::CampaignStageModelCache;
    use crate::assets::{load_character_asset, EnemyAssetCache};
    use crate::async_loader::warm_cache::trim_combined_warm_caches;
    use sh2_core::campaign::CampaignStagePropSpawn;
    use sh2_core::config::WorldTextureQuality;

    let Some(ctx) = sh2_renderer::RenderContext::new_headless(sh2_renderer::RendererConfig {
        width: 64,
        height: 64,
        ..Default::default()
    }) else {
        return;
    };
    let resolver = AssetPathResolver::resolve();
    if !resolver.game_root.join("data/chr/item/c1b.mdl").exists() {
        return;
    }
    let prop_asset = load_character_asset(
        &ctx,
        "data/chr/item/c1b.mdl",
        &["data/chr/item/c1b.mdl"],
        &[],
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load retail c1b.mdl");

    let mut pickups = CampaignPickupCache::new();
    let mut props = CampaignStagePropCache::new();
    let mut stage_models = CampaignStageModelCache::new();
    let mut enemies = EnemyAssetCache::new();

    // Tight 1-byte budget (smaller than any real model, simulating low-RAM pressure).
    props.set_warm_policy_and_budget(WorldTextureQuality::OriginalPs2, false, 1);
    trim_combined_warm_caches(1, &mut pickups, &mut props, &mut stage_models, &mut enemies);
    props.insert_active_preloaded_asset(0x0300, prop_asset);
    trim_combined_warm_caches(1, &mut pickups, &mut props, &mut stage_models, &mut enemies);

    assert_eq!(
        props.resident_asset_count(),
        1,
        "incoming preloaded prop must stay alive through trim before frame 1"
    );
    let spawn = [CampaignStagePropSpawn {
        kind: 0x0300,
        instance_id: 0,
        mdl_rel_path: "data/chr/item/c1b.mdl",
        position_mm: [0.0, 0.0, 0.0],
        rotation_rad: [0.0, 0.0, 0.0],
    }];
    assert!(
        !props.sync_active_props(&ctx, &spawn, WorldTextureQuality::OriginalPs2),
        "frame 1 sync must hit freshly preloaded active prop with zero disk reload"
    );
    assert_eq!(props.resident_asset_count(), 1);
}

#[test]
fn test_sh2_456_frame1_demotion_triggers_combined_warm_trim() {
    use super::super::pickups::CampaignPickupCache;
    use super::super::props::CampaignStagePropCache;
    use super::super::stage_models::CampaignStageModelCache;
    use crate::assets::{load_character_asset, EnemyAssetCache};
    use crate::async_loader::warm_cache::{combined_warm_lru_bytes, trim_warm_caches_if_grew};
    use sh2_core::config::WorldTextureQuality;

    let Some(ctx) = sh2_renderer::RenderContext::new_headless(sh2_renderer::RendererConfig {
        width: 64,
        height: 64,
        ..Default::default()
    }) else {
        return;
    };
    let resolver = AssetPathResolver::resolve();
    if !resolver.game_root.join("data/chr/item/c1b.mdl").exists()
        || !resolver.game_root.join("data/chr/item/c2b.mdl").exists()
    {
        return;
    }
    let c1b = load_character_asset(
        &ctx,
        "data/chr/item/c1b.mdl",
        &["data/chr/item/c1b.mdl"],
        &[],
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load retail c1b.mdl");
    let c2b = load_character_asset(
        &ctx,
        "data/chr/item/c2b.mdl",
        &["data/chr/item/c2b.mdl"],
        &[],
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load retail c2b.mdl");
    let c1b_bytes = c1b.estimated_vram_bytes;
    let c2b_bytes = c2b.estimated_vram_bytes;
    let tight_budget = c1b_bytes.max(c2b_bytes);

    let mut pickups = CampaignPickupCache::new();
    let mut props = CampaignStagePropCache::new();
    let mut stage_models = CampaignStageModelCache::new();
    let mut enemies = EnemyAssetCache::new();

    // Seed warm cache with c1b (fits), then pre-stage unused c2b as active preloaded prop.
    props.set_warm_policy_and_budget(WorldTextureQuality::OriginalPs2, false, tight_budget);
    props.insert_warm_asset(0x0300, c1b);
    props.insert_active_preloaded_asset(0x0301, c2b);
    let prev_warm = combined_warm_lru_bytes(&pickups, &props, &stage_models, &enemies);
    assert_eq!(prev_warm, c1b_bytes);

    // Frame-1 sync with empty active list demotes c2b into warm_cache; combined trim runs
    // immediately because warm bytes grew, capping total back within `tight_budget`.
    // Use a separate cache budget equal to `c1b_bytes + c2b_bytes` so `insert` doesn't pre-evict
    // and we verify `trim_warm_caches_if_grew` enforces the combined cap.
    props.set_warm_policy_and_budget(
        WorldTextureQuality::OriginalPs2,
        false,
        c1b_bytes + c2b_bytes,
    );
    assert!(!props.sync_active_props(&ctx, &[], WorldTextureQuality::OriginalPs2));
    assert!(
        combined_warm_lru_bytes(&pickups, &props, &stage_models, &enemies) > prev_warm,
        "demoting unused preloaded prop must grow warm bytes before combined trim"
    );
    let trimmed = trim_warm_caches_if_grew(
        prev_warm,
        tight_budget,
        &mut pickups,
        &mut props,
        &mut stage_models,
        &mut enemies,
    );
    assert!(trimmed);
    assert!(
        combined_warm_lru_bytes(&pickups, &props, &stage_models, &enemies) <= tight_budget,
        "combined warm cache must be strictly trimmed back under budget immediately after demotion"
    );
    assert!(
        !trim_warm_caches_if_grew(
            combined_warm_lru_bytes(&pickups, &props, &stage_models, &enemies),
            tight_budget,
            &mut pickups,
            &mut props,
            &mut stage_models,
            &mut enemies,
        ),
        "steady-state frames with no warm-cache growth must skip trimming"
    );
}

#[test]
fn sh2_421_new_game_resets_locked_or_dead_can_quicksave() {
    use sh2_core::campaign::evaluate_pause_quicksave;
    use sh2_core::combat::WeaponGrip;
    use sh2_core::config::ActionDifficulty;
    use sh2_core::scenario::{ScenarioKind, ScenarioState};

    let mut scenario = ScenarioState::new(ScenarioKind::LetterFromSilentHeaven);
    scenario.current_stage = 44;

    // 1. Simulate a boss lock (`DAT_0079b830 = 0`) followed by a `DAT_01fb8117` dying/dead latch
    //    and 0 HP from a prior session.
    scenario.health = 0.0;
    assert!(!evaluate_pause_quicksave(
        &mut scenario.can_quicksave,
        scenario.current_stage,
        true,
        true,
    ));
    assert!(!scenario.can_quicksave);

    // 2. Starting a New Game (`is_continue == false`) via `CampaignRoomController::start_session`'s
    //    `reset_scenario_for_session` must restore `can_quicksave = true` (`FUN_00408260` `0x00408315`),
    //    full HP, and empty weapon grip.
    let weapon = super::super::reset_scenario_for_session(
        &mut scenario,
        ScenarioKind::LetterFromSilentHeaven,
        ActionDifficulty::Normal,
        WeaponGrip::WoodenPlank,
        false,
    );
    assert_eq!(weapon, WeaponGrip::None);
    assert!(scenario.health > 0.0);
    assert!(
        scenario.can_quicksave,
        "New Game must restore DAT_0079b830 = 1 (sh2pc.exe 0x00408315)"
    );
    assert!(evaluate_pause_quicksave(
        &mut scenario.can_quicksave,
        3,
        false,
        true,
    ));
}

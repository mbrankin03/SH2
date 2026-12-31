//! Unified Start-to-Credits Campaign Game Loop (`gamemain.c` / `PlayableMain` `0x0020b3c0` /
//! `connectMain` `0x0020bf80`, `SH2-112`).
//!
//! Decomposed into cohesive, zero-GPU-dependency submodules (`AGENTS.md` §1–§2):
//! - [`state`]: Typed campaign lifecycle states (`CampaignPhase`, `ConnectStep`, `ScreenFadeState`).
//! - [`stage_loader`]: Unified 58-stage asset & entity manifest resolver (`RoomLoadManifest`).
//! - [`cutscene_handoff`]: Automatic `.dds`/`.bik` trigger evaluation and zero-smear camera handoff.
//! - [`orchestrator`]: Deterministic [`CampaignOrchestrator`] driving `SimulationCore`, `EventEngine`,
//!   and `OutdoorTileStreamer` while emitting typed [`CampaignEffects`] for `sh2-app`.

pub mod adjacent_rooms;
pub mod boat_state;
pub(crate) mod connect;
pub mod cutscene_handoff;
pub mod dynamic_collision;
pub(crate) mod gameplay;
pub mod golden_path;
pub mod indoor_rooms;
pub mod io;
pub mod npc_spawns;
pub mod orchestrator;
pub mod prop_transform;
pub mod quicksave;
pub mod replay;
pub mod retail_events;
pub mod room_name;
pub mod save;
pub mod seamless_door;
pub mod soak_bot;
pub mod stage_audio;
pub mod stage_entry;
pub mod stage_hooks;
pub mod stage_loader;
pub mod stage_props;
pub mod stage_runtime;
pub mod state;

pub use adjacent_rooms::{adjacent_door_rooms, AdjacentDoorRoom};
pub use boat_state::{
    apply_boat_water_height, boat_anim_frame_range, james_boat_anim_frame_range,
    resolve_james_boat_hand_poses, sample_clip_loop_frames, CampaignBoatPhase,
    CampaignBoatRenderState, CampaignBoatTracker, BOAT_ANIM_IDLE_SPEED_PC,
    BOAT_ANIM_IDLE_SPEED_PS2, BOAT_ANM_REL_PATH, BOAT_MDL_REL_PATH, FLAG_LAKE_ARRIVED_HOTEL,
    FLAG_LAKE_BOARDED_BOAT, FLAG_LAKE_CAMERA_DONE, JAMES_BOAT_ANM_REL_PATH,
    JAMES_BOAT_LEFT_HAND_POSE, JAMES_BOAT_RIGHT_HAND_POSE, JAMES_STG_LAKE_ROWING_FRAME_OFFSET,
    LAKE_BOAT_HOTEL_PARKED_POS_MM, LAKE_BOAT_HOTEL_PARKED_YAW_RAD, LAKE_BOAT_PIER_PARKED_POS_MM,
    LAKE_BOAT_PIER_PARKED_YAW_RAD, LAKE_BOAT_ROW_START_POS_MM, LAKE_BOAT_ROW_START_YAW_RAD,
    LAKE_JAMES_HOTEL_DISEMBARK_POS_MM, LAKE_JAMES_HOTEL_DISEMBARK_YAW_RAD, STAGE_LAKE_ID,
};
pub use cutscene_handoff::{
    apply_post_cutscene_handoff, build_fmv_trigger_from_chain, end_bik_audio_track_for_demo_no,
    ending_stage_for_demo_no, evaluate_auto_stage_demo, pre_demo_fmv_for_demo_no, AutoDemoRule,
    DramaDemoTrigger, FmvTrigger, PreDemoFmvRule, AUTO_STAGE_DEMO_RULES, PRE_DEMO_FMV_RULES,
};
pub use dynamic_collision::{apply_collision_wall_commands, apply_stage_dynamic_collision};
pub use golden_path::{
    GoldenPathAction, GoldenPathAssertion, GoldenPathError, GoldenPathReport, GoldenPathRunner,
    GOLDEN_PATH_DT_60HZ,
};
pub use indoor_rooms::{clear_indoor_area_cache, resolve_indoor_room_id};
pub use io::{
    AmbientVoiceStream, CampaignEffects, CampaignTickInput, MariaConnectSync, ScriptedEnemyDespawn,
    ScriptedEnemySpawn, ScriptedPlayerDamage, StagePositionalSound,
};
pub use npc_spawns::{
    evaluate_stage_room_npcs, evaluate_stage_room_npcs_into, npc_anim_clip_for_id, CampaignNpcKind,
    CampaignNpcSpawn, NpcAnimClip, STG4_ANGELA_ANM_REL_PATH,
};
pub use orchestrator::CampaignOrchestrator;
pub use prop_transform::{build_prop_world_matrix, prop_uses_world_screen_ry_pi};
pub use quicksave::{
    can_pause_quicksave, evaluate_pause_quicksave, is_quicksave_forbidden_stage,
    QUICKSAVE_FORBIDDEN_STAGES,
};
pub use replay::{
    built_in_replay_routes, compare_dumps, decode_dump_gzip, encode_dump_gzip, find_built_in_route,
    fnv1a_64_hex, read_dump_file, verify_double_run_determinism, write_dump_file, BuiltInRouteSpec,
    CampaignReplayRecorder, CampaignReplayRunner, DeterminismCheckReport, EnemyTickSnapshot,
    ReplayCombatSetup, ReplayCompareReport, ReplayControlScheme, ReplayDumpExecution,
    ReplayEnemySpawn, ReplayEnemySpecies, ReplayError, ReplayInputFrame, ReplayOutcome,
    ReplayRecording, ReplayRunConfig, ReplayStateDump, ReplayWeaponKind, StateDivergence,
    TickStateSnapshot, WaypointGoal, WaypointOutcome, DEFAULT_REPLAY_SEED, REPLAY_FIXED_DT_SEC,
    REPLAY_FORMAT_VERSION, STATE_DUMP_SCHEMA_VERSION,
};
pub use save::{
    validate_save_data, CampaignSaveSnapshot, ClearDataProfile, SaveSlotEntry, SaveSlotKind,
    SaveSlotRepository, SaveValidationError, AUTOSAVE_FILENAME, BINARY_SAVE_MAGIC,
    CLEAR_DATA_FILENAME, LEGACY_SAVE_FORMAT_VERSION, MAX_DISPLAY_PLAY_TIME_SECS,
    MAX_RETAIL_STAGE_ID, PS2_MAX_FILES_PER_CARD, PS2_MEMORY_CARD_COUNT, QUICKSAVE_FILENAME,
    SAVE_FORMAT_VERSION,
};
pub use seamless_door::{
    build_door_portal_quad, classify_seamless_door, classify_seamless_warm_transition,
    extract_event_door_candidates, is_excluded_seamless_room, lerp_draw_env_data,
    lerp_room_fog_evaluation, lookup_verified_door_portal, DoorPortalDescriptor,
    EventDoorCandidate, SeamlessDoorCrossFadeState, SeamlessDoorEligibility, SeamlessDoorQuery,
    SeamlessFallbackReason, SeamlessWarmTransitionQuery, VerifiedDoorPortal,
    EXCLUDED_SEAMLESS_ROOM_IDS, SEAMLESS_CROSSFADE_DURATION_SECS, VERIFIED_DOOR_PORTALS,
};
pub use soak_bot::{
    CldWalkingBot, CombatSoakConfig, CombatSoakHarness, CombatSoakReport, CombatSoakSpeciesResult,
    SoakBotConfig, SoakInvariantTracker, SoakReport, SoakViolation, SoakWaypoint,
    SoakWaypointOutcome, ALL_SOAK_ENEMY_SPECIES,
};
pub use stage_audio::StageAudioCoordinator;
pub use stage_entry::{
    collect_stage_key_items, resolve_canonical_stage_entry_pose, stage_events_and_ev_pos,
};
pub use stage_hooks::{eval_room_init_hook, eval_stage_init_hook, wish_room_init_door_override};
pub use stage_loader::{
    resolve_outdoor_area_block, resolve_outdoor_room_id, resolve_room_id_for_stage_pos,
    resolve_stage_manifest, room_area_dir, room_id_matches_outdoor_block, CampaignEnemySpawn,
    CampaignPickupSpawn, RoomLoadManifest,
};
pub use stage_props::{
    evaluate_stage_model_props, evaluate_stage_model_props_for_room_into,
    evaluate_stage_model_props_into, model_list_entry_visible, stage_model_list,
    stage_prop_mdl_rel_path, CampaignStagePropSpawn,
};
pub use stage_runtime::{evaluate_room_fake_spot, tick_stage_runtime};
pub use state::{
    CampaignPhase, ConnectStep, FadeColor, FadeDirection, FmvExitState, OverlayMenuKind,
    RoomLoadTarget, ScreenFadeState, MAIN_SCENARIO_START_STAGE, PS2_DEFAULT_FADE_SPEED,
    SAVE_EXIT_FADE_OUT_BLACK_DURATION_SECS, SAVE_FADE_IN_RED_DURATION_SECS,
    SAVE_FADE_OUT_RED_DURATION_SECS, SAVE_FADE_RED_RGB, SAVE_RETURN_FADE_IN_BLACK_DURATION_SECS,
    SD_VOICE_STOP, SE_GAME_OVER, SH2EE_DELAYED_FADE_IN_START, WISH_SCENARIO_START_STAGE,
};

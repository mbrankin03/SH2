//! sh2-debug: Developer tools, free-cam noclip, room warper, hitbox visualizer, 3D Model Viewer, and FMV Cutscene Player.

pub mod bug_reporter;
pub mod camera;
pub mod dev_assists;
pub mod dev_console;
pub mod fmv_viewer;
pub mod grapple_viewer;
pub mod model_viewer;
pub mod photo_mode;
pub mod playtest_overlay;
pub mod qa_launcher;
pub mod qa_tour;
pub mod repro_queue;
pub mod retail_bridge;
pub mod rosetta_tuner;
pub mod subclips;
pub mod visualizer;

pub use bug_reporter::{
    build_sanitized_payload, cached_crash_telemetry, encode_multipart_form,
    mark_pending_crash_upload, recent_log_lines, record_log_line, resolve_endpoint_url,
    resolve_ingest_token, resolve_public_key, resolve_reports_root,
    resolve_reports_root_cross_platform, sanitize_logs, sanitize_telemetry, sanitize_text,
    spawn_async_report_upload, spawn_pending_crash_sweep, try_cached_crash_telemetry,
    try_recent_log_lines, update_cached_crash_telemetry, validate_endpoint_url,
    write_bug_report_bundle, write_crash_report_bundle, BugReportCategory, BugReportError,
    BugReportKind, BugReportTelemetry, BugReporterModalState, EncryptedBundlePayload,
    LogRingBuffer, ReportUploadConfig, SavedBugReport, UploadError, UploadOutcome, UtcTimestamp,
    BUG_REPORT_MAX_NOTE_LEN, BUG_REPORT_TOAST_DURATION_SECS, DEFAULT_REPORTS_DIR,
    DEFAULT_REPORT_ENDPOINT_URL, LOG_RING_BUFFER_CAPACITY, PENDING_UPLOAD_MARKER,
    REPORT_TOKEN_FILENAME, SH2_REPORTS_DIR_ENV, SH2_REPORT_ENDPOINT_ENV, SH2_REPORT_PUBKEY_ENV,
    SH2_REPORT_TOKEN_ENV,
};

pub use dev_assists::{
    compute_cutscene_end_frame, compute_cutscene_seek_frame, scale_frame_dt_secs,
    DevPlaytestAssists, DEV_ASSIST_SPEED_LEVELS, DEV_CUTSCENE_END_LEAD_SECS,
    DEV_CUTSCENE_NATIVE_FPS, DEV_FAST_FORWARD_MULTIPLIER, DEV_MAX_SCALED_FRAME_DT_SECS,
};
pub use dev_console::{
    find_checkpoint, generate_checkpoint_save_pack, parse_dev_command, CheckpointPreset,
    DevCheatsState, DevCommand, DevConsoleState, DevConsoleTab, COMMAND_HELP,
    DEV_SPEED_MULTIPLIERS, HOTKEY_HELP, PLAYTEST_CHECKPOINTS,
};
pub use fmv_viewer::{
    FmvAspectMode, FmvCatalogEntry, FmvCategory, FmvVideoSource, FmvViewerState, FMV_CATALOG,
};
pub use grapple_viewer::{GrapplePairEntry, GrappleViewerState, JamesAnmSource, GRAPPLE_CATALOG};
pub use model_viewer::{
    ModelCategory, ModelViewerEntry, ModelViewerState, OrbitCamera, StageLightingRig,
    TextureSourceMode, ViewerRenderMode, BESTIARY_CATALOG,
};
pub use photo_mode::{
    compute_aspect_rect, compute_director_voice_sync, compute_director_voice_sync_with_seek,
    compute_safe_frame_rects, focal_mm_from_fov_y, fov_y_from_focal_mm, DirectorAction,
    DirectorActorSummary, DirectorCameraReadout, DirectorInspectorState, DirectorVoiceSync,
    PhotoAtmosphereOverrides, PhotoCamera, PhotoCameraMode, PhotoModeState, PhotoModeTab,
    RoomBoundsAabb, SafeFrameGuide, SafeFrameRect, PHOTO_DEFAULT_ORBIT_DIST_MM,
    PHOTO_DEFAULT_SPEED_MM_PER_SEC, PHOTO_FOCAL_MAX_MM, PHOTO_FOCAL_MIN_MM,
    PHOTO_FOG_COLOR_PRESETS, PHOTO_FOG_DENSITY_MAX, PHOTO_FOG_DENSITY_MIN, PHOTO_ORBIT_MAX_DIST_MM,
    PHOTO_ORBIT_MIN_DIST_MM, PHOTO_PITCH_MAX_RAD, PHOTO_ROLL_MAX_DEG, PHOTO_SENSOR_HEIGHT_MM,
    PHOTO_TOAST_DURATION_SECS,
};
pub use playtest_overlay::{
    PlaytestCameraMode, PlaytestFramePhasesMs, PlaytestLineTone, PlaytestOverlayLine,
    PlaytestOverlaySnapshot, PlaytestOverlayState, PlaytestPlayerLifeState,
    PLAYTEST_MAX_DISPLAYED_SE_IDS, PLAYTEST_MAX_DISPLAYED_TILES,
};
pub use qa_launcher::{
    discover_repro_session_folders, QaBadgeTone, QaLauncherAction, QaLauncherContext,
    QaLauncherRow, QaLauncherSection, QaLauncherState, QaSweepKind, QaSweepStatus,
    ReproActiveSummary, ReproSessionFolder, ALL_QA_LAUNCHER_SECTIONS, ALL_QA_SWEEPS,
};
pub use qa_tour::{
    ParseQaTourPlaylistError, QaTourPlaylistKind, QaTourSession, QaTourStop, ALL_QA_TOUR_PLAYLISTS,
    STOPS_BLUECREEK, STOPS_BOSSES, STOPS_CAMPAIGN, STOPS_CUTAWAYS, STOPS_CUTSCENES, STOPS_HOSPITAL,
    STOPS_HOTEL, STOPS_LABYRINTH, STOPS_PRISON, STOPS_TOWN, STOPS_WOODSIDE,
};
pub use repro_queue::{
    parse_repro_camera_mode, ReproEntry, ReproQueue, ReproQueueError, REPRO_TELEMETRY_FILENAME,
};
pub use retail_bridge::{
    build_config_for_mirror_mode, compare_frame, compute_mirror_deltas, format_mirror_hud_lines,
    load_golden_trace_jsonl, parse_golden_trace_jsonl, retail_input_to_gamepad_snapshot,
    run_headless_trace_diff, strict_vanilla_parity_config, validate_vanilla_parity_config,
    FrameDivergence, GoldenTraceFile, GoldenTraceHeader, MirrorCameraSource,
    MirrorConnectionStatus, MirrorDeltaMetrics, MirrorVisualMode, MirroredActor, MirroredAudio,
    MirroredCamera, MirroredEffect2Instance, MirroredFog, MirroredInput, MirroredSe2dChannel,
    MirroredSe3dChannel, MirroredSnapshot, PortEnemyState, PortFrameState, RetailMirrorPacket,
    RetailMirrorReceiver, RetailParityBundleData, TraceDiffError, TraceDiffReport,
    TraceDiffTolerances, TraceEnvironmentInfo, TraceSubsystem, DEFAULT_RETAIL_MIRROR_PORT,
    RETAIL_MIRROR_SCHEMA_VERSION,
};
pub use rosetta_tuner::{
    parse_rosetta_command, RosettaAmbiFogTuner, RosettaCommand, RosettaFogTuner, RosettaGammaTuner,
    RosettaNoiseTuner, RosettaSliderEntry, RosettaSpotLightTuner, RosettaTunerState,
};
pub use subclips::{sub_clips_for_anm, ViewerSubClip};
pub use visualizer::{
    build_chara_collision_debug_lines, build_collision_debug_lines,
    build_collision_debug_lines_iter, build_debug_segment_lines, build_hitbox_cylinder_debug_lines,
    build_poly_fan_debug_lines, build_poly_sphere_debug_lines,
    build_scissor_hit_polygon_debug_lines, build_skeleton_debug_lines, build_wireframe_lines,
    cl_dbg_material_color, DebugLineVertex, ScissorHitPolygon,
};

#[derive(Debug, Default)]
pub struct DebugState {
    pub noclip: bool,
    pub wireframe_collision: bool,
    pub show_hitboxes: bool,
    pub show_fog_params: bool,
}

//! Live Retail Shadow Mirror receiver, `VanillaParity` profile isolation, delta metrics,
//! and headless Golden Trace Differ (`SH2-401`, `SH2-403`).

pub mod diff;
pub mod packet;
pub mod profile;
pub mod receiver;

pub use diff::{
    compare_frame, load_golden_trace_jsonl, parse_golden_trace_jsonl,
    retail_input_to_gamepad_snapshot, run_headless_trace_diff, strict_vanilla_parity_config,
    validate_vanilla_parity_config, FrameDivergence, GoldenTraceFile, GoldenTraceHeader,
    PortEnemyState, PortFrameState, TraceDiffError, TraceDiffReport, TraceDiffTolerances,
    TraceEnvironmentInfo, TraceSubsystem,
};
pub use packet::{
    MirroredActor, MirroredAudio, MirroredCamera, MirroredEffect2Instance, MirroredFog,
    MirroredInput, MirroredSe2dChannel, MirroredSe3dChannel, MirroredSnapshot, RetailMirrorPacket,
    DEFAULT_RETAIL_MIRROR_PORT, RETAIL_MIRROR_SCHEMA_VERSION,
};
pub use profile::{build_config_for_mirror_mode, MirrorCameraSource, MirrorVisualMode};
pub use receiver::{
    compute_mirror_deltas, format_mirror_hud_lines, MirrorConnectionStatus, MirrorDeltaMetrics,
    RetailMirrorReceiver, RetailParityBundleData,
};

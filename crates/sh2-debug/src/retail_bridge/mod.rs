//! Live Retail Shadow Mirror receiver, `VanillaParity` profile isolation, and delta metrics
//! (`SH2-401`, Phase 2 of `docs/10_RETAIL_PARITY_BRIDGE_AND_DEBUG_SPEC.md`).

pub mod packet;
pub mod profile;
pub mod receiver;

pub use packet::{
    MirroredActor, MirroredAudio, MirroredCamera, MirroredFog, MirroredSe2dChannel,
    MirroredSe3dChannel, MirroredSnapshot, RetailMirrorPacket, DEFAULT_RETAIL_MIRROR_PORT,
    RETAIL_MIRROR_SCHEMA_VERSION,
};
pub use profile::{build_config_for_mirror_mode, MirrorCameraSource, MirrorVisualMode};
pub use receiver::{
    compute_mirror_deltas, format_mirror_hud_lines, MirrorConnectionStatus, MirrorDeltaMetrics,
    RetailMirrorReceiver, RetailParityBundleData,
};

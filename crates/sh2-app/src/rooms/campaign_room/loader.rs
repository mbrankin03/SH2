//! Fog uniform construction for the unified Campaign Game Loop (`SH2-112`, `SH2-219`).
//!
//! Room/stage asset preparation and GPU upload now run asynchronously via
//! [`crate::async_loader::room`].

use sh2_core::campaign::RoomLoadManifest;
use sh2_renderer::fog::FogUniforms;

/// Evaluates retail PS2/PC fog uniforms for a campaign [`RoomLoadManifest`].
pub(crate) fn fog_for_campaign_manifest(
    manifest: &RoomLoadManifest,
    fog_quality: sh2_core::config::FogQuality,
    volumetric_light: bool,
    enable_sh2ee_world_fixes: bool,
) -> FogUniforms {
    let ps2_room_id = sh2_core::fog::room_id_from_stage_code(&manifest.room_id);
    let eval = sh2_core::fog::evaluate_stage_fog_with_fixes(
        &manifest.room_id,
        &sh2_core::fog::RoomFogContext {
            room_id: ps2_room_id,
            ..Default::default()
        },
        enable_sh2ee_world_fixes,
    );
    FogUniforms::from_room_evaluation(&eval, fog_quality, volumetric_light)
}

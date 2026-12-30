//! `.map` tier resolution and room fog setup helpers split out of `assets.rs`.

use std::path::PathBuf;

#[cfg(feature = "dev-tools")]
use crate::synthetic_geometry::{
    create_fallback_room_geometry, create_model_viewer_pedestal_geometry,
    create_surface_sfx_test_room_geometry, create_synthetic_fog_runway_geometry,
};
use sh2_assets::formats::map::MapFile;
use sh2_assets::formats::TextureLoader;
use sh2_core::config::WorldTextureQuality;
use sh2_ui::menu::TestRoomKind;

#[cfg(not(feature = "dev-tools"))]
fn empty_fallback_map(name: &str) -> MapFile {
    MapFile {
        name: name.to_string(),
        materials: Vec::new(),
        textures: std::collections::HashMap::new(),
        batches: Vec::new(),
    }
}

/// Loads a single `.map` tier (`OriginalPs2`, `Sh2eeHd`, or `Ai4kMaster`) from the resolved game
/// roots with graceful fallback if the preferred tier file is unavailable (`SH2-181`).
#[allow(dead_code)]
pub(crate) fn load_map_for_quality_from_roots(
    rel_map_path: &str,
    map_name: &str,
    quality: WorldTextureQuality,
) -> Option<MapFile> {
    load_map_for_quality_from_roots_with_fixes(rel_map_path, map_name, quality, false)
}

/// Loads a single `.map` tier honoring both `quality` and `enable_sh2ee_world_fixes` (`SH2-181`,
/// `SH2-270`). When `quality == OriginalPs2` and `enable_sh2ee_world_fixes == true`, merges
/// native-resolution `sh2e/` texture parity fixes without pulling in HD upscales.
pub(crate) fn load_map_for_quality_from_roots_with_fixes(
    rel_map_path: &str,
    map_name: &str,
    quality: WorldTextureQuality,
    enable_sh2ee_world_fixes: bool,
) -> Option<MapFile> {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let base_roots = [
        resolver.game_root.to_string_lossy().to_string(),
        "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2".to_string(),
    ];
    let prefer_sh2ee = quality != WorldTextureQuality::OriginalPs2;
    let apply_4k = quality.uses_4k_albedo();
    for base in &base_roots {
        let loader = TextureLoader::new(
            PathBuf::from(base).join("data"),
            Some(PathBuf::from(base).join("sh2e")),
        );
        let loaded = loader
            .load_map_for_enhancement_with_fixes(
                rel_map_path,
                map_name,
                prefer_sh2ee,
                apply_4k,
                enable_sh2ee_world_fixes,
            )
            .or_else(|err| match quality {
                WorldTextureQuality::Sh2eeHd => {
                    loader.load_map_with_hd_overrides(rel_map_path, map_name)
                }
                WorldTextureQuality::OriginalPs2 => loader.load_sh2e_map(rel_map_path, map_name),
                WorldTextureQuality::Ai4kMaster | WorldTextureQuality::Ai4kNeuralPbr => Err(err),
            });
        if let Ok(map) = loaded {
            return Some(map);
        }
    }
    None
}

/// Builds [`sh2_renderer::fog::FogUniforms`] strictly from `sh2_core::fog::evaluate_room_fog`
/// (`SetupDrawEnvData` `0x00251370` / `sh2pc.exe` `sh2pc_00470000.c:9133-9196`) in default
/// `ClassicPs2` mode so no uncited hardcoded fog constants exist in `assets.rs` (`SH2-153`).
fn fog_uniforms_for_room_id(room_id: u32) -> sh2_renderer::fog::FogUniforms {
    let eval = sh2_core::fog::evaluate_room_fog(&sh2_core::fog::RoomFogContext {
        room_id,
        ..Default::default()
    });
    sh2_renderer::fog::FogUniforms::from_room_evaluation(
        &eval,
        sh2_core::config::FogQuality::ClassicPs2,
        false,
    )
}

/// Loads ONLY the active `quality` tier `.map` geometry/textures plus spawn pose and fog uniforms
/// for `room` honoring `enable_sh2ee_world_fixes` (`SH2-181`, `SH2-270`).
pub(crate) fn find_map_file_for_room_for_quality_with_fixes(
    room: TestRoomKind,
    quality: WorldTextureQuality,
    enable_sh2ee_world_fixes: bool,
) -> (MapFile, glam::Vec3, f32, sh2_renderer::fog::FogUniforms) {
    match room {
        TestRoomKind::ObservationDeck | TestRoomKind::AudioDebugRoom => {
            let fog = fog_uniforms_for_room_id(sh2_core::fog::R_OBSV_DECK_ID);
            if let Some(map) = load_map_for_quality_from_roots_with_fixes(
                "bg/ob/ob01.map",
                "ob01",
                quality,
                enable_sh2ee_world_fixes,
            ) {
                tracing::info!(
                    "Loaded authentic Observation Deck level geometry (ob01.map, tier={:?})",
                    quality
                );
                // Authentic parking lot overlook coordinates: X: 0.0, Y: -100.0, Z: -5000.0
                return (map, glam::Vec3::new(0.0, -100.0, -5000.0), 0.0, fog);
            }
            tracing::warn!("Failed to load ob01.map; using synthetic fog runway fallback");
            #[cfg(feature = "dev-tools")]
            let fallback = create_synthetic_fog_runway_geometry();
            #[cfg(not(feature = "dev-tools"))]
            let fallback = empty_fallback_map("ob01_fallback");
            (fallback, glam::Vec3::new(0.0, -100.0, 0.0), 0.0, fog)
        }
        TestRoomKind::RestroomStart => {
            let fog = fog_uniforms_for_room_id(sh2_core::fog::R_RESTROOM_START_ID);
            if let Some(map) = load_map_for_quality_from_roots_with_fixes(
                "bg/er/er01.map",
                "er01",
                quality,
                enable_sh2ee_world_fixes,
            ) {
                tracing::info!(
                    "Loaded authentic Opening Restroom level geometry (er01.map, tier={:?})",
                    quality
                );
                // Authentic PS2 stage 2 (er01) post-prologue mirror spawn coordinates:
                // James stands at the sink: X: -19606.6, Y: 0.0 (floor), Z: 20429.55, Facing: -PI/2 (-1.5707964 rad, West towards mirror)
                return (
                    map,
                    glam::Vec3::new(-19606.6, 0.0, 20429.55),
                    -std::f32::consts::FRAC_PI_2,
                    fog,
                );
            }
            tracing::warn!("Failed to load er01.map; using fallback room geometry");
            #[cfg(feature = "dev-tools")]
            let fallback = create_fallback_room_geometry();
            #[cfg(not(feature = "dev-tools"))]
            let fallback = empty_fallback_map("er01_fallback");
            (
                fallback,
                glam::Vec3::new(0.0, -800.0, 2000.0),
                std::f32::consts::PI,
                fog,
            )
        }
        TestRoomKind::HotelBoilerRoom => {
            // `RR_DrawEnvData` (`room_no = 21`, `SLUS_202.28` `0x00369520`): Nighttime `SetupDrawEnvData` defaults.
            let fog = fog_uniforms_for_room_id(0);
            if let Some(map) = load_map_for_quality_from_roots_with_fixes(
                "bg/rr/rr21.map",
                "rr21",
                quality,
                enable_sh2ee_world_fixes,
            ) {
                tracing::info!(
                    "Loaded authentic Lakeview Hotel Boiler Room level geometry (rr21.map, tier={:?})",
                    quality
                );
                // Authentic rr21 hotel boiler room entrance coordinates (open doorway corridor, outside boiler collision hulls):
                // Floor Y = 0.0, X = -100850.0, Z = -59400.0, facing North-East into the room (yaw = 2.0 rad)
                return (map, glam::Vec3::new(-100850.0, 0.0, -59400.0), 2.0, fog);
            }
            tracing::warn!("Failed to load rr21.map; using fallback room geometry");
            #[cfg(feature = "dev-tools")]
            let fallback = create_fallback_room_geometry();
            #[cfg(not(feature = "dev-tools"))]
            let fallback = empty_fallback_map("rr21_fallback");
            (
                fallback,
                glam::Vec3::new(0.0, -800.0, 2000.0),
                std::f32::consts::PI,
                fog,
            )
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::SyntheticFogRunway => {
            tracing::info!("Generated Synthetic Fog Runway with calibrated distance markers.");
            let fog = fog_uniforms_for_room_id(sh2_core::fog::R_FOREST_CEMETERY_ID);
            (
                create_synthetic_fog_runway_geometry(),
                glam::Vec3::new(0.0, -100.0, 0.0),
                0.0,
                fog,
            )
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::FallbackSandbox => {
            tracing::info!("Generated built-in Fallback Sandbox room.");
            let fog = fog_uniforms_for_room_id(0);
            (
                create_fallback_room_geometry(),
                glam::Vec3::new(0.0, -800.0, 2000.0),
                std::f32::consts::PI,
                fog,
            )
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::ModelAndTextureViewer
        | TestRoomKind::FmvCutsceneViewer
        | TestRoomKind::LoadingScreenTest
        | TestRoomKind::GrappleAnimationRoom
        | TestRoomKind::InventoryAndItemsRoom
        | TestRoomKind::PuzzleAndCutawayRoom
        | TestRoomKind::StoryStagesAndEndingsRoom => {
            // Non-fogged inspection sandbox (`density = 0.0`, matching `R_RESTROOM_START_ID`).
            let fog = fog_uniforms_for_room_id(sh2_core::fog::R_RESTROOM_START_ID);
            (
                create_model_viewer_pedestal_geometry(),
                glam::Vec3::new(0.0, 0.0, 0.0),
                0.0,
                fog,
            )
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::CombatArena | TestRoomKind::HorrorTriggersRoom => {
            tracing::info!(
                "Generated Combat / Horror Testing Arena Stage ({:?}).",
                room
            );
            let fog = fog_uniforms_for_room_id(sh2_core::fog::R_RESTROOM_START_ID);
            (
                create_fallback_room_geometry(),
                // Spawn James at Z = -1500.0, facing North (0.0 rad) directly looking toward the enemies (Z = 1200..2000)
                glam::Vec3::new(0.0, 0.0, -1500.0),
                0.0,
                fog,
            )
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::SurfaceSfxTestRoom => {
            tracing::info!(
                "Generated 8-Material Surface Footstep & 3D SFX Attenuation Test Room (SH2-61)."
            );
            let fog = fog_uniforms_for_room_id(sh2_core::fog::R_RESTROOM_START_ID);
            (
                create_surface_sfx_test_room_geometry(),
                // Spawn James on Pad 0 (Concrete, X = -4300, Z = -3200) facing East (+X) across the 8 material pads
                glam::Vec3::new(-4300.0, 0.0, -3200.0),
                std::f32::consts::FRAC_PI_2,
                fog,
            )
        }
        #[cfg(not(feature = "dev-tools"))]
        _ => {
            let fog = fog_uniforms_for_room_id(sh2_core::fog::R_RESTROOM_START_ID);
            (empty_fallback_map("empty"), glam::Vec3::ZERO, 0.0, fog)
        }
    }
}

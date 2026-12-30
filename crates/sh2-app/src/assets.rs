//! Level, collision, camera, character model, texture, and animation asset loading helpers.

mod character;
mod character_bytes;
mod character_kg1;
mod character_loaders;
mod character_textures;
mod cutscene;
mod enemies;
mod indoor_companions;
mod map_loading;
mod map_prep;

pub(crate) use character::{
    load_character_asset, load_character_asset_with_anm_offset, prepare_character_asset_cpu,
    prepare_character_asset_cpu_with_anm_offset, prepare_character_texture_reload_cpu,
    CharacterAsset, CharacterTextureSource, PreparedCharacterAsset,
};
pub(crate) use character_loaders::load_anm_file;
#[cfg(feature = "dev-tools")]
pub(crate) use character_loaders::load_viewer_entry_asset;
#[cfg(test)]
pub(crate) use character_textures::prepare_character_textures_cpu;
pub(crate) use character_textures::PreparedCharacterTextureSlot;
pub(crate) use cutscene::{
    load_cutscene_voice_wav_for_source, open_drama_demo_session, ActiveDramaDemoSession,
};
pub(crate) use enemies::{EnemyAssetCache, EnemyAssetSlot};
pub(crate) use indoor_companions::{
    load_indoor_companion_maps_for_quality_with_fixes, load_indoor_companion_maps_with_loader,
};
#[allow(unused_imports)]
pub(crate) use map_loading::load_map_for_quality_from_roots;
pub(crate) use map_loading::{
    find_map_file_for_room_for_quality_with_fixes, load_map_for_quality_from_roots_with_fixes,
};
#[allow(unused_imports)]
pub(crate) use map_prep::PreparedMapTexEntry;
pub(crate) use map_prep::{MapTierAssets, PreparedMapAssets};

#[cfg(feature = "dev-tools")]
use crate::synthetic_geometry::create_surface_sfx_test_room_cld;
use sh2_ui::menu::TestRoomKind;

/// Locate and load authentic `.cld` collision file for the given test room, falling back to procedural bounds.
pub(crate) fn find_cld_file_for_room(room: TestRoomKind) -> sh2_core::collision::CollisionWorld {
    let resolver = sh2_assets::AssetPathResolver::resolve();

    let cld_relative = match room {
        TestRoomKind::ObservationDeck | TestRoomKind::AudioDebugRoom => Some("bg/ob/ob01.cld"),
        TestRoomKind::RestroomStart => Some("bg/er/er01.cld"),
        TestRoomKind::HotelBoilerRoom => Some("bg/rr/rr21.cld"),
        _ => None,
    };

    if let Some(rel) = cld_relative {
        if let Some(p) = resolver.resolve_file(rel) {
            if let Ok(data) = std::fs::read(&p) {
                if let Ok(cld) = sh2_assets::formats::cld::parse_cld(&data) {
                    tracing::info!(
                        "Loaded authentic .cld collision file ({}) with {} floors and {} walls",
                        p.display(),
                        cld.floors.len(),
                        cld.walls.len()
                    );
                    return sh2_core::collision::CollisionWorld::from_cld(&cld);
                }
            }
        }
    }

    #[cfg(feature = "dev-tools")]
    if room == TestRoomKind::SurfaceSfxTestRoom {
        let cld = create_surface_sfx_test_room_cld();
        tracing::info!(
            "Created 8-material SurfaceSfxTestRoom collision geometry ({} floor triangles, {} walls)",
            cld.floors.len(),
            cld.walls.len()
        );
        return sh2_core::collision::CollisionWorld::from_cld(&cld);
    }

    if room == TestRoomKind::CombatArena || room == TestRoomKind::HorrorTriggersRoom {
        tracing::info!(
            "Using open unobstructed arena collision bounds for {:?}",
            room
        );
        // Wide 12000x16000 room with 3500 height and NO center pillar (pw=0, pl=0)
        // so the camera raycast is never blocked or clamped near the center.
        return sh2_core::collision::CollisionWorld::create_synthetic_room(
            12000.0, 16000.0, 3500.0, 0.0, 0.0,
        );
    }

    tracing::warn!(
        "Using synthetic fallback room collision bounds for {:?}",
        room
    );
    sh2_core::collision::CollisionWorld::create_synthetic_room(
        8000.0, 12000.0, 3000.0, 600.0, 600.0,
    )
}

/// Returns the retail room camera identifier (`<room>`) for a `TestRoomKind`, if backed by an authentic stage (`SH2-50`).
pub(crate) const fn room_cam_id_for_test_room(room: TestRoomKind) -> Option<&'static str> {
    match room {
        TestRoomKind::ObservationDeck | TestRoomKind::AudioDebugRoom => Some("ob01"),
        TestRoomKind::RestroomStart => Some("er01"),
        TestRoomKind::HotelBoilerRoom => Some("rr21"),
        _ => None,
    }
}

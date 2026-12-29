//! CPU/GPU byte-footprint estimators for skeletal character, prop, pickup, and enemy assets
//! backing the byte-budgeted warm LRU cache (`SH2-456`).

use sh2_assets::formats::mdls::ModelFile;
use sh2_renderer::SkeletalVertex;

use super::character_textures::PreparedCharacterTextureSlot;

/// Estimates CPU/GPU byte footprint of a parsed model's vertex and strip index buffers (`SH2-456`).
pub(crate) fn estimate_character_geometry_bytes(model: &ModelFile) -> usize {
    let vert_bytes = model
        .vertices
        .positions
        .len()
        .saturating_mul(std::mem::size_of::<SkeletalVertex>());
    let idx_bytes: usize = model
        .primitives
        .iter()
        .map(|p| p.length.saturating_mul(std::mem::size_of::<u32>()))
        .sum();
    vert_bytes.saturating_add(idx_bytes)
}

/// Estimates GPU VRAM bytes occupied by prepared character texture slots (`SH2-456`).
pub(crate) fn estimate_prepared_texture_slots_bytes(
    slots: &[PreparedCharacterTextureSlot],
) -> usize {
    slots
        .iter()
        .map(|slot| match slot {
            PreparedCharacterTextureSlot::Default => 0,
            PreparedCharacterTextureSlot::Raw2d { rgba, .. } => rgba.len(),
            PreparedCharacterTextureSlot::MipmappedPbr {
                diffuse, normal, ..
            } => diffuse
                .estimated_bytes()
                .saturating_add(normal.as_ref().map_or(0, |n| n.estimated_bytes())),
        })
        .sum()
}

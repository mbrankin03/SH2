//! Character `.kg1` stencil/drop-shadow model loading (`sh2shd_shadow_model.c`, `SH2-268`, `SH2-438`).

use std::path::Path;

use sh2_assets::formats::kg::{companion_shadow_kg1_path, parse_kg1, KgFile};

/// Loads a character's `.kg1` stencil/drop-shadow model from disk (`sh2shd_shadow_model.c`,
/// `SH2-268`, `SH2-438`).
///
/// Tries the direct `<stem>.kg1` sibling first (with `sh2e/` -> `data/` fallback), and when that
/// file is missing or a 0-byte retail placeholder (e.g. `hhl_jms.kg1`, `hll_jms.kg1`,
/// `lll_jms.kg1`, `lll_mar.kg1`), falls back to [`companion_shadow_kg1_path`] matching
/// `SLUS_202.28` `CharaDataLoadStage` (`0x00235fe0`) and `CharaDataLoadRoom` (`0x00236170`).
/// Intentionally shadowless 0-byte assets (`boat.kg1`, `bos.kg1`, `tyu.kg1`, `item/*.kg1`) and
/// mirror reflection models (`r*.mdl`) return `None`.
pub(crate) fn load_character_kg1(base: &Path, mdl_rel: &str) -> Option<KgFile> {
    let read_non_empty_kg1 = |rel: &str| -> Option<KgFile> {
        let bytes = std::fs::read(base.join(rel)).ok().or_else(|| {
            let stripped = rel.strip_prefix("sh2e/")?;
            std::fs::read(base.join("data").join(stripped)).ok()
        })?;
        parse_kg1(&bytes).ok().filter(|k| !k.parts.is_empty())
    };

    if let Some(kg_rel) = mdl_rel.strip_suffix(".mdl").map(|s| format!("{s}.kg1")) {
        if let Some(kg) = read_non_empty_kg1(&kg_rel) {
            return Some(kg);
        }
    }

    let companion_rel = companion_shadow_kg1_path(mdl_rel)?;
    let mut kg = read_non_empty_kg1(companion_rel)?;
    // Playable/companion 36-bone Maria rigs (`lll_mar.mdl` `0x105` and `lxx_mar.mdl` `0x10e`)
    // share 73-bone NPC Maria's `hhh_mar.kg1` (`0x106`, bone IDs `0..=41`); remap every part's
    // bone ID through `sh2shd_make_reftag_pool_char_p_maria` (`SLUS_202.28` `0x0018c420`,
    // `sh2shd/sh2shd_char_jms.c:257-325`) so max bone ID `41 -> 32 < 36`.
    let file_name = mdl_rel.rsplit(['/', '\\']).next().unwrap_or(mdl_rel);
    if file_name.eq_ignore_ascii_case("lll_mar.mdl")
        || file_name.eq_ignore_ascii_case("lxx_mar.mdl")
    {
        for part in &mut kg.parts {
            part.bone_or_object_id =
                sh2_renderer::shadow::sh2shd_remap_p_maria_bone_id(part.bone_or_object_id);
        }
    }
    Some(kg)
}

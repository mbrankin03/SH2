//! Indoor `2x2` companion `.map` loader (`SLUS_202.28` `loadBgAll_ExecLoadRequestIndoor2x2`
//! `0x002714b0`, `LoadBg/loadbg_all.c:344-385`).
//!
//! Some multi-level indoor rooms split their geometry across consecutive `.map` files in the
//! same `2x2` block (`base..=base+3`), where companion `.map` files exist without their own
//! `.cld` file and with `sub_count == 1` (geometry-only, sharing the primary room's embedded
//! texture table) — e.g. Lakeview Hotel Final Boss `ru73.map` (`sub_count == 2`) + `ru74.map`
//! (`sub_count == 1`, no `ru74.cld`) and Toluca Prison `ps66.map` + `ps67.map`.

use sh2_assets::formats::map::MapFile;
use sh2_core::config::WorldTextureQuality;

use super::load_map_for_quality_from_roots_with_fixes;

/// Parses an indoor room stem such as `"ru73"` into `("ru", 73, 2)`.
fn parse_room_prefix_and_id(room_id: &str) -> Option<(&str, u16, usize)> {
    let trimmed = room_id
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(room_id)
        .strip_suffix(".map")
        .or_else(|| room_id.strip_suffix(".MAP"))
        .unwrap_or(room_id);
    let digits_start = trimmed.rfind(|c: char| !c.is_ascii_digit())? + 1;
    if digits_start == 0 || digits_start >= trimmed.len() {
        return None;
    }
    let prefix = &trimmed[..digits_start];
    let digits = &trimmed[digits_start..];
    let num = digits.parse::<u16>().ok()?;
    Some((prefix, num, digits.len()))
}

/// Returns `true` if `prefix` belongs to an outdoor multi-tile streaming area (`ca`, `cb`, `cc`, `cd`, `qt`).
fn is_outdoor_prefix(prefix: &str) -> bool {
    matches!(
        prefix.to_ascii_lowercase().as_str(),
        "ca" | "cb" | "cc" | "cd" | "qt"
    )
}

/// Discovers and loads companion indoor `.map` files in the `2x2` indoor block (`base+1..=base+3`)
/// for `primary_room_id` where `<area><id>.map` exists without its own `.cld` file
/// (`loadBgAll_ExecLoadRequestIndoor2x2` `0x002714b0`).
///
/// Must be called **before** `primary_map.textures` is drained by `PreparedMapAssets::prepare_cpu`
/// so geometry-only companions (`sub_count == 1`, `textures.is_empty()`) inherit their referenced
/// textures from `primary_map.textures`.
#[allow(dead_code)]
pub(crate) fn load_indoor_companion_maps_for_quality(
    primary_map: &MapFile,
    primary_map_rel_path: &str,
    primary_room_id: &str,
    quality: WorldTextureQuality,
) -> Vec<MapFile> {
    load_indoor_companion_maps_for_quality_with_fixes(
        primary_map,
        primary_map_rel_path,
        primary_room_id,
        quality,
        false,
    )
}

/// Discovers and loads companion indoor `.map` files in the `2x2` indoor block (`base+1..=base+3`)
/// honoring both `quality` and `enable_sh2ee_world_fixes` (`SH2-270`).
pub(crate) fn load_indoor_companion_maps_for_quality_with_fixes(
    primary_map: &MapFile,
    primary_map_rel_path: &str,
    primary_room_id: &str,
    quality: WorldTextureQuality,
    enable_sh2ee_world_fixes: bool,
) -> Vec<MapFile> {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let loader = sh2_assets::formats::texture::TextureLoader::new(
        &resolver.data_dir,
        resolver.sh2e_dir.as_deref(),
    );
    load_indoor_companion_maps_with_loader(
        &resolver,
        &loader,
        primary_map,
        primary_map_rel_path,
        primary_room_id,
        quality,
        enable_sh2ee_world_fixes,
    )
}

/// Reuses caller-owned `resolver` and `loader` to discover and load companion indoor `.map` files
/// in the `2x2` indoor block (`base+1..=base+3`) without constructing a fresh `AssetPathResolver`
/// or `TextureLoader` per companion (`SH2-456`).
pub(crate) fn load_indoor_companion_maps_with_loader(
    resolver: &sh2_assets::AssetPathResolver,
    loader: &sh2_assets::formats::texture::TextureLoader,
    primary_map: &MapFile,
    primary_map_rel_path: &str,
    primary_room_id: &str,
    quality: WorldTextureQuality,
    enable_sh2ee_world_fixes: bool,
) -> Vec<MapFile> {
    let Some((prefix, base_num, digit_width)) = parse_room_prefix_and_id(primary_room_id) else {
        return Vec::new();
    };
    if is_outdoor_prefix(prefix) {
        return Vec::new();
    }

    let norm_primary = primary_map_rel_path.replace('\\', "/");
    let parent_dir = norm_primary
        .rsplit_once('/')
        .map(|(dir, _)| dir)
        .unwrap_or("");
    let prefix_lower = prefix.to_ascii_lowercase();
    let prefer_sh2ee = quality != WorldTextureQuality::OriginalPs2;
    let apply_4k = quality.uses_4k_albedo();

    let mut companions = Vec::new();
    for offset in 1..=3u16 {
        let Some(comp_num) = base_num.checked_add(offset) else {
            break;
        };
        let comp_room = format!("{prefix_lower}{comp_num:0digit_width$}");
        let comp_cld_rel = if parent_dir.is_empty() {
            format!("data/bg/{prefix_lower}/{comp_room}.cld")
        } else {
            format!("{parent_dir}/{comp_room}.cld")
        };
        if resolver.resolve_file(&comp_cld_rel).is_some() {
            // Reached an independent room with its own `.cld`; stop scanning this block.
            break;
        }
        let comp_map_rel = if parent_dir.is_empty() {
            format!("data/bg/{prefix_lower}/{comp_room}.map")
        } else {
            format!("{parent_dir}/{comp_room}.map")
        };
        let loaded = loader
            .load_map_for_enhancement_with_fixes(
                &comp_map_rel,
                &comp_room,
                prefer_sh2ee,
                apply_4k,
                enable_sh2ee_world_fixes,
            )
            .or_else(|err| match quality {
                WorldTextureQuality::Sh2eeHd => {
                    loader.load_map_with_hd_overrides(&comp_map_rel, &comp_room)
                }
                WorldTextureQuality::OriginalPs2 => loader.load_sh2e_map(&comp_map_rel, &comp_room),
                WorldTextureQuality::Ai4kMaster | WorldTextureQuality::Ai4kNeuralPbr => Err(err),
            })
            .or_else(|_| {
                load_map_for_quality_from_roots_with_fixes(
                    &comp_map_rel,
                    &comp_room,
                    quality,
                    enable_sh2ee_world_fixes,
                )
                .ok_or(())
            });
        if let Ok(mut comp_map) = loaded {
            // Geometry-only companion (`sub_count == 1`, e.g. `ru74.map`) shares the primary
            // room's embedded texture table (`ru73.map`).
            if comp_map.textures.is_empty() && !primary_map.textures.is_empty() {
                for mat in &comp_map.materials {
                    let tex_id = mat.texture_id as u32;
                    if let Some(tex) = primary_map.textures.get(&tex_id) {
                        comp_map
                            .textures
                            .entry(tex_id)
                            .or_insert_with(|| tex.clone());
                    }
                }
            }
            tracing::info!(
                "[Indoor 2x2] Loaded companion map '{}' for '{}' ({} batches, {} textures inherited)",
                comp_map_rel,
                primary_room_id,
                comp_map.batches.len(),
                comp_map.textures.len()
            );
            companions.push(comp_map);
        }
    }
    companions
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_indoor_room_prefix_and_id() {
        assert_eq!(parse_room_prefix_and_id("ru73"), Some(("ru", 73, 2)));
        assert_eq!(parse_room_prefix_and_id("ps66"), Some(("ps", 66, 2)));
        assert_eq!(
            parse_room_prefix_and_id("data/bg/ru/ru73.map"),
            Some(("ru", 73, 2))
        );
        assert!(is_outdoor_prefix("cb"));
        assert!(!is_outdoor_prefix("ru"));
    }

    #[test]
    fn retail_ru73_loads_companion_ru74_with_inherited_textures_and_ru69_voice_decodes() {
        let Some(primary) = super::super::load_map_for_quality_from_roots(
            "data/bg/ru/ru73.map",
            "ru73",
            WorldTextureQuality::OriginalPs2,
        ) else {
            return;
        };
        let comps = load_indoor_companion_maps_for_quality(
            &primary,
            "data/bg/ru/ru73.map",
            "ru73",
            WorldTextureQuality::OriginalPs2,
        );
        assert_eq!(
            comps.len(),
            1,
            "ru73 must load exactly 1 indoor 2x2 companion (ru74.map)"
        );
        assert_eq!(comps[0].name, "ru74");
        assert!(
            !comps[0].batches.is_empty(),
            "ru74.map must contain rooftop geometry batches"
        );
        assert!(
            !comps[0].textures.is_empty(),
            "ru74.map (sub_count == 1) must inherit referenced textures from ru73.map"
        );

        // Verify Stage 44 (`ru69`) ambient voice `voice.afs[120]` (`0xead8`) & `stage_hotel_1f_b_msg_e.mes`.
        let wav = crate::assets::load_cutscene_voice_wav_for_source(
            sh2_core::endings::MARY_CORRIDOR_VOICE_AFS_INDEX,
            sh2_core::AudioPackSource::Auto,
        )
        .expect("voice.afs[120] (0xead8) must decode from retail voice.afs");
        assert!(
            !wav.data.is_empty(),
            "voice.afs[120] must contain decoded PCM audio"
        );

        let mes = crate::rooms::campaign_room::messages::load_mes_table_for_language(
            crate::rooms::campaign_room::messages::stage_mes_rel_path(44)
                .expect("stage 44 .mes path"),
            false,
            sh2_core::config::GameLanguage::English,
        )
        .expect("stage_hotel_1f_b_msg_e.mes must load");
        for msg_id in 17..=42usize {
            assert!(
                mes.get_text(msg_id).is_some_and(|s| !s.trim().is_empty()),
                "stage_hotel_1f_b_msg_e.mes must contain non-empty subtitle msg_id={msg_id}"
            );
        }
    }
}

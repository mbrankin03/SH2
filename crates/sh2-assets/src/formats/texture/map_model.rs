//! `.map` level geometry and `.mdl` model loading with SH2:EE and 4K HD override merging.

use super::shared_area_cache::{
    merge_cached_native_res_sh2e_textures, merge_cached_shared_area_textures,
};
use super::{find_case_insensitive, TextureLoader};
use crate::error::AssetError;
use std::fs;
use std::path::Path;

impl TextureLoader {
    /// Loads a `.map` level geometry file from vanilla `data/` (merging shared `<area>.map` textures from `data/`)
    /// without applying `sh2e/` or 4K AI Master texture overrides, for side-by-side Original PS2 vs 4K comparison.
    pub fn load_vanilla_map(
        &self,
        relative_map_path: impl AsRef<Path>,
        map_name: &str,
    ) -> Result<crate::formats::map::MapFile, AssetError> {
        let rel = relative_map_path.as_ref();
        let clean_rel = rel
            .strip_prefix("data")
            .or_else(|_| rel.strip_prefix("sh2e"))
            .unwrap_or(rel);

        let data_map_path = self
            .resolve_in_data(clean_rel)
            .or_else(|| self.resolve_in_sh2e(clean_rel))
            .ok_or_else(|| {
                AssetError::Io(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("Vanilla map not found: {}", clean_rel.display()),
                ))
            })?;

        let bytes = fs::read(&data_map_path)?;
        let mut map = crate::formats::map::parse_map(&bytes, map_name)?;
        // Vanilla `data/` textures (including `ap.map`/`hp.map` `tid=11290` `fmt=3`) must never
        // be tagged as SH2:EE DXT4 grime glass (`SH2-103`, `SH2-256`).
        for tex in map.textures.values_mut() {
            if tex.is_dxt4() {
                tex.kind = crate::formats::map::MapTexture::KIND_DXT5;
            }
        }

        if let Some(parent_dir) = clean_rel.parent() {
            if let Some(area_name) = parent_dir.file_name().and_then(|s| s.to_str()) {
                if !area_name.is_empty() {
                    let shared_rel = parent_dir.join(format!("{area_name}.map"));
                    if shared_rel != clean_rel {
                        if let Some(data_shared) = self.resolve_in_data(&shared_rel) {
                            let needed_tids = Self::referenced_material_tids(&map);
                            if !needed_tids.is_empty() {
                                if let Some(bank) = self.shared_area_cache.get_or_load(&data_shared)
                                {
                                    merge_cached_shared_area_textures(
                                        &bank,
                                        &needed_tids,
                                        &mut map,
                                        false,
                                        false,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }

        Ok(map)
    }

    /// Loads a `.map` level geometry file from vanilla `data/` (preserving 1:1 PS2/PC geometry,
    /// materials, and native texture dimensions) and selectively merges same-resolution (`width`
    /// and `height` equal) texture fixes from `sh2e/` and its shared `<area>.map` bank (`SH2-270`).
    ///
    /// Used when `WorldTextureQuality::OriginalPs2` is paired with `enable_sh2ee_world_fixes == true`
    /// so Creature Labs PC-port texture regressions fixed at native PS2 resolution by SH2:EE (such as
    /// `ob01.map` `tid=4660` `[0..96, 256..320]` ground grate DXT3 alpha border corruption) are
    /// repaired without pulling in any SH2:EE HD upscales (`sh2e_tex.width > orig_tex.width ||
    /// sh2e_tex.height > orig_tex.height`) or altered geometry/materials.
    pub fn load_vanilla_map_with_native_sh2ee_fixes(
        &self,
        relative_map_path: impl AsRef<Path>,
        map_name: &str,
    ) -> Result<crate::formats::map::MapFile, AssetError> {
        let rel = relative_map_path.as_ref();
        let clean_rel = rel
            .strip_prefix("data")
            .or_else(|_| rel.strip_prefix("sh2e"))
            .unwrap_or(rel);

        let mut map = self.load_vanilla_map(clean_rel, map_name)?;
        let filter = if map.materials.is_empty() {
            None
        } else {
            Some(Self::referenced_material_tids(&map))
        };

        if let Some(sh2e_map_path) = self.resolve_in_sh2e(clean_rel) {
            self.merge_native_res_sh2e_textures_from_path(
                &sh2e_map_path,
                filter.as_ref(),
                &mut map,
            );
        }

        if let Some(parent_dir) = clean_rel.parent() {
            if let Some(area_name) = parent_dir.file_name().and_then(|s| s.to_str()) {
                if !area_name.is_empty() {
                    let shared_rel = parent_dir.join(format!("{area_name}.map"));
                    if shared_rel != clean_rel {
                        if let Some(sh2e_shared) = self.resolve_in_sh2e(&shared_rel) {
                            if filter.as_ref().is_none_or(|tids| !tids.is_empty()) {
                                if let Some(bank) = self.shared_area_cache.get_or_load(&sh2e_shared)
                                {
                                    merge_cached_native_res_sh2e_textures(
                                        &bank,
                                        filter.as_ref(),
                                        &mut map,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }

        Ok(map)
    }

    /// Loads a `.map` level geometry file with SH2:EE high-resolution texture pack (`sh2e/`)
    /// and shared stage area texture bank merging (`<area>.map`), without applying 4K AI Master overrides.
    pub fn load_sh2e_map(
        &self,
        relative_map_path: impl AsRef<Path>,
        map_name: &str,
    ) -> Result<crate::formats::map::MapFile, AssetError> {
        let rel = relative_map_path.as_ref();
        let clean_rel = rel
            .strip_prefix("data")
            .or_else(|_| rel.strip_prefix("sh2e"))
            .unwrap_or(rel);

        let sh2e_map_path = self.resolve_in_sh2e(clean_rel);
        let data_map_path = self.resolve_in_data(clean_rel);

        let mut mod_map: Option<crate::formats::map::MapFile> = None;
        if let Some(ref vfs) = self.mod_vfs {
            if let Some((mod_id, mod_bytes)) = vfs.read_mod_bytes(clean_rel) {
                match crate::formats::map::parse_map(&mod_bytes, map_name) {
                    Ok(parsed) => mod_map = Some(parsed),
                    Err(err) => {
                        tracing::warn!(
                            "[ModVfs] Mod '{}' map override '{}' failed to parse ({}); falling back to vanilla",
                            mod_id,
                            clean_rel.display(),
                            err
                        );
                    }
                }
            }
        }

        let mut map = if let Some(parsed) = mod_map {
            parsed
        } else {
            let primary_is_sh2e = sh2e_map_path.is_some();
            let primary_path = sh2e_map_path
                .as_ref()
                .or(data_map_path.as_ref())
                .ok_or_else(|| {
                    AssetError::Io(std::io::Error::new(
                        std::io::ErrorKind::NotFound,
                        format!("Map not found: {}", clean_rel.display()),
                    ))
                })?;

            let primary_bytes = fs::read(primary_path)?;
            let mut parsed = crate::formats::map::parse_map(&primary_bytes, map_name)?;
            if !primary_is_sh2e {
                for tex in parsed.textures.values_mut() {
                    if tex.is_dxt4() {
                        tex.kind = crate::formats::map::MapTexture::KIND_DXT5;
                    }
                }
            }
            parsed
        };

        // If both sh2e and vanilla data maps exist, ensure any missing or higher-res textures are
        // merged, and sanitize any `sh2e/` override that introduced stray transparent texels onto
        // a strictly opaque vanilla `data/` texture (`SH2-243`, e.g. `ap22.map` `tid=1998`/`1999`).
        if let (Some(_), Some(ref van_path)) = (&sh2e_map_path, &data_map_path) {
            let filter = if map.materials.is_empty() {
                None
            } else {
                Some(Self::referenced_material_tids(&map))
            };
            self.merge_map_textures_from_path(van_path, filter.as_ref(), &mut map, true, false);
        }

        // Merge shared area texture bank `<area>.map` in the same directory (e.g. `bg/ob/ob.map` for `bg/ob/ob01.map`)
        self.merge_shared_area_textures(clean_rel, &mut map);

        Ok(map)
    }

    /// Loads a `.map` level geometry file with SH2:EE high-resolution texture pack interception,
    /// shared stage area texture bank merging (`<area>.map`), and 4K AI Master overrides.
    ///
    /// # Interceptor Precedence
    /// 1. Resolves the geometry and primary embedded textures from `sh2e/bg/.../*.map` first,
    ///    falling back to `data/bg/.../*.map`.
    /// 2. If both `sh2e/` and `data/` versions of the `.map` exist, compares every embedded texture
    ///    by `texture_id` and keeps whichever texture has the higher pixel resolution (`width * height`).
    /// 3. Automatically locates and merges the shared stage texture bank `<area>.map` in the same
    ///    directory (e.g. `bg/ob/ob.map` for `bg/ob/ob01.map`, or `bg/rr/rr.map` for `bg/rr/rr21.map`),
    ///    resolving shared area foliage, sign, and environment textures referenced by room materials.
    /// 4. Applies 4K AI Master texture overrides from `ai_4k_dir/map/<tex_id>.dds` or `.zip` if present.
    pub fn load_map_with_hd_overrides(
        &self,
        relative_map_path: impl AsRef<Path>,
        map_name: &str,
    ) -> Result<crate::formats::map::MapFile, AssetError> {
        let mut map = self.load_sh2e_map(relative_map_path, map_name)?;
        self.apply_4k_map_texture_overrides(&mut map);
        Ok(map)
    }

    /// Loads a `.map` level geometry file according to the active enhancement mode (`SH2-108`):
    ///
    /// - `prefer_sh2ee == false`: Strict 1:1 Vanilla PS2/PC (`load_vanilla_map`, `data/` only).
    /// - `prefer_sh2ee == true && !apply_4k`: SH2:EE revitalized `.map` geometry & textures (`load_sh2e_map`, `sh2e/`).
    /// - `prefer_sh2ee == true && apply_4k`: SH2:EE `.map` + 4K AI Master texture overrides (`load_map_with_hd_overrides`).
    pub fn load_map_for_enhancement(
        &self,
        relative_map_path: impl AsRef<Path>,
        map_name: &str,
        prefer_sh2ee: bool,
        apply_4k: bool,
    ) -> Result<crate::formats::map::MapFile, AssetError> {
        self.load_map_for_enhancement_with_fixes(
            relative_map_path,
            map_name,
            prefer_sh2ee,
            apply_4k,
            false,
        )
    }

    /// Loads a `.map` level geometry file honoring both the texture quality tier (`prefer_sh2ee`,
    /// `apply_4k`) and the `enable_sh2ee_world_fixes` toggle (`SH2-108`, `SH2-270`):
    ///
    /// - `prefer_sh2ee == false && !enable_sh2ee_world_fixes`: 100% raw retail `data/` (`load_vanilla_map`).
    /// - `prefer_sh2ee == false && enable_sh2ee_world_fixes`: `data/` geometry/materials + native-res
    ///   (`sh2e_tex.width == orig_tex.width && sh2e_tex.height == orig_tex.height`) texture parity
    ///   fixes merged from `sh2e/` (`load_vanilla_map_with_native_sh2ee_fixes`).
    /// - `prefer_sh2ee == true && !apply_4k`: SH2:EE revitalized `.map` (`load_sh2e_map`).
    /// - `prefer_sh2ee == true && apply_4k`: SH2:EE `.map` + 4K AI Master overrides (`load_map_with_hd_overrides`).
    pub fn load_map_for_enhancement_with_fixes(
        &self,
        relative_map_path: impl AsRef<Path>,
        map_name: &str,
        prefer_sh2ee: bool,
        apply_4k: bool,
        enable_sh2ee_world_fixes: bool,
    ) -> Result<crate::formats::map::MapFile, AssetError> {
        if !prefer_sh2ee {
            if enable_sh2ee_world_fixes {
                self.load_vanilla_map_with_native_sh2ee_fixes(relative_map_path, map_name)
            } else {
                self.load_vanilla_map(relative_map_path, map_name)
            }
        } else if apply_4k {
            self.load_map_with_hd_overrides(relative_map_path, map_name)
        } else {
            self.load_sh2e_map(relative_map_path, map_name)
        }
    }

    fn referenced_material_tids(
        target_map: &crate::formats::map::MapFile,
    ) -> std::collections::HashSet<u32> {
        target_map
            .materials
            .iter()
            .map(|m| u32::from(m.texture_id))
            .filter(|&tid| tid != 0)
            .collect()
    }

    fn merge_native_res_sh2e_textures_from_path(
        &self,
        path: &Path,
        filter_tids: Option<&std::collections::HashSet<u32>>,
        target_map: &mut crate::formats::map::MapFile,
    ) {
        if let Ok(bytes) = fs::read(path) {
            if let Ok(donor_textures) =
                crate::formats::map::parse_map_textures_only(&bytes, filter_tids)
            {
                merge_native_res_sh2e_textures(&mut target_map.textures, donor_textures);
            }
        }
    }

    fn merge_map_textures_from_path(
        &self,
        path: &Path,
        filter_tids: Option<&std::collections::HashSet<u32>>,
        target_map: &mut crate::formats::map::MapFile,
        sanitize_opaque_overrides: bool,
        donor_is_sh2e: bool,
    ) {
        if let Ok(bytes) = fs::read(path) {
            if let Ok(donor_textures) =
                crate::formats::map::parse_map_textures_only(&bytes, filter_tids)
            {
                for (tid, mut donor_tex) in donor_textures {
                    if !donor_is_sh2e && donor_tex.is_dxt4() {
                        donor_tex.kind = crate::formats::map::MapTexture::KIND_DXT5;
                    }
                    let (wrap_u, wrap_v) = target_map.texture_uv_wrap_axes(tid);
                    match target_map.textures.get_mut(&tid) {
                        Some(existing)
                            if existing.width.saturating_mul(existing.height)
                                >= donor_tex.width.saturating_mul(donor_tex.height) =>
                        {
                            // For SH2:EE DXT4 grime-glass textures (`FlashlightReflection.cpp:96-98`,
                            // `SH2-103`), `force_opaque_alpha()` clamps only stray `alpha == 0` holes
                            // to `1` (`clamp_nonzero_bc3_alpha`) while preserving the grime alpha mask!
                            if sanitize_opaque_overrides && donor_tex.is_fully_opaque() {
                                existing.force_opaque_alpha();
                            }
                            // Repair SH2:EE packed-atlas white->black gutter DXT block crush
                            // (e.g. `sh2e/bg/ap/ap50.map` `tid=2121` `DXT4` door number plates
                            // `201..210`, `SH2-377`), preserving `KIND_DXT4` and its alpha mask.
                            if sanitize_opaque_overrides
                                && !donor_is_sh2e
                                && !wrap_u
                                && !wrap_v
                                && existing.width >= donor_tex.width
                                && existing.height >= donor_tex.height
                                && existing.width.is_multiple_of(donor_tex.width)
                                && existing.height.is_multiple_of(donor_tex.height)
                            {
                                if let Ok(van_rgba) = donor_tex.to_rgba() {
                                    if super::overrides_4k::gutter_repair::vanilla_has_white_gutter_edge(
                                        &van_rgba,
                                        donor_tex.width,
                                        donor_tex.height,
                                    ) {
                                        if let Ok(orig_sh2e_rgba) = existing.to_rgba() {
                                            let mut sh2e_rgba = orig_sh2e_rgba.clone();
                                            if super::overrides_4k::gutter_repair::repair_4k_black_gutter_bleed(
                                                &mut sh2e_rgba,
                                                existing.width,
                                                existing.height,
                                                &van_rgba,
                                                donor_tex.width,
                                                donor_tex.height,
                                            ) {
                                                if existing.is_dxt4() {
                                                    super::overrides_4k::gutter_repair::patch_dirty_bc3_blocks_in_place(
                                                        &mut existing.data,
                                                        &orig_sh2e_rgba,
                                                        &sh2e_rgba,
                                                        existing.width,
                                                        existing.height,
                                                    );
                                                } else {
                                                    existing.kind =
                                                        crate::formats::map::MapTexture::KIND_RGBA8;
                                                    existing.data = sh2e_rgba;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        _ => {
                            target_map.textures.insert(tid, donor_tex);
                        }
                    }
                }
            }
        }
    }

    fn merge_shared_area_textures(
        &self,
        clean_rel: &Path,
        target_map: &mut crate::formats::map::MapFile,
    ) {
        let Some(parent_dir) = clean_rel.parent() else {
            return;
        };
        let Some(area_name) = parent_dir.file_name().and_then(|s| s.to_str()) else {
            return;
        };
        if area_name.is_empty() {
            return;
        }

        let shared_rel = parent_dir.join(format!("{area_name}.map"));
        if shared_rel == clean_rel {
            return;
        }

        let needed_tids = Self::referenced_material_tids(target_map);
        if needed_tids.is_empty() {
            return;
        }

        let has_sh2e_shared = self.resolve_in_sh2e(&shared_rel);
        if let Some(ref sh2e_shared) = has_sh2e_shared {
            if let Some(bank) = self.shared_area_cache.get_or_load(sh2e_shared) {
                merge_cached_shared_area_textures(&bank, &needed_tids, target_map, false, true);
            }
        }
        if let Some(data_shared) = self.resolve_in_data(&shared_rel) {
            if let Some(bank) = self.shared_area_cache.get_or_load(&data_shared) {
                merge_cached_shared_area_textures(
                    &bank,
                    &needed_tids,
                    target_map,
                    has_sh2e_shared.is_some(),
                    false,
                );
            }
        }
    }

    /// Loads a `.mdl` character/item model with SH2:EE high-resolution texture pack interception,
    /// returning `(vanilla_model, optional_hd_override_model)` via `Arc` to avoid deep-cloning
    /// `ModelFile` when a single mod or `sh2e/` override satisfies both slots (`SH2-181`).
    pub fn load_model_with_hd_overrides(
        &self,
        relative_mdl_path: impl AsRef<Path>,
    ) -> Result<
        (
            std::sync::Arc<crate::formats::mdls::ModelFile>,
            Option<std::sync::Arc<crate::formats::mdls::ModelFile>>,
        ),
        AssetError,
    > {
        let rel = relative_mdl_path.as_ref();
        // Strip leading "data/" or "sh2e/" if caller passed a prefixed relative path
        let clean_rel = rel
            .strip_prefix("data")
            .or_else(|_| rel.strip_prefix("sh2e"))
            .unwrap_or(rel);

        if let Some(ref vfs) = self.mod_vfs {
            if let Some((mod_id, bytes)) = vfs.read_mod_bytes(clean_rel) {
                match crate::formats::mdls::parse_mdl(&bytes) {
                    Ok(mod_mdl) => {
                        let arc = std::sync::Arc::new(mod_mdl);
                        return Ok((std::sync::Arc::clone(&arc), Some(arc)));
                    }
                    Err(err) => {
                        tracing::warn!(
                            "[ModVfs] Mod '{}' model '{}' failed to parse ({}); falling back to vanilla",
                            mod_id,
                            clean_rel.display(),
                            err
                        );
                    }
                }
            }
        }

        let sh2e_mdl_path = self.sh2e_dir.as_ref().and_then(|sh2e| {
            let cand = sh2e.join(clean_rel);
            if cand.exists() {
                Some(cand)
            } else {
                find_case_insensitive(sh2e, clean_rel)
            }
        });

        let data_mdl_path = {
            let cand = self.data_dir.join(clean_rel);
            if cand.exists() {
                Some(cand)
            } else {
                find_case_insensitive(&self.data_dir, clean_rel)
            }
        };

        match (data_mdl_path, sh2e_mdl_path) {
            (Some(van_p), Some(hd_p)) => {
                let van_bytes = fs::read(&van_p)?;
                let van_mdl = std::sync::Arc::new(crate::formats::mdls::parse_mdl(&van_bytes)?);
                let hd_mdl = fs::read(&hd_p)
                    .ok()
                    .and_then(|b| crate::formats::mdls::parse_mdl(&b).ok())
                    .map(std::sync::Arc::new);
                Ok((van_mdl, hd_mdl))
            }
            (Some(van_p), None) => {
                let van_bytes = fs::read(&van_p)?;
                let van_mdl = std::sync::Arc::new(crate::formats::mdls::parse_mdl(&van_bytes)?);
                Ok((van_mdl, None))
            }
            (None, Some(hd_p)) => {
                let hd_bytes = fs::read(&hd_p)?;
                let hd_mdl = std::sync::Arc::new(crate::formats::mdls::parse_mdl(&hd_bytes)?);
                Ok((std::sync::Arc::clone(&hd_mdl), Some(hd_mdl)))
            }
            (None, None) => Err(AssetError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("Model not found: {}", rel.display()),
            ))),
        }
    }
}

/// Replaces textures in `target` with matching-ID entries from `donor` (`sh2e/`) **only** when
/// `sh2e_tex.width == orig_tex.width && sh2e_tex.height == orig_tex.height` (`SH2-270`).
///
/// Any higher-resolution HD upscale, mismatched dimension, or texture ID absent from `target` is
/// ignored so `OriginalPs2` + `enable_sh2ee_world_fixes == true` preserves exact native PS2
/// resolution and geometry/material tables.
pub(crate) fn merge_native_res_sh2e_textures(
    target: &mut std::collections::HashMap<u32, crate::formats::map::MapTexture>,
    donor: std::collections::HashMap<u32, crate::formats::map::MapTexture>,
) {
    for (tid, mut sh2e_tex) in donor {
        let Some(orig_tex) = target.get(&tid) else {
            continue;
        };
        if sh2e_tex.width != orig_tex.width || sh2e_tex.height != orig_tex.height {
            continue;
        }
        if sh2e_tex.is_dxt4() {
            sh2e_tex.kind = crate::formats::map::MapTexture::KIND_DXT5;
        }
        if orig_tex.is_fully_opaque() {
            sh2e_tex.force_opaque_alpha();
        }
        target.insert(tid, sh2e_tex);
    }
}

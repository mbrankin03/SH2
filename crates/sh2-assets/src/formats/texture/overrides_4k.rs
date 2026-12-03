//! 4K AI Master texture pack overrides, quality-tier texture loading, and cutout alpha sanitization.

use super::container::decode_texture_bytes;
use super::zip_archive::{
    read_raw_texture_bytes_from_stored_zip, read_relative_texture_from_stored_zip,
    read_texture_from_stored_zip,
};
use super::{DecodedTexture, TextureLoader};
use crate::error::AssetError;
use crate::formats::dxt::{is_opaque_bc1_blocks, parse_dds_precompressed, PrecompressedDds};
use std::fs;
use std::path::Path;

impl TextureLoader {
    fn load_4k_override_dds_from_root(
        &self,
        root: &Path,
        sub: &str,
        tex_id: u32,
        zip_candidates: &[&str],
    ) -> Option<PrecompressedDds> {
        let rel_key = format!("{sub}/{tex_id}");
        if root.is_dir() {
            let p = root.join(sub).join(format!("{tex_id}.dds"));
            if p.is_file() {
                if let Ok(bytes) = fs::read(&p) {
                    if let Ok(dds) = parse_dds_precompressed(&bytes) {
                        return Some(dds);
                    }
                }
            }
            for zip_name in zip_candidates {
                let nested_zip = root.join(zip_name);
                if nested_zip.is_file() {
                    if let Some((entry_name, bytes)) =
                        read_raw_texture_bytes_from_stored_zip(&nested_zip, &rel_key)
                    {
                        if entry_name.ends_with(".dds") {
                            if let Ok(dds) = parse_dds_precompressed(&bytes) {
                                return Some(dds);
                            }
                        }
                    }
                }
            }
        }
        if root.is_file() && root.extension().is_some_and(|e| e == "zip") {
            if let Some((entry_name, bytes)) =
                read_raw_texture_bytes_from_stored_zip(root, &rel_key)
            {
                if entry_name.ends_with(".dds") {
                    if let Ok(dds) = parse_dds_precompressed(&bytes) {
                        return Some(dds);
                    }
                }
            }
        }
        None
    }

    fn load_4k_override_from_root(
        &self,
        root: &Path,
        sub: &str,
        tex_id: u32,
        zip_candidates: &[&str],
    ) -> Option<DecodedTexture> {
        // 1. If `root` is a directory, check extracted files `<root>/<sub>/<tex_id>.{dds,png}` first
        if root.is_dir() {
            for ext in ["dds", "png"] {
                let p = root.join(sub).join(format!("{tex_id}.{ext}"));
                if p.is_file() {
                    if let Ok(bytes) = fs::read(&p) {
                        if let Ok(decoded) = decode_texture_bytes(&bytes, &p) {
                            return Some(decoded);
                        }
                    }
                }
            }
            for zip_name in zip_candidates {
                let nested_zip = root.join(zip_name);
                if nested_zip.is_file() {
                    if let Some(dec) = read_texture_from_stored_zip(&nested_zip, sub, tex_id) {
                        return Some(dec);
                    }
                }
            }
        }

        // 2. If `root` itself is a `.zip` archive, read directly from it
        if root.is_file() && root.extension().is_some_and(|e| e == "zip") {
            if let Some(dec) = read_texture_from_stored_zip(root, sub, tex_id) {
                return Some(dec);
            }
        }

        None
    }

    fn load_4k_override_dds_from_sub(&self, sub: &str, tex_id: u32) -> Option<PrecompressedDds> {
        let root = self.ai_4k_dir.as_ref()?;
        let zip_candidates: &[&str] = if sub == "normal" {
            &["sh2_4k_normals_sobel.zip", "sh2_4k_normals.zip"]
        } else {
            &["sh2_4k_albedo.zip", "sh2_4k_textures.zip"]
        };
        self.load_4k_override_dds_from_root(root, sub, tex_id, zip_candidates)
    }

    fn load_4k_override_from_sub(&self, sub: &str, tex_id: u32) -> Option<DecodedTexture> {
        let root = self.ai_4k_dir.as_ref()?;
        let zip_candidates: &[&str] = if sub == "normal" {
            &["sh2_4k_normals_sobel.zip", "sh2_4k_normals.zip"]
        } else {
            &["sh2_4k_albedo.zip", "sh2_4k_textures.zip"]
        };
        self.load_4k_override_from_root(root, sub, tex_id, zip_candidates)
    }

    /// Resolves a pre-compressed 4K `.dds` world `.map` texture override (`map/<tex_id>.dds`)
    /// without decoding it to RGBA8 (`SH2-219`), honoring `exclude_map_tids` (`SH2-225`).
    pub fn load_4k_map_texture_dds(&self, tex_id: u32) -> Option<PrecompressedDds> {
        if self.exclude_map_tids.contains(&tex_id) {
            return None;
        }
        self.load_4k_override_dds_from_sub("map", tex_id)
    }

    /// Resolves a pre-compressed 4K `.dds` normal + roughness map (`normal/<tex_id>.dds`) for the
    /// requested mode (`prefer_neural_pbr`) without decoding it to RGBA8 (`SH2-219`).
    pub fn load_4k_normal_dds_for_mode(
        &self,
        tex_id: u32,
        prefer_neural_pbr: bool,
    ) -> Option<PrecompressedDds> {
        if prefer_neural_pbr {
            if let Some(pbr_root) = self.ai_4k_neural_pbr_dir.as_ref() {
                if let Some(dds) = self.load_4k_override_dds_from_root(
                    pbr_root,
                    "normal",
                    tex_id,
                    &["sh2_4k_normals_neural_pbr.zip", "sh2_4k_normals.zip"],
                ) {
                    return Some(dds);
                }
            }
        }
        self.load_4k_override_dds_from_sub("normal", tex_id)
    }

    /// Resolves and decodes a 4K AI upscaled world `.map` texture override (`map/<tex_id>.dds` or `.png`),
    /// honoring `exclude_map_tids` (`SH2-225`).
    pub fn load_4k_map_texture_override(&self, tex_id: u32) -> Option<DecodedTexture> {
        if self.exclude_map_tids.contains(&tex_id) {
            return None;
        }
        self.load_4k_override_from_sub("map", tex_id)
    }

    /// Resolves and decodes a 4K AI upscaled character `.mdl` texture override (`chr/<tex_id>.dds` or `.png`), if available.
    pub fn load_4k_chr_texture_override(&self, tex_id: u32) -> Option<DecodedTexture> {
        self.load_4k_override_from_sub("chr", tex_id)
    }

    /// Resolves and decodes a 4K AI synthesized normal detail map (`normal/<tex_id>.dds` or `.png`)
    /// from the baseline Sobel 4K pack (`mods/sh2_4k_textures/`), if available.
    pub fn load_4k_normal_map_override(&self, tex_id: u32) -> Option<DecodedTexture> {
        self.load_4k_override_from_sub("normal", tex_id)
    }

    /// Resolves and decodes a 4K Neural PBR normal + intrinsic roughness map (`normal/<tex_id>.dds`)
    /// from the Colab Marigold v1.1 pack (`mods/sh2_4k_pbr_colab/`), falling back to the baseline
    /// Sobel normal pack if the Neural PBR pack is not installed or lacks `tex_id`.
    pub fn load_4k_neural_pbr_normal_map_override(&self, tex_id: u32) -> Option<DecodedTexture> {
        if let Some(pbr_root) = self.ai_4k_neural_pbr_dir.as_ref() {
            if let Some(dec) = self.load_4k_override_from_root(
                pbr_root,
                "normal",
                tex_id,
                &["sh2_4k_normals_neural_pbr.zip", "sh2_4k_normals.zip"],
            ) {
                return Some(dec);
            }
        }
        self.load_4k_normal_map_override(tex_id)
    }

    /// Resolves and decodes the 4K normal + roughness map for `tex_id` matching the requested mode:
    /// `prefer_neural_pbr == true` selects `mods/sh2_4k_pbr_colab/` (Marigold v1.1) with Sobel
    /// fallback; `false` selects the baseline Sobel normal pack (`mods/sh2_4k_textures/`).
    pub fn load_4k_normal_map_for_mode(
        &self,
        tex_id: u32,
        prefer_neural_pbr: bool,
    ) -> Option<DecodedTexture> {
        if prefer_neural_pbr {
            self.load_4k_neural_pbr_normal_map_override(tex_id)
        } else {
            self.load_4k_normal_map_override(tex_id)
        }
    }

    /// Normalizes a relative game texture path (e.g. `"data/etc/effect/footmark.tbn2"`,
    /// `"pic/map/outmape.tex"`, `"menu/mc/savebg.tbn2"`) into its 4K pack key without extension
    /// (e.g. `"effect/footmark"`, `"pic/map/outmape"`, `"menu/mc/savebg"`).
    pub fn normalize_4k_relative_key(relative_path: impl AsRef<Path>) -> String {
        let s = relative_path
            .as_ref()
            .to_string_lossy()
            .replace('\\', "/")
            .to_ascii_lowercase();
        let trimmed = s
            .trim_start_matches("./")
            .trim_start_matches("data/")
            .trim_start_matches("sh2e/");
        let no_ext = match trimmed.rsplit_once('.') {
            Some((stem, "tex" | "tbn2" | "dds" | "png")) => stem,
            _ => trimmed,
        };
        if let Some(rest) = no_ext
            .strip_prefix("etc/effect/")
            .or_else(|| no_ext.strip_prefix("pic/effect/"))
            .or_else(|| no_ext.strip_prefix("effect/"))
        {
            format!("effect/{rest}")
        } else {
            no_ext.to_string()
        }
    }

    /// Normalized relative texture keys excluded from 4K AI (`realesr-general-wdn-x4v3`) overrides
    /// (`SH2-230`).
    ///
    /// These 8 paths are unused 512×512 retail `data/pic/` duplicate stills that have no SH2:EE
    /// 2048×2048 counterpart at the duplicate path (SH2:EE ships its hand-remastered HD versions
    /// at the canonical `sh2pc.exe` paths `pic/etc/p_letterm.tex`, `pic/etc/p_letterm_w.tex`,
    /// `pic/etc/p_laura_letter.tex`, `pic/etc/p_memo.tex`, `pic/out/p_lostmemory.tex`, and
    /// `pic/htl/p_redreling.tex`, per `sh2pc_00470000.c:1573-1616`). Excluding them here ensures
    /// even older `sh2_4k_textures.zip` archives never serve distorted 512→2048 AI handwriting.
    pub const EXCLUDED_4K_RELATIVE_KEYS: &'static [&'static str] = &[
        "pic/item/p_letterm",
        "pic/item/p_letterm_w",
        "pic/item/p_laura_letter",
        "pic/item/p_memo",
        "pic/item/p_lostmemory",
        "pic/item/p_redreling",
        "pic/etc/p_lostmemory",
        "pic/etc/p_redreling",
    ];

    /// Returns `true` when `relative_path` matches a low-res duplicate still excluded from 4K AI
    /// overrides (`SH2-230`), forcing clean fallback to SH2:EE / original retail textures.
    pub fn is_4k_relative_override_excluded(relative_path: impl AsRef<Path>) -> bool {
        let key = Self::normalize_4k_relative_key(relative_path);
        Self::EXCLUDED_4K_RELATIVE_KEYS.contains(&key.as_str())
    }

    /// Resolves and decodes a 4K AI upscaled non-`.map`/non-`.mdl` texture override
    /// (`effect/`, `pic/`, `menu/`, `ps2/`) from `mods/sh2_4k_textures/` or `sh2_4k_textures.zip`.
    pub fn load_4k_relative_texture_override(
        &self,
        relative_path: impl AsRef<Path>,
    ) -> Option<DecodedTexture> {
        let root = self.ai_4k_dir.as_ref()?;
        let rel_key = Self::normalize_4k_relative_key(relative_path);
        if rel_key.is_empty() || Self::EXCLUDED_4K_RELATIVE_KEYS.contains(&rel_key.as_str()) {
            return None;
        }

        if root.is_dir() {
            for ext in ["dds", "png"] {
                let p = root.join(format!("{rel_key}.{ext}"));
                if p.is_file() {
                    if let Ok(bytes) = fs::read(&p) {
                        if let Ok(decoded) = decode_texture_bytes(&bytes, &p) {
                            return Some(decoded);
                        }
                    }
                }
            }
            for zip_name in ["sh2_4k_albedo.zip", "sh2_4k_textures.zip"] {
                let nested_zip = root.join(zip_name);
                if nested_zip.is_file() {
                    if let Some(dec) = read_relative_texture_from_stored_zip(&nested_zip, &rel_key)
                    {
                        return Some(dec);
                    }
                }
            }
        }

        if root.is_file() && root.extension().is_some_and(|e| e == "zip") {
            if let Some(dec) = read_relative_texture_from_stored_zip(root, &rel_key) {
                return Some(dec);
            }
        }

        None
    }

    /// Resolves and decodes a named 4K AI texture override (`<sub>/<rel_stem>.dds` or `.png`, e.g.
    /// `("ps2", "etc/start00")` or `("pic", "etc/start00")`) by delegating to
    /// [`Self::load_4k_relative_texture_override`].
    pub fn load_4k_named_override(&self, sub: &str, rel_stem: &str) -> Option<DecodedTexture> {
        self.load_4k_relative_texture_override(Path::new(sub).join(rel_stem))
    }

    /// Loads and decodes a texture according to the active `WorldTextureQuality` tier (`SH2-142`):
    ///
    /// - `prefer_sh2ee == false`: Strict 1:1 Vanilla PS2/PC (`data/` only, no `sh2e/` or 4K).
    /// - `prefer_sh2ee == true && !apply_4k`: SH2:EE HD (`sh2e/` -> `data/`).
    /// - `prefer_sh2ee == true && apply_4k`: 4K AI Master (`mods/sh2_4k_textures/` -> `sh2e/` -> `data/`).
    pub fn load_texture_for_quality(
        &self,
        relative_path: impl AsRef<Path>,
        prefer_sh2ee: bool,
        apply_4k: bool,
    ) -> Result<DecodedTexture, AssetError> {
        let rel = relative_path.as_ref();
        let clean_rel = rel
            .strip_prefix("data")
            .or_else(|_| rel.strip_prefix("sh2e"))
            .unwrap_or(rel);

        if !prefer_sh2ee {
            let path = self.resolve_in_data(clean_rel).ok_or_else(|| {
                AssetError::Io(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!(
                        "Vanilla texture not found in data/: {}",
                        clean_rel.display()
                    ),
                ))
            })?;
            let bytes = fs::read(&path)?;
            return decode_texture_bytes(&bytes, &path);
        }

        if apply_4k {
            if let Some(decoded) = self.load_4k_relative_texture_override(clean_rel) {
                return Ok(decoded);
            }
        }

        self.load_texture(clean_rel)
    }

    /// Relative candidate paths for the `Effect2` blood atlas (`data/pic/effect/bloodtex0.tbn2`,
    /// `data/etc/effect/bloodtex0.tbn2`, and `sh2e/effect/bloodtex0.tbn2` override).
    ///
    /// References:
    /// - `sh2pc.exe` `0x00690f28` (`data/pic/effect/bloodtex0.tbn2`)
    /// - `sh2pc.exe` `0x0069322c` (`data/etc/effect/bloodtex0.tbn2`)
    pub const BLOOD_TEXTURE_PATHS: [&'static str; 3] = [
        "effect/bloodtex0.tbn2",
        "pic/effect/bloodtex0.tbn2",
        "etc/effect/bloodtex0.tbn2",
    ];

    /// Loads and decodes `bloodtex0.tbn2` (`512x512` DXT5 blood pool, splatter, drop, and
    /// footprint atlas) honoring the active `WorldTextureQuality` tier and `sh2e` overrides.
    pub fn load_blood_texture(
        &self,
        prefer_sh2ee: bool,
        apply_4k: bool,
    ) -> Result<DecodedTexture, AssetError> {
        let candidates: &[&str] = if prefer_sh2ee {
            &Self::BLOOD_TEXTURE_PATHS
        } else {
            &Self::BLOOD_TEXTURE_PATHS[1..]
        };

        let mut last_err = None;
        for &rel in candidates {
            match self.load_texture_for_quality(rel, prefer_sh2ee, apply_4k) {
                Ok(tex) => return Ok(tex),
                Err(e) => last_err = Some(e),
            }
        }
        Err(last_err.unwrap_or_else(|| {
            AssetError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "bloodtex0.tbn2 not found",
            ))
        }))
    }

    /// Applies 4K AI Master texture overrides (`map/<tex_id>.dds` or `.png`, or `sh2_4k_textures.zip`) to a parsed [`MapFile`](crate::formats::map::MapFile),
    /// replacing any embedded texture where the 4K AI pack provides a higher-resolution surface.
    pub fn apply_4k_map_texture_overrides(&self, target_map: &mut crate::formats::map::MapFile) {
        let Some(root) = self.ai_4k_dir.as_ref() else {
            return;
        };
        let is_valid_source = (root.is_file() && root.extension().is_some_and(|e| e == "zip"))
            || root.join("map").is_dir()
            || root.join("sh2_4k_albedo.zip").is_file()
            || root.join("sh2_4k_textures.zip").is_file();
        if !is_valid_source {
            return;
        }

        let mut overridden_count = 0usize;

        // Collect all texture IDs referenced by materials or already embedded in the map,
        // skipping any `tex_id` listed in `exclude_map_tids` (`SH2-225`).
        let mut candidate_tids: Vec<u32> = target_map
            .textures
            .keys()
            .copied()
            .filter(|tid| !self.exclude_map_tids.contains(tid))
            .collect();
        for mat in &target_map.materials {
            let tid = mat.texture_id as u32;
            if tid != 0 && !self.exclude_map_tids.contains(&tid) && !candidate_tids.contains(&tid) {
                candidate_tids.push(tid);
            }
        }

        // Decode 4K AI Master PNG/DDS overrides in parallel with bounded concurrency (max 4 workers)
        // to cap transient decoded 4K RGBA8 RAM (~16 MB per 2048x2048 texture) (`SH2-181`).
        const MAX_4K_DECODE_WORKERS: usize = 4;
        let worker_count = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .min(MAX_4K_DECODE_WORKERS)
            .min(candidate_tids.len().max(1));
        let next_idx = std::sync::atomic::AtomicUsize::new(0);
        let decoded_entries: std::sync::Mutex<Vec<(u32, crate::formats::map::MapTexture)>> =
            std::sync::Mutex::new(Vec::new());

        std::thread::scope(|scope| {
            for _ in 0..worker_count {
                scope.spawn(|| loop {
                    let idx = next_idx.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if idx >= candidate_tids.len() {
                        break;
                    }
                    let tid = candidate_tids[idx];
                    // Prefer raw pre-compressed BC1/BC3 `.dds` (`SH2-219`) to avoid decoding
                    // 16 MB RGBA8 buffers for opaque textures; fall back to RGBA decode for
                    // `.png` overrides or BC7/unsupported DDS.
                    if let Some(dds) = self.load_4k_map_texture_dds(tid) {
                        let new_area = (dds.width as usize).saturating_mul(dds.height as usize);
                        if new_area > 0 {
                            if let (Some(kind), Some((_, _, level0))) =
                                (dds.format.dxt_kind(), dds.mip_levels.into_iter().next())
                            {
                                let map_kind = if kind == 1 {
                                    crate::formats::map::MapTexture::KIND_DXT1
                                } else {
                                    crate::formats::map::MapTexture::KIND_DXT5
                                };
                                if let Ok(mut guard) = decoded_entries.lock() {
                                    guard.push((
                                        tid,
                                        crate::formats::map::MapTexture {
                                            id: tid,
                                            width: dds.width as usize,
                                            height: dds.height as usize,
                                            kind: map_kind,
                                            data: level0,
                                        },
                                    ));
                                }
                                continue;
                            }
                        }
                    }
                    if let Some(decoded) = self.load_4k_map_texture_override(tid) {
                        let new_area = decoded.width.saturating_mul(decoded.height);
                        if new_area > 0 {
                            if let Ok(mut guard) = decoded_entries.lock() {
                                guard.push((
                                    tid,
                                    crate::formats::map::MapTexture {
                                        id: tid,
                                        width: decoded.width,
                                        height: decoded.height,
                                        kind: crate::formats::map::MapTexture::KIND_RGBA8,
                                        data: decoded.rgba,
                                    },
                                ));
                            }
                        }
                    }
                });
            }
        });

        if let Ok(entries) = decoded_entries.into_inner() {
            for (tid, mut map_tex) in entries {
                let existing = target_map.textures.get(&tid);
                let existing_area = existing
                    .map(|t| t.width.saturating_mul(t.height))
                    .unwrap_or(0);
                let new_area = map_tex.width.saturating_mul(map_tex.height);
                if new_area >= existing_area {
                    if let Some(van_tex) = existing {
                        // Skip vanilla cutout sanitization entirely when the 4K override is
                        // strictly opaque BC1 (`c0 > c1` in every block) or when the vanilla
                        // texture itself has no cutout (`alpha < 4`), keeping `map_tex` in
                        // compact pre-compressed BC1/BC3 form (`SH2-219`).
                        let up_is_strictly_opaque_bc1 = map_tex.kind
                            == crate::formats::map::MapTexture::KIND_DXT1
                            && is_opaque_bc1_blocks(&map_tex.data);
                        if !up_is_strictly_opaque_bc1 {
                            let van_is_opaque_bc1 = van_tex.kind
                                == crate::formats::map::MapTexture::KIND_DXT1
                                && is_opaque_bc1_blocks(&van_tex.data);
                            if !van_is_opaque_bc1 {
                                if let Ok(van_rgba) = van_tex.to_rgba() {
                                    let van_has_cutout =
                                        van_rgba.as_chunks::<4>().0.iter().any(|px| px[3] < 4);
                                    if van_has_cutout {
                                        if map_tex.kind
                                            != crate::formats::map::MapTexture::KIND_RGBA8
                                        {
                                            if let Ok(up_rgba) = map_tex.to_rgba() {
                                                map_tex.kind =
                                                    crate::formats::map::MapTexture::KIND_RGBA8;
                                                map_tex.data = up_rgba;
                                            }
                                        }
                                        if map_tex.kind
                                            == crate::formats::map::MapTexture::KIND_RGBA8
                                        {
                                            let up_has_alpha = map_tex
                                                .data
                                                .as_chunks::<4>()
                                                .0
                                                .iter()
                                                .any(|px| px[3] < 255);
                                            if up_has_alpha {
                                                Self::sanitize_4k_cutout_alpha_against_vanilla(
                                                    &mut map_tex.data,
                                                    map_tex.width,
                                                    map_tex.height,
                                                    &van_rgba,
                                                    van_tex.width,
                                                    van_tex.height,
                                                );
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    target_map.textures.insert(tid, map_tex);
                    overridden_count += 1;
                }
            }
        }
        if overridden_count > 0 {
            tracing::info!(
                "Applied {} 4K AI Master map texture overrides from {}",
                overridden_count,
                root.display()
            );
        }
    }

    /// Masks circular-wrap border bleed, zero-gutter atlas cross-seam bleed, and low-alpha AI/DXT5
    /// fringe in an upscaled 4K cutout texture against the original retail vanilla texture's exact
    /// alpha footprint.
    ///
    /// Only runs when `vanilla_rgba` actually contains transparent cutout texels (`alpha < 4`),
    /// leaving opaque/non-cutout world textures untouched. Each upscaled texel `(x, y)` maps to
    /// its containing vanilla texel `(vx, vy) = ((x * van_w) / up_w, (y * van_h) / up_h)`; if
    /// `vanilla_rgba` has `alpha == 0` at `(vx, vy)`, the upscaled alpha is zeroed so
    /// `MAP_ALPHA_TEST_THRESHOLD` (`0.5 / 255.0`, `SLUS_202.28` `TEST_1 = 0x5000d` / `sh2pc.exe`
    /// `D3DRS_ALPHAREF = 0`) cleanly discards transparent borders and zero-gutter atlas seams
    /// (such as `ob.map` `tid=4656` row `y=351 [a=0]` adjacent to `y=352 [a=255, #00FF00]` and
    /// column `x=64 [a=0]` adjacent to `x=63 [a=255]`) without hairline or chroma-key bleed.
    pub fn sanitize_4k_cutout_alpha_against_vanilla(
        upscaled_rgba_or_bgra: &mut [u8],
        up_w: usize,
        up_h: usize,
        vanilla_rgba: &[u8],
        van_w: usize,
        van_h: usize,
    ) {
        if up_w == 0
            || up_h == 0
            || van_w == 0
            || van_h == 0
            || upscaled_rgba_or_bgra.len() < up_w * up_h * 4
            || vanilla_rgba.len() < van_w * van_h * 4
        {
            return;
        }

        let van_has_cutout = vanilla_rgba.as_chunks::<4>().0.iter().any(|px| px[3] < 4);
        if !van_has_cutout {
            return;
        }

        for y in 0..up_h {
            let vy = ((y * van_h) / up_h).min(van_h - 1);
            let van_row = vy * van_w;
            let dst_row = y * up_w;

            for x in 0..up_w {
                let vx = ((x * van_w) / up_w).min(van_w - 1);
                if vanilla_rgba[(van_row + vx) * 4 + 3] == 0 {
                    upscaled_rgba_or_bgra[(dst_row + x) * 4 + 3] = 0;
                }
            }
        }
    }
}

/// Parses an optional newline-separated `exclude_map_tids.txt` denylist inside the 4K pack
/// directory (`#` comments and blank lines ignored), returning the set of `.map` `tex_id`s that
/// should skip 4K AI overrides (both albedo and paired 4K normal maps) and keep their
/// original/SH2:EE surface (`SH2-225`).
///
/// Note: `tools/texture_pipeline/text_textures_manifest.json` lists textures that have already
/// been cleanly re-upscaled with non-AI `Lanczos4 + Bounded CAS` and packaged inside the 4K ZIPs.
/// `exclude_map_tids.txt` is an independent, optional runtime escape hatch for quickly bypassing
/// newly spotted 4K overrides during playtesting without repackaging the ZIPs.
pub(super) fn load_exclude_map_tids_from_dir(
    ai_4k_dir: Option<&Path>,
) -> std::collections::HashSet<u32> {
    let mut out = std::collections::HashSet::new();
    let Some(root) = ai_4k_dir else {
        return out;
    };
    let dir = if root.is_file() {
        root.parent().unwrap_or(root)
    } else {
        root
    };
    let path = dir.join("exclude_map_tids.txt");
    let Ok(contents) = fs::read_to_string(&path) else {
        return out;
    };
    for line in contents.lines() {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if let Ok(tid) = trimmed.parse::<u32>() {
            out.insert(tid);
        }
    }
    out
}

#[cfg(test)]
mod exclude_tid_tests {
    use super::*;

    #[test]
    fn with_excluded_4k_map_tids_tracks_denylisted_ids() {
        let loader = TextureLoader::with_4k_dir("/nonexistent/data", None::<&str>, None::<&str>)
            .with_excluded_4k_map_tids([2492, 2493]);
        assert!(loader.is_4k_map_tid_excluded(2492));
        assert!(loader.is_4k_map_tid_excluded(2493));
        assert!(!loader.is_4k_map_tid_excluded(2494));
    }

    #[test]
    fn load_exclude_map_tids_from_dir_parses_comments_and_short_circuits_loaders() {
        let tmp_dir =
            std::env::temp_dir().join(format!("sh2_225_exclude_tids_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp_dir);
        let file_path = tmp_dir.join("exclude_map_tids.txt");
        fs::write(
            &file_path,
            "# Full line comment\n\n  2492  # ca28 newspaper\n2493\nnot_a_number\n-5\n",
        )
        .expect("write exclude_map_tids.txt");

        let parsed = load_exclude_map_tids_from_dir(Some(&tmp_dir));
        assert!(parsed.contains(&2492));
        assert!(parsed.contains(&2493));
        assert_eq!(parsed.len(), 2);

        let map_dir = tmp_dir.join("map");
        let _ = fs::create_dir_all(&map_dir);
        fs::write(map_dir.join("2493.dds"), b"DDS ").expect("write dummy dds");
        let loader = TextureLoader::with_4k_dir(&tmp_dir, None::<&str>, Some(&tmp_dir));
        assert!(loader.is_4k_map_tid_excluded(2493));
        assert!(loader.load_4k_map_texture_dds(2493).is_none());
        assert!(loader.load_4k_map_texture_override(2493).is_none());

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}

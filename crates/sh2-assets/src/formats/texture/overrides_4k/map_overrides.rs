use super::super::TextureLoader;
use crate::formats::dxt::is_opaque_bc1_blocks;

impl TextureLoader {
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
        // skipping any `tex_id` listed in `exclude_map_tids` (`SH2-225`) or tagged as an
        // SH2:EE `DXT4` grime-glass texture (`SH2-103`) whose alpha channel encodes the
        // `FlashlightReflection.cpp` specular roughness mask (`1 - a`).
        let mut candidate_tids: Vec<u32> = target_map
            .textures
            .iter()
            .filter(|(tid, tex)| !self.exclude_map_tids.contains(tid) && !tex.is_dxt4())
            .map(|(&tid, _)| tid)
            .collect();
        for mat in &target_map.materials {
            let tid = mat.texture_id as u32;
            let is_dxt4 = target_map
                .textures
                .get(&tid)
                .is_some_and(crate::formats::map::MapTexture::is_dxt4);
            if tid != 0
                && !is_dxt4
                && !self.exclude_map_tids.contains(&tid)
                && !candidate_tids.contains(&tid)
            {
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
                            if van_tex.is_fully_opaque() {
                                // Base retail `.map` texture is 100% opaque (`alpha == 255`
                                // everywhere, e.g. `ap22.map` door `tid=1998`/`1999`). Force the
                                // 4K override's alpha to `255` so DXT5 re-encode / upscale noise
                                // cannot trip `sh2pc.exe`'s `D3DRS_ALPHATESTENABLE = 1, AREF = 0`
                                // (`FUN_005b4cc0` `0x005b4cc0`) and punch holes in solid surfaces
                                // (`SH2-243`). Preserves compact pre-compressed BC3 in-place.
                                map_tex.force_opaque_alpha();
                            } else if let Ok(van_rgba) = van_tex.to_rgba() {
                                let van_has_cutout =
                                    van_rgba.as_chunks::<4>().0.iter().any(|px| px[3] < 4);
                                if van_has_cutout {
                                    if map_tex.kind != crate::formats::map::MapTexture::KIND_RGBA8 {
                                        if let Ok(up_rgba) = map_tex.to_rgba() {
                                            map_tex.kind =
                                                crate::formats::map::MapTexture::KIND_RGBA8;
                                            map_tex.data = up_rgba;
                                        }
                                    }
                                    if map_tex.kind == crate::formats::map::MapTexture::KIND_RGBA8 {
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

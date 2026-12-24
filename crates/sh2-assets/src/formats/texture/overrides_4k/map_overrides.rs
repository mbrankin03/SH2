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
                        let mut cached_van_rgba: Option<Vec<u8>> = None;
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
                                cached_van_rgba = Some(van_rgba);
                            }
                        }

                        // Repair AI-upscaled black-gutter seam bleed on packed `.map` atlases
                        // (`!wrap_u && !wrap_v`, e.g. `ap50.map` `tid=2121` split door number
                        // plates `201..210`, `SH2-377`). Keeps `map_tex` in compact pre-compressed
                        // BC1/BC3 whenever no white->black gutter transition is present.
                        let (wrap_u, wrap_v) = target_map.texture_uv_wrap_axes(tid);
                        if !wrap_u
                            && !wrap_v
                            && map_tex.width > van_tex.width
                            && map_tex.height > van_tex.height
                            && map_tex.width.is_multiple_of(van_tex.width)
                            && map_tex.height.is_multiple_of(van_tex.height)
                        {
                            let van_rgba_ref = if let Some(ref v) = cached_van_rgba {
                                Some(v.as_slice())
                            } else if let Ok(v) = van_tex.to_rgba() {
                                cached_van_rgba = Some(v);
                                cached_van_rgba.as_deref()
                            } else {
                                None
                            };
                            if let Some(van_rgba) = van_rgba_ref {
                                if super::gutter_repair::vanilla_has_white_gutter_edge(
                                    van_rgba,
                                    van_tex.width,
                                    van_tex.height,
                                ) {
                                    if map_tex.kind == crate::formats::map::MapTexture::KIND_RGBA8 {
                                        super::gutter_repair::repair_4k_black_gutter_bleed(
                                            &mut map_tex.data,
                                            map_tex.width,
                                            map_tex.height,
                                            van_rgba,
                                            van_tex.width,
                                            van_tex.height,
                                        );
                                    } else if let Ok(mut up_rgba) = map_tex.to_rgba() {
                                        if super::gutter_repair::repair_4k_black_gutter_bleed(
                                            &mut up_rgba,
                                            map_tex.width,
                                            map_tex.height,
                                            van_rgba,
                                            van_tex.width,
                                            van_tex.height,
                                        ) {
                                            map_tex.kind =
                                                crate::formats::map::MapTexture::KIND_RGBA8;
                                            map_tex.data = up_rgba;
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
    /// fringe in an upscaled 4K cutout texture against the original retail vanilla texture's
    /// bilinearly reconstructed alpha footprint (`SH2-149`, `SH2-315`).
    ///
    /// Only runs when `vanilla_rgba` actually contains transparent cutout texels (`alpha < 4`),
    /// leaving opaque/non-cutout world textures untouched. Each upscaled texel center `(x + 0.5,
    /// y + 0.5)` is mapped to continuous vanilla texel coordinates `(fx, fy) = ((x + 0.5) * van_w /
    /// up_w - 0.5, (y + 0.5) * van_h / up_h - 0.5)` clamped to `[0, van - 1]`, and bilinearly
    /// samples the vanilla binary alpha presence (`alpha > 0 ? 1.0 : 0.0`, matching PS2
    /// `SLUS_202.28` `shGs_InitDefaultRegsEnv` `0x001909e0` `TEST_1 = 0x5000d` `ATST = NOTEQUAL,
    /// AREF = 0` and `sh2pc.exe` `FUN_005b4cc0` `0x005b4cc0` `D3DRS_ALPHAFUNC = GREATER,
    /// D3DRS_ALPHAREF = 0`).
    ///
    /// Zeroing upscaled alpha wherever the bilinear vanilla presence is `< 0.5` (the exact midpoint
    /// isoline of `[0.0, 1.0]`):
    /// - Eliminates `4x4` nearest-neighbor stair-stepped blockiness on upscaled foliage/ground
    ///   cutouts (e.g. `ca11.map` `tid=2391` `4096x2048` fallen-leaf patch) by smoothly following
    ///   diagonal and curved contours.
    /// - Preserves exact zero-gutter horizontal/vertical atlas seam protection (e.g. `ob.map`
    ///   `tid=4656` row `y=351 [a=0]` adjacent to `y=352 [a=255, #00FF00]`, where every upscaled
    ///   row inside `y=351` has `fy <= 351.375` => bilinear presence `<= 0.375 < 0.5`).
    /// - Preserves intentional semi-transparent vanilla regions (`0 < alpha < 255`) because
    ///   presence is evaluated on `alpha > 0`, not raw alpha magnitude.
    pub fn sanitize_4k_cutout_alpha_against_vanilla(
        upscaled_rgba_or_bgra: &mut [u8],
        up_w: usize,
        up_h: usize,
        vanilla_rgba: &[u8],
        van_w: usize,
        van_h: usize,
    ) {
        let Some(up_len) = up_w.checked_mul(up_h).and_then(|n| n.checked_mul(4)) else {
            return;
        };
        let Some(van_len) = van_w.checked_mul(van_h).and_then(|n| n.checked_mul(4)) else {
            return;
        };
        if up_len == 0
            || van_len == 0
            || upscaled_rgba_or_bgra.len() < up_len
            || vanilla_rgba.len() < van_len
        {
            return;
        }

        let van_has_cutout = vanilla_rgba.as_chunks::<4>().0.iter().any(|px| px[3] < 4);
        if !van_has_cutout {
            return;
        }

        // Precompute horizontal bilinear sample coordinates `(x0, x1, tx)` once per column.
        let max_vx = (van_w - 1) as f32;
        let max_vy = (van_h - 1) as f32;
        let scale_x = van_w as f32 / up_w as f32;
        let scale_y = van_h as f32 / up_h as f32;
        let x_samples: Vec<(usize, usize, f32)> = (0..up_w)
            .map(|x| {
                let fx = ((x as f32 + 0.5) * scale_x - 0.5).clamp(0.0, max_vx);
                let x0 = fx.floor() as usize;
                let x1 = (x0 + 1).min(van_w - 1);
                (x0, x1, fx - x0 as f32)
            })
            .collect();

        for y in 0..up_h {
            let fy = ((y as f32 + 0.5) * scale_y - 0.5).clamp(0.0, max_vy);
            let y0 = fy.floor() as usize;
            let y1 = (y0 + 1).min(van_h - 1);
            let ty = fy - y0 as f32;
            let van_row0 = y0 * van_w;
            let van_row1 = y1 * van_w;
            let dst_row = y * up_w;

            for (x, &(x0, x1, tx)) in x_samples.iter().enumerate() {
                let a00 = f32::from(u8::from(vanilla_rgba[(van_row0 + x0) * 4 + 3] > 0));
                let a10 = f32::from(u8::from(vanilla_rgba[(van_row0 + x1) * 4 + 3] > 0));
                let a01 = f32::from(u8::from(vanilla_rgba[(van_row1 + x0) * 4 + 3] > 0));
                let a11 = f32::from(u8::from(vanilla_rgba[(van_row1 + x1) * 4 + 3] > 0));
                let top = a00 + (a10 - a00) * tx;
                let bot = a01 + (a11 - a01) * tx;
                let van_presence = top + (bot - top) * ty;
                if van_presence < 0.5 {
                    upscaled_rgba_or_bgra[(dst_row + x) * 4 + 3] = 0;
                }
            }
        }
    }
}

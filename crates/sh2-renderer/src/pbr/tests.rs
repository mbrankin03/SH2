//! Unit and retail-asset integration tests for `sh2-renderer::pbr` (`SH2-511`).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use sh2_assets::formats::map::{parse_map, MapMaterial};
use sh2_assets::formats::texture::TextureLoader;

use super::{
    blinn_phong_power_to_ggx_roughness, clamp_uv_to_subrect_inset, classify_map_texture_uv_layout,
    decouple_map_vertex_lighting, MapUvAtlasLayout, PbrMaterialResolver, PbrMaterialTier,
    UvSubRect, DEFAULT_DIELECTRIC_F0, DEFAULT_MATTE_METALLIC, DEFAULT_MATTE_ROUGHNESS,
    PBR_EMISSIVE_RULES_NAME, PBR_SIDECAR_DIR_NAME, PBR_SIDECAR_MANIFEST_NAME,
};
use crate::context::prepare_4k_map_normal_cpu_for_layout;
use crate::light::SpotlightUniforms;
use crate::pipeline::GeometryPipeline;

fn retail_data_dir() -> Option<PathBuf> {
    let p = PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data");
    p.exists().then_some(p)
}

fn retail_sh2e_dir() -> Option<PathBuf> {
    let p = PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/sh2e");
    p.exists().then_some(p)
}

fn make_mat(mode: u16, texture_id: u16, color: u32, specularity: f32) -> MapMaterial {
    MapMaterial {
        mode,
        texture_id,
        color,
        overlay: 0xff00_0000,
        specularity,
    }
}

#[test]
fn tier1_sidecar_manifest_specificity_and_graceful_absence() {
    // Missing mods directory falls back gracefully to Tier 2/3.
    let missing = PathBuf::from("/nonexistent_sh2_pbr_mods_dir_test_511");
    let empty_res = PbrMaterialResolver::from_mods_dir(&missing);
    assert_eq!(empty_res.override_count(), 0);
    assert_eq!(empty_res.emissive_rule_count(), 0);

    // Temp sidecar pack under `temp_dir()`.
    let root =
        std::env::temp_dir().join(format!("sh2_511_pbr_sidecar_test_{}", std::process::id()));
    let sidecar_dir = root.join(PBR_SIDECAR_DIR_NAME);
    std::fs::create_dir_all(&sidecar_dir).expect("create temp sidecar dir");
    let manifest_json = r#"{
        "version": 1,
        "materials": [
            {
                "texture_id": 2497,
                "roughness": 0.42,
                "metallic": 0.1,
                "f0": 0.05,
                "textures": { "normal": "normals/2497_n.png" }
            },
            {
                "room": "er01",
                "texture_id": 2497,
                "roughness": 0.18,
                "metallic": 0.85,
                "textures": { "roughness": "rough/er01_2497_r.png" }
            },
            {
                "room": "er01",
                "material_index": 3,
                "texture_id": 2497,
                "roughness": 0.12,
                "metallic": 0.0,
                "emissive_rgb": [1.0, 0.2, 0.1],
                "emissive_strength": 3.5
            },
            {
                "room": "ap108",
                "material_index": 14,
                "texture_id": 1930,
                "emissive_strength": 2.25
            }
        ]
    }"#;
    let emissive_json = r#"[
        {
            "label": "red_save_square",
            "room": "ap",
            "texture_id": 9001,
            "shader_mode": 0,
            "emissive_rgb": [0.9, 0.05, 0.05],
            "emissive_strength": 2.5
        }
    ]"#;
    std::fs::write(sidecar_dir.join(PBR_SIDECAR_MANIFEST_NAME), manifest_json)
        .expect("write manifest");
    std::fs::write(sidecar_dir.join(PBR_EMISSIVE_RULES_NAME), emissive_json)
        .expect("write emissive rules");

    let resolver = PbrMaterialResolver::from_mods_dir(&root);
    assert_eq!(resolver.override_count(), 4);
    assert_eq!(resolver.emissive_rule_count(), 1);

    // 1. Generic tid match (`cb05`, mat 0, tid 2497).
    let mat = make_mat(1, 2497, 0xff80_4020, 0.0);
    let r_tid =
        resolver.resolve_map_material("cb05", 0, &mat, MapUvAtlasLayout::MultiSubRectPacked, false);
    assert_eq!(r_tid.tier, PbrMaterialTier::SidecarOverride);
    assert!((r_tid.roughness - 0.42).abs() < 1e-6);
    assert!((r_tid.metallic - 0.1).abs() < 1e-6);
    assert!((r_tid.f0 - 0.05).abs() < 1e-6);
    assert!(r_tid.has_4k_normal_map);
    assert!(!r_tid.roughness_from_normal_alpha);
    assert_eq!(
        r_tid.sidecar_textures.normal,
        Some(sidecar_dir.join("normals/2497_n.png"))
    );

    // 2. Room + tid beats generic tid (`er01`, mat 1, tid 2497).
    let r_room_tid = resolver.resolve_map_material(
        "bg/er/er01.MAP",
        1,
        &mat,
        MapUvAtlasLayout::SingleRect,
        true,
    );
    assert_eq!(r_room_tid.tier, PbrMaterialTier::SidecarOverride);
    assert!((r_room_tid.roughness - 0.18).abs() < 1e-6);
    assert!((r_room_tid.metallic - 0.85).abs() < 1e-6);
    assert!(!r_room_tid.roughness_from_normal_alpha);

    // 3. Room + mat_index + tid beats room + tid (`er01`, mat 3, tid 2497).
    let r_exact =
        resolver.resolve_map_material("er01", 3, &mat, MapUvAtlasLayout::SingleRect, true);
    assert_eq!(r_exact.tier, PbrMaterialTier::SidecarOverride);
    assert!((r_exact.roughness - 0.12).abs() < 1e-6);
    assert_eq!(r_exact.emissive_rgb, [1.0, 0.2, 0.1]);
    assert!((r_exact.emissive_strength - 3.5).abs() < 1e-6);

    // 4. Emissive rule fires on prefix `"ap"` matching `"ap10"`.
    let save_mat = make_mat(0, 9001, 0xffff_ffff, 0.0);
    let r_emissive =
        resolver.resolve_map_material("ap10", 0, &save_mat, MapUvAtlasLayout::SingleRect, false);
    assert_eq!(r_emissive.tier, PbrMaterialTier::HeuristicSynthesis);
    assert_eq!(r_emissive.emissive_rgb, [0.9, 0.05, 0.05]);
    assert!((r_emissive.emissive_strength - 2.5).abs() < 1e-6);

    // 5. Tier 1 `emissive_strength` without `emissive_rgb` preserves Tier 2 `mode == 3` RGB.
    let mode3 = make_mat(3, 1930, 0xff00_0000, 0.0);
    let r_scaled_m3 =
        resolver.resolve_map_material("ap108", 14, &mode3, MapUvAtlasLayout::SingleRect, false);
    assert_eq!(r_scaled_m3.tier, PbrMaterialTier::SidecarOverride);
    assert_eq!(r_scaled_m3.emissive_rgb, [1.0, 1.0, 1.0]);
    assert!((r_scaled_m3.emissive_strength - 2.25).abs() < 1e-6);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn tier2_heuristics_and_tier3_matte_fallback_and_c26_separation() {
    let resolver = PbrMaterialResolver::empty();

    // Tier 2: `mode & 0xff == 2` with `specularity = 50.0` (233 / 252 retail specular mats).
    let spec_mat = make_mat(2, 3336, 0xffcc_9966, 50.0);
    let r_spec =
        resolver.resolve_map_material("er01", 4, &spec_mat, MapUvAtlasLayout::Wrapping, true);
    let expected_r = blinn_phong_power_to_ggx_roughness(50.0);
    assert_eq!(r_spec.tier, PbrMaterialTier::HeuristicSynthesis);
    assert!((r_spec.roughness - expected_r).abs() < 1e-6);
    assert!(expected_r > 0.40 && expected_r < 0.50);
    assert!(r_spec.uses_c26_tint);
    assert!(!r_spec.uses_baked_vertex_radiance);
    assert_eq!(r_spec.base_color_tint, spec_mat.diffuse_rgba_f32());
    assert!(r_spec.has_4k_normal_map);
    assert!(r_spec.roughness_from_normal_alpha);

    // Tier 2: `mode == 3` halogen fixture.
    let mode3 = make_mat(3, 1930, 0xff00_0000, 0.0);
    let r_m3 =
        resolver.resolve_map_material("ap108", 14, &mode3, MapUvAtlasLayout::SingleRect, false);
    assert_eq!(r_m3.tier, PbrMaterialTier::HeuristicSynthesis);
    assert_eq!(r_m3.emissive_rgb, [1.0, 1.0, 1.0]);
    assert_eq!(r_m3.emissive_strength, 1.0);
    assert!(!r_m3.uses_c26_tint);
    assert!(r_m3.uses_baked_vertex_radiance);
    assert_eq!(r_m3.base_color_tint, [1.0, 1.0, 1.0, 1.0]);

    // Tier 3: `mode == 0` with no rule stays non-emissive matte dielectric (`0.85/0.0/0.04`).
    let mode0 = make_mat(0, 1862, 0xff88_8888, 0.0);
    let r_m0 = resolver.resolve_map_material(
        "ap01",
        17,
        &mode0,
        MapUvAtlasLayout::MultiSubRectPacked,
        true,
    );
    assert_eq!(r_m0.tier, PbrMaterialTier::MatteFallback);
    assert_eq!(r_m0.roughness, DEFAULT_MATTE_ROUGHNESS);
    assert_eq!(r_m0.metallic, DEFAULT_MATTE_METALLIC);
    assert_eq!(r_m0.f0, DEFAULT_DIELECTRIC_F0);
    assert_eq!(r_m0.emissive_strength, 0.0);
    assert!(!r_m0.has_4k_normal_map);

    // Tier 3: untextured `mode == 4` keeps baked `v5` flag and ignores black `c26 = 0xff000000`.
    let untex_m4 = make_mat(4, 0, 0xff00_0000, 0.0);
    let r_m4 =
        resolver.resolve_map_material("er01", 0, &untex_m4, MapUvAtlasLayout::SingleRect, false);
    assert_eq!(r_m4.tier, PbrMaterialTier::MatteFallback);
    assert!(r_m4.is_untextured);
    assert!(!r_m4.uses_c26_tint);
    assert!(r_m4.uses_baked_vertex_radiance);
    assert_eq!(r_m4.base_color_tint, [1.0, 1.0, 1.0, 1.0]);
    assert_eq!(r_m4.roughness, 0.85);
    assert_eq!(r_m4.metallic, 0.0);
    assert_eq!(r_m4.f0, 0.04);
}

#[test]
fn decouple_map_vertex_lighting_matches_vs_1_to_8_modes() {
    let v5 = [0.25, 0.35, 0.45];
    let c26 = [0.80, 0.60, 0.40];

    for mode in [1u32, 2, 6] {
        let on = decouple_map_vertex_lighting(mode, v5, c26, true);
        let off = decouple_map_vertex_lighting(mode, v5, c26, false);
        assert_eq!(on.c26_tint_rgb, c26);
        assert_eq!(off.c26_tint_rgb, c26);
        assert_eq!(on.baked_vertex_radiance_rgb, [1.0, 1.0, 1.0]);
    }

    for mode in [4u32, 5, 7] {
        let off = decouple_map_vertex_lighting(mode, v5, c26, false);
        assert_eq!(off.c26_tint_rgb, [1.0, 1.0, 1.0]);
        assert_eq!(off.baked_vertex_radiance_rgb, v5);

        let on = decouple_map_vertex_lighting(mode, v5, c26, true);
        assert_eq!(on.c26_tint_rgb, [1.0, 1.0, 1.0]);
        assert_eq!(on.baked_vertex_radiance_rgb, [0.0, 0.0, 0.0]);
    }

    assert_eq!(
        decouple_map_vertex_lighting(0, v5, c26, true).baked_vertex_radiance_rgb,
        [1.0, 1.0, 1.0]
    );
    assert_eq!(
        decouple_map_vertex_lighting(3, v5, c26, true).baked_vertex_radiance_rgb,
        v5
    );
}

#[test]
fn clamp_uv_to_subrect_inset_prevents_border_bleed() {
    let rect = UvSubRect {
        min_u: 0.25,
        min_v: 0.50,
        max_u: 0.75,
        max_v: 1.00,
        triangle_count: 2,
    };
    let clamped = clamp_uv_to_subrect_inset([0.0, 1.2], rect, 512, 512);
    let half = 0.5 / 512.0;
    assert!((clamped[0] - (0.25 + half)).abs() < 1e-6);
    assert!((clamped[1] - (1.00 - half)).abs() < 1e-6);

    let tiny = UvSubRect {
        min_u: 0.5000,
        min_v: 0.5000,
        max_u: 0.5005,
        max_v: 0.5005,
        triangle_count: 1,
    };
    let mid = clamp_uv_to_subrect_inset([0.0, 1.0], tiny, 512, 512);
    assert!((mid[0] - 0.50025).abs() < 1e-6);
    assert!((mid[1] - 0.50025).abs() < 1e-6);
}

#[test]
fn atlas_classifier_rejects_non_finite_unreferenced_and_corner_pinch() {
    use sh2_assets::formats::map::{BatchGroup, MapBatch, MapFile};
    let batch = |uvs: Vec<[f32; 2]>, indices: Vec<u32>| MapBatch {
        group: BatchGroup::Opaque,
        material_index: 0,
        geo_id: 0,
        bounds_min: [0.0; 3],
        bounds_max: [0.0; 3],
        positions: vec![[0.0; 3]; uvs.len()],
        colors: vec![[255; 4]; uvs.len()],
        normals: vec![[0.0, 1.0, 0.0]; uvs.len()],
        uvs,
        indices,
    };
    let nan_map = MapFile {
        name: "nan".into(),
        materials: vec![make_mat(1, 42, 0xffff_ffff, 0.0)],
        textures: HashMap::new(),
        batches: vec![batch(
            vec![[f32::NAN, 0.0], [0.5, 0.5], [1.0, 0.0]],
            vec![0, 1, 2],
        )],
    };
    let a = classify_map_texture_uv_layout(&nan_map, 42);
    assert_eq!(a.layout, MapUvAtlasLayout::Unreferenced);
    assert_eq!(a.component_count, 0);
    assert!(a.layout.suppresses_whole_atlas_normal());
    assert!(classify_map_texture_uv_layout(&nan_map, 0)
        .layout
        .suppresses_whole_atlas_normal());

    // Two quads touching only at `(0.5, 0.5)` must classify `MultiSubRectPacked`.
    let pinch_map = MapFile {
        name: "pinch".into(),
        materials: vec![make_mat(1, 77, 0xffff_ffff, 0.0)],
        textures: HashMap::new(),
        batches: vec![batch(
            vec![
                [0.0, 0.0],
                [0.5, 0.0],
                [0.5, 0.5],
                [0.0, 0.5],
                [0.5, 0.5],
                [1.0, 0.5],
                [1.0, 1.0],
                [0.5, 1.0],
            ],
            vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
        )],
    };
    let p = classify_map_texture_uv_layout(&pinch_map, 77);
    assert_eq!(p.layout, MapUvAtlasLayout::MultiSubRectPacked);
    assert_eq!(p.component_count, 2);
}

#[test]
fn uniform_and_shader_guard_default_strictly_inactive() {
    let mut u = SpotlightUniforms::default();
    assert_eq!(u.char_light_flags[2], 0.0);
    assert_eq!(u.char_light_flags[3], 0.0);
    u.set_decouple_baked_vertex_lighting(true);
    assert_eq!(u.char_light_flags[2], 0.0, "must leave .z free for SH2-513");
    assert_eq!(u.char_light_flags[3], 1.0);
    u.set_decouple_baked_vertex_lighting(false);
    assert_eq!(u.char_light_flags[3], 0.0);

    let wgsl = GeometryPipeline::WGSL_SHADER;
    assert!(wgsl.contains("spotlight.char_light_flags.w > 0.5"));
    assert!(!wgsl.contains("char_light_flags.z > 0.5"));
    assert!(wgsl.contains("baked_v5_term"));
}

#[test]
fn retail_map_uv_classifier_and_full_corpus_stats() {
    let Some(data_dir) = retail_data_dir() else {
        return;
    };
    let loader = TextureLoader::new(&data_dir, retail_sh2e_dir().as_deref());

    // Known SH2-361 packed atlases must remain classified `MultiSubRectPacked` and suppressed.
    for (rel, stem, tid) in [
        ("bg/cb/cb05.map", "cb05", 2497u32),
        ("bg/cb/cb52.map", "cb52", 2497u32),
        ("bg/ap/ap92.map", "ap92", 2290u32),
    ] {
        let bytes = std::fs::read(data_dir.join(rel)).expect("read retail .map");
        let map = parse_map(&bytes, stem).expect("parse retail .map");
        let analysis = classify_map_texture_uv_layout(&map, tid);
        assert_eq!(
            analysis.layout,
            MapUvAtlasLayout::MultiSubRectPacked,
            "{stem} tid={tid} must stay MultiSubRectPacked (components={})",
            analysis.component_count
        );
        assert!(analysis.layout.suppresses_whole_atlas_normal());
        assert!(
            prepare_4k_map_normal_cpu_for_layout(&loader, tid, false, true, analysis.layout)
                .is_none(),
            "{stem} tid={tid} must remain suppressed in prepare_4k_map_normal_cpu_for_layout"
        );
    }

    // Corner-pinch / T-junction sheets caught by UV-edge connectivity (previously false `SingleRect`).
    for (rel, stem, tid) in [
        ("bg/hp/hp162.map", "hp162", 6330u32),
        ("bg/hp/hp178.map", "hp178", 3700u32),
        ("bg/ca/ca10.map", "ca10", 2386u32),
    ] {
        let map =
            parse_map(&std::fs::read(data_dir.join(rel)).expect("read"), stem).expect("parse");
        let a = classify_map_texture_uv_layout(&map, tid);
        assert_eq!(
            a.layout,
            MapUvAtlasLayout::MultiSubRectPacked,
            "{stem} tid={tid} corner-pinched sheet must classify MultiSubRectPacked"
        );
    }

    // Known single-rect `[0, 1]` retail surface (`hp01.map` `tid=6224`).
    let hp01 = parse_map(
        &std::fs::read(data_dir.join("bg/hp/hp01.map")).expect("read hp01"),
        "hp01",
    )
    .expect("parse hp01");
    let hp_single = classify_map_texture_uv_layout(&hp01, 6224);
    assert_eq!(hp_single.layout, MapUvAtlasLayout::SingleRect);
    assert_eq!(hp_single.component_count, 1);
    assert!(!hp_single.layout.suppresses_whole_atlas_normal());
    if loader.load_4k_normal_dds_for_mode(6224, false).is_some()
        || loader.load_4k_normal_map_for_mode(6224, false).is_some()
    {
        assert!(
            prepare_4k_map_normal_cpu_for_layout(&loader, 6224, false, true, hp_single.layout)
                .is_some(),
            "single-rect hp01 tid=6224 must be unblocked for 4K PBR normals"
        );
    }

    // Full retail `data/bg/**/*.map` corpus scan.
    let bg_root = data_dir.join("bg");
    let mut map_paths = Vec::new();
    for entry in std::fs::read_dir(&bg_root).expect("read data/bg") {
        let dir = entry.expect("dir entry").path();
        if !dir.is_dir() {
            continue;
        }
        for file in std::fs::read_dir(&dir).expect("read subdir") {
            let p = file.expect("file entry").path();
            if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("map")) {
                map_paths.push(p);
            }
        }
    }
    map_paths.sort();

    let mut pair_counts: HashMap<MapUvAtlasLayout, usize> = HashMap::new();
    let mut all_tids: HashSet<u32> = HashSet::new();
    let mut wrap_tids: HashSet<u32> = HashSet::new();
    let mut multi_tids: HashSet<u32> = HashSet::new();
    let (mut max_tex_w, mut max_tex_h) = (0usize, 0usize);
    let (mut mode2_count, mut mode2_spec_count, mut non_mode2_spec_count, mut mode3_count) =
        (0usize, 0usize, 0usize, 0usize);

    for path in &map_paths {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("map");
        let Ok(map) = parse_map(&bytes, stem) else {
            continue;
        };
        let mut seen = HashSet::new();
        for mat in &map.materials {
            let bm = mat.mode & 0xff;
            if bm == 2 {
                mode2_count += 1;
                if mat.specularity != 0.0 {
                    mode2_spec_count += 1;
                }
            } else {
                if mat.specularity != 0.0 {
                    non_mode2_spec_count += 1;
                }
                if bm == 3 {
                    mode3_count += 1;
                }
            }
            let tid = u32::from(mat.texture_id);
            if tid == 0 || !seen.insert(tid) {
                continue;
            }
            if let Some(tex) = map.textures.get(&tid) {
                max_tex_w = max_tex_w.max(tex.width);
                max_tex_h = max_tex_h.max(tex.height);
            }
            let a = classify_map_texture_uv_layout(&map, tid);
            *pair_counts.entry(a.layout).or_insert(0) += 1;
            if a.component_count == 0 {
                continue;
            }
            all_tids.insert(tid);
            match a.layout {
                MapUvAtlasLayout::Wrapping => {
                    wrap_tids.insert(tid);
                }
                MapUvAtlasLayout::MultiSubRectPacked | MapUvAtlasLayout::Unreferenced => {
                    multi_tids.insert(tid);
                }
                MapUvAtlasLayout::SingleRect => {}
            }
        }
    }

    assert_eq!(mode2_count, 252);
    assert_eq!(mode2_spec_count, 252);
    assert_eq!(non_mode2_spec_count, 0);
    assert_eq!(mode3_count, 12);
    assert!(
        max_tex_w <= 1024 && max_tex_h <= 1024,
        "UV_CONNECTIVITY_QUANT=2048 assumes <=1024px native .map sheets, got {max_tex_w}x{max_tex_h}"
    );

    let never_wrap: HashSet<u32> = all_tids.difference(&wrap_tids).copied().collect();
    let single_only_count = never_wrap.difference(&multi_tids).count();
    let multi_count = never_wrap.intersection(&multi_tids).count();
    let wrap_count = wrap_tids.len();
    let total = all_tids.len().max(1);
    eprintln!(
        "[SH2-511 Corpus] maps={} max_native_dim={}x{} unique_tids={} wrap={} ({:.1}%) single_rect_only={} ({:.1}%) multi_sub_rect_packed={} ({:.1}%) unblocked_total={} ({:.1}%) mode2_spec={}/{} mode3={} pairs={pair_counts:?}",
        map_paths.len(),
        max_tex_w,
        max_tex_h,
        all_tids.len(),
        wrap_count,
        100.0 * wrap_count as f64 / total as f64,
        single_only_count,
        100.0 * single_only_count as f64 / total as f64,
        multi_count,
        100.0 * multi_count as f64 / total as f64,
        wrap_count + single_only_count,
        100.0 * (wrap_count + single_only_count) as f64 / total as f64,
        mode2_spec_count,
        mode2_count,
        mode3_count,
    );

    assert!(
        single_only_count > 0,
        "corpus must contain single-rect TIDs"
    );
    assert!(wrap_count + single_only_count > wrap_count);
}

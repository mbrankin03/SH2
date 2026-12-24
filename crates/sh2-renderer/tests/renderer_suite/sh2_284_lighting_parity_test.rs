//! Deterministic 1:1 parity unit tests for **SH2-284**:
//! 1. `screen_fog` RGB tint modulation (`fog_view_screen_fog` `0x0016c1c0:2704`,
//!    `sh2pc.exe` `FUN_00486fc0` `D3DTOP_MODULATE2X` & `FUN_00487210:4366`).
//! 2. Per-model/per-material SH2:EE `SpecularFix` (`Patches/Specular.cpp:68-100`) preserving
//!    Maria's eyes (`_mar` mat `3` / `dmr` mat `1`) at `1.0` while halving other character parts.
//! 3. `VideoOptions::default().grain_intensity == 100` (`DAT_002adb52 = 0x60` `32/128` PS2 weight).
//! 4. `sh2shd_get_shape_no` (`0x0018e0e0`) + all 9 per-species selectors (`0x0018e290..0x0018ee60`),
//!    `sh2shd_make_reftag_pool_char_p_maria` (`0x0018c420`), and
//!    `sh2shd_make_reftag_pool_outdoor_for_parallel` / `sh2shd_renew_outdoor_man_for_parallel`
//!    (`0x001a11d0` / `0x001a1a90`).

use std::collections::HashSet;

use glam::{Mat4, Vec3};
use sh2_assets::formats::kg::{KgBoundingSphere, KgFile, KgPart, KgStrip, KgStripGeometry};
use sh2_assets::formats::mdls::{ModelFile, ModelPrimitive};
use sh2_core::config::VideoOptions;
use sh2_renderer::fog::{modulate_screen_fog_rgb, ScreenFogPipeline};
use sh2_renderer::shadow::{
    sh2shd_get_shape_no, sh2shd_get_shape_no_edb, sh2shd_get_shape_no_jms, sh2shd_get_shape_no_mar,
    sh2shd_get_shape_no_mkn, sh2shd_get_shape_no_nse, sh2shd_get_shape_no_oni,
    sh2shd_get_shape_no_p_mar, sh2shd_get_shape_no_red, sh2shd_get_shape_no_scu,
    sh2shd_make_reftag_pool_char_p_maria, sh2shd_make_reftag_pool_outdoor_for_parallel,
    sh2shd_remap_p_maria_bone_id, sh2shd_renew_outdoor_man_for_parallel, OutdoorParallelStripKind,
    OUTDOOR_STRIP_TYPE3_MIN_EXTRUDE_MM, OUTDOOR_STRIP_TYPE4_MIN_EXTRUDE_MM,
};
use sh2_renderer::skeletal::{
    is_james_model_name, pack_aligned_material_buffer_for_model_named, SkeletalMaterialUniforms,
};

#[test]
fn screen_fog_rgb_tint_modulates_fog_color_2x_and_clamps() {
    // Neutral mid-grey texel (0.5) * warm amber fog color [0.8, 0.4, 0.2] * 2.0 == [0.8, 0.4, 0.2]
    let tinted = modulate_screen_fog_rgb(0.5, [0.8, 0.4, 0.2]);
    assert!((tinted[0] - 0.8).abs() < 1e-6);
    assert!((tinted[1] - 0.4).abs() < 1e-6);
    assert!((tinted[2] - 0.2).abs() < 1e-6);

    // Clamps cleanly at 1.0 under D3DTOP_MODULATE2X / GS TFX=MODULATE
    let clamped = modulate_screen_fog_rgb(0.9, [0.8, 0.7, 0.3]);
    assert_eq!(clamped[0], 1.0);
    assert_eq!(clamped[1], 1.0);
    assert!((clamped[2] - 0.54).abs() < 1e-6);

    // WGSL shader must modulate by `fog.particle_color.rgb` (`fogSetColor` `_DAT_0058153c`
    // normalized in PS2 GS `/ 128.0` units, distinct from indoor black `FOGCOL`, `SH2-389`).
    assert!(
        ScreenFogPipeline::WGSL_SHADER
            .contains("vec3<f32>(screen_fog_texel) * fog.particle_color.rgb"),
        "ScreenFogPipeline WGSL must modulate screen_fog_rgb by fog.particle_color.rgb"
    );
}

#[test]
fn video_options_default_grain_intensity_is_100_ps2_authentic() {
    let v = VideoOptions::default();
    assert_eq!(
        v.grain_intensity, 100,
        "Default grain_intensity must be 100 for 1:1 PS2 DAT_002adb52 = 0x60 (32/128 weight)"
    );
}

#[test]
fn per_model_material_specular_preserves_maria_eyes_and_detects_james() {
    assert!(is_james_model_name("data/chr/jms/hhh_jms.mdl"));
    assert!(is_james_model_name("rlll_jms"));
    assert!(!is_james_model_name("data/chr/mar/hhh_mar.mdl"));
    assert!(!is_james_model_name("data/chr/scu/scu.mdl"));

    let mut model = ModelFile {
        chara_id: 0,
        bone_count: 1,
        parents: vec![255],
        initial_matrices: vec![Mat4::IDENTITY.to_cols_array_2d()],
        inv_initial_matrices: vec![Mat4::IDENTITY.to_cols_array_2d()],
        pairs: Vec::new(),
        pair_matrices: Vec::new(),
        primitives: (0..4)
            .map(|_| ModelPrimitive {
                bone_indices: vec![0],
                pair_indices: vec![],
                texture_index: 0,
                start: 0,
                length: 0,
                pose_index: 0,
                material_type: 4,
                backface_culling: 1,
                specular: [128.0, 128.0, 128.0],
                specular_scale: 3.25,
                diffuse: [1.0, 1.0, 1.0],
                ambient: [0.5, 0.5, 0.5],
                envmap_coeff: 0,
                is_transparent: false,
            })
            .collect(),
        strip_indices: Vec::new(),
        vertices: Default::default(),
        textures: Default::default(),
        dxt4_texture_ids: Default::default(),
        clusters: Vec::new(),
    };

    let (mar_bytes, mar_offsets) =
        pack_aligned_material_buffer_for_model_named(&model, "data/chr/mar/hhh_mar.mdl", 256);
    let elem = std::mem::size_of::<SkeletalMaterialUniforms>();
    for (idx, &off) in mar_offsets.iter().enumerate() {
        let off = off as usize;
        let mat: &SkeletalMaterialUniforms = bytemuck::from_bytes(&mar_bytes[off..off + elem]);
        let expected = if idx == 3 { 1.0 } else { 0.5 };
        assert!(
            (mat._reserved[2] - expected).abs() < 1e-6,
            "Maria prim {idx} expected spec scale {expected}, got {}",
            mat._reserved[2]
        );
    }

    // `dmr` item model keeps material index 1 at 1.0
    model.primitives.truncate(2);
    let (dmr_bytes, dmr_offsets) =
        pack_aligned_material_buffer_for_model_named(&model, "data/chr/item/dmr.mdl", 256);
    let dmr0: &SkeletalMaterialUniforms =
        bytemuck::from_bytes(&dmr_bytes[dmr_offsets[0] as usize..dmr_offsets[0] as usize + elem]);
    let dmr1: &SkeletalMaterialUniforms =
        bytemuck::from_bytes(&dmr_bytes[dmr_offsets[1] as usize..dmr_offsets[1] as usize + elem]);
    assert!((dmr0._reserved[2] - 0.5).abs() < 1e-6);
    assert!((dmr1._reserved[2] - 1.0).abs() < 1e-6);

    // James has all primitives at 0.5 in Enhanced mode
    let (jms_bytes, jms_offsets) =
        pack_aligned_material_buffer_for_model_named(&model, "data/chr/jms/hhh_jms.mdl", 256);
    let jms0: &SkeletalMaterialUniforms =
        bytemuck::from_bytes(&jms_bytes[jms_offsets[0] as usize..jms_offsets[0] as usize + elem]);
    assert!((jms0._reserved[2] - 0.5).abs() < 1e-6);
}

#[test]
fn sh2shd_all_nine_pose_selectors_are_exact_bijections_and_p_maria_remaps_match() {
    type ShapeSelectorFn = fn(u16) -> Option<u8>;
    let species_cases: &[(u16, usize, ShapeSelectorFn)] = &[
        (0x100, 16, sh2shd_get_shape_no_jms),
        (0x103, 16, sh2shd_get_shape_no_jms),
        (0x105, 17, sh2shd_get_shape_no_p_mar),
        (0x106, 17, sh2shd_get_shape_no_mar),
        (0x200, 16, sh2shd_get_shape_no_scu),
        (0x201, 13, sh2shd_get_shape_no_mkn),
        (0x205, 14, sh2shd_get_shape_no_edb),
        (0x207, 17, sh2shd_get_shape_no_nse),
        (0x20b, 17, sh2shd_get_shape_no_nse),
        (0x208, 16, sh2shd_get_shape_no_red),
        (0x209, 17, sh2shd_get_shape_no_oni),
    ];

    for &(chara_id, expected_count, direct_fn) in species_cases {
        let mut seen = HashSet::new();
        for bone_id in 0..=64u16 {
            let dispatched = sh2shd_get_shape_no(chara_id, bone_id);
            let direct = direct_fn(bone_id);
            assert_eq!(
                dispatched, direct,
                "mismatch for chara {chara_id:#x} bone {bone_id:#x}"
            );
            if let Some(shape) = dispatched {
                assert!(
                    usize::from(shape) < expected_count,
                    "shape {shape} out of range for chara {chara_id:#x}"
                );
                assert!(
                    seen.insert(shape),
                    "duplicate shape {shape} for chara {chara_id:#x}"
                );
            }
        }
        assert_eq!(
            seen.len(),
            expected_count,
            "chara {chara_id:#x} must map exactly {expected_count} unique shapes"
        );
    }

    // Unsupported chara_id returns None (-1 in SLUS_202.28 0x0018e0e0)
    assert_eq!(sh2shd_get_shape_no(0x999, 0x00), None);

    // Every NPC Maria (`0x106`) bone remapped by `sh2shd_remap_p_maria_bone_id` must produce
    // the EXACT SAME shape index under `sh2shd_get_shape_no_p_mar`!
    for npc_bone in 0..=64u16 {
        if let Some(npc_shape) = sh2shd_get_shape_no_mar(npc_bone) {
            let p_bone = sh2shd_remap_p_maria_bone_id(npc_bone);
            assert_eq!(
                sh2shd_get_shape_no_p_mar(p_bone),
                Some(npc_shape),
                "p_maria remap {npc_bone:#x} -> {p_bone:#x} must preserve shape {npc_shape}"
            );
        }
    }

    // Build synthetic Maria `.kg1` with mixed strip types (4, 5, 6) and verify `sh2shd_make_reftag_pool_char_p_maria`
    let kg = KgFile {
        header_flags: 0,
        header_type: 0,
        parts: vec![
            KgPart {
                bone_or_object_id: 0x1e, // remaps to 0x16 -> shape 0
                bounding_sphere: KgBoundingSphere::default(),
                world_matrix: Mat4::IDENTITY.to_cols_array_2d(),
                strips: vec![
                    KgStrip {
                        vertex_count: 4,
                        strip_type: 5,
                        bounding_sphere: KgBoundingSphere::default(),
                        geometry: KgStripGeometry::PlanarPolygon {
                            normal: [0.0, -1.0, 0.0],
                            vertices: vec![],
                        },
                    },
                    KgStrip {
                        vertex_count: 4,
                        strip_type: 4, // ignored by char reftag builder (only 5|6 emit DMA refs)
                        bounding_sphere: KgBoundingSphere::default(),
                        geometry: KgStripGeometry::PlanarPolygon {
                            normal: [0.0, -1.0, 0.0],
                            vertices: vec![],
                        },
                    },
                ],
            },
            KgPart {
                bone_or_object_id: 0x29, // remaps to 0x20 -> shape 13
                bounding_sphere: KgBoundingSphere::default(),
                world_matrix: Mat4::IDENTITY.to_cols_array_2d(),
                strips: vec![KgStrip {
                    vertex_count: 4,
                    strip_type: 6,
                    bounding_sphere: KgBoundingSphere::default(),
                    geometry: KgStripGeometry::PlanarPolygon {
                        normal: [0.0, -1.0, 0.0],
                        vertices: vec![],
                    },
                }],
            },
        ],
    };
    let pool = sh2shd_make_reftag_pool_char_p_maria(&kg);
    assert!(pool.within_pool_limit);
    assert_eq!(pool.parts.len(), 2);
    assert_eq!(pool.parts[0].remapped_bone_id, 0x16);
    assert_eq!(pool.parts[0].shape_no, Some(0));
    assert_eq!(pool.parts[0].active_strip_indices, vec![0]);
    assert_eq!(pool.parts[1].remapped_bone_id, 0x20);
    assert_eq!(pool.parts[1].shape_no, Some(13));
    assert_eq!(pool.parts[1].active_strip_indices, vec![0]);
    // Part 0: 3 hdr + (3+1) strip0 + 1 strip1 + 1 ret = 9; Part 1: 3 hdr + (3+1) strip0 + 1 ret = 8 => 17
    assert_eq!(pool.qword_count, 17);
}

#[test]
fn sh2shd_outdoor_parallel_pool_filters_types_1_to_6_and_clamps_extrusion() {
    let dummy_strip = |strip_type: u16| KgStrip {
        vertex_count: 4,
        strip_type,
        bounding_sphere: KgBoundingSphere::default(),
        geometry: KgStripGeometry::PlanarPolygon {
            normal: [0.0, -1.0, 0.0],
            vertices: vec![],
        },
    };
    let rot90_y = Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2).to_cols_array_2d();
    let kg2 = KgFile {
        header_flags: 0,
        header_type: 2,
        parts: vec![
            KgPart {
                bone_or_object_id: 0,
                bounding_sphere: KgBoundingSphere::default(),
                world_matrix: rot90_y,
                strips: vec![dummy_strip(3), dummy_strip(7), dummy_strip(10)],
            },
            KgPart {
                bone_or_object_id: 1,
                bounding_sphere: KgBoundingSphere::default(),
                world_matrix: Mat4::IDENTITY.to_cols_array_2d(),
                strips: vec![
                    dummy_strip(4),
                    dummy_strip(1),
                    dummy_strip(6),
                    dummy_strip(8),
                ],
            },
            KgPart {
                bone_or_object_id: 2,
                bounding_sphere: KgBoundingSphere::default(),
                world_matrix: Mat4::IDENTITY.to_cols_array_2d(),
                strips: vec![dummy_strip(2)],
            },
        ],
    };

    let pool = sh2shd_make_reftag_pool_outdoor_for_parallel(&kg2);
    assert!(pool.within_pool_limit);
    // Part 0: only strip 0 (type 3); types 7 & 10 excluded
    assert_eq!(pool.parts[0].strips.len(), 1);
    assert_eq!(
        pool.parts[0].strips[0].kind,
        OutdoorParallelStripKind::Wall34
    );
    // Part 1: strips 0 (type 4), 1 (type 1), 2 (type 6); type 8 excluded
    assert_eq!(pool.parts[1].strips.len(), 3);
    assert_eq!(
        pool.parts[1].strips[0].kind,
        OutdoorParallelStripKind::Wall34
    );
    assert_eq!(
        pool.parts[1].strips[1].kind,
        OutdoorParallelStripKind::Planar12
    );
    assert_eq!(
        pool.parts[1].strips[2].kind,
        OutdoorParallelStripKind::Closed56
    );
    // Part 2: strip 0 (type 2)
    assert_eq!(pool.parts[2].strips.len(), 1);
    assert_eq!(
        pool.parts[2].strips[0].kind,
        OutdoorParallelStripKind::Planar12
    );

    // Exact qwords:
    // Part 0: 3 hdr + 4 (type 3) + 1 ret = 8
    // Part 1: 3 hdr + 4 (type 4) + 3 (type 1) + 4 (type 6) + 1 ret = 15
    // Part 2: 3 hdr + 3 (type 2) + 1 ret = 7
    assert_eq!(pool.qword_count, 30);

    // Renewal with base_extrude_mm = 5000.0 (< 8000.0 and < 10000.0)
    let renewals = sh2shd_renew_outdoor_man_for_parallel(&pool, Vec3::X, 5000.0, 888);
    assert_eq!(renewals.len(), 3);
    // Part 0: type 3 clamps to 8000.0, inverse of +90° Y rotates +X to +Z
    assert_eq!(
        renewals[0].extrude_length_mm,
        OUTDOOR_STRIP_TYPE3_MIN_EXTRUDE_MM
    );
    assert!((renewals[0].local_light_dir - Vec3::Z).length() < 1e-4);
    assert_eq!(renewals[0].env_flag, 888);
    // Part 1: type 4 clamps to 10000.0
    assert_eq!(
        renewals[1].extrude_length_mm,
        OUTDOOR_STRIP_TYPE4_MIN_EXTRUDE_MM
    );
    // Part 2: type 2 keeps base 5000.0
    assert_eq!(renewals[2].extrude_length_mm, 5000.0);
}

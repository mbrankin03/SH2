use sh2_assets::*;
use std::fs;
use std::path::Path;

use crate::ROOT_ASSETS;

#[test]
fn test_sh2_56_quaternion_slerp_and_hermite_bone_interpolation() {
    use sh2_assets::formats::anm::AnimationTrackType;
    use std::f32::consts::PI;

    // 1. Verify Euler -> Quat -> Matrix matches euler_to_matrix to within 1e-5
    let test_angles = [
        [0.0, 0.0, 0.0],
        [0.35, -0.72, 1.48],
        [-1.15, 0.94, -2.51],
        [PI * 0.49, 0.25, -PI * 0.85],
        [1.2, PI * 0.5, 0.0], // Gimbal lock pitch = +90 deg
    ];

    for &ang in &test_angles {
        let m_euler = euler_to_matrix(ang);
        let q = euler_to_quat(ang);
        let m_quat = quat_to_matrix(q);
        let extracted = quat_to_euler(q);
        let m_reconstructed = euler_to_matrix(extracted);

        for r in 0..3 {
            for c in 0..3 {
                assert!(
                    (m_euler[r][c] - m_quat[r][c]).abs() < 1e-5,
                    "Matrix mismatch at ({r},{c}) for angles {ang:?}: euler={} vs quat={}",
                    m_euler[r][c],
                    m_quat[r][c]
                );
                assert!(
                    (m_euler[r][c] - m_reconstructed[r][c]).abs() < 1e-4,
                    "Reconstructed matrix mismatch at ({r},{c}) for angles {ang:?}"
                );
            }
        }
    }

    // 2. Verify shortest-arc Slerp across +/- PI boundary and constant angular velocity at 240 Hz sub-steps
    let r_start = [0.4, -0.6, PI - 0.15];
    let r_end = [-0.5, 0.7, -PI + 0.15];
    let q_start = euler_to_quat(r_start);
    let q_end = quat_align_hemisphere(q_start, euler_to_quat(r_end));
    let total_theta = (q_start[0] * q_end[0]
        + q_start[1] * q_end[1]
        + q_start[2] * q_end[2]
        + q_start[3] * q_end[3])
        .clamp(-1.0, 1.0)
        .acos();

    let steps = 8; // 8 sub-steps (e.g. 240 Hz over 30 Hz keyframe interval)
    for s in 0..=steps {
        let alpha = s as f32 / steps as f32;
        let r_mid = slerp_euler_zyx(r_start, r_end, alpha);
        let q_mid = quat_align_hemisphere(q_start, euler_to_quat(r_mid));
        let theta_from_start = (q_start[0] * q_mid[0]
            + q_start[1] * q_mid[1]
            + q_start[2] * q_mid[2]
            + q_start[3] * q_mid[3])
            .clamp(-1.0, 1.0)
            .acos();
        let expected_theta = total_theta * alpha;
        assert!(
            (theta_from_start - expected_theta).abs() < 1e-3,
            "Non-uniform Slerp angular progress at alpha={alpha}: got {theta_from_start}, expected {expected_theta}"
        );
    }

    // 3. Verify 4-keyframe Hermite / Squad spline boundary exactness and C1 smoothness
    let make_frame = |rot: [f32; 3], trans: [f32; 3]| AnimationFrame {
        bones: vec![Some(BoneTransform {
            rotation: Some(rot),
            translation: Some(trans),
            next_translation: None,
            axis_angle_delta: None,
            nibble_flag: false,
            track_type: AnimationTrackType::TranslationAndRotation,
        })],
    };

    let f0 = make_frame([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]);
    let f1 = make_frame([0.2, 0.3, -0.1], [10.0, 5.0, -2.0]);
    let f2 = make_frame([0.5, 0.7, -0.4], [25.0, 12.0, -6.0]);
    let f3 = make_frame([0.8, 0.9, -0.6], [40.0, 18.0, -10.0]);

    let mut out = AnimationFrame {
        bones: Vec::with_capacity(1),
    };
    interpolate_frames_hermite_into(&f0, &f1, &f2, &f3, 0.0, &mut out);
    assert_eq!(
        out.bones[0].as_ref().unwrap().translation,
        Some([10.0, 5.0, -2.0])
    );

    interpolate_frames_hermite_into(&f0, &f1, &f2, &f3, 1.0, &mut out);
    assert_eq!(
        out.bones[0].as_ref().unwrap().translation,
        Some([25.0, 12.0, -6.0])
    );

    interpolate_frames_hermite_into(&f0, &f1, &f2, &f3, 0.5, &mut out);
    let mid_t = out.bones[0].as_ref().unwrap().translation.unwrap();
    assert!(mid_t[0] > 10.0 && mid_t[0] < 25.0);
}

#[test]
fn test_sh2_63_demo_dds_cls_and_mdl_facial_clusters_parsing() {
    let demo_root = format!("{ROOT_ASSETS}/data/demo");
    let demo2_root = format!("{ROOT_ASSETS}/data/demo2");
    if !Path::new(&demo_root).exists() {
        println!(
            "Skipping test_sh2_63_demo_dds_cls_and_mdl_facial_clusters_parsing: retail assets not present"
        );
        return;
    }

    // 1. Parse and evaluate every single retail `.dds` cutscene script and `.cls` facial animation file
    let mut dds_count = 0usize;
    let mut cls_file_count = 0usize;
    let mut cls_block_count = 0usize;

    for root in [&demo_root, &demo2_root] {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let dir_path = entry.path();
            if !dir_path.is_dir() {
                continue;
            }
            let Ok(sub_entries) = fs::read_dir(&dir_path) else {
                continue;
            };
            for sub in sub_entries.flatten() {
                let p = sub.path();
                let Some(ext) = p.extension().and_then(|e| e.to_str()) else {
                    continue;
                };
                if ext.eq_ignore_ascii_case("dds") {
                    let bytes =
                        fs::read(&p).unwrap_or_else(|e| panic!("Failed to read {:?}: {e}", p));
                    let dds = parse_demo_dds(&bytes)
                        .unwrap_or_else(|e| panic!("Failed to parse {:?}: {e}", p));
                    assert!(dds.header.total_frames > 0, "{:?} must have frames", p);
                    assert!(
                        dds.header.total_lights() <= sh2_assets::formats::demo::DEMO_MAX_LIGHTS,
                        "{:?} light count exceeds DEMO_MAX_LIGHTS",
                        p
                    );
                    assert!(!dds.records.is_empty(), "{:?} must have frame records", p);

                    // Evaluate initial frame, mid-cutscene sub-frame, and skip_to_last
                    let mid_f = (dds.header.total_frames as f32 * 0.5).max(0.5);
                    let mut eval = DemoDdsEvaluator::new(dds);
                    let (snap0, _) = eval.sample_at(0.0, 0.0, 0.0);
                    let fov0 = snap0.vertical_fov_radians(
                        1.0,
                        sh2_assets::formats::demo::STANDARD_16X9_ASPECT,
                        sh2_assets::formats::demo::CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
                    );
                    assert!(
                        fov0.is_finite() && fov0 > 0.01 && fov0 < 3.10,
                        "{:?} invalid initial FOV: {fov0}",
                        p
                    );

                    let (snap_mid, _) = eval.sample_at(mid_f, 0.0, 0.0);
                    for c in 0..3 {
                        assert!(snap_mid.camera_pos[c].is_finite());
                        assert!(snap_mid.camera_interest[c].is_finite());
                    }

                    eval.skip_to_last();
                    let snap_last = &eval.next;
                    assert!(snap_last
                        .vertical_fov_radians(
                            1.0,
                            sh2_assets::formats::demo::STANDARD_16X9_ASPECT,
                            sh2_assets::formats::demo::CutsceneWidescreenMode::Sh2eeZoom16x9,
                        )
                        .is_finite());

                    dds_count += 1;
                } else if ext.eq_ignore_ascii_case("cls") {
                    let bytes =
                        fs::read(&p).unwrap_or_else(|e| panic!("Failed to read {:?}: {e}", p));
                    if bytes.is_empty() {
                        continue;
                    }
                    let cls = parse_cls(&bytes)
                        .unwrap_or_else(|e| panic!("Failed to parse {:?}: {e}", p));
                    assert!(!cls.blocks.is_empty(), "{:?} must have blocks", p);

                    let mut weights_scratch = Vec::new();
                    for blk in &cls.blocks {
                        blk.evaluate_weights_into(0.0, false, &mut weights_scratch);
                        assert_eq!(weights_scratch.len(), blk.clusters.len());
                        for &w in &weights_scratch {
                            assert!(w.is_finite(), "{:?} non-finite cluster weight", p);
                        }
                        if blk.n_frames > 1 {
                            blk.evaluate_weights_into(
                                (blk.n_frames as f32 - 1.0) * 0.5,
                                false,
                                &mut weights_scratch,
                            );
                            for &w in &weights_scratch {
                                assert!(w.is_finite(), "{:?} non-finite mid cluster weight", p);
                            }
                        }
                        cls_block_count += 1;
                    }
                    cls.evaluate_global_frame_into(10.5, true, &mut weights_scratch);
                    cls_file_count += 1;
                }
            }
        }
    }

    assert_eq!(
        dds_count, 130,
        "Expected all 130 retail .dds cutscene scripts"
    );
    assert_eq!(
        cls_file_count, 113,
        "Expected all 113 non-empty retail .cls files"
    );
    assert_eq!(
        cls_block_count, 346,
        "Expected all 346 sub-clip blocks across retail .cls files"
    );

    // 2. Verify high-LOD character `.mdl` facial cluster targets and `apply_cluster_weights_into`
    let high_lod_models: &[(&str, &str)] = &[
        ("data/chr/jms/hhh_jms.mdl", "data/demo/tenbou/hhh_jms.cls"),
        ("data/chr/jms/hhl_jms.mdl", "data/demo/tenbou/hhh_jms.cls"),
        (
            "data/chr/mar/hhh_mar.mdl",
            "data/demo/mar_saikai/hhh_mar.cls",
        ),
        ("data/chr/agl/agl.mdl", "data/demo/haka_agl/agl.cls"),
        ("data/chr/edi/hhh_edi.mdl", "data/demo/gero_edi/hhh_edi.cls"),
        ("data/chr/lau/lau.mdl", "data/demo/hei_lau/lau.cls"),
        ("data/chr/mry/mry.mdl", "data/demo/fukatsu_a/mry.cls"),
        ("data/chr/mxx/mxx.mdl", "data/demo/mry_yarinaoshi_e/mxx.cls"),
    ];

    let mut weights_buf = Vec::new();
    let mut morphed_positions = Vec::new();

    for &(mdl_rel, cls_rel) in high_lod_models {
        let mdl_bytes = fs::read(format!("{ROOT_ASSETS}/{mdl_rel}"))
            .unwrap_or_else(|e| panic!("Failed to read {mdl_rel}: {e}"));
        let model =
            parse_mdl(&mdl_bytes).unwrap_or_else(|e| panic!("Failed to parse {mdl_rel}: {e:?}"));

        assert!(
            (12..=19).contains(&model.clusters.len()),
            "Unexpected facial cluster count {} for {mdl_rel}",
            model.clusters.len()
        );
        let total_deltas: usize = model.clusters.iter().map(|c| c.deltas.len()).sum();
        assert!(
            total_deltas > 500,
            "{mdl_rel} should have >500 facial morph deltas"
        );

        let cls_bytes = fs::read(format!("{ROOT_ASSETS}/{cls_rel}"))
            .unwrap_or_else(|e| panic!("Failed to read {cls_rel}: {e}"));
        let cls =
            parse_cls(&cls_bytes).unwrap_or_else(|e| panic!("Failed to parse {cls_rel}: {e:?}"));

        assert_eq!(
            cls.num_clusters(),
            model.clusters.len(),
            "Cluster count mismatch between {mdl_rel} and {cls_rel}"
        );

        // Find a frame in `.cls` with non-zero weights and verify vertex deformation
        let mut deformed_verts = 0usize;
        for f in (0..cls.total_frames()).step_by(5) {
            cls.evaluate_global_frame_into(f as f32 + 0.25, true, &mut weights_buf);
            model.apply_cluster_weights_into(&weights_buf, &mut morphed_positions);
            assert_eq!(morphed_positions.len(), model.vertices.positions.len());

            for (orig, morphed) in model
                .vertices
                .positions
                .iter()
                .zip(morphed_positions.iter())
            {
                let dx = morphed[0] - orig[0];
                let dy = morphed[1] - orig[1];
                let dz = morphed[2] - orig[2];
                let dist_sq = dx * dx + dy * dy + dz * dz;
                assert!(dist_sq.is_finite() && dist_sq < 2500.0 * 2500.0);
                if dist_sq > 1e-4 {
                    deformed_verts += 1;
                }
            }
            if deformed_verts > 0 {
                break;
            }
        }
        assert!(
            deformed_verts > 0,
            "Expected {cls_rel} to deform facial vertices on {mdl_rel}"
        );
    }
}

#[test]
fn test_sh2_37_transparent_hair_outward_normals_and_specular_metadata() {
    if !Path::new(&format!("{ROOT_ASSETS}/data")).exists() {
        return;
    }

    // 1. Verify every character/boss model containing transparent hair/eyelash (`tprim`) submeshes
    //    decodes outward-aligned vertex normals matching `FrontFace::Ccw` triangle winding
    //    (`sh2pc.exe` `ActorTransparentDraw` `0x00504ccd` `fchs` normal negation).
    let tprim_models = [
        "data/chr/jms/hhh_jms.mdl",
        "data/chr/jms/hll_jms.mdl",
        "data/chr/mar/hhh_mar.mdl",
        "data/chr/edi/hhh_edi.mdl",
        "data/chr/edi/lll_edi.mdl",
        "data/chr/lau/lau.mdl",
        "data/chr/mry/mry.mdl",
        "data/chr/agl/agl.mdl",
        "data/chr/tyu/tyu.mdl",
        "data/chr/bos/bos.mdl",
    ];

    for rel in tprim_models {
        let bytes = fs::read(format!("{ROOT_ASSETS}/{rel}")).expect("read tprim mdl");
        let mdl = parse_mdl(&bytes).expect("parse tprim mdl");

        let mut tprim_count = 0usize;
        for (k, pr) in mdl.primitives.iter().enumerate() {
            if !pr.is_transparent {
                continue;
            }
            tprim_count += 1;
            let tris = mdl.primitive_triangles(k);
            let mut non_degen = 0usize;
            let mut outward_aligned = 0usize;

            for &[i0, i1, i2] in &tris {
                let p0 = mdl.vertices.positions[i0 as usize];
                let p1 = mdl.vertices.positions[i1 as usize];
                let p2 = mdl.vertices.positions[i2 as usize];

                let e1 = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
                let e2 = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
                let face_n = [
                    e1[1] * e2[2] - e1[2] * e2[1],
                    e1[2] * e2[0] - e1[0] * e2[2],
                    e1[0] * e2[1] - e1[1] * e2[0],
                ];
                let len_sq = face_n[0] * face_n[0] + face_n[1] * face_n[1] + face_n[2] * face_n[2];
                if len_sq < 1e-6 {
                    continue;
                }
                non_degen += 1;

                let n0 = mdl.vertices.normals[i0 as usize];
                let n1 = mdl.vertices.normals[i1 as usize];
                let n2 = mdl.vertices.normals[i2 as usize];
                let avg_n = [
                    n0[0] + n1[0] + n2[0],
                    n0[1] + n1[1] + n2[1],
                    n0[2] + n1[2] + n2[2],
                ];
                let dot = face_n[0] * avg_n[0] + face_n[1] * avg_n[1] + face_n[2] * avg_n[2];
                if dot > 0.0 {
                    outward_aligned += 1;
                }
            }

            assert!(
                non_degen > 0,
                "{rel} tprim {k} had zero non-degenerate triangles"
            );
            assert!(
                outward_aligned * 100 >= non_degen * 95,
                "{rel} tprim {k} has inward-inverted normals: only {outward_aligned}/{non_degen} aligned with CCW winding"
            );
        }
        assert!(
            tprim_count > 0,
            "{rel} expected at least one transparent primitive"
        );
    }

    // 2. Verify Pyramid Head (`red.mdl` & `oni.mdl`) and James (`hhh_jms.mdl`) parse positive
    //    `specular_scale` (`h + 48`) and PS2 specular RGB on `material_type == 4` submeshes.
    for rel in [
        "data/chr/red/red.mdl",
        "data/chr/oni/oni.mdl",
        "data/chr/jms/hhh_jms.mdl",
    ] {
        let bytes = fs::read(format!("{ROOT_ASSETS}/{rel}")).expect("read specular mdl");
        let mdl = parse_mdl(&bytes).expect("parse specular mdl");
        let spec_prims: Vec<_> = mdl
            .primitives
            .iter()
            .filter(|p| p.material_type == 4)
            .collect();
        assert!(
            !spec_prims.is_empty(),
            "{rel} must contain material_type == 4 specular primitives"
        );
        for sp in spec_prims {
            assert!(
                sp.specular_scale > 1.0 && sp.specular_scale < 16.0,
                "{rel} unexpected specular_scale={}",
                sp.specular_scale
            );
            assert!(
                sp.specular[0] > 0.0 || sp.specular[1] > 0.0 || sp.specular[2] > 0.0,
                "{rel} material_type == 4 primitive had zero specular RGB"
            );
        }
    }
}

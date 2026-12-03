use super::*;

#[test]
fn test_catalog_completeness_and_lookup() {
    assert_eq!(BESTIARY_CATALOG.len(), 31);

    let mut viewer = ModelViewerState::new();
    assert_eq!(viewer.current_entry().id, "hhh_jms");

    // Verify all 3 James LODs plus Maria, NPCs, enemies, bosses, and weapons exist in catalog
    assert!(viewer.select_by_name("hhh_jms"));
    assert_eq!(viewer.current_entry().category, ModelCategory::Protagonist);

    assert!(viewer.select_by_name("hll_jms"));
    assert_eq!(
        viewer.current_entry().mdl_paths,
        &["data/chr/jms/hll_jms.mdl"]
    );

    assert!(viewer.select_by_name("lll_jms"));
    assert_eq!(
        viewer.current_entry().mdl_paths,
        &["data/chr/jms/lll_jms.mdl"]
    );

    // Verify pose preset cycling resets on model change
    assert_eq!(viewer.cycle_pose_preset(9), 1);
    assert_eq!(viewer.cycle_pose_preset(9), 2);
    assert!(viewer.select_by_name("lll_mar"));
    assert_eq!(viewer.selected_pose_preset_index, 0);
    assert!(!viewer.available_subclips().is_empty());

    assert!(viewer.select_by_name("xmar"));
    assert_eq!(viewer.current_entry().id, "xmar");

    assert!(viewer.select_by_name("lau"));
    assert_eq!(viewer.current_entry().category, ModelCategory::StoryNpc);

    assert!(viewer.select_by_name("scu"));
    assert_eq!(viewer.current_entry().category, ModelCategory::Enemy);

    assert!(viewer.select_by_name("red"));
    assert_eq!(viewer.current_entry().category, ModelCategory::Boss);

    assert!(viewer.select_by_name("pipe"));
    assert_eq!(viewer.current_entry().category, ModelCategory::WeaponOrItem);
}

#[test]
fn test_animation_scrubbing_and_speed() {
    let mut viewer = ModelViewerState::new();
    viewer.set_total_frames(100);

    viewer.tick(1.0);
    assert!((viewer.current_frame - 30.0).abs() < 0.01);

    viewer.step_frame(1);
    assert!(viewer.is_paused);
    assert_eq!(viewer.current_frame, 31.0);

    viewer.current_frame = 0.0;
    viewer.step_frame(-1);
    assert_eq!(viewer.current_frame, 99.0);

    viewer.is_paused = false;
    viewer.reverse_playback();
    assert_eq!(viewer.playback_speed, -1.0);
    viewer.tick(0.5);
    assert!((viewer.current_frame - 84.0).abs() < 0.01);
}

#[test]
fn test_orbit_camera_and_render_modes() {
    let mut viewer = ModelViewerState::new();
    let initial_dist = viewer.camera.distance;
    viewer.camera.zoom(-400.0);
    assert_eq!(viewer.camera.distance, initial_dist - 400.0);

    viewer.camera.orbit(0.5, 0.25);
    let view = viewer.camera.view_matrix();
    assert!(!view.is_nan());

    assert_eq!(viewer.render_mode, ViewerRenderMode::Textured);
    viewer.render_mode = viewer.render_mode.next();
    assert_eq!(viewer.render_mode, ViewerRenderMode::Wireframe);
    viewer.render_mode = viewer.render_mode.next();
    assert_eq!(viewer.render_mode, ViewerRenderMode::SkeletonJoints);
    viewer.render_mode = viewer.render_mode.next();
    assert_eq!(viewer.render_mode, ViewerRenderMode::UntexturedClay);
    assert_eq!(viewer.render_mode.shader_mode_code(), 1);
}

#[test]
fn test_sh2_34_npc_subclip_cycling_and_playback_bounds() {
    let mut viewer = ModelViewerState::new();
    assert!(viewer.select_by_name("agl"));
    viewer.set_total_frames(298);
    assert_eq!(viewer.available_subclips().len(), 4);
    assert!(viewer.active_subclip().is_none());

    viewer.next_subclip();
    let sc0 = viewer.active_subclip().expect("subclip 0 active");
    assert_eq!(sc0.clip.start_frame, 133);
    assert_eq!(sc0.clip.end_frame, 206);
    assert!((viewer.base_fps - 1.875).abs() < 1e-4);

    viewer.next_subclip();
    let sc1 = viewer.active_subclip().expect("subclip 1 active");
    assert_eq!(sc1.clip.start_frame, 0);
    assert_eq!(sc1.clip.end_frame, 63);
    assert!((viewer.current_frame - 0.0).abs() < 1e-4);

    viewer.step_frame(-1);
    assert_eq!(viewer.current_frame, 63.0);
    let (f0, f1, _) = viewer.sample_cursor();
    assert_eq!(f0, 63);
    assert_eq!(f1, 0);

    assert!(viewer.select_by_name("lll_edi"));
    viewer.set_total_frames(437);
    assert_eq!(viewer.available_subclips().len(), 21);

    let weapon_frames = [
        ("wp_handgun", 0usize),
        ("wp_shotgun", 1),
        ("wp_riflgun", 2),
        ("wp_sp", 3),
        ("wp_kakuzai", 4),
        ("wp_pipe", 5),
        ("wp_nata", 6),
        ("wp_csaw", 7),
    ];
    for (wp_id, expected_frame) in weapon_frames {
        assert!(viewer.select_by_name(wp_id));
        viewer.set_total_frames(8);
        viewer.is_paused = false;
        assert_eq!(viewer.selected_subclip_index, Some(0));
        viewer.tick(0.5);
        let (f0, f1, _) = viewer.sample_cursor();
        assert_eq!(f0, expected_frame);
        assert_eq!(f1, expected_frame);
    }
}

#[test]
fn test_all_bestiary_catalog_models_and_animations_skin_cleanly() {
    use sh2_assets::formats::anm::{
        compute_bind_locals, compute_skin_matrices, evaluate_pose, parse_anm,
    };
    use sh2_assets::formats::mdls::parse_mdl;
    use std::path::Path;

    let root = "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2";
    if !Path::new(root).exists() {
        return;
    }

    for entry in BESTIARY_CATALOG {
        let mut mdl_bytes = None;
        for &mp in entry.mdl_paths {
            let p = format!("{root}/{mp}");
            if let Ok(b) = std::fs::read(&p) {
                mdl_bytes = Some((mp, b));
                break;
            }
        }
        let (mdl_path, mdl_bytes) = mdl_bytes
            .unwrap_or_else(|| panic!("Catalog entry '{}' missing all .mdl files", entry.id));
        let model = parse_mdl(&mdl_bytes)
            .unwrap_or_else(|e| panic!("Failed to parse '{}': {:?}", mdl_path, e));
        let bind_locals = compute_bind_locals(&model.parents, &model.initial_matrices);

        for (vi, (bones, weights)) in model
            .vertices
            .bone_indices
            .iter()
            .zip(model.vertices.weights.iter())
            .enumerate()
        {
            let sum: f32 = weights.iter().sum();
            assert!(
                (sum - 1.0).abs() < 1e-3,
                "Entry '{}' ({}) vertex {} weights sum to {}",
                entry.id,
                mdl_path,
                vi,
                sum
            );
            for j in 0..4 {
                if weights[j] > 0.0 {
                    assert!(
                        (bones[j] as usize) < model.bone_count,
                        "Entry '{}' ({}) vertex {} weight[{}]={} has out-of-range bone_idx={}",
                        entry.id,
                        mdl_path,
                        vi,
                        j,
                        weights[j],
                        bones[j]
                    );
                }
            }
        }

        for &ap in entry.anm_paths {
            let p = format!("{root}/{ap}");
            let anm_bytes = std::fs::read(&p)
                .unwrap_or_else(|_| panic!("Catalog entry '{}' missing '{}'", entry.id, ap));
            let anm = parse_anm(&anm_bytes, model.bone_count, &model.parents).unwrap_or_else(|e| {
                panic!(
                    "Entry '{}' ({}, {} bones) failed to parse '{}': {:?}",
                    entry.id, mdl_path, model.bone_count, ap, e
                )
            });
            assert!(
                !anm.frames.is_empty(),
                "Entry '{}' animation '{}' produced 0 frames",
                entry.id,
                ap
            );

            for sc in crate::subclips::sub_clips_for_anm(entry.id, ap) {
                assert!(
                    sc.clip.start_frame <= sc.clip.end_frame
                        && (sc.clip.end_frame as usize) < anm.frames.len(),
                    "Entry '{}' animation '{}' sub-clip '{}' range {}..={} exceeds total frames {}",
                    entry.id,
                    ap,
                    sc.label,
                    sc.clip.start_frame,
                    sc.clip.end_frame,
                    anm.frames.len()
                );
            }

            let check_frames = [0, anm.frames.len() / 2, anm.frames.len() - 1];
            for &fi in &check_frames {
                let pose = evaluate_pose(&model.parents, &bind_locals, &anm.frames[fi]);
                let skin = compute_skin_matrices(&pose, &model.initial_matrices);

                let mut min_pt = [f32::INFINITY; 3];
                let mut max_pt = [f32::NEG_INFINITY; 3];

                for (pos, (bones, weights)) in model.vertices.positions.iter().zip(
                    model
                        .vertices
                        .bone_indices
                        .iter()
                        .zip(model.vertices.weights.iter()),
                ) {
                    let mut skinned = [0.0f32; 3];
                    for j in 0..4 {
                        let w = weights[j];
                        if w > 0.0 {
                            let m = &skin[bones[j] as usize];
                            skinned[0] += w
                                * (m[0][0] * pos[0]
                                    + m[0][1] * pos[1]
                                    + m[0][2] * pos[2]
                                    + m[0][3]);
                            skinned[1] += w
                                * (m[1][0] * pos[0]
                                    + m[1][1] * pos[1]
                                    + m[1][2] * pos[2]
                                    + m[1][3]);
                            skinned[2] += w
                                * (m[2][0] * pos[0]
                                    + m[2][1] * pos[1]
                                    + m[2][2] * pos[2]
                                    + m[2][3]);
                        }
                    }
                    for c in 0..3 {
                        assert!(
                            skinned[c].is_finite(),
                            "Non-finite skinned coord in '{}' / '{}' frame {}",
                            entry.id,
                            ap,
                            fi
                        );
                        min_pt[c] = min_pt[c].min(skinned[c]);
                        max_pt[c] = max_pt[c].max(skinned[c]);
                    }
                }

                let span_x = max_pt[0] - min_pt[0];
                let span_y = max_pt[1] - min_pt[1];
                let span_z = max_pt[2] - min_pt[2];
                assert!(
                    span_x < 5000.0 && span_y < 5000.0 && span_z < 5000.0,
                    "Exploding/skewed vertices detected in '{}' ('{}' frame {}): span=({:.1}, {:.1}, {:.1})",
                    entry.id,
                    ap,
                    fi,
                    span_x,
                    span_y,
                    span_z
                );
            }
        }
    }
}

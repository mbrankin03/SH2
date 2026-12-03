#[cfg(test)]
mod renderer_tests {
    use sh2_assets::formats::map::{BatchGroup, MapBatch, MapFile, MapMaterial};
    use sh2_renderer::*;

    fn create_synthetic_cube_map() -> MapFile {
        let mut map = MapFile::default();
        map.materials.push(MapMaterial {
            mode: 1,
            texture_id: 0,
            color: 0xFFFFFFFF,
            overlay: 0,
            specularity: 0.5,
        });

        // 8 vertices for a 1x1x1 test cube centered at origin
        let positions = vec![
            [-1.0, -1.0, 1.0],
            [1.0, -1.0, 1.0],
            [1.0, 1.0, 1.0],
            [-1.0, 1.0, 1.0],
            [-1.0, -1.0, -1.0],
            [-1.0, 1.0, -1.0],
            [1.0, 1.0, -1.0],
            [1.0, -1.0, -1.0],
        ];

        let normals = vec![
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -1.0],
            [0.0, 0.0, -1.0],
            [0.0, 0.0, -1.0],
            [0.0, 0.0, -1.0],
        ];

        let uvs = vec![
            [0.0, 0.0],
            [1.0, 0.0],
            [1.0, 1.0],
            [0.0, 1.0],
            [1.0, 0.0],
            [1.0, 1.0],
            [0.0, 1.0],
            [0.0, 0.0],
        ];

        let colors = vec![[255, 255, 255, 255]; 8];

        let indices = vec![
            0, 1, 2, 2, 3, 0, // Front
            1, 7, 6, 6, 2, 1, // Right
            7, 4, 5, 5, 6, 7, // Back
            4, 0, 3, 3, 5, 4, // Left
            3, 2, 6, 6, 5, 3, // Top
            4, 7, 1, 1, 0, 4, // Bottom
        ];

        map.batches.push(MapBatch {
            group: BatchGroup::Opaque,
            material_index: 0,
            geo_id: 1,
            positions,
            uvs,
            colors,
            normals,
            indices,
        });

        map
    }

    #[test]
    fn test_render_context_initialization_and_synthetic_room() {
        let config = RendererConfig {
            width: 320,
            height: 240,
            enable_hdr: true,
            enable_fog: true,
            enable_post: true,
        };

        let ctx = match RenderContext::new_headless(config) {
            Some(ctx) => ctx,
            None => {
                println!(
                    "Skipping headless render test: no suitable GPU adapter in CI environment"
                );
                return;
            }
        };

        assert_eq!(ctx.depth_format, wgpu::TextureFormat::Depth32Float);
        assert_eq!(ctx.hdr_format, wgpu::TextureFormat::Rgba16Float);

        let eye = glam::Vec3::new(0.0, 0.0, 5.0);
        let target = glam::Vec3::ZERO;
        let up = glam::Vec3::Y;
        let view = glam::Mat4::look_at_rh(eye, target, up);
        let proj = sh2_renderer::perspective_rh_reverse_z(
            std::f32::consts::FRAC_PI_4,
            320.0 / 240.0,
            0.1,
            100.0,
        );
        let view_proj = proj * view;
        let inv_proj = proj.inverse();

        ctx.update_camera(view_proj, inv_proj, eye);
        ctx.update_fog(&fog::FogUniforms::default());
        ctx.update_spotlight(&light::SpotlightUniforms::default());
        ctx.update_post(&post::PostUniforms {
            time: 1.0 / 60.0,
            grain_intensity: 0.65,
            exposure: 1.0,
            frame_count: 1,
            ..post::PostUniforms::default()
        });

        // Test with synthetic cube geometry (always available in CI)
        let cube_map = create_synthetic_cube_map();
        let gpu_map = GpuMap::from_map(&ctx.device, &cube_map);
        assert_eq!(gpu_map.batches.len(), 1);
        assert_eq!(gpu_map.batches[0].num_indices, 36);

        ctx.render_gpu_map(&gpu_map);
        let _ = ctx.device.poll(wgpu::Maintain::wait());

        // Test with real map file if present on disk
        let path =
            "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/bg/rr/rr21.map";
        if let Ok(bytes) = std::fs::read(path) {
            let map = MapFile::parse(&bytes).expect("Failed to parse rr21.map");
            let real_gpu_map = GpuMap::from_map(&ctx.device, &map);
            ctx.render_gpu_map(&real_gpu_map);
            let _ = ctx.device.poll(wgpu::Maintain::wait());
        }

        // Test with real character model and skeletal animation pipeline (SH2-8)
        let mdl_path =
            "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/chr/jms/hll_jms.mdl";
        let anm_path =
            "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/chr/jms/jms_basic1.anm";

        if let (Ok(mdl_bytes), Ok(anm_bytes)) = (std::fs::read(mdl_path), std::fs::read(anm_path)) {
            use sh2_assets::formats::anm::{
                compute_bind_locals, compute_skin_matrices, evaluate_pose, parse_anm,
            };
            use sh2_assets::formats::mdls::parse_mdl;

            let model = parse_mdl(&mdl_bytes).expect("Failed to parse hll_jms.mdl");
            let anm = parse_anm(&anm_bytes, model.bone_count, &model.parents)
                .expect("Failed to parse jms_basic1.anm");

            assert_eq!(anm.bone_count, model.bone_count);
            assert!(!anm.frames.is_empty());

            let gpu_skeletal = ctx.compile_skeletal_mesh(&model);
            assert!(gpu_skeletal.total_indices > 0);

            // Verify pose variant initialization (James hll_jms has 31 prims, but inactive hand variants are omitted)
            let active_prims: Vec<_> = gpu_skeletal
                .primitives
                .iter()
                .filter(|p| p.is_active)
                .collect();
            assert_eq!(
                active_prims.len(),
                13,
                "Expected 13 active primitives (base mesh + default open hands)"
            );
            let inactive_prims: Vec<_> = gpu_skeletal
                .primitives
                .iter()
                .filter(|p| !p.is_active)
                .collect();
            assert_eq!(
                inactive_prims.len(),
                18,
                "Expected 18 inactive hand pose variants"
            );

            let locals = compute_bind_locals(&model.parents, &model.initial_matrices);
            let pose0 = evaluate_pose(&model.parents, &locals, &anm.frames[0]);
            let skin_matrices = compute_skin_matrices(&pose0, &model.initial_matrices);

            // Execute scene render pass containing both static world and skinned character
            ctx.render_scene(
                Some(&gpu_map),
                None,
                &[(&gpu_skeletal, &skin_matrices, None)],
            );
            let _ = ctx.device.poll(wgpu::Maintain::wait());

            // Test SH2-36 Model & Texture Viewer modes: Bone Skeleton + Wireframe + Clay/Normals shaders
            let world_id = [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ];
            let skel_lines =
                sh2_debug::build_skeleton_debug_lines(&model.parents, &pose0, &world_id, 45.0);
            assert!(!skel_lines.is_empty());

            let tris = model.primitive_triangles(0);
            let wire_lines = sh2_debug::build_wireframe_lines(
                &model.vertices.positions,
                &model.vertices.bone_indices,
                &model.vertices.weights,
                &skin_matrices,
                &tris,
                [0.15, 0.92, 0.65, 1.0],
            );
            assert!(!wire_lines.is_empty());

            // Render Untextured Clay (mode 1.0) and Surface Normals (mode 2.0) with debug lines
            for mode in [1.0f32, 2.0f32, 3.0f32] {
                ctx.update_camera_with_mode(view_proj, inv_proj, eye, mode);
                ctx.render_scene_with_debug_lines(
                    Some(&gpu_map),
                    None,
                    &[(&gpu_skeletal, &skin_matrices, None)],
                    &skel_lines,
                );
                let _ = ctx.device.poll(wgpu::Maintain::wait());
            }
        }

        // Test with real Maria model and animation (SH2-12)
        let mar_mdl_path =
            "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/chr/mar/lll_mar.mdl";
        let mar_anm_path =
            "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data/chr/mar/lll_mar.anm";

        if let (Ok(mdl_bytes), Ok(anm_bytes)) =
            (std::fs::read(mar_mdl_path), std::fs::read(mar_anm_path))
        {
            use sh2_assets::formats::anm::{
                compute_bind_locals, compute_skin_matrices, evaluate_pose, parse_anm,
            };
            use sh2_assets::formats::mdls::parse_mdl;

            let model = parse_mdl(&mdl_bytes).expect("Failed to parse lll_mar.mdl");
            let anm = parse_anm(&anm_bytes, model.bone_count, &model.parents)
                .expect("Failed to parse lll_mar.anm");

            assert_eq!(anm.bone_count, model.bone_count);
            assert!(!anm.frames.is_empty());

            let gpu_skeletal = ctx.compile_skeletal_mesh(&model);
            assert!(gpu_skeletal.total_indices > 0);

            // Verify pose variant initialization (James hll_jms has 31 prims, but inactive hand variants are omitted)
            let active_prims: Vec<_> = gpu_skeletal
                .primitives
                .iter()
                .filter(|p| p.is_active)
                .collect();
            assert_eq!(
                active_prims.len(),
                13,
                "Expected 13 active primitives (base mesh + default open hands)"
            );
            let inactive_prims: Vec<_> = gpu_skeletal
                .primitives
                .iter()
                .filter(|p| !p.is_active)
                .collect();
            assert_eq!(
                inactive_prims.len(),
                18,
                "Expected 18 inactive hand pose variants"
            );

            let locals = compute_bind_locals(&model.parents, &model.initial_matrices);
            let pose0 = evaluate_pose(&model.parents, &locals, &anm.frames[0]);
            let skin_matrices = compute_skin_matrices(&pose0, &model.initial_matrices);

            ctx.render_scene(
                Some(&gpu_map),
                None,
                &[(&gpu_skeletal, &skin_matrices, None)],
            );
            let _ = ctx.device.poll(wgpu::Maintain::wait());

            // Test SH2-36 Model & Texture Viewer modes: Bone Skeleton + Wireframe + Clay/Normals shaders
            let world_id = [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ];
            let skel_lines =
                sh2_debug::build_skeleton_debug_lines(&model.parents, &pose0, &world_id, 45.0);
            assert!(!skel_lines.is_empty());

            let tris = model.primitive_triangles(0);
            let wire_lines = sh2_debug::build_wireframe_lines(
                &model.vertices.positions,
                &model.vertices.bone_indices,
                &model.vertices.weights,
                &skin_matrices,
                &tris,
                [0.15, 0.92, 0.65, 1.0],
            );
            assert!(!wire_lines.is_empty());

            // Render Untextured Clay (mode 1.0) and Surface Normals (mode 2.0) with debug lines
            for mode in [1.0f32, 2.0f32, 3.0f32] {
                ctx.update_camera_with_mode(view_proj, inv_proj, eye, mode);
                ctx.render_scene_with_debug_lines(
                    Some(&gpu_map),
                    None,
                    &[(&gpu_skeletal, &skin_matrices, None)],
                    &skel_lines,
                );
                let _ = ctx.device.poll(wgpu::Maintain::wait());
            }
        }

        // Test animated post-processing update over sequential frames
        for frame in 1..=5 {
            ctx.update_post(&post::PostUniforms {
                time: frame as f32 / 60.0,
                grain_intensity: 0.8,
                exposure: 1.0,
                frame_count: frame,
                ..post::PostUniforms::default()
            });
            ctx.render_gpu_map(&gpu_map);
            let _ = ctx.device.poll(wgpu::Maintain::wait());
        }

        // Test SH2-10: Planar YUV420p FMV Cutscene Pipeline & 16x Anisotropic Mipmapped Textures
        let fmv_pipeline = FmvVideoPipeline::new(&ctx.device, RenderContext::OUTPUT_FORMAT);
        let yuv_surface = fmv_pipeline.create_video_surface(&ctx.device, 320, 240);
        let synth_frame =
            sh2_assets::formats::bink::Yuv420Frame::generate_synthetic_test_frame(320, 240, 12);
        fmv_pipeline.upload_frame(&ctx.queue, &yuv_surface, &synth_frame);

        let mut fmv_encoder = ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Headless FMV Test Encoder"),
            });
        let fmv_uniforms = FmvUniforms::default();
        fmv_pipeline.update_uniforms(&ctx.queue, &fmv_uniforms);
        fmv_pipeline.render(&mut fmv_encoder, &yuv_surface, &ctx.ldr_output_view);
        ctx.queue.submit(std::iter::once(fmv_encoder.finish()));
        let _ = ctx.device.poll(wgpu::Maintain::wait());

        // Test mipmapped anisotropic texture bind group creation
        let rgba_64 = vec![180u8; 64 * 64 * 4];
        let mip_bg = ctx.create_mipmapped_texture_bind_group(
            64,
            64,
            &rgba_64,
            Some("Test 64x64 Mipmapped Anisotropic Texture"),
        );
        ctx.render_scene(Some(&gpu_map), Some(std::slice::from_ref(&mip_bg)), &[]);
        let _ = ctx.device.poll(wgpu::Maintain::wait());

        // Test SH2-70 & SH2-72: Multi-pass Opaque/Cutout, Coplanar Decal (depth-biased), and Transparent pipelines
        let mut multi_group_map = create_synthetic_cube_map();
        let base_batch = multi_group_map.batches[0].clone();
        multi_group_map.batches.push(MapBatch {
            group: BatchGroup::Decal,
            material_index: 0,
            geo_id: 2,
            ..base_batch.clone()
        });
        multi_group_map.batches.push(MapBatch {
            group: BatchGroup::Transparent,
            material_index: 0,
            geo_id: 3,
            ..base_batch
        });

        let gpu_multi = GpuMap::from_map(&ctx.device, &multi_group_map);
        assert_eq!(gpu_multi.batches.len(), 3);
        assert_eq!(gpu_multi.batches[0].group, BatchGroup::Opaque);
        assert!(!gpu_multi.batches[0].is_transparent);
        assert_eq!(gpu_multi.batches[1].group, BatchGroup::Decal);
        assert!(!gpu_multi.batches[1].is_transparent);
        assert_eq!(gpu_multi.batches[2].group, BatchGroup::Transparent);
        assert!(gpu_multi.batches[2].is_transparent);

        ctx.render_gpu_map(&gpu_multi);
        ctx.render_scene(Some(&gpu_multi), Some(&[mip_bg]), &[]);
        let _ = ctx.device.poll(wgpu::Maintain::wait());

        // Test SH2-105: Room 312 Sunset ambient tint, Rm 307 Closet darkened preset, and PS2 DoF + Motion Blur GPU compute passes
        ctx.update_spotlight(&light::SpotlightUniforms {
            ambient_tint: [1.0, 1.0, 227.0 / 255.0, 0.55],
            ..light::SpotlightUniforms::default()
        });
        ctx.update_post(&post::PostUniforms {
            time: 0.5,
            grain_intensity: 0.65,
            exposure: 1.0,
            frame_count: 15,
            dof_tap_offset_px: [1.5, -1.5],
            dof_strength: 0.85,
            motion_blur_strength: 0.60,
            ..post::PostUniforms::default()
        });
        ctx.render_gpu_map(&gpu_multi);
        let _ = ctx.device.poll(wgpu::Maintain::wait());
    }
}

#[test]
fn test_sh2_93_first_person_skeletal_body_region_and_mirror_visibility() {
    use sh2_assets::formats::mdls::parse_mdl;
    use sh2_core::PlayerMeshVisibility;
    use sh2_renderer::{classify_primitive_body_region, GpuSkeletalPrimitive, SkeletalBodyRegion};

    let root = "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2";
    for rel in [
        "data/chr/jms/hll_jms.mdl",
        "data/chr/jms/hhh_jms.mdl",
        "data/chr/mar/lll_mar.mdl",
        "data/chr/mar/hhh_mar.mdl",
    ] {
        let full = format!("{root}/{rel}");
        if !std::path::Path::new(&full).exists() {
            continue;
        }
        let mdl = parse_mdl(&std::fs::read(&full).expect("read mdl")).expect("parse mdl");
        let regions: Vec<SkeletalBodyRegion> = (0..mdl.primitives.len())
            .map(|k| {
                let tris = mdl.primitive_triangles(k);
                classify_primitive_body_region(&mdl, k, &tris)
            })
            .collect();
        assert!(
            regions.contains(&SkeletalBodyRegion::HeadAndHair),
            "{rel} must classify head/hair primitives"
        );
        assert!(
            regions.contains(&SkeletalBodyRegion::UpperTorso),
            "{rel} must classify upper-torso primitives"
        );
        assert!(
            regions.contains(&SkeletalBodyRegion::LowerOrHands),
            "{rel} must preserve lower-body/hand primitives"
        );
    }

    // Primitive with 30 below-neck indices followed by 6 cranial indices.
    let prim = GpuSkeletalPrimitive {
        first_index: 120,
        index_count: 36,
        body_index_count: 30,
        texture_index: 0,
        is_transparent: false,
        backface_culling: true,
        material_type: 2,
        pose_index: 0,
        is_active: true,
        material_dynamic_offset: 0,
    };
    assert_eq!(
        prim.draw_range(PlayerMeshVisibility::FullBody, false),
        Some(120..156)
    );
    assert_eq!(
        prim.draw_range(PlayerMeshVisibility::HideHeadOnly, false),
        Some(120..150),
        "First-Person foreground drops only cranial triangles"
    );
    assert_eq!(
        prim.draw_range(PlayerMeshVisibility::HideHeadOnly, true),
        Some(120..156),
        "Planar mirror reflections must still draw head & hair in First-Person mode"
    );
    let head_only = GpuSkeletalPrimitive {
        body_index_count: 0,
        ..prim.clone()
    };
    assert_eq!(
        head_only.draw_range(PlayerMeshVisibility::HideHeadOnly, false),
        None
    );
    let inactive = GpuSkeletalPrimitive {
        is_active: false,
        ..prim
    };
    assert_eq!(
        inactive.draw_range(PlayerMeshVisibility::FullBody, true),
        None
    );
}

#[test]
fn test_sh2_37_bestiary_materials_hair_and_specular_pipeline() {
    use sh2_assets::formats::anm::{compute_bind_locals, compute_skin_matrices, evaluate_pose};
    use sh2_assets::formats::mdls::parse_mdl;
    use sh2_renderer::*;

    let root = "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2";
    if !std::path::Path::new(root).exists() {
        return;
    }

    // 1. Verify James's breast-pocket flashlight (`pose_index == 21`) is active by default across
    //    all three LOD models (`hhh_jms`, `hll_jms`, `lll_jms`) and pose presets cover weapon grips.
    for (rel, min_presets) in [
        ("data/chr/jms/hhh_jms.mdl", 2usize),
        ("data/chr/jms/hll_jms.mdl", 9),
        ("data/chr/jms/lll_jms.mdl", 9),
    ] {
        let mdl = parse_mdl(&std::fs::read(format!("{root}/{rel}")).expect("read jms mdl"))
            .expect("parse jms mdl");
        assert!(
            mdl.primitives.iter().any(|p| p.pose_index == 21),
            "{rel} must contain breast-pocket flashlight primitives (pose_index == 21)"
        );
        assert!(
            is_default_active_pose(&mdl, 21),
            "{rel} must activate pose_index == 21 by default"
        );
        let presets = discover_pose_presets(&mdl);
        assert!(
            presets.len() >= min_presets,
            "{rel} expected >= {min_presets} pose presets, got {}",
            presets.len()
        );
        assert!(presets[0].active_poses.contains(&21));
    }

    // 2. Compile and render character/boss models (including transparent hair `tprim`,
    //    `material_type == 4` specular gloss submeshes, and planar mirror front-face culling)
    //    through a headless wgpu `RenderContext` with zero validation errors.
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 320,
        height: 240,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        println!("Skipping headless GPU render verification: no suitable GPU adapter");
        return;
    };

    let eye = glam::Vec3::new(0.0, -900.0, 2400.0);
    let view = glam::Mat4::look_at_rh(
        eye,
        glam::Vec3::new(0.0, -850.0, 0.0),
        glam::Vec3::new(0.0, -1.0, 0.0),
    );
    let proj = sh2_renderer::perspective_rh_reverse_z(
        42.0_f32.to_radians(),
        320.0 / 240.0,
        10.0,
        50_000.0,
    );
    ctx.update_camera_with_mode(proj * view, proj.inverse(), eye, 0.0);
    ctx.update_spotlight(&light::SpotlightUniforms {
        position: [eye.x, eye.y, eye.z, 1.0],
        direction_inner: [0.0, 0.0, -1.0, 0.90],
        color_outer: [2.4, 2.2, 1.9, 0.70],
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        ..Default::default()
    });

    let min_align = ctx.device.limits().min_uniform_buffer_offset_alignment;

    for (rel, expect_specular, expect_transparent) in [
        ("data/chr/jms/hhh_jms.mdl", true, true),
        ("data/chr/jms/lll_jms.mdl", true, true),
        ("data/chr/red/red.mdl", true, false),
        ("data/chr/oni/oni.mdl", true, false),
        ("data/chr/mar/hhh_mar.mdl", true, true),
        ("data/chr/mar/lll_mar.mdl", true, true),
        ("data/chr2/mar/lxx_mar.mdl", true, true),
    ] {
        let mdl =
            parse_mdl(&std::fs::read(format!("{root}/{rel}")).expect("read mdl")).expect("parse");
        let mut gpu_mesh = ctx.compile_skeletal_mesh(&mdl);

        assert_eq!(
            gpu_mesh.primitives.iter().any(|p| p.material_type == 4),
            expect_specular,
            "Unexpected specular material_type == 4 presence in {rel}"
        );
        assert_eq!(
            gpu_mesh.primitives.iter().any(|p| p.is_transparent),
            expect_transparent,
            "Unexpected two-pass transparent hair/cutout presence in {rel}"
        );

        // Verify Maria's `tid = 1245` gloss-mask fingernails stay opaque while `tid = 1246` hair cards
        // on `lll_mar` / `lxx_mar` (and `prim[23]` on `lll_jms`) promote to two-pass alpha.
        if rel == "data/chr/jms/lll_jms.mdl" {
            assert!(
                gpu_mesh.primitives[23].is_transparent,
                "lll_jms prim[23] hair card must promote to two-pass transparency"
            );
            assert!(!gpu_mesh.primitives[0].is_transparent);
        }
        if rel == "data/chr/mar/lll_mar.mdl" {
            assert!(!gpu_mesh.primitives[11].is_transparent);
            assert!(!gpu_mesh.primitives[12].is_transparent);
            for k in [19, 20, 21, 22, 24, 25] {
                assert!(
                    gpu_mesh.primitives[k].is_transparent,
                    "lll_mar prim[{k}] hair card must promote to two-pass transparency"
                );
            }
        }
        if rel == "data/chr2/mar/lxx_mar.mdl" {
            assert!(!gpu_mesh.primitives[14].is_transparent);
            assert!(!gpu_mesh.primitives[15].is_transparent);
            for k in [24, 25, 26, 27, 29, 30] {
                assert!(
                    gpu_mesh.primitives[k].is_transparent,
                    "lxx_mar prim[{k}] hair card must promote to two-pass transparency"
                );
            }
        }

        for prim in &gpu_mesh.primitives {
            assert_eq!(
                prim.material_dynamic_offset % min_align,
                0,
                "{rel}: unaligned dynamic material offset {}",
                prim.material_dynamic_offset
            );
        }

        let presets = discover_pose_presets(&mdl);
        if presets.len() > 1 {
            gpu_mesh.apply_pose_preset(&presets[1]);
            gpu_mesh.apply_pose_preset(&presets[0]);
        }

        let bind_locals = compute_bind_locals(&mdl.parents, &mdl.initial_matrices);
        let empty_frame = sh2_assets::formats::anm::AnimationFrame {
            bones: vec![None; mdl.bone_count],
        };
        let pose = evaluate_pose(&mdl.parents, &bind_locals, &empty_frame);
        let skin = compute_skin_matrices(&pose, &mdl.initial_matrices);
        let mut mirror_skin = skin.clone();
        for m in &mut mirror_skin {
            m[0][0] = -m[0][0];
            m[0][1] = -m[0][1];
            m[0][2] = -m[0][2];
            m[0][3] = -m[0][3];
        }

        let draws = [
            (&gpu_mesh, skin.as_slice(), None),
            (&gpu_mesh, mirror_skin.as_slice(), None),
        ];
        ctx.render_scene(None, None, &draws);
        let _ = ctx.device.poll(wgpu::Maintain::wait());
    }
}

#[test]
fn test_sh2_225_prev_frame_copy_skip_and_capture_transitions() {
    use sh2_renderer::{post, RenderContext, RendererConfig};

    let config = RendererConfig {
        width: 64,
        height: 64,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    };
    let Some(mut ctx) = RenderContext::new_headless(config) else {
        return;
    };

    // 1. Normal idle frame (no motion blur, no filter retain): skips prev_frame copy.
    ctx.update_post(&post::PostUniforms {
        frame_count: 1,
        motion_blur_strength: 0.0,
        flags: 0,
        ..post::PostUniforms::default()
    });
    ctx.render_scene(None, None, &[]);
    assert!(
        !ctx.is_prev_frame_valid(),
        "idle frames must skip prev_frame_texture copy"
    );

    // 2. Transition into `POST_FLAG_FILTER_RETAIN` (`false -> true`): captures live frame once.
    ctx.update_post(&post::PostUniforms {
        frame_count: 2,
        motion_blur_strength: 0.0,
        flags: post::POST_FLAG_FILTER_RETAIN,
        ..post::PostUniforms::default()
    });
    ctx.render_scene(None, None, &[]);
    assert!(
        ctx.is_prev_frame_valid(),
        "first POST_FLAG_FILTER_RETAIN frame must capture live output into prev_frame_texture"
    );

    // 3. Subsequent retained frame keeps `prev_frame_valid == true` without overwriting it.
    ctx.update_post(&post::PostUniforms {
        frame_count: 3,
        motion_blur_strength: 0.0,
        flags: post::POST_FLAG_FILTER_RETAIN,
        ..post::PostUniforms::default()
    });
    ctx.render_scene(None, None, &[]);
    assert!(ctx.is_prev_frame_valid());

    // 4. Resize invalidates `prev_frame_valid` so the next frame re-captures cleanly.
    ctx.resize(96, 96);
    assert!(
        !ctx.is_prev_frame_valid(),
        "resize must invalidate prev_frame_valid"
    );

    // 5. Transition into `motion_blur_strength > 0.001` captures a valid frame immediately.
    ctx.update_post(&post::PostUniforms {
        frame_count: 4,
        motion_blur_strength: 0.5,
        flags: 0,
        ..post::PostUniforms::default()
    });
    ctx.render_scene(None, None, &[]);
    assert!(
        ctx.is_prev_frame_valid(),
        "active motion blur must copy ldr_output_texture into prev_frame_texture"
    );

    // 6. Disabling motion blur skips the copy again and invalidates stale prev_frame_texture.
    ctx.update_post(&post::PostUniforms {
        frame_count: 5,
        motion_blur_strength: 0.0,
        flags: 0,
        ..post::PostUniforms::default()
    });
    ctx.render_scene(None, None, &[]);
    assert!(!ctx.is_prev_frame_valid());
}

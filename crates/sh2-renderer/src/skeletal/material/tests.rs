use super::*;

fn sample_prim(mtype: u8, cull: u32, spec: [f32; 3], spec_scale: f32) -> ModelPrimitive {
    ModelPrimitive {
        bone_indices: vec![0],
        pair_indices: vec![],
        texture_index: 0,
        start: 0,
        length: 3,
        pose_index: 0,
        material_type: mtype,
        backface_culling: cull,
        diffuse: [0.7, 0.7, 0.7],
        ambient: [0.3, 0.3, 0.3],
        specular: spec,
        specular_scale: spec_scale,
        envmap_coeff: 0,
        is_transparent: false,
    }
}

#[test]
fn material_uniform_normalizes_ps2_specular_and_shininess() {
    // Pyramid Head `red.mdl` `prim[0]` (`material_type == 4`, `specular_scale == 4.68`, `spec ~= 82.43`)
    let red_helmet = sample_prim(4, 1, [82.43, 83.84, 82.43], 4.68);
    let u = SkeletalMaterialUniforms::from_primitive(&red_helmet);
    assert_eq!(u.diffuse_mtype[3], 4.0);
    assert_eq!(u.specular_cull[3], 1.0);
    assert!((u.specular_cull[0] - 82.43 / 128.0).abs() < 1e-5);
    assert!((u.ambient_shininess[3] - 4.68).abs() < 1e-5);

    // James `hhh_jms.mdl` `prim[1]` eyes (`material_type == 4`, `specular_scale == 3.25`)
    let jms_eyes = sample_prim(4, 1, [128.0, 128.0, 128.0], 3.25);
    let u_jms_eyes = SkeletalMaterialUniforms::from_primitive(&jms_eyes);
    assert!((u_jms_eyes.ambient_shininess[3] - 3.25).abs() < 1e-5);

    // Non-positive or non-finite `specular_scale` falls back to `DEFAULT_SPECULAR_UV_SCALE` (`0.5`).
    let zero_spec = sample_prim(4, 1, [128.0, 128.0, 128.0], 0.0);
    assert_eq!(
        SkeletalMaterialUniforms::from_primitive(&zero_spec).ambient_shininess[3],
        DEFAULT_SPECULAR_UV_SCALE
    );
    let nan_spec = sample_prim(4, 1, [128.0, 128.0, 128.0], f32::NAN);
    assert_eq!(
        SkeletalMaterialUniforms::from_primitive(&nan_spec).ambient_shininess[3],
        DEFAULT_SPECULAR_UV_SCALE
    );

    // Maria `hhh_mar.mdl` `prim[3]` eyes (`specular == 384.0` -> unclamped `384.0 / 128.0 = 3.0`,
    // matching `sh2pc.exe` `FUN_00501540` `0x00501a47` & `SLUS_202.28` `MakeSpecularPacket` `0x0012d090`)
    let mar_eyes = sample_prim(4, 1, [384.0, 384.0, 384.0], 3.25);
    let u_eyes = SkeletalMaterialUniforms::from_primitive(&mar_eyes);
    assert!((u_eyes.specular_cull[0] - 3.0).abs() < 1e-6);
    assert!((u_eyes.specular_cull[1] - 3.0).abs() < 1e-6);
    assert!((u_eyes.specular_cull[2] - 3.0).abs() < 1e-6);

    // `material_type == 2` and `3` must zero specular even if raw bytes are non-zero (`arm.mdl`, `tyu.mdl`)
    let mut arm_prim = sample_prim(3, 0, [85.38, 83.20, 84.61], 0.0);
    arm_prim.envmap_coeff = 0x40;
    let u_arm = SkeletalMaterialUniforms::from_primitive(&arm_prim);
    assert_eq!(u_arm.specular_cull, [0.0, 0.0, 0.0, 0.0]);
    assert!((u_arm._reserved[0] - 0.5).abs() < 1e-6);
}

#[test]
fn packed_material_buffer_respects_256_byte_alignment() {
    let prims = vec![
        sample_prim(2, 1, [0.0; 3], 0.0),
        sample_prim(4, 0, [128.0; 3], 3.25),
    ];
    let (bytes, offsets) = pack_aligned_material_buffer(&prims, 256);
    assert_eq!(offsets, vec![0, 256]);
    assert_eq!(bytes.len(), 512);
}

#[test]
fn gs_alpha_test_matches_slus_002a9780_and_sh2pc_00503800() {
    let atest = GsAlphaTest::from_gs_test_1(PS2_GS_TEST_ALPHA_GREATER_ZERO);
    assert!(atest.enabled);
    assert_eq!(atest.atst, 6);
    assert_eq!(atest.aref, 0);
    assert_eq!(atest.afail, 0);
    assert!(!atest.passes(0));
    assert!(atest.passes(1));
    assert!(atest.passes(255));

    let opaque = GsAlphaTest::from_gs_test_1(PS2_GS_TEST_OPAQUE_NO_ATEST);
    assert!(!opaque.enabled);
    assert!(opaque.passes(0));
    assert!(opaque.passes(128));

    // Verify normalized UNORM threshold matches `alpha_u8 > 0` across all 256 8-bit values:
    for a in 0u8..=255 {
        let norm = (a as f32) / 255.0;
        assert_eq!(norm >= PS2_ALPHA_TEST_THRESHOLD, atest.passes(a));
    }

    // Verify WGSL shader uses the exact PS2 alpha-test constant (`alpha_u8 > 0`, `SH2-206`, `SH2-348`)
    // in both opaque (`pass_mode == 0u`) and Vanilla PS2 sorted transparent (`pass_mode == 1u/2u`) paths,
    // and gates the Enhanced two-pass `0.5` core/fringe split strictly behind `!is_vanilla_ps2`.
    let wgsl = super::super::shader::WGSL_SKINNING_SHADER;
    assert!(wgsl.contains("PS2_ALPHA_TEST_THRESHOLD"));
    assert!(!wgsl.contains("PS2_ALPHA_OPAQUE_THRESHOLD"));
    assert!(!wgsl.contains("tex_color.a < 0.90"));
    assert!(!wgsl.contains("tex_color.a >= 0.90"));
    assert!(
        wgsl.contains("if material._reserved.w > 0.5 && tex_color.a < PS2_ALPHA_TEST_THRESHOLD")
    );
    assert!(wgsl.contains("let min_alpha = select(0.5, PS2_ALPHA_TEST_THRESHOLD, is_vanilla_ps2);"));
    assert!(wgsl.contains(
        "if is_vanilla_ps2 || tex_color.a < PS2_ALPHA_TEST_THRESHOLD || tex_color.a >= 0.5"
    ));
}

#[test]
fn opaque_alpha_test_reserved_flag_matches_sh2pc_fun_004ffde0() {
    assert_eq!(SkeletalMaterialUniforms::default()._reserved[3], 1.0);
    assert_eq!(
        SkeletalMaterialUniforms::from_primitive(&sample_prim(2, 1, [0.0; 3], 0.0))._reserved[3],
        1.0
    );

    let elem_size = std::mem::size_of::<SkeletalMaterialUniforms>();
    let build_model = |chara_id: u32| ModelFile {
        chara_id,
        bone_count: 1,
        parents: vec![255],
        initial_matrices: Vec::new(),
        inv_initial_matrices: Vec::new(),
        pairs: Vec::new(),
        pair_matrices: Vec::new(),
        primitives: vec![sample_prim(2, 1, [0.0; 3], 0.0)],
        strip_indices: Vec::new(),
        vertices: sh2_assets::formats::mdls::ModelVertices::default(),
        textures: std::collections::HashMap::new(),
        dxt4_texture_ids: std::collections::HashSet::new(),
        clusters: Vec::new(),
    };

    for exempt_id in [0x0403u32, 0x0426, 0x0712, 0x0722] {
        let model = build_model(exempt_id);
        let (bytes, offsets) = pack_aligned_material_buffer_for_model_named(&model, "", 256);
        let mat: &SkeletalMaterialUniforms =
            bytemuck::from_bytes(&bytes[offsets[0] as usize..offsets[0] as usize + elem_size]);
        assert_eq!(
            mat._reserved[3], 0.0,
            "exempt chara_id 0x{exempt_id:04x} must disable opaque alpha-test"
        );
    }

    for normal_id in [0x0100u32, 0x0106, 0x0208] {
        let model = build_model(normal_id);
        let (bytes, offsets) = pack_aligned_material_buffer_for_model_named(&model, "", 256);
        let mat: &SkeletalMaterialUniforms =
            bytemuck::from_bytes(&bytes[offsets[0] as usize..offsets[0] as usize + elem_size]);
        assert_eq!(
            mat._reserved[3], 1.0,
            "non-exempt chara_id 0x{normal_id:04x} must enable opaque alpha-test"
        );
    }
}

#[test]
fn vanilla_ps2_pcss_params_helper_discriminates_profiles() {
    assert!(crate::lighting_ops::is_vanilla_ps2_pcss_params([
        0.0, 0.66, 0.024, 1.0
    ]));
    assert!(crate::lighting_ops::is_vanilla_ps2_pcss_params([
        0.0, 0.0, 0.0, 0.0
    ]));
    assert!(!crate::lighting_ops::is_vanilla_ps2_pcss_params([
        0.0, 0.66, 0.024, 0.5
    ]));
    assert!(!crate::lighting_ops::is_vanilla_ps2_pcss_params([
        1.0, 0.66, 0.024, 0.5
    ]));
}

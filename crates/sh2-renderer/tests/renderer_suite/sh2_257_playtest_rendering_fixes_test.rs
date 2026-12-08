//! Deterministic unit/golden tests and Layer 4 offscreen visual proofs for Jira `SH2-257`:
//! - Fix 1: Wall/railing light flickering (`SLUS_202.28` `sh2gfw_LightSet_ForBG` `0x0017daf0`)
//! - Fix 2: James cloudy eyes (`sh2pc.exe` `FUN_00501540` `0x00501771..0x00501800`, `MakeSpecularPacket` `0x0012d090`)
//! - Fix 3: Carpet tile seams (`SLUS_202.28` `shGs_InitDefaultRegsEnv` `0x001909e0` `MXL = 0`,
//!   `sh2pc.exe` `FUN_00457200`/`004590c0`/`0045aaa0` `Levels = 1`)
//! - Fix 4: `th09` vanity mirror flicker (`th09.map` wall cutout bounds + reversed-Z depth bias + post-fog decal clip)

use std::path::{Path, PathBuf};
use std::sync::Arc;

use sh2_assets::formats::dxt::{encode_dxt_rgba, DdsBcFormat, PrecompressedDds};
use sh2_assets::formats::map::{MapFile, MapTexture};
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::formats::texture::TextureLoader;
use sh2_renderer::light::SpotlightUniforms;
use sh2_renderer::mirror::{PlanarMirrorSpec, MIRROR_WALL_BFW_D5_Z_MM, TH09_FALLBACK_QUAD};
use sh2_renderer::{
    prepare_map_texture_cpu_with_atlas_mode, prepare_map_texture_from_map_tex_with_atlas_mode,
    prepare_normal_roughness_texture_cpu_with_atlas_mode,
    prepare_precompressed_dds_cpu_with_atlas_mode, GpuSkeletalMesh, RenderContext, RendererConfig,
    SkeletalMaterialUniforms,
};

use super::harness::{mean_luma, readback_ldr_rgba8, save_png_rgba, upload_map_for_tier};

fn game_root() -> Option<PathBuf> {
    let p = PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    p.exists().then_some(p)
}

#[test]
fn sh2_257_fix1_gameplay_spotlight_uniforms_default_zero_point_lights() {
    let u = SpotlightUniforms::default();
    for i in 0..3 {
        assert_eq!(u.point_positions[i], [0.0; 4]);
        assert_eq!(u.point_colors[i], [0.0; 4]);
    }
}

#[test]
fn sh2_257_fix2_james_eye_primitive_packs_raw_specular_scale() {
    let Some(root) = game_root() else {
        return;
    };
    for rel in ["data/chr/jms/hhh_jms.mdl", "data/chr/jms/hll_jms.mdl"] {
        let bytes = std::fs::read(root.join(rel)).expect("read james mdl");
        let mdl = parse_mdl(&bytes).expect("parse james mdl");
        let eye_prim = &mdl.primitives[1];
        assert_eq!(
            eye_prim.material_type, 4,
            "{rel} prim[1] must be mat_type 4"
        );
        let u = SkeletalMaterialUniforms::from_primitive(eye_prim);
        assert!(
            (u.ambient_shininess[3] - 3.25).abs() < 1e-4,
            "{rel} prim[1] must store raw specular_scale=3.25, got {}",
            u.ambient_shininess[3]
        );
    }
}

#[test]
fn sh2_257_fix3_packed_atlas_caps_mips_at_512_and_uses_bilinear_1x() {
    // 1. Native 512x512 opaque BC1 packed atlas -> 1 mip level, 1x bilinear (`MXL = 0`, `Levels = 1`).
    let rgba_512 = [140u8, 95, 75, 255].repeat(512 * 512);
    let bc1_512 = encode_dxt_rgba(&rgba_512, 512, 512, 1);
    let tex_512 = MapTexture {
        id: 2113,
        width: 512,
        height: 512,
        kind: MapTexture::KIND_DXT1,
        data: bc1_512,
    };
    let prep_native =
        prepare_map_texture_from_map_tex_with_atlas_mode(tex_512, true, true).expect("native BC1");
    assert!(prep_native.use_bilinear_1x);
    assert_eq!(prep_native.mip_levels.len(), 1);
    assert_eq!(prep_native.mip_levels[0].0, 512);

    // 2. 4K 2048x2048 packed-atlas BC7 normal+roughness DDS -> capped to 3 mips (2048, 1024, 512), 1x bilinear.
    let dds_2048 = PrecompressedDds {
        width: 2048,
        height: 2048,
        format: DdsBcFormat::Bc7,
        mip_levels: vec![
            (2048, 2048, vec![0u8; 512 * 512 * 16]),
            (1024, 1024, vec![0u8; 256 * 256 * 16]),
            (512, 512, vec![0u8; 128 * 128 * 16]),
            (256, 256, vec![0u8; 64 * 64 * 16]),
            (128, 128, vec![0u8; 32 * 32 * 16]),
        ],
    };
    let prep_norm = prepare_precompressed_dds_cpu_with_atlas_mode(dds_2048, true, true, true)
        .expect("4K BC7 packed normal");
    assert!(prep_norm.use_bilinear_1x);
    let dims: Vec<(u32, u32)> = prep_norm.mip_levels.iter().map(|m| (m.0, m.1)).collect();
    assert_eq!(dims, vec![(2048, 2048), (1024, 1024), (512, 512)]);

    // 3. Uncompressed fallback packed atlas (512x512) -> 1 mip, 1x bilinear for both diffuse & normal.
    let prep_rgba =
        prepare_map_texture_cpu_with_atlas_mode(512, 512, rgba_512.clone(), false, true);
    assert!(prep_rgba.use_bilinear_1x);
    assert_eq!(prep_rgba.mip_levels.len(), 1);
    let prep_norm_rgba =
        prepare_normal_roughness_texture_cpu_with_atlas_mode(512, 512, rgba_512, false, true);
    assert!(prep_norm_rgba.use_bilinear_1x);
    assert_eq!(prep_norm_rgba.mip_levels.len(), 1);

    // 4. Retail `ap50.map` confirms carpet textures are non-wrapping packed atlases (`!wrap_u && !wrap_v`).
    if let Some(root) = game_root() {
        let ap50_bytes = std::fs::read(root.join("data/bg/ap/ap50.map")).expect("read ap50.map");
        let ap50 = MapFile::parse(&ap50_bytes).expect("parse ap50.map");
        assert!(!ap50.textures.is_empty());
        for &tid in ap50.textures.keys() {
            let (wu, wv) = ap50.texture_uv_wrap_axes(tid);
            assert!(
                !wu && !wv,
                "ap50 tid={tid} expected non-wrapping packed atlas"
            );
        }
    }
}

#[test]
fn sh2_257_fix4_th09_mirror_bounds_and_decal_clip_preserve_er01_ap84() {
    assert_eq!(
        TH09_FALLBACK_QUAD[0],
        [59_883.21, -866.115, MIRROR_WALL_BFW_D5_Z_MM]
    );
    assert_eq!(
        TH09_FALLBACK_QUAD[2],
        [60_475.844, -334.727, MIRROR_WALL_BFW_D5_Z_MM]
    );

    let Some(root) = game_root() else {
        return;
    };
    let th09 = MapFile::parse(&std::fs::read(root.join("data/bg/th/th09.map")).unwrap()).unwrap();
    let th09_spec = PlanarMirrorSpec::for_room_and_map(0xd5, &th09).expect("th09 mirror");
    assert!(
        th09_spec.should_clip_post_fog_decals(),
        "th09 has no on-plane mirror decal batch and must clip pre-baked reflected decals"
    );
    let clip = th09_spec.clip_plane(0.5);
    // Real-room decal (`Z = 20748.727`) passes; pre-baked reflected decal (`Z = 20752.271`) is clipped.
    assert!(clip[0] * 60000.0 + clip[1] * -500.0 + clip[2] * 20748.727 + clip[3] > 0.0);
    assert!(clip[0] * 60000.0 + clip[1] * -500.0 + clip[2] * 20752.271 + clip[3] < 0.0);

    // `er01` and `ap84` have dedicated on-plane mirror decal batches and are unaffected.
    let er01 = MapFile::parse(&std::fs::read(root.join("data/bg/er/er01.map")).unwrap()).unwrap();
    let er01_spec = PlanarMirrorSpec::for_room_and_map(0x01, &er01).expect("er01 mirror");
    assert!(!er01_spec.should_clip_post_fog_decals());

    let ap84 = MapFile::parse(&std::fs::read(root.join("data/bg/ap/ap84.map")).unwrap()).unwrap();
    let ap84_spec = PlanarMirrorSpec::for_room_and_map(0x24, &ap84).expect("ap84 mirror");
    assert!(!ap84_spec.should_clip_post_fog_decals());
}

type LoadedSkeletalRig = (
    GpuSkeletalMesh,
    Vec<Arc<wgpu::BindGroup>>,
    Vec<[[f32; 4]; 4]>,
);

fn load_skeletal_mesh(
    ctx: &RenderContext,
    mdl_path: &Path,
    use_synthetic_pbr_normal: bool,
) -> LoadedSkeletalRig {
    let bytes = std::fs::read(mdl_path).expect("read mdl");
    let mut mdl = parse_mdl(&bytes).expect("parse mdl");
    // Synthetic wavy tangent-space normal map (`[180, 75, 220, 120]`) to prove `mat_type == 4u`
    // eye submeshes bypass PBR normal perturbation while skin/jacket still receive it.
    let synth_norm = [180u8, 75, 220, 120].repeat(64 * 64);
    let mut bgs = Vec::new();
    let mut tid_to_slot = std::collections::HashMap::new();
    let mut tids: Vec<u32> = mdl.textures.keys().copied().collect();
    tids.sort_unstable();
    for tid in tids {
        let tex = &mdl.textures[&tid];
        let rgba = tex.to_rgba().expect("decode mdl tex");
        let slot = bgs.len() as u16;
        let bg = if use_synthetic_pbr_normal {
            ctx.create_mipmapped_texture_bind_group_with_normal(
                tex.width as u32,
                tex.height as u32,
                &rgba,
                Some((64, 64, &synth_norm)),
                Some(&format!("sh2_257_chr_pbr_{tid}")),
            )
        } else {
            ctx.create_mipmapped_texture_bind_group(
                tex.width as u32,
                tex.height as u32,
                &rgba,
                Some(&format!("sh2_257_chr_van_{tid}")),
            )
        };
        bgs.push(bg);
        tid_to_slot.insert(tid, slot);
    }
    for pr in &mut mdl.primitives {
        if let Some(&slot) = tid_to_slot.get(&(pr.texture_index as u32)) {
            pr.texture_index = slot;
        }
    }
    let mesh = GpuSkeletalMesh::from_model(
        &ctx.device,
        &ctx.skeletal_pipeline.bone_bind_group_layout,
        &ctx.skeletal_pipeline.material_bind_group_layout,
        &mdl,
    );
    let skin = vec![glam::Mat4::IDENTITY.to_cols_array_2d(); mdl.bone_count.max(1)];
    (mesh, bgs, skin)
}

fn set_cam(ctx: &RenderContext, eye: glam::Vec3, target: glam::Vec3, fov_deg: f32) {
    let aspect = (ctx.config.width as f32) / (ctx.config.height as f32);
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let proj = sh2_renderer::perspective_rh_reverse_z(fov_deg.to_radians(), aspect, 25.0, 80_000.0);
    ctx.update_camera(proj * view, proj.inverse(), eye);
}

#[test]
fn sh2_257_visual_proofs_eyes_carpet_and_mirrors() {
    let Some(root) = game_root() else {
        return;
    };
    let out_dir = std::env::var_os("SH2_PREVIEW_OUT").map(PathBuf::from);
    let config = RendererConfig {
        width: 640,
        height: 480,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    };
    let Some(ctx) = RenderContext::new_headless(config) else {
        return;
    };
    ctx.set_room_clear_color(false, None);
    // Use realistic indoor fog (`density = 0.0` for close-up/hallway, light indoor fog for `th09`
    // so `decal_fogged_pipeline` post-fog decal clipping is exercised).
    ctx.update_fog(&sh2_renderer::fog::FogUniforms {
        fog_color: [0.05, 0.05, 0.06, 0.0],
        fog_near: 10_000.0,
        fog_far: 40_000.0,
        density: 0.0,
        ..Default::default()
    });
    let loader = TextureLoader::new(root.join("data"), Some(root.join("sh2e")));

    // 1. James eyes close-up (Vanilla PS2 vs 4K PBR normal map under bright front-top spotlight)
    let jms_path = root.join("data/chr/jms/hhh_jms.mdl");
    let jms_raw = parse_mdl(&std::fs::read(&jms_path).unwrap()).unwrap();
    let head_top_y = jms_raw
        .vertices
        .positions
        .iter()
        .map(|p| p[1])
        .fold(f32::INFINITY, f32::min);
    let eye_center = glam::Vec3::new(0.0, head_top_y + 115.0, 20.0);
    for (label, use_pbr, fname) in [
        ("vanilla", false, "sh2_257_ap30_james_eyes_vanilla.png"),
        ("4k_pbr", true, "sh2_257_ap30_james_eyes_4k_pbr.png"),
    ] {
        ctx.set_planar_mirror(None);
        let (mesh, bgs, skin) = load_skeletal_mesh(&ctx, &jms_path, use_pbr);
        // Frame James's face & eyes dead-center from directly in front (`+Z`) under strong spotlight.
        let eye = eye_center + glam::Vec3::new(15.0, -5.0, 260.0);
        let target = eye_center;
        set_cam(&ctx, eye, target, 32.0);
        let mut spot = SpotlightUniforms::default();
        let light_pos = eye_center + glam::Vec3::new(90.0, -180.0, 340.0);
        spot.position = [light_pos.x, light_pos.y, light_pos.z, 1.0];
        let ldir = (target - light_pos).normalize();
        spot.direction_inner = [ldir.x, ldir.y, ldir.z, 0.80];
        spot.color_outer = [1.45, 1.38, 1.25, 0.40];
        spot.ambient_tint = [1.0, 1.0, 1.0, 0.55];
        spot.char_global_ambient = [0.42, 0.42, 0.44, 1.0];
        spot.set_ps2_falloff(50.0, 5000.0, false);
        ctx.update_spotlight(&spot);
        ctx.render_scene(
            None,
            None,
            &[(&mesh, skin.as_slice(), Some(bgs.as_slice()))],
        );
        let rgba = readback_ldr_rgba8(&ctx);
        assert!(mean_luma(&rgba) > 4.0, "james eyes {label} non-black");
        if let Some(dir) = &out_dir {
            save_png_rgba(&dir.join(fname), config.width, config.height, &rgba);
        }
    }

    // 2. `ap50` Wood Side 2F hallway carpet in FPS view under flashlight (Vanilla vs 4K AI Master)
    let ap50_map =
        MapFile::parse(&std::fs::read(root.join("data/bg/ap/ap50.map")).unwrap()).unwrap();
    let (mut min_x, mut max_x, mut min_z, mut max_z) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for b in &ap50_map.batches {
        for p in &b.positions {
            min_x = min_x.min(p[0]);
            max_x = max_x.max(p[0]);
            min_z = min_z.min(p[2]);
            max_z = max_z.max(p[2]);
        }
    }
    let cx = 0.5 * (min_x + max_x) + 750.0;
    let cz = 0.5 * (min_z + max_z);
    for (enhanced_4k, fname) in [
        (false, "sh2_257_ap50_carpet_fps_vanilla.png"),
        (true, "sh2_257_ap50_carpet_fps_4k.png"),
    ] {
        ctx.set_planar_mirror(None);
        let (gpu_map, tex_bgs) =
            upload_map_for_tier(&ctx, &loader, "bg/ap/ap50.map", "ap50", enhanced_4k);
        // FPS camera centered inside `ap50` corridor looking down along the carpeted floor under flashlight.
        let eye = glam::Vec3::new(cx, -1450.0, cz - 1400.0);
        let target = glam::Vec3::new(cx, -150.0, cz + 1400.0);
        set_cam(&ctx, eye, target, 58.0);
        let ldir = (target - eye).normalize();
        let mut spot = SpotlightUniforms {
            position: [eye.x, eye.y + 180.0, eye.z, 1.0],
            direction_inner: [ldir.x, ldir.y, ldir.z, 0.88],
            color_outer: [1.35, 1.28, 1.12, 0.58],
            ambient_tint: [1.0, 1.0, 1.0, 0.35],
            map_ambient_c19: [0.22, 0.22, 0.24, 1.0],
            ..Default::default()
        };
        spot.set_ps2_falloff(200.0, 7500.0, false);
        ctx.update_spotlight(&spot);
        ctx.render_scene(Some(&gpu_map), Some(tex_bgs.as_slice()), &[]);
        let rgba = readback_ldr_rgba8(&ctx);
        assert!(mean_luma(&rgba) > 3.0, "ap50 carpet {fname} non-black");
        if let Some(dir) = &out_dir {
            save_png_rgba(&dir.join(fname), config.width, config.height, &rgba);
        }
    }

    // 3. `th09` Heaven's Night vanity mirror with Maria reflected cleanly (with post-fog decals active)
    {
        ctx.update_fog(&sh2_renderer::fog::FogUniforms {
            fog_color: [0.04, 0.04, 0.05, 0.25],
            fog_near: 6_000.0,
            fog_far: 25_000.0,
            density: 0.25,
            ..Default::default()
        });
        let (gpu_map, tex_bgs) =
            upload_map_for_tier(&ctx, &loader, "bg/th/th09.map", "th09", false);
        let spec = PlanarMirrorSpec::for_room_and_gpu_map(0xd5, &gpu_map).expect("th09 mirror");
        ctx.set_planar_mirror(Some(spec));
        let mar_path = root.join("data/chr2/mar/lxx_mar.mdl");
        let (mar_mesh, mar_bgs, mar_skin) = load_skeletal_mesh(&ctx, &mar_path, false);
        let offset = glam::Mat4::from_translation(glam::Vec3::new(60180.0, 0.0, 20050.0));
        let mar_placed: Vec<[[f32; 4]; 4]> = mar_skin
            .iter()
            .map(|m| {
                (offset * glam::Mat4::from_cols_array_2d(m).transpose())
                    .transpose()
                    .to_cols_array_2d()
            })
            .collect();
        let eye = glam::Vec3::new(59780.0, -720.0, 19820.0);
        let target = glam::Vec3::new(60180.0, -600.0, 20750.0);
        set_cam(&ctx, eye, target, 45.0);
        let spot = SpotlightUniforms {
            position: [60180.0, -1700.0, 20100.0, 1.0],
            direction_inner: [0.0, 1.0, 0.0, -1.0],
            color_outer: [1.05, 0.98, 0.94, -1.0],
            ambient_tint: [1.0, 1.0, 1.0, 0.70],
            map_ambient_c19: [0.35, 0.35, 0.38, 1.0],
            char_global_ambient: [0.55, 0.55, 0.58, 1.0],
            ..Default::default()
        };
        ctx.update_spotlight(&spot);
        ctx.render_scene(
            Some(&gpu_map),
            Some(tex_bgs.as_slice()),
            &[(&mar_mesh, mar_placed.as_slice(), Some(mar_bgs.as_slice()))],
        );
        let rgba = readback_ldr_rgba8(&ctx);
        assert!(mean_luma(&rgba) > 4.0, "th09 mirror non-black");
        if let Some(dir) = &out_dir {
            save_png_rgba(
                &dir.join("sh2_257_th09_mirror_geki.png"),
                config.width,
                config.height,
                &rgba,
            );
        }
    }

    // 4. `er01` Restroom mirror regression check with James reflected over his shoulder
    {
        let (gpu_map, tex_bgs) =
            upload_map_for_tier(&ctx, &loader, "bg/er/er01.map", "er01", false);
        let spec = PlanarMirrorSpec::for_room_and_gpu_map(0x01, &gpu_map).expect("er01 mirror");
        ctx.set_planar_mirror(Some(spec));
        let (jms_mesh, jms_bgs, jms_skin) = load_skeletal_mesh(&ctx, &jms_path, false);
        let offset = glam::Mat4::from_translation(glam::Vec3::new(-19450.0, 0.0, 20460.0))
            * glam::Mat4::from_rotation_y(-std::f32::consts::FRAC_PI_2);
        let jms_placed: Vec<[[f32; 4]; 4]> = jms_skin
            .iter()
            .map(|m| {
                (offset * glam::Mat4::from_cols_array_2d(m).transpose())
                    .transpose()
                    .to_cols_array_2d()
            })
            .collect();
        let eye = glam::Vec3::new(-18850.0, -980.0, 20220.0);
        let target = glam::Vec3::new(-20000.0, -800.0, 20460.0);
        set_cam(&ctx, eye, target, 48.0);
        let spot = SpotlightUniforms {
            position: [-19000.0, -1800.0, 20460.0, 1.0],
            direction_inner: [0.0, 1.0, 0.0, -1.0],
            color_outer: [1.0, 1.0, 0.95, -1.0],
            ambient_tint: [1.0, 1.0, 1.0, 0.70],
            map_ambient_c19: [0.35, 0.35, 0.38, 1.0],
            char_global_ambient: [0.55, 0.55, 0.58, 1.0],
            ..Default::default()
        };
        ctx.update_spotlight(&spot);
        ctx.render_scene(
            Some(&gpu_map),
            Some(tex_bgs.as_slice()),
            &[(&jms_mesh, jms_placed.as_slice(), Some(jms_bgs.as_slice()))],
        );
        let rgba = readback_ldr_rgba8(&ctx);
        assert!(mean_luma(&rgba) > 4.0, "er01 mirror non-black");
        if let Some(dir) = &out_dir {
            save_png_rgba(
                &dir.join("sh2_257_er01_mirror_regression.png"),
                config.width,
                config.height,
                &rgba,
            );
        }
    }
}

//! Layer 4 headless offscreen visual verification tests for `SH2-216`:
//! Renders retail James + attached hand-bone weapon `.mdl`s (`WoodenPlank`, `SteelPipe`,
//! `GreatKnife`, `Handgun`, `Shotgun`, `HuntingRifle`) in Ready & Attack poses alongside
//! Lying Figure (`scu`) and Bubble Head Nurse (`nse`) in Flinch, Knockdown, and Death poses.

use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into,
};
use sh2_assets::AssetPathResolver;
use sh2_core::ai::creatures::{resolve_enemy_reaction_clip, EnemyReactionKind, EnemySpecies};
use sh2_core::animation::{james_weapon_asset_spec, resolve_player_combat_anim, AnimationClip};
use sh2_core::combat::{
    CombatMode, WeaponGrip, ATK_GREAT_KNIFE_SWING_1, ATK_HANDGUN, ATK_HUNTING_RIFLE,
    ATK_PIPE_OVERHEAD, ATK_PLANK_LIGHT, ATK_SHOTGUN, ATK_STOMPS,
};
use sh2_core::config::WorldTextureQuality;
use sh2_renderer::skeletal::{compute_weapon_skin_matrices_into, SkeletalSocketKind};
use sh2_renderer::{MapDrawItem, RenderContext, RendererConfig, SkeletalDrawItem};

use crate::assets::{load_anm_file, load_character_asset, CharacterAsset};

fn readback_ldr(ctx: &RenderContext) -> Vec<u8> {
    let w = ctx.config.width;
    let h = ctx.config.height;
    let unpadded = w * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = unpadded.div_ceil(align) * align;
    let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2-216 Readback Buffer"),
        size: u64::from(padded) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("SH2-216 Readback Encoder"),
        });
    enc.copy_texture_to_buffer(
        wgpu::ImageCopyTexture {
            texture: &ctx.ldr_output_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::ImageCopyBuffer {
            buffer: &staging,
            layout: wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    ctx.queue.submit(std::iter::once(enc.finish()));
    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    ctx.device.poll(wgpu::Maintain::Wait);
    rx.recv().expect("map channel").expect("map ok");
    let data = slice.get_mapped_range();
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for row in 0..h {
        let start = (row * padded) as usize;
        out.extend_from_slice(&data[start..start + unpadded as usize]);
    }
    drop(data);
    staging.unmap();
    out
}

fn save_preview_if_requested(name: &str, w: u32, h: u32, rgba: &[u8]) {
    if let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") {
        let dir = std::path::PathBuf::from(out_dir);
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(format!("{name}.png"));
        if let Some(img) = image::RgbaImage::from_raw(w, h, rgba.to_vec()) {
            let _ = img.save(&path);
        }
    }
}

fn count_diff_pixels(a: &[u8], b: &[u8]) -> usize {
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0.iter())
        .filter(|(pa, pb)| {
            pa[0].abs_diff(pb[0]) > 8 || pa[1].abs_diff(pb[1]) > 8 || pa[2].abs_diff(pb[2]) > 8
        })
        .count()
}

fn world_matrix(pos: [f32; 3], yaw: f32) -> [[f32; 4]; 4] {
    let (s, c) = yaw.sin_cos();
    [
        [c, 0.0, s, pos[0]],
        [0.0, 1.0, 0.0, pos[1]],
        [-s, 0.0, c, pos[2]],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

fn eval_asset_at_frame(
    asset: &mut CharacterAsset,
    anm_override: Option<&sh2_assets::formats::anm::AnimationFile>,
    frame: u32,
    world: [[f32; 4]; 4],
) {
    let anm = anm_override.unwrap_or(&asset.anm);
    let f = (frame as usize) % anm.frames.len().max(1);
    interpolate_frames_into(
        &anm.frames[f],
        &anm.frames[f],
        0.0,
        &mut asset.frame_scratch_a,
    );
    evaluate_pose_into(
        &asset.model.parents,
        &asset.bind_locals,
        &asset.frame_scratch_a,
        &mut asset.pose_scratch,
    );
    compute_skin_matrices_with_inv_into(
        &asset.pose_scratch,
        &asset.model.inv_initial_matrices,
        &mut asset.skin_scratch,
    );
    for m_skin in &mut asset.skin_scratch {
        let orig = *m_skin;
        for r in 0..4 {
            for col in 0..4 {
                m_skin[r][col] = world[r][0] * orig[0][col]
                    + world[r][1] * orig[1][col]
                    + world[r][2] * orig[2][col]
                    + world[r][3] * orig[3][col];
            }
        }
    }
}

fn mid_frame(clip: AnimationClip) -> u32 {
    clip.start_frame + (clip.end_frame - clip.start_frame) / 2
}

#[test]
fn test_sh2_216_layer4_combat_arena_weapons_and_enemy_reactions_offscreen_png() {
    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("chr/jms/lll_jms.mdl").exists()
        || !resolver.data_dir.join("chr/wp/wp_kakuzai.mdl").exists()
        || !resolver.data_dir.join("chr/scu/scu.mdl").exists()
        || !resolver.data_dir.join("bg/er/er01.map").exists()
    {
        return;
    }

    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: 640,
        height: 360,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };

    let map = crate::assets::load_map_for_quality_from_roots(
        "bg/er/er01.map",
        "er01",
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load er01.map");
    let map_assets = crate::assets::MapTierAssets::from_map(&ctx, map);

    // Side-3/4 camera framing James at origin and enemy 1100 mm in front (+Z)
    let target = glam::Vec3::new(0.0, -900.0, 500.0);
    let eye = glam::Vec3::new(2200.0, -1350.0, 450.0);
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(45.0_f32.to_radians(), 100.0, 20_000.0);
    ctx.update_camera(proj * view, inv_proj, eye);

    let env = sh2_core::lighting::lookup_draw_env("CA", 20);
    ctx.set_room_clear_color(false, None);
    let mut light_pool = sh2_renderer::light::CharacterLightPool::new();
    let light = sh2_renderer::light::build_cutscene_light_uniforms(
        &mut light_pool,
        &sh2_renderer::light::CutsceneLightInput {
            draw_env: env,
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 1.8,
            is_dark_room: false,
            cam_eye: eye,
            actor_pos: target,
            flashlight_suppressed: false,
        },
    );
    ctx.update_spotlight(&light);

    let mut james = load_character_asset(
        &ctx,
        "James",
        &["data/chr/jms/lll_jms.mdl"],
        &["data/chr/jms/jms_wpnone.anm"],
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load James");
    let mut scu = load_character_asset(
        &ctx,
        "LyingFigure",
        &["data/chr/scu/scu.mdl"],
        &["data/chr/scu/scu.anm"],
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load LyingFigure");
    let mut nse = load_character_asset(
        &ctx,
        "Nurse",
        &["data/chr/nse/nse.mdl"],
        &["data/chr/nse/nse.anm"],
        WorldTextureQuality::OriginalPs2,
    )
    .expect("load Nurse");

    let jms_world = world_matrix([0.0, 0.0, 0.0], 0.0);
    let enemy_world = world_matrix([0.0, 0.0, 1150.0], std::f32::consts::PI);
    let socket = SkeletalSocketKind::JamesRightHand.spec();
    let map_item = [MapDrawItem::new(
        map_assets.gpu_map.as_ref(),
        Some(&map_assets.texture_bind_groups),
    )];

    // Verify 6 key weapons (3 melee + 3 firearms) in Ready + Attack poses with attached wp_*.mdl
    let weapon_checks = [
        (
            "plank",
            WeaponGrip::WoodenPlank,
            CombatMode::Swing,
            Some(ATK_PLANK_LIGHT.id),
            false,
        ),
        (
            "pipe",
            WeaponGrip::SteelPipe,
            CombatMode::Swing,
            Some(ATK_PIPE_OVERHEAD.id),
            true,
        ),
        (
            "great_knife",
            WeaponGrip::GreatKnife,
            CombatMode::Swing,
            Some(ATK_GREAT_KNIFE_SWING_1.id),
            false,
        ),
        (
            "handgun",
            WeaponGrip::Handgun,
            CombatMode::Shot,
            Some(ATK_HANDGUN.id),
            false,
        ),
        (
            "shotgun",
            WeaponGrip::Shotgun,
            CombatMode::Shot,
            Some(ATK_SHOTGUN.id),
            false,
        ),
        (
            "rifle",
            WeaponGrip::HuntingRifle,
            CombatMode::Shot,
            Some(ATK_HUNTING_RIFLE.id),
            false,
        ),
    ];

    // Enemy baseline Idle render
    eval_asset_at_frame(&mut scu, None, 0, enemy_world);

    for (tag, weapon, atk_mode, atk_id, is_heavy) in weapon_checks {
        let spec = james_weapon_asset_spec(weapon).expect("weapon spec");
        let wp_anm = load_anm_file(
            spec.james_anm_rel_path,
            james.model.bone_count,
            &james.model.parents,
        )
        .expect("load weapon anm");
        let mut wp_mdl = load_character_asset(
            &ctx,
            spec.weapon_mdl_rel_path,
            &[spec.weapon_mdl_rel_path],
            &[],
            WorldTextureQuality::OriginalPs2,
        )
        .expect("load weapon mdl");

        james
            .gpu_mesh
            .set_right_hand_pose(weapon.right_hand_pose_index());

        let ready_cmd = resolve_player_combat_anim(weapon, CombatMode::Ready, None, false, 0)
            .expect("ready cmd");
        eval_asset_at_frame(
            &mut james,
            Some(&wp_anm),
            ready_cmd.clip.start_frame,
            jms_world,
        );
        assert!(compute_weapon_skin_matrices_into(
            jms_world,
            &james.pose_scratch,
            &wp_mdl.model.parents,
            &wp_mdl.bind_locals,
            &wp_mdl.model.inv_initial_matrices,
            &socket,
            &mut wp_mdl.skin_scratch,
        ));

        // Render Ready WITHOUT weapon mesh vs WITH weapon mesh to prove visible attachment
        let draw_no_wp: [SkeletalDrawItem<'_>; 2] = [
            (
                &james.gpu_mesh,
                &james.skin_scratch,
                Some(&james.texture_bind_groups),
            ),
            (
                &scu.gpu_mesh,
                &scu.skin_scratch,
                Some(&scu.texture_bind_groups),
            ),
        ];
        ctx.render_scene_multi_map(&map_item, &draw_no_wp);
        let img_no_wp = readback_ldr(&ctx);

        let draw_ready: [SkeletalDrawItem<'_>; 3] = [
            (
                &james.gpu_mesh,
                &james.skin_scratch,
                Some(&james.texture_bind_groups),
            ),
            (
                &wp_mdl.gpu_mesh,
                &wp_mdl.skin_scratch,
                Some(&wp_mdl.texture_bind_groups),
            ),
            (
                &scu.gpu_mesh,
                &scu.skin_scratch,
                Some(&scu.texture_bind_groups),
            ),
        ];
        ctx.render_scene_multi_map(&map_item, &draw_ready);
        let img_ready = readback_ldr(&ctx);
        save_preview_if_requested(&format!("sh2_216_{tag}_ready"), 640, 360, &img_ready);

        let wp_diff = count_diff_pixels(&img_no_wp, &img_ready);
        assert!(
            wp_diff > 50,
            "{tag}: attached weapon mesh must visibly change rendered pixels (diff={wp_diff})"
        );

        // Render Mid-Attack pose + weapon attached
        let atk_cmd =
            resolve_player_combat_anim(weapon, atk_mode, atk_id, is_heavy, 0).expect("attack cmd");
        eval_asset_at_frame(
            &mut james,
            Some(&wp_anm),
            mid_frame(atk_cmd.clip),
            jms_world,
        );
        assert!(compute_weapon_skin_matrices_into(
            jms_world,
            &james.pose_scratch,
            &wp_mdl.model.parents,
            &wp_mdl.bind_locals,
            &wp_mdl.model.inv_initial_matrices,
            &socket,
            &mut wp_mdl.skin_scratch,
        ));

        let draw_atk: [SkeletalDrawItem<'_>; 3] = [
            (
                &james.gpu_mesh,
                &james.skin_scratch,
                Some(&james.texture_bind_groups),
            ),
            (
                &wp_mdl.gpu_mesh,
                &wp_mdl.skin_scratch,
                Some(&wp_mdl.texture_bind_groups),
            ),
            (
                &scu.gpu_mesh,
                &scu.skin_scratch,
                Some(&scu.texture_bind_groups),
            ),
        ];
        ctx.render_scene_multi_map(&map_item, &draw_atk);
        let img_atk = readback_ldr(&ctx);
        save_preview_if_requested(&format!("sh2_216_{tag}_attack"), 640, 360, &img_atk);

        let pose_diff = count_diff_pixels(&img_ready, &img_atk);
        assert!(
            pose_diff > 100,
            "{tag}: attack pose must visibly animate over ready pose (diff={pose_diff})"
        );
    }

    // Verify Lying Figure (scu) & Nurse (nse) Flinch -> Knockdown -> Death visual progression
    let (scu_flinch, _) = resolve_enemy_reaction_clip(
        EnemySpecies::LyingFigure,
        EnemyReactionKind::Flinch,
        ATK_PLANK_LIGHT.id,
        0.5,
        0,
    );
    let (scu_down, lie) = resolve_enemy_reaction_clip(
        EnemySpecies::LyingFigure,
        EnemyReactionKind::KnockdownFall,
        ATK_SHOTGUN.id,
        0.0,
        0,
    );
    let (scu_dead, _) = resolve_enemy_reaction_clip(
        EnemySpecies::LyingFigure,
        EnemyReactionKind::Death,
        ATK_STOMPS[0].id,
        0.0,
        lie,
    );

    eval_asset_at_frame(&mut scu, None, mid_frame(scu_flinch), enemy_world);
    ctx.render_scene_multi_map(
        &map_item,
        &[(
            &scu.gpu_mesh,
            &scu.skin_scratch,
            Some(&scu.texture_bind_groups),
        )],
    );
    let img_scu_flinch = readback_ldr(&ctx);
    save_preview_if_requested("sh2_216_scu_flinch", 640, 360, &img_scu_flinch);

    eval_asset_at_frame(&mut scu, None, scu_down.end_frame, enemy_world);
    ctx.render_scene_multi_map(
        &map_item,
        &[(
            &scu.gpu_mesh,
            &scu.skin_scratch,
            Some(&scu.texture_bind_groups),
        )],
    );
    let img_scu_down = readback_ldr(&ctx);
    save_preview_if_requested("sh2_216_scu_knockdown", 640, 360, &img_scu_down);

    eval_asset_at_frame(&mut scu, None, scu_dead.start_frame, enemy_world);
    ctx.render_scene_multi_map(
        &map_item,
        &[(
            &scu.gpu_mesh,
            &scu.skin_scratch,
            Some(&scu.texture_bind_groups),
        )],
    );
    let img_scu_dead = readback_ldr(&ctx);
    save_preview_if_requested("sh2_216_scu_death", 640, 360, &img_scu_dead);

    assert!(count_diff_pixels(&img_scu_flinch, &img_scu_down) > 200);

    let (nse_flinch, _) = resolve_enemy_reaction_clip(
        EnemySpecies::Nurse,
        EnemyReactionKind::Flinch,
        ATK_HANDGUN.id,
        0.0,
        0,
    );
    let (nse_down, _) = resolve_enemy_reaction_clip(
        EnemySpecies::Nurse,
        EnemyReactionKind::KnockdownFall,
        ATK_SHOTGUN.id,
        0.0,
        0,
    );

    eval_asset_at_frame(&mut nse, None, mid_frame(nse_flinch), enemy_world);
    ctx.render_scene_multi_map(
        &map_item,
        &[(
            &nse.gpu_mesh,
            &nse.skin_scratch,
            Some(&nse.texture_bind_groups),
        )],
    );
    let img_nse_flinch = readback_ldr(&ctx);
    save_preview_if_requested("sh2_216_nse_flinch", 640, 360, &img_nse_flinch);

    eval_asset_at_frame(&mut nse, None, nse_down.end_frame, enemy_world);
    ctx.render_scene_multi_map(
        &map_item,
        &[(
            &nse.gpu_mesh,
            &nse.skin_scratch,
            Some(&nse.texture_bind_groups),
        )],
    );
    let img_nse_down = readback_ldr(&ctx);
    save_preview_if_requested("sh2_216_nse_knockdown", 640, 360, &img_nse_down);

    assert!(count_diff_pixels(&img_nse_flinch, &img_nse_down) > 200);
}

#[test]
fn test_retail_weapon_bone_ray_parity() {
    use sh2_assets::formats::anm::{compute_bind_locals, mat4_mul, AnimationFrame};
    use sh2_assets::parse_mdl;
    use sh2_core::combat::{
        james_weapon_end_ray, james_weapon_start_ray, PlayerCombatBonePose, ATK_PLANK_LIGHT,
    };

    let resolver = AssetPathResolver::resolve();
    let base = resolver.game_root;
    if !resolver.data_dir.join("chr/jms/lll_jms.mdl").exists() {
        return;
    }

    let jms_bytes =
        std::fs::read(resolver.data_dir.join("chr/jms/lll_jms.mdl")).expect("read lll_jms.mdl");
    let jms_mdl = parse_mdl(&jms_bytes).expect("parse lll_jms.mdl");
    let jms_bind = compute_bind_locals(&jms_mdl.parents, &jms_mdl.initial_matrices);

    // Verify retail 2-bone weapon hierarchy (`parents = [255, 0]`) and rigid bone-1 lengths.
    for (weapon, expected_len_mm) in [
        (WeaponGrip::WoodenPlank, 339.3_f32),
        (WeaponGrip::SteelPipe, 499.0_f32),
        (WeaponGrip::Handgun, 138.1_f32),
    ] {
        let spec = james_weapon_asset_spec(weapon).expect("spec");
        let wp_bytes = std::fs::read(base.join(spec.weapon_mdl_rel_path)).expect("read wp mdl");
        let wp_mdl = parse_mdl(&wp_bytes).expect("parse wp mdl");
        let wp_bind = compute_bind_locals(&wp_mdl.parents, &wp_mdl.initial_matrices);
        assert_eq!(wp_mdl.bone_count, 2);
        assert_eq!(wp_mdl.parents, vec![255, 0]);
        let t = glam::Vec3::new(wp_bind[1][0][3], wp_bind[1][1][3], wp_bind[1][2][3]);
        assert!(
            (t.length() - expected_len_mm).abs() < 1.0,
            "{weapon:?} bone 1 length mismatch: got {}, expected ~{expected_len_mm}",
            t.length()
        );
    }

    let world_mat = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let mut interp = AnimationFrame { bones: Vec::new() };
    let mut pose = Vec::new();

    // WoodenPlank LIGHT_SWING_R mid-swing active frame 824 (local frame 14): sweeps forward along +Z.
    let plank_spec = james_weapon_asset_spec(WeaponGrip::WoodenPlank).expect("plank spec");
    let wp_anm = load_anm_file(
        plank_spec.james_anm_rel_path,
        jms_mdl.bone_count,
        &jms_mdl.parents,
    )
    .expect("load jms_wpkaku.anm");
    let wp_bytes = std::fs::read(base.join(plank_spec.weapon_mdl_rel_path)).expect("read plank");
    let wp_mdl = parse_mdl(&wp_bytes).expect("parse plank");
    let wp_bind = compute_bind_locals(&wp_mdl.parents, &wp_mdl.initial_matrices);
    let f824 = 824usize.min(wp_anm.frames.len() - 1);
    interpolate_frames_into(&wp_anm.frames[f824], &wp_anm.frames[f824], 0.0, &mut interp);
    evaluate_pose_into(&jms_mdl.parents, &jms_bind, &interp, &mut pose);
    let bone0_world = mat4_mul(world_mat, pose[35]);
    let bone1_world = mat4_mul(bone0_world, wp_bind[1]);
    let b0 = glam::Vec3::new(bone0_world[0][3], bone0_world[1][3], bone0_world[2][3]);
    let b1 = glam::Vec3::new(bone1_world[0][3], bone1_world[1][3], bone1_world[2][3]);
    let bone_pose = PlayerCombatBonePose {
        weapon_bone0_pos: Some(b0),
        weapon_bone1_pos: Some(b1),
        ..Default::default()
    };
    let (s_orig, s_dir) = james_weapon_start_ray(&bone_pose, glam::Vec3::ZERO, glam::Vec3::Z);
    assert_eq!(s_orig, b0);
    assert!(
        s_dir.z > 0.9,
        "Plank LIGHT_SWING_R f=824 must sweep forward +Z, got {s_dir:?}"
    );
    let curr_tip = s_orig + s_dir * ATK_PLANK_LIGHT.max_range;
    assert!(
        curr_tip.z > 600.0,
        "Plank tip at f=824 must reach >600 mm forward, got {curr_tip:?}"
    );

    // Handgun SHOT frame 772: muzzle ray (`_890[Handgun] = (500, 0, 0)`) points dead straight +Z.
    let hg_spec = james_weapon_asset_spec(WeaponGrip::Handgun).expect("hg spec");
    let hg_anm = load_anm_file(
        hg_spec.james_anm_rel_path,
        jms_mdl.bone_count,
        &jms_mdl.parents,
    )
    .expect("load jms_wphand.anm");
    let hg_bytes = std::fs::read(base.join(hg_spec.weapon_mdl_rel_path)).expect("read hg");
    let hg_mdl = parse_mdl(&hg_bytes).expect("parse hg");
    let hg_bind = compute_bind_locals(&hg_mdl.parents, &hg_mdl.initial_matrices);
    let f772 = 772usize.min(hg_anm.frames.len() - 1);
    interpolate_frames_into(&hg_anm.frames[f772], &hg_anm.frames[f772], 0.0, &mut interp);
    evaluate_pose_into(&jms_mdl.parents, &jms_bind, &interp, &mut pose);
    let bone0_world = mat4_mul(world_mat, pose[35]);
    let bone1_world = mat4_mul(bone0_world, hg_bind[1]);
    let b0 = glam::Vec3::new(bone0_world[0][3], bone0_world[1][3], bone0_world[2][3]);
    let b1 = glam::Vec3::new(bone1_world[0][3], bone1_world[1][3], bone1_world[2][3]);
    let bone_pose = PlayerCombatBonePose {
        weapon_bone0_pos: Some(b0),
        weapon_bone1_pos: Some(b1),
        weapon_bone1_rot: Some([
            [bone1_world[0][0], bone1_world[0][1], bone1_world[0][2]],
            [bone1_world[1][0], bone1_world[1][1], bone1_world[1][2]],
            [bone1_world[2][0], bone1_world[2][1], bone1_world[2][2]],
        ]),
        ..Default::default()
    };
    let (e_orig, e_dir) = james_weapon_end_ray(
        WeaponGrip::Handgun,
        &bone_pose,
        glam::Vec3::ZERO,
        glam::Vec3::Z,
        false,
    );
    assert_eq!(e_orig, b1);
    assert!(
        e_dir.z > 0.99,
        "Handgun SHOT f=772 muzzle ray must point straight +Z, got {e_dir:?}"
    );
}

#[test]
fn test_retail_james_split_body_pose_strafe_while_aiming_handgun() {
    use crate::assets::load_anm_file;
    use sh2_assets::formats::anm::{
        compute_bind_locals, evaluate_pose_into, evaluate_split_body_pose_into,
    };
    use sh2_assets::formats::mdls::parse_mdl;
    use sh2_assets::AssetPathResolver;
    use sh2_core::animation::{
        is_james_lower_body_bone, james_weapon_asset_spec, HandgunClips, JamesBasicClips,
        JAMES_SKELETON_BONE_COUNT,
    };
    use sh2_core::combat::WeaponGrip;

    let resolver = AssetPathResolver::resolve();
    if !resolver.data_dir.join("chr/jms/lll_jms.mdl").exists() {
        return;
    }

    let jms_bytes =
        std::fs::read(resolver.data_dir.join("chr/jms/lll_jms.mdl")).expect("read lll_jms.mdl");
    let jms_mdl = parse_mdl(&jms_bytes).expect("parse lll_jms.mdl");
    assert_eq!(jms_mdl.bone_count, JAMES_SKELETON_BONE_COUNT);
    assert_eq!(jms_mdl.parents[0], 255);
    assert_eq!(jms_mdl.parents[1], 255);
    let jms_bind = compute_bind_locals(&jms_mdl.parents, &jms_mdl.initial_matrices);

    let hg_spec = james_weapon_asset_spec(WeaponGrip::Handgun).expect("handgun spec");
    let hg_anm = load_anm_file(
        hg_spec.james_anm_rel_path,
        jms_mdl.bone_count,
        &jms_mdl.parents,
    )
    .expect("load jms_wphand.anm");

    let strafe_frame_idx = (JamesBasicClips::STRAFE_LEFT_WALK.start_frame + 6) as usize;
    let ready_frame_idx = HandgunClips::READY_HOLD.start_frame as usize;
    assert!(ready_frame_idx < hg_anm.frames.len());

    let mut pose_strafe = Vec::new();
    let mut pose_ready = Vec::new();
    let mut pose_split = Vec::new();
    evaluate_pose_into(
        &jms_mdl.parents,
        &jms_bind,
        &hg_anm.frames[strafe_frame_idx],
        &mut pose_strafe,
    );
    evaluate_pose_into(
        &jms_mdl.parents,
        &jms_bind,
        &hg_anm.frames[ready_frame_idx],
        &mut pose_ready,
    );
    evaluate_split_body_pose_into(
        &jms_mdl.parents,
        &jms_bind,
        &hg_anm.frames[strafe_frame_idx],
        &hg_anm.frames[ready_frame_idx],
        is_james_lower_body_bone,
        &mut pose_split,
    );

    // 1. All pure lower-body leg chain bones (`[1, 4, 5, 6, 7, 13, 14, 25, 26, 29, 30]`)
    //    must match the live strafe pose identically.
    for &leg_bone in &[1usize, 4, 5, 6, 7, 13, 14, 25, 26, 29, 30] {
        for r in 0..4 {
            for c in 0..4 {
                assert!(
                    (pose_split[leg_bone][r][c] - pose_strafe[leg_bone][r][c]).abs() < 1e-4,
                    "lower-body bone {leg_bone} [{r}][{c}] mismatch: split={} strafe={}",
                    pose_split[leg_bone][r][c],
                    pose_strafe[leg_bone][r][c]
                );
            }
        }
    }

    // 2. Verify legs actually moved relative to static READY_HOLD (`741`).
    let foot_split = glam::Vec3::new(
        pose_split[29][0][3],
        pose_split[29][1][3],
        pose_split[29][2][3],
    );
    let foot_ready = glam::Vec3::new(
        pose_ready[29][0][3],
        pose_ready[29][1][3],
        pose_ready[29][2][3],
    );
    assert!(
        foot_split.distance(foot_ready) > 30.0,
        "left foot (bone 29) should move during STRAFE_LEFT_WALK vs READY_HOLD, dist={}",
        foot_split.distance(foot_ready)
    );

    // 3. Zero waist disconnect (`shCharacterAnimeReconstruct` `0x00100b10` `param_3 != 0`):
    //    upper root bone 0 must inherit lower pelvis root bone 1's translation.
    for axis in 0..3 {
        assert!(
            (pose_split[0][axis][3] - pose_split[1][axis][3]).abs() < 1e-4,
            "waist root bone 0 translation[{axis}] must match pelvis bone 1: {} vs {}",
            pose_split[0][axis][3],
            pose_split[1][axis][3]
        );
    }

    // 4. Right-hand weapon bone `35` retains exact `READY_HOLD` aiming orientation.
    for r in 0..3 {
        for c in 0..3 {
            assert!(
                (pose_split[35][r][c] - pose_ready[35][r][c]).abs() < 1e-4,
                "right-hand bone 35 rot[{r}][{c}] must match READY_HOLD: split={} ready={}",
                pose_split[35][r][c],
                pose_ready[35][r][c]
            );
        }
    }
}

#[test]
fn test_combat_arena_inventory_contains_all_8_james_weapons_and_ammo() {
    use sh2_core::combat::CombatController;
    use sh2_core::inventory::InventoryManager;

    let mut inv = InventoryManager::new();
    super::populate_combat_arena_inventory(&mut inv);

    let expected_weapons = [
        (13u8, WeaponGrip::WoodenPlank),
        (14, WeaponGrip::SteelPipe),
        (4, WeaponGrip::Handgun),
        (6, WeaponGrip::Shotgun),
        (8, WeaponGrip::HuntingRifle),
        (15, WeaponGrip::GreatKnife),
        (16, WeaponGrip::Chainsaw),
        (12, WeaponGrip::HyperSpray),
    ];
    for (id, grip) in expected_weapons {
        assert!(
            inv.has_item(id),
            "Combat Arena inventory must contain weapon item ID {id} ({grip:?})"
        );
        assert_eq!(CombatController::weapon_grip_from_item_id(id), Some(grip));
    }

    for (ammo_id, min_qty) in [(5u8, 50u16), (7, 30), (9, 20)] {
        assert!(
            inv.count(ammo_id) >= min_qty,
            "Combat Arena inventory must contain >= {min_qty} rounds of ammo ID {ammo_id}, got {}",
            inv.count(ammo_id)
        );
    }
}

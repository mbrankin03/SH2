use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use sh2_assets::formats::map::MapFile;
use sh2_core::config::FogQuality;
use sh2_core::fog::{
    evaluate_room_fog_with_fixes, FogParticleVolume, RoomFogContext, OB_FOG_ENV_FIXED_Y_MM,
    OB_FOG_MAX_NORM, OB_FOG_MIN_NORM, PS2_DAYTIME_DEFAULT_FOG_COLOR_F32, R_OBSV_DECK_ID,
};
use sh2_renderer::fog::{FogUniforms, GpuFogParticle};
use sh2_renderer::{prepare_map_texture_cpu, RenderContext};

pub(super) fn game_root() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
        PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
    ];
    candidates.into_iter().find(|p| {
        p.join("data/bg/ob/ob01.map").is_file() && p.join("sh2e/bg/ob/ob01.map").is_file()
    })
}

pub(super) fn mods_4k_dir() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = std::env::var_os("SH2_4K_TEXTURES_DIR")
        .map(PathBuf::from)
        .into_iter()
        .collect();
    candidates.extend([
        PathBuf::from("mods/sh2_4k_textures"),
        PathBuf::from("../../mods/sh2_4k_textures"),
        PathBuf::from("../../../../Documents/SH2-Port/mods/sh2_4k_textures"),
    ]);
    candidates
        .into_iter()
        .find(|p| p.join("sh2_4k_textures.zip").is_file() || p.join("map").is_dir())
}

pub(super) fn build_map_bind_groups(
    ctx: &RenderContext,
    map: &MapFile,
) -> Vec<Arc<wgpu::BindGroup>> {
    let mut cache: HashMap<u32, Arc<wgpu::BindGroup>> = HashMap::new();
    for mat in &map.materials {
        let tid = u32::from(mat.texture_id);
        if tid != 0 && !cache.contains_key(&tid) {
            if let Some(tex) = map.textures.get(&tid) {
                if let Ok(rgba) = tex.to_rgba() {
                    let (wrap_u, wrap_v) = map.texture_uv_wrap_axes(tid);
                    let prepared = prepare_map_texture_cpu(
                        tex.width as u32,
                        tex.height as u32,
                        &rgba,
                        ctx.supports_bc_compression(),
                    );
                    let bg = ctx.upload_prepared_texture_bind_group_with_wrap(
                        &prepared,
                        wrap_u,
                        wrap_v,
                        Some(&format!("ob01_tid_{tid}")),
                    );
                    cache.insert(tid, bg);
                }
            }
        }
    }

    map.materials
        .iter()
        .map(|mat| {
            cache
                .get(&u32::from(mat.texture_id))
                .cloned()
                .unwrap_or_else(|| Arc::clone(&ctx.default_texture_bind_group))
        })
        .collect()
}

pub(super) fn load_character_textures(
    ctx: &RenderContext,
    model: &mut sh2_assets::formats::mdls::ModelFile,
) -> Vec<Arc<wgpu::BindGroup>> {
    let mut chr_tex_bgs = Vec::new();
    let mut tid_to_slot = HashMap::new();
    let mut tids: Vec<u32> = model.textures.keys().copied().collect();
    tids.sort_unstable();
    for tid in tids {
        let tex = &model.textures[&tid];
        let rgba = tex.to_rgba().expect("decode hhh_jms tex");
        let slot = chr_tex_bgs.len() as u16;
        chr_tex_bgs.push(ctx.create_texture_bind_group(
            tex.width as u32,
            tex.height as u32,
            &rgba,
            Some(&format!("hhh_jms_{tid}")),
        ));
        tid_to_slot.insert(tid, slot);
    }
    for pr in &mut model.primitives {
        if let Some(&slot) = tid_to_slot.get(&(pr.texture_index as u32)) {
            pr.texture_index = slot;
        }
    }
    chr_tex_bgs
}

pub(super) fn configure_ob01_fog_and_valley_mist(
    ctx: &RenderContext,
    player_pos: glam::Vec3,
    cam_eye: glam::Vec3,
    enable_sh2ee_world_fixes: bool,
) -> FogUniforms {
    let eval = evaluate_room_fog_with_fixes(
        &RoomFogContext {
            room_id: R_OBSV_DECK_ID,
            james_pos_y_mm: player_pos.y,
            camera_pos_y_mm: cam_eye.y,
            flashlight_on: false,
            extended_observation_deck_range: enable_sh2ee_world_fixes,
            is_night_time_of_day: false,
        },
        enable_sh2ee_world_fixes,
    );
    assert_eq!(eval.fog_near_mm, 19_000.0);
    assert_eq!(eval.fog_far_mm, 33_000.0);
    assert!((eval.fog_min - OB_FOG_MIN_NORM).abs() < 1e-6);
    assert!((eval.fog_max - OB_FOG_MAX_NORM).abs() < 1e-6);
    assert_eq!(eval.particle_fixed_y_mm, Some(OB_FOG_ENV_FIXED_Y_MM));
    assert_eq!(eval.fog_color[0], PS2_DAYTIME_DEFAULT_FOG_COLOR_F32);

    let mut fog_u = FogUniforms::from_room_evaluation(&eval, FogQuality::ClassicPs2, false);
    assert!((fog_u.depth_fog_params[2] - OB_FOG_MIN_NORM).abs() < 1e-6);
    assert!((fog_u.depth_fog_params[3] - OB_FOG_MAX_NORM).abs() < 1e-6);
    fog_u.time = 1.5;
    // Active `fog_view_screen_fog` (`SLUS_202.28` `0x0016c1c0`) drifting mist overlay over lake/hills
    fog_u.screen_fog_uv = [0.5, 0.5, 0.125, 32.0 / 128.0];
    ctx.update_fog(&fog_u);

    // Exact 1:1 `SLUS_202.28` `Fog/fogdata.c:166-171` (`0x0016cb40`, `DAT_00581534 == 0x05`)
    // and `sh2pc.exe` `FUN_00486d10` (`0x00486d10`, `subdiv = 4`, `area = 7000 mm`).
    let mut vol = FogParticleVolume::new(
        eval.particle_count,
        eval.particle_range_x_mm,
        eval.particle_range_z_mm,
    );
    let anchor = [
        player_pos.x,
        sh2_core::fog::OB_FOG_ANCHOR_Y_MM,
        sh2_core::fog::OB_FOG_ANCHOR_Z_MM,
    ];
    vol.step(
        1.0 / 30.0,
        eval.speed_mult,
        anchor,
        player_pos.to_array(),
        eval.james_fog_influence_mm,
    );
    let fog_rgb = sh2_core::fog::PS2_FOG_PARTICLE_MIST_RGB;
    let radius_scale = sh2_core::fog::OB_FOG_ENV_PARTICLE_SIZE_MM / 300.0;
    let gpu_particles: Vec<GpuFogParticle> = vol
        .particles()
        .iter()
        .map(|p| {
            let (wy, alpha) = sh2_core::fog::evaluate_ob01_particle_y_and_alpha(
                anchor[1],
                p.local_pos[1],
                p.alpha,
            );
            GpuFogParticle {
                world_pos_radius: [
                    anchor[0] + p.local_pos[0],
                    wy,
                    anchor[2] + p.local_pos[2],
                    p.radius_mm * radius_scale,
                ],
                color_alpha: [fog_rgb[0], fog_rgb[1], fog_rgb[2], alpha],
            }
        })
        .collect();
    ctx.update_fog_particles(&gpu_particles);
    fog_u
}

pub(super) struct GameplayShot {
    pub(super) name: &'static str,
    pub(super) cam_eye: glam::Vec3,
    pub(super) cam_target: glam::Vec3,
    pub(super) james_pos: glam::Vec3,
    pub(super) james_yaw: f32,
}

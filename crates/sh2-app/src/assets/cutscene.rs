//! Cutscene session loader (`ActiveDramaDemoSession`, `open_drama_demo_session`, `load_cutscene_voice_wav_for_source`) (`SH2-63`).

use std::path::PathBuf;
use std::sync::Arc;

use crate::assets::{
    load_character_asset_with_anm_offset, load_indoor_companion_maps_for_quality_with_fixes,
    load_map_for_quality_from_roots_with_fixes, CharacterAsset, MapTierAssets,
};
use sh2_core::config::WorldTextureQuality;
use sh2_renderer::{GpuMap, RenderContext};

/// Active in-engine real-time 3D cutscene session (`DramaDemoPlayer` + loaded `.mes` table + actor models/animations + stage `.map`).
pub(crate) struct ActiveDramaDemoSession {
    pub player: sh2_core::DramaDemoPlayer,
    pub messages: Option<sh2_assets::formats::mes::MessageTable>,
    /// Preloaded cutscene voice track (`voice.afs[stream_no - 60000]`, matching `DramaDemoMain`
    /// `_demo_status |= 0x80` stream preload at `SLUS_202.28` `0x001b0f00` / `sh2pc.exe` `0x004a2110`)
    /// so playback begins at `scene_frame >= stream_start` with zero mid-cutscene disk I/O hitch (`SH2-188`).
    pub preloaded_voice_wav: Option<sh2_assets::WavEntry>,
    /// Loaded 3D character/prop assets (`.mdl`, `.anm`, `.cls`) corresponding 1:1 with `player.actors`.
    pub actor_assets: Vec<Option<CharacterAsset>>,
    /// Per-actor planar mirror reflection skinning scratch buffers (`0..player.actors.len()`).
    pub actor_mirror_skin_scratch: Vec<Vec<[[f32; 4]; 4]>>,
    /// Authentic stage `.map` geometry and textures loaded for the single active quality tier (`SH2-181`).
    pub stage_gpu_map: Option<Arc<GpuMap>>,
    pub stage_texture_bind_groups: Option<Vec<Arc<wgpu::BindGroup>>>,
    /// Companion indoor `2x2` `.map` meshes loaded alongside `stage_gpu_map`
    /// (`loadBgAll_ExecLoadRequestIndoor2x2` `0x002714b0`, e.g. `ru74.map` during `DramaDemo #88`
    /// `mry_yarinaoshi_a`, `SH2-259`).
    pub companion_stage_maps: Vec<(Arc<GpuMap>, Vec<Arc<wgpu::BindGroup>>)>,
    /// Active [`WorldTextureQuality`] tier currently resident for this cutscene session (`SH2-181`).
    pub loaded_quality: WorldTextureQuality,
    /// Whether native-res `sh2e/` parity fixes were active when this cutscene stage map loaded (`SH2-270`).
    pub loaded_sh2ee_world_fixes: bool,
    /// Stateful 8-shot handgun flash tracker for Stage 9 `sankaku1` (`demo_no == 14`, `0x008e0f60`).
    pub closet_gunshot_tracker: sh2_core::ClosetGunshotTracker,
    /// One-shot guard for Stage 7 `ev_prog[6]` (`sh2pc.exe` `0x0059a6c4..0x0059a6f6`, `demo_no == 12`
    /// `clock_push.dds`): fires `SeCallPos(0x3e84, 1.0f, 0x8e3028, 0)` once `scene_frame > 30.0` (`SH2-369`).
    pub clock_push_se_fired: bool,
    /// One-shot guard for SH2:EE `PlayWavSound.cpp:334..339` (`demo_no == 14`, `scene_frame > 1900.0`):
    /// plays `MenuAudioBank::closet_bonus_audio` (`sankaku_toujyou_2.wav`) once when
    /// `enable_sh2ee_world_fixes` and `sh2e/model/b_doo.glb` are active (`SH2-474`).
    pub closet_bonus_audio_played: bool,
    /// Active playback handle for `sankaku_toujyou_2.wav`, stopped immediately on toggle-off,
    /// scrub backward, or session drop (`StopWavSoundBuffer(ClosetCutsceneID)`, `PlayWavSound.cpp:345`).
    pub closet_bonus_audio_handle: Option<sh2_audio::Sfx2dHandle>,
    /// Cached world-space `(muzzle_pos_mm, muzzle_dir)` from `i_handgun_pos` bone 0 (`FUN_00545bc0`).
    pub cached_handgun_muzzle_ray: Option<(glam::Vec3, glam::Vec3)>,
    /// Cached world-space `(pocket_pos_mm, pocket_dir)` from `hhh_jms_pos` bone 3
    /// (`SLUS_202.28` `shGetJamesLightPosOriginal` `0x0010f0c0`).
    pub cached_james_chest_light: Option<(glam::Vec3, glam::Vec3)>,
    #[allow(dead_code)]
    pub catalog_index: usize,
}

impl ActiveDramaDemoSession {
    /// Immediately stops `sankaku_toujyou_2.wav` (`PlayWavSound.cpp:345`) and clears the one-shot flag.
    pub fn stop_closet_bonus_audio(&mut self) {
        if let Some(handle) = self.closet_bonus_audio_handle.take() {
            sh2_audio::stop_sfx_2d_immediate(handle);
        }
        self.closet_bonus_audio_played = false;
    }

    /// Reloads cutscene actor textures and stage `.map` geometry/textures on demand when
    /// `WorldTextureQuality` or `enable_sh2ee_world_fixes` changes mid-cutscene (`SH2-181`, `SH2-270`).
    pub fn reload_for_quality(
        &mut self,
        render_ctx: &RenderContext,
        quality: WorldTextureQuality,
        enable_sh2ee_world_fixes: bool,
    ) {
        self.player.set_sh2ee_world_fixes(enable_sh2ee_world_fixes);
        let fixes_changed = (quality == WorldTextureQuality::OriginalPs2
            || self.loaded_quality == WorldTextureQuality::OriginalPs2)
            && self.loaded_sh2ee_world_fixes != enable_sh2ee_world_fixes;
        if self.loaded_quality == quality && !fixes_changed {
            return;
        }
        if self.loaded_quality != quality {
            for actor in self.actor_assets.iter_mut().flatten() {
                actor.reload_textures_for_quality(render_ctx, quality);
            }
        }
        let info = self.player.info;
        if !info.stage_map_path.is_empty() {
            if let Some(map) = load_map_for_quality_from_roots_with_fixes(
                info.stage_map_path,
                info.stage_name,
                quality,
                enable_sh2ee_world_fixes,
            ) {
                let companions = load_indoor_companion_maps_for_quality_with_fixes(
                    &map,
                    info.stage_map_path,
                    info.stage_name,
                    quality,
                    enable_sh2ee_world_fixes,
                );
                let assets = MapTierAssets::from_map_for_quality(render_ctx, map, quality);
                self.stage_gpu_map = Some(assets.gpu_map);
                self.stage_texture_bind_groups = Some(assets.texture_bind_groups);
                self.companion_stage_maps = companions
                    .into_iter()
                    .map(|comp| {
                        let ca = MapTierAssets::from_map_for_quality(render_ctx, comp, quality);
                        (ca.gpu_map, ca.texture_bind_groups)
                    })
                    .collect();
            }
        }
        self.loaded_quality = quality;
        self.loaded_sh2ee_world_fixes = enable_sh2ee_world_fixes;
    }
}

/// Loads a [`sh2_core::DramaDemoPlayInfo`] cutscene script (`.dds`), its stage `.mes` dialogue table,
/// its `voice.afs` audio track (`stream_no - 60000` per `sh2pc.exe` `FUN_00514b40` `0x00514b40`),
/// and all actor 3D models (`.mdl`), motion clips (`.anm`), and facial morph clusters (`.cls`) from disk
/// for the single active `quality` tier (`SH2-181`, `SH2-188`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn open_drama_demo_session(
    render_ctx: &RenderContext,
    catalog_index: usize,
    viewport_aspect: f32,
    widescreen_mode: sh2_core::CutsceneWidescreenMode,
    border_mode: sh2_core::CutsceneBorderMode,
    quality: WorldTextureQuality,
    enable_sh2ee_world_fixes: bool,
    audio_pack: sh2_core::AudioPackSource,
    language: sh2_core::config::GameLanguage,
) -> Option<ActiveDramaDemoSession> {
    let total = sh2_core::drama_demo_catalog_len();
    if total == 0 {
        return None;
    }
    let idx = catalog_index % total;
    let info = *sh2_core::drama_demo_catalog_get(idx)?;

    let resolver = sh2_assets::AssetPathResolver::resolve();
    let base_roots = [
        resolver.game_root.to_string_lossy().to_string(),
        "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2".to_string(),
    ];

    let mut dds_bytes = None;
    for base in &base_roots {
        let p = PathBuf::from(base).join(info.dds_path);
        if let Ok(bytes) = std::fs::read(&p) {
            dds_bytes = Some(bytes);
            break;
        }
    }

    let dds_bytes = dds_bytes?;
    let script = sh2_assets::formats::demo::parse_demo_dds(&dds_bytes).ok()?;

    let fallback_root =
        PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    let mes_roots = [resolver.game_root.as_path(), fallback_root.as_path()];
    let messages = sh2_assets::formats::mes::load_localized_mes_table(
        &mes_roots,
        info.mes_path,
        language.code(),
        quality != WorldTextureQuality::OriginalPs2,
    );

    let mut player = sh2_core::DramaDemoPlayer::new_with_framing(
        info,
        script,
        viewport_aspect,
        widescreen_mode,
        border_mode,
    );
    player.set_sh2ee_world_fixes(enable_sh2ee_world_fixes);
    let mut actor_assets = Vec::with_capacity(player.actors.len());
    let mut actor_mirror_skin_scratch = Vec::with_capacity(player.actors.len());

    let is_born_from_a_wish = info.dds_path.starts_with("data/demo2/");
    for actor in &player.actors {
        let loaded = if let Some(anim_info) = actor.anim_info {
            let dc_override = anim_info
                .mdl_path
                .strip_prefix("data/chr/")
                .map(|rest| format!("data/chr2/{rest}"));
            let mdl_candidates: Vec<&str> = if is_born_from_a_wish {
                if let Some(ref dc) = dc_override {
                    vec![dc.as_str(), anim_info.mdl_path]
                } else {
                    vec![anim_info.mdl_path]
                }
            } else {
                vec![anim_info.mdl_path]
            };
            let anm_candidates = [actor.anm_path.as_str()];
            load_character_asset_with_anm_offset(
                render_ctx,
                anim_info.actor_name,
                &mdl_candidates,
                &anm_candidates,
                actor.anm_byte_offset,
                quality,
            )
        } else {
            None
        };
        let bone_cap = loaded.as_ref().map(|a| a.model.bone_count).unwrap_or(0);
        actor_mirror_skin_scratch.push(Vec::with_capacity(bone_cap));
        actor_assets.push(loaded);
    }

    let loaded_actor_count = actor_assets.iter().filter(|a| a.is_some()).count();

    let mut stage_gpu_map = None;
    let mut stage_texture_bind_groups = None;
    let mut companion_stage_maps = Vec::new();
    if !info.stage_map_path.is_empty() {
        if let Some(map) = load_map_for_quality_from_roots_with_fixes(
            info.stage_map_path,
            info.stage_name,
            quality,
            enable_sh2ee_world_fixes,
        ) {
            let companions = load_indoor_companion_maps_for_quality_with_fixes(
                &map,
                info.stage_map_path,
                info.stage_name,
                quality,
                enable_sh2ee_world_fixes,
            );
            let assets = MapTierAssets::from_map_for_quality(render_ctx, map, quality);
            stage_gpu_map = Some(assets.gpu_map);
            stage_texture_bind_groups = Some(assets.texture_bind_groups);
            companion_stage_maps = companions
                .into_iter()
                .map(|comp| {
                    let ca = MapTierAssets::from_map_for_quality(render_ctx, comp, quality);
                    (ca.gpu_map, ca.texture_bind_groups)
                })
                .collect();
        }
    }

    let preloaded_voice_wav = player
        .info
        .voice_afs_index()
        .and_then(|afs_idx| load_cutscene_voice_wav_for_source(afs_idx, audio_pack));

    tracing::info!(
        "[Cutscene Player] Opened DramaDemo #{}: '{}' ({}, stage={}, tier={:?}) -> {} frames, {}/{} actors loaded, {} lights, voice_afs={:?} (preloaded={})",
        info.demo_no,
        info.title,
        info.dds_path,
        info.stage_map_path,
        quality,
        player.total_frames(),
        loaded_actor_count,
        player.actors.len(),
        player.evaluator.script.header.total_lights(),
        info.voice_afs_index(),
        preloaded_voice_wav.is_some(),
    );

    Some(ActiveDramaDemoSession {
        player,
        messages,
        preloaded_voice_wav,
        actor_assets,
        actor_mirror_skin_scratch,
        stage_gpu_map,
        stage_texture_bind_groups,
        companion_stage_maps,
        loaded_quality: quality,
        loaded_sh2ee_world_fixes: enable_sh2ee_world_fixes,
        closet_gunshot_tracker: sh2_core::ClosetGunshotTracker::default(),
        clock_push_se_fired: false,
        closet_bonus_audio_played: false,
        closet_bonus_audio_handle: None,
        cached_handgun_muzzle_ray: None,
        cached_james_chest_light: None,
        catalog_index: idx,
    })
}

impl Drop for ActiveDramaDemoSession {
    fn drop(&mut self) {
        // Ensure `sankaku_toujyou_2.wav` never leaks past cutscene exit, skip, or forced teardown
        // (`PlayWavSound.cpp:342..346`).
        self.stop_closet_bonus_audio();
    }
}

/// Decodes a cutscene voice track (`voice.afs` entry `afs_index` = `stream_no - 60000` per
/// `sh2pc.exe` `FUN_00514b40` `0x00514b40`) from disk into a [`sh2_assets::WavEntry`] by parsing
/// only the `AFS\0` header/TOC and seek-reading the single requested entry (`SH2-175`, `SH2-188`).
///
/// Honors `audio_pack` (`Ps2Original` prefers `data/sound/adx/voice/voice.afs`; `EnhancedLossless`
/// prefers `sh2e/sound/adx/voice/voice.afs`), falling back to the alternate pack if absent or unreadable.
pub(crate) fn load_cutscene_voice_wav_for_source(
    afs_index: usize,
    audio_pack: sh2_core::AudioPackSource,
) -> Option<sh2_assets::WavEntry> {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let base_roots = [
        resolver.game_root.to_string_lossy().to_string(),
        "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2".to_string(),
    ];
    let rel_candidates = match audio_pack {
        sh2_core::AudioPackSource::Ps2Original => [
            "data/sound/adx/voice/voice.afs",
            "sh2e/sound/adx/voice/voice.afs",
        ],
        sh2_core::AudioPackSource::Auto | sh2_core::AudioPackSource::EnhancedLossless => [
            "sh2e/sound/adx/voice/voice.afs",
            "data/sound/adx/voice/voice.afs",
        ],
    };
    for base in &base_roots {
        for rel in &rel_candidates {
            let p = PathBuf::from(base).join(rel);
            if let Ok(mut file) = std::fs::File::open(&p) {
                match sh2_assets::decode_afs_entry_from_reader(&mut file, afs_index) {
                    Ok(wav) => return Some(wav),
                    Err(e) => {
                        tracing::warn!(
                            "[Cutscene Voice] Failed to decode voice.afs[{}] from '{}': {}",
                            afs_index,
                            p.display(),
                            e
                        );
                    }
                }
            }
        }
    }
    tracing::warn!(
        "[Cutscene Voice] Could not locate/decode voice.afs[{}] (pack={:?}, game_root='{}')",
        afs_index,
        audio_pack,
        resolver.game_root.display()
    );
    None
}

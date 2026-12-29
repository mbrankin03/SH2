//! Level, collision, camera, character model, texture, and animation asset loading helpers.

mod character;
mod character_bytes;
mod character_kg1;
mod character_loaders;
mod character_textures;
mod cutscene;
mod enemies;
mod indoor_companions;

pub(crate) use character::{
    load_character_asset, load_character_asset_with_anm_offset, prepare_character_asset_cpu,
    prepare_character_asset_cpu_with_anm_offset, prepare_character_texture_reload_cpu,
    CharacterAsset, CharacterTextureSource, PreparedCharacterAsset,
};
pub(crate) use character_loaders::load_anm_file;
#[cfg(feature = "dev-tools")]
pub(crate) use character_loaders::load_viewer_entry_asset;
#[cfg(test)]
pub(crate) use character_textures::prepare_character_textures_cpu;
pub(crate) use character_textures::PreparedCharacterTextureSlot;
pub(crate) use cutscene::{
    load_cutscene_voice_wav_for_source, open_drama_demo_session, ActiveDramaDemoSession,
};
pub(crate) use enemies::{EnemyAssetCache, EnemyAssetSlot};
pub(crate) use indoor_companions::{
    load_indoor_companion_maps_for_quality_with_fixes, load_indoor_companion_maps_with_loader,
};

use std::path::PathBuf;
use std::sync::Arc;

#[cfg(feature = "dev-tools")]
use crate::synthetic_geometry::{
    create_fallback_room_geometry, create_model_viewer_pedestal_geometry,
    create_surface_sfx_test_room_cld, create_surface_sfx_test_room_geometry,
    create_synthetic_fog_runway_geometry,
};
#[cfg(not(feature = "dev-tools"))]
fn empty_fallback_map(name: &str) -> MapFile {
    MapFile {
        name: name.to_string(),
        materials: Vec::new(),
        textures: std::collections::HashMap::new(),
        batches: Vec::new(),
    }
}
use sh2_assets::formats::map::MapFile;
use sh2_assets::formats::TextureLoader;
use sh2_core::config::WorldTextureQuality;
use sh2_renderer::RenderContext;
use sh2_ui::menu::TestRoomKind;

/// Locate and load authentic `.cld` collision file for the given test room, falling back to procedural bounds.
pub(crate) fn find_cld_file_for_room(room: TestRoomKind) -> sh2_core::collision::CollisionWorld {
    let resolver = sh2_assets::AssetPathResolver::resolve();

    let cld_relative = match room {
        TestRoomKind::ObservationDeck | TestRoomKind::AudioDebugRoom => Some("bg/ob/ob01.cld"),
        TestRoomKind::RestroomStart => Some("bg/er/er01.cld"),
        TestRoomKind::HotelBoilerRoom => Some("bg/rr/rr21.cld"),
        _ => None,
    };

    if let Some(rel) = cld_relative {
        if let Some(p) = resolver.resolve_file(rel) {
            if let Ok(data) = std::fs::read(&p) {
                if let Ok(cld) = sh2_assets::formats::cld::parse_cld(&data) {
                    tracing::info!(
                        "Loaded authentic .cld collision file ({}) with {} floors and {} walls",
                        p.display(),
                        cld.floors.len(),
                        cld.walls.len()
                    );
                    return sh2_core::collision::CollisionWorld::from_cld(&cld);
                }
            }
        }
    }

    #[cfg(feature = "dev-tools")]
    if room == TestRoomKind::SurfaceSfxTestRoom {
        let cld = create_surface_sfx_test_room_cld();
        tracing::info!(
            "Created 8-material SurfaceSfxTestRoom collision geometry ({} floor triangles, {} walls)",
            cld.floors.len(),
            cld.walls.len()
        );
        return sh2_core::collision::CollisionWorld::from_cld(&cld);
    }

    if room == TestRoomKind::CombatArena || room == TestRoomKind::HorrorTriggersRoom {
        tracing::info!(
            "Using open unobstructed arena collision bounds for {:?}",
            room
        );
        // Wide 12000x16000 room with 3500 height and NO center pillar (pw=0, pl=0)
        // so the camera raycast is never blocked or clamped near the center.
        return sh2_core::collision::CollisionWorld::create_synthetic_room(
            12000.0, 16000.0, 3500.0, 0.0, 0.0,
        );
    }

    tracing::warn!(
        "Using synthetic fallback room collision bounds for {:?}",
        room
    );
    sh2_core::collision::CollisionWorld::create_synthetic_room(
        8000.0, 12000.0, 3000.0, 600.0, 600.0,
    )
}

/// Returns the retail room camera identifier (`<room>`) for a `TestRoomKind`, if backed by an authentic stage (`SH2-50`).
pub(crate) const fn room_cam_id_for_test_room(room: TestRoomKind) -> Option<&'static str> {
    match room {
        TestRoomKind::ObservationDeck | TestRoomKind::AudioDebugRoom => Some("ob01"),
        TestRoomKind::RestroomStart => Some("er01"),
        TestRoomKind::HotelBoilerRoom => Some("rr21"),
        _ => None,
    }
}

/// Loads a single `.map` tier (`OriginalPs2`, `Sh2eeHd`, or `Ai4kMaster`) from the resolved game
/// roots with graceful fallback if the preferred tier file is unavailable (`SH2-181`).
#[allow(dead_code)]
pub(crate) fn load_map_for_quality_from_roots(
    rel_map_path: &str,
    map_name: &str,
    quality: WorldTextureQuality,
) -> Option<MapFile> {
    load_map_for_quality_from_roots_with_fixes(rel_map_path, map_name, quality, false)
}

/// Loads a single `.map` tier honoring both `quality` and `enable_sh2ee_world_fixes` (`SH2-181`,
/// `SH2-270`). When `quality == OriginalPs2` and `enable_sh2ee_world_fixes == true`, merges
/// native-resolution `sh2e/` texture parity fixes without pulling in HD upscales.
pub(crate) fn load_map_for_quality_from_roots_with_fixes(
    rel_map_path: &str,
    map_name: &str,
    quality: WorldTextureQuality,
    enable_sh2ee_world_fixes: bool,
) -> Option<MapFile> {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let base_roots = [
        resolver.game_root.to_string_lossy().to_string(),
        "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2".to_string(),
    ];
    let prefer_sh2ee = quality != WorldTextureQuality::OriginalPs2;
    let apply_4k = quality.uses_4k_albedo();
    for base in &base_roots {
        let loader = TextureLoader::new(
            PathBuf::from(base).join("data"),
            Some(PathBuf::from(base).join("sh2e")),
        );
        let loaded = loader
            .load_map_for_enhancement_with_fixes(
                rel_map_path,
                map_name,
                prefer_sh2ee,
                apply_4k,
                enable_sh2ee_world_fixes,
            )
            .or_else(|err| match quality {
                WorldTextureQuality::Sh2eeHd => {
                    loader.load_map_with_hd_overrides(rel_map_path, map_name)
                }
                WorldTextureQuality::OriginalPs2 => loader.load_sh2e_map(rel_map_path, map_name),
                WorldTextureQuality::Ai4kMaster | WorldTextureQuality::Ai4kNeuralPbr => Err(err),
            });
        if let Ok(map) = loaded {
            return Some(map);
        }
    }
    None
}

/// Builds [`sh2_renderer::fog::FogUniforms`] strictly from `sh2_core::fog::evaluate_room_fog`
/// (`SetupDrawEnvData` `0x00251370` / `sh2pc.exe` `sh2pc_00470000.c:9133-9196`) in default
/// `ClassicPs2` mode so no uncited hardcoded fog constants exist in `assets.rs` (`SH2-153`).
fn fog_uniforms_for_room_id(room_id: u32) -> sh2_renderer::fog::FogUniforms {
    let eval = sh2_core::fog::evaluate_room_fog(&sh2_core::fog::RoomFogContext {
        room_id,
        ..Default::default()
    });
    sh2_renderer::fog::FogUniforms::from_room_evaluation(
        &eval,
        sh2_core::config::FogQuality::ClassicPs2,
        false,
    )
}

/// Loads ONLY the active `quality` tier `.map` geometry/textures plus spawn pose and fog uniforms
/// for `room` honoring `enable_sh2ee_world_fixes` (`SH2-181`, `SH2-270`).
pub(crate) fn find_map_file_for_room_for_quality_with_fixes(
    room: TestRoomKind,
    quality: WorldTextureQuality,
    enable_sh2ee_world_fixes: bool,
) -> (MapFile, glam::Vec3, f32, sh2_renderer::fog::FogUniforms) {
    match room {
        TestRoomKind::ObservationDeck | TestRoomKind::AudioDebugRoom => {
            let fog = fog_uniforms_for_room_id(sh2_core::fog::R_OBSV_DECK_ID);
            if let Some(map) = load_map_for_quality_from_roots_with_fixes(
                "bg/ob/ob01.map",
                "ob01",
                quality,
                enable_sh2ee_world_fixes,
            ) {
                tracing::info!(
                    "Loaded authentic Observation Deck level geometry (ob01.map, tier={:?})",
                    quality
                );
                // Authentic parking lot overlook coordinates: X: 0.0, Y: -100.0, Z: -5000.0
                return (map, glam::Vec3::new(0.0, -100.0, -5000.0), 0.0, fog);
            }
            tracing::warn!("Failed to load ob01.map; using synthetic fog runway fallback");
            #[cfg(feature = "dev-tools")]
            let fallback = create_synthetic_fog_runway_geometry();
            #[cfg(not(feature = "dev-tools"))]
            let fallback = empty_fallback_map("ob01_fallback");
            (fallback, glam::Vec3::new(0.0, -100.0, 0.0), 0.0, fog)
        }
        TestRoomKind::RestroomStart => {
            let fog = fog_uniforms_for_room_id(sh2_core::fog::R_RESTROOM_START_ID);
            if let Some(map) = load_map_for_quality_from_roots_with_fixes(
                "bg/er/er01.map",
                "er01",
                quality,
                enable_sh2ee_world_fixes,
            ) {
                tracing::info!(
                    "Loaded authentic Opening Restroom level geometry (er01.map, tier={:?})",
                    quality
                );
                // Authentic PS2 stage 2 (er01) post-prologue mirror spawn coordinates:
                // James stands at the sink: X: -19606.6, Y: 0.0 (floor), Z: 20429.55, Facing: -PI/2 (-1.5707964 rad, West towards mirror)
                return (
                    map,
                    glam::Vec3::new(-19606.6, 0.0, 20429.55),
                    -std::f32::consts::FRAC_PI_2,
                    fog,
                );
            }
            tracing::warn!("Failed to load er01.map; using fallback room geometry");
            #[cfg(feature = "dev-tools")]
            let fallback = create_fallback_room_geometry();
            #[cfg(not(feature = "dev-tools"))]
            let fallback = empty_fallback_map("er01_fallback");
            (
                fallback,
                glam::Vec3::new(0.0, -800.0, 2000.0),
                std::f32::consts::PI,
                fog,
            )
        }
        TestRoomKind::HotelBoilerRoom => {
            // `RR_DrawEnvData` (`room_no = 21`, `SLUS_202.28` `0x00369520`): Nighttime `SetupDrawEnvData` defaults.
            let fog = fog_uniforms_for_room_id(0);
            if let Some(map) = load_map_for_quality_from_roots_with_fixes(
                "bg/rr/rr21.map",
                "rr21",
                quality,
                enable_sh2ee_world_fixes,
            ) {
                tracing::info!(
                    "Loaded authentic Lakeview Hotel Boiler Room level geometry (rr21.map, tier={:?})",
                    quality
                );
                // Authentic rr21 hotel boiler room entrance coordinates (open doorway corridor, outside boiler collision hulls):
                // Floor Y = 0.0, X = -100850.0, Z = -59400.0, facing North-East into the room (yaw = 2.0 rad)
                return (map, glam::Vec3::new(-100850.0, 0.0, -59400.0), 2.0, fog);
            }
            tracing::warn!("Failed to load rr21.map; using fallback room geometry");
            #[cfg(feature = "dev-tools")]
            let fallback = create_fallback_room_geometry();
            #[cfg(not(feature = "dev-tools"))]
            let fallback = empty_fallback_map("rr21_fallback");
            (
                fallback,
                glam::Vec3::new(0.0, -800.0, 2000.0),
                std::f32::consts::PI,
                fog,
            )
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::SyntheticFogRunway => {
            tracing::info!("Generated Synthetic Fog Runway with calibrated distance markers.");
            let fog = fog_uniforms_for_room_id(sh2_core::fog::R_FOREST_CEMETERY_ID);
            (
                create_synthetic_fog_runway_geometry(),
                glam::Vec3::new(0.0, -100.0, 0.0),
                0.0,
                fog,
            )
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::FallbackSandbox => {
            tracing::info!("Generated built-in Fallback Sandbox room.");
            let fog = fog_uniforms_for_room_id(0);
            (
                create_fallback_room_geometry(),
                glam::Vec3::new(0.0, -800.0, 2000.0),
                std::f32::consts::PI,
                fog,
            )
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::ModelAndTextureViewer
        | TestRoomKind::FmvCutsceneViewer
        | TestRoomKind::LoadingScreenTest
        | TestRoomKind::GrappleAnimationRoom
        | TestRoomKind::InventoryAndItemsRoom
        | TestRoomKind::PuzzleAndCutawayRoom
        | TestRoomKind::StoryStagesAndEndingsRoom => {
            // Non-fogged inspection sandbox (`density = 0.0`, matching `R_RESTROOM_START_ID`).
            let fog = fog_uniforms_for_room_id(sh2_core::fog::R_RESTROOM_START_ID);
            (
                create_model_viewer_pedestal_geometry(),
                glam::Vec3::new(0.0, 0.0, 0.0),
                0.0,
                fog,
            )
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::CombatArena | TestRoomKind::HorrorTriggersRoom => {
            tracing::info!(
                "Generated Combat / Horror Testing Arena Stage ({:?}).",
                room
            );
            let fog = fog_uniforms_for_room_id(sh2_core::fog::R_RESTROOM_START_ID);
            (
                create_fallback_room_geometry(),
                // Spawn James at Z = -1500.0, facing North (0.0 rad) directly looking toward the enemies (Z = 1200..2000)
                glam::Vec3::new(0.0, 0.0, -1500.0),
                0.0,
                fog,
            )
        }
        #[cfg(feature = "dev-tools")]
        TestRoomKind::SurfaceSfxTestRoom => {
            tracing::info!(
                "Generated 8-Material Surface Footstep & 3D SFX Attenuation Test Room (SH2-61)."
            );
            let fog = fog_uniforms_for_room_id(sh2_core::fog::R_RESTROOM_START_ID);
            (
                create_surface_sfx_test_room_geometry(),
                // Spawn James on Pad 0 (Concrete, X = -4300, Z = -3200) facing East (+X) across the 8 material pads
                glam::Vec3::new(-4300.0, 0.0, -3200.0),
                std::f32::consts::FRAC_PI_2,
                fog,
            )
        }
        #[cfg(not(feature = "dev-tools"))]
        _ => {
            let fog = fog_uniforms_for_room_id(sh2_core::fog::R_RESTROOM_START_ID);
            (empty_fallback_map("empty"), glam::Vec3::ZERO, 0.0, fog)
        }
    }
}

/// Paired GPU geometry and per-material diffuse texture bind groups compiled from the same
/// [`MapFile`] so `GpuMapBatch::material_index` can never index into a mismatched material table
/// when switching between `Original PS2 / PC`, `SH2:EE`, and `4K AI Master` (`SH2-121`).
#[derive(Clone)]
pub(crate) struct MapTierAssets {
    pub gpu_map: Arc<sh2_renderer::GpuMap>,
    pub texture_bind_groups: Vec<Arc<wgpu::BindGroup>>,
}

impl MapTierAssets {
    /// Compiles both the [`sh2_renderer::GpuMap`] vertex/index buffers and matching per-material
    /// diffuse texture bind groups from an owned `map_file` in lockstep (without PBR normal maps).
    #[cfg(test)]
    pub fn from_map(render_ctx: &RenderContext, map_file: MapFile) -> Self {
        Self::from_map_for_quality(render_ctx, map_file, WorldTextureQuality::OriginalPs2)
    }

    /// Compiles both the [`sh2_renderer::GpuMap`] vertex/index buffers and matching per-material
    /// diffuse + optional PBR normal/roughness bind groups for `quality` (`SH2-92`, `SH2-181`).
    pub fn from_map_for_quality(
        render_ctx: &RenderContext,
        map_file: MapFile,
        quality: WorldTextureQuality,
    ) -> Self {
        PreparedMapAssets::prepare_cpu(map_file, quality, render_ctx.supports_bc_compression())
            .upload_to_gpu(render_ctx)
    }
}

/// CPU-prepared `.map` geometry and diffuse/normal textures ready for fast main-thread GPU upload (`SH2-219`).
pub(crate) struct PreparedMapAssets {
    pub(crate) map_file: MapFile,
    pub(crate) prepared_textures: Vec<PreparedMapTexEntry>,
}

pub(crate) struct PreparedMapTexEntry {
    pub(crate) m_idx: usize,
    pub(crate) tex_id: u32,
    pub(crate) diffuse: sh2_renderer::PreparedGpuTexture,
    pub(crate) normal: Option<sh2_renderer::PreparedGpuTexture>,
}

impl PreparedMapAssets {
    /// Performs all `.map` texture decoding, 4K PBR normal loading, and parallel mipmap/BC prep
    /// on CPU threads without touching `wgpu` (`SH2-219`).
    pub fn prepare_cpu(map_file: MapFile, quality: WorldTextureQuality, supports_bc: bool) -> Self {
        Self::prepare_cpu_skipping(map_file, quality, supports_bc, |_, _| false)
    }

    /// Variant of [`Self::prepare_cpu`] skipping CPU mip/BC/normal prep for any
    /// `(tex_id, is_packed_atlas)` already resident in an outdoor or indoor GPU texture cache
    /// (`SH2-456`), leaving the raw texture in `map_file.textures` for safe eviction fallback.
    pub fn prepare_cpu_skipping(
        mut map_file: MapFile,
        quality: WorldTextureQuality,
        supports_bc: bool,
        skip_pred: impl Fn(u32, bool) -> bool,
    ) -> Self {
        let prepared_textures =
            prepare_map_textures_cpu(&mut map_file, quality, supports_bc, &skip_pred);
        Self {
            map_file,
            prepared_textures,
        }
    }

    /// Uploads the prepared `.map` buffers and textures to the GPU on the main thread.
    pub fn upload_to_gpu(self, render_ctx: &RenderContext) -> MapTierAssets {
        let gpu_map = Arc::new(sh2_renderer::GpuMap::from_map(
            &render_ctx.device,
            &self.map_file,
        ));
        let mut tex_bg_cache: std::collections::HashMap<u32, Arc<wgpu::BindGroup>> =
            std::collections::HashMap::with_capacity(self.prepared_textures.len());
        for entry in &self.prepared_textures {
            let (wrap_u, wrap_v) = self.map_file.texture_uv_wrap_axes(entry.tex_id);
            let bg = render_ctx.upload_prepared_texture_bind_group_with_normal(
                &entry.diffuse,
                entry.normal.as_ref(),
                wrap_u,
                wrap_v,
                Some(&format!(
                    "Map Material {} Texture {}",
                    entry.m_idx, entry.tex_id
                )),
            );
            tex_bg_cache.insert(entry.tex_id, bg);
        }

        let mut texture_bind_groups = Vec::with_capacity(self.map_file.materials.len());
        for mat in &self.map_file.materials {
            let tex_id = mat.texture_id as u32;
            if let Some(bg) = tex_bg_cache.get(&tex_id) {
                texture_bind_groups.push(Arc::clone(bg));
            } else {
                texture_bind_groups.push(Arc::clone(&render_ctx.default_texture_bind_group));
            }
        }

        debug_assert!(
            gpu_map.all_batches_within_material_table(texture_bind_groups.len()),
            "GpuMap '{}' has batch material_index >= texture_bind_groups.len() ({})",
            self.map_file.name,
            texture_bind_groups.len()
        );
        MapTierAssets {
            gpu_map,
            texture_bind_groups,
        }
    }
}

/// Runs parallel CPU mipmap/BC preparation for all unique textures referenced by `map_file` (`SH2-181`, `SH2-219`).
fn prepare_map_textures_cpu(
    map_file: &mut MapFile,
    quality: WorldTextureQuality,
    supports_bc: bool,
    skip_pred: &dyn Fn(u32, bool) -> bool,
) -> Vec<PreparedMapTexEntry> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    // Drain unique textures referenced by materials so each texture is owned by a single worker
    // and dropped immediately after CPU mip/BC preparation. Compute `(wrap_u, wrap_v)` up front
    // so non-wrapping packed `.map` atlases (`!wrap_u && !wrap_v`, e.g. `ap50` carpet) cap mips
    // at 512 and use 1x bilinear filtering (`SH2-257`).
    let mut work_items: Vec<(usize, u32, bool, sh2_assets::formats::map::MapTexture)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (m_idx, mat) in map_file.materials.iter().enumerate() {
        let tex_id = mat.texture_id as u32;
        if seen.insert(tex_id) {
            let (wrap_u, wrap_v) = map_file.texture_uv_wrap_axes(tex_id);
            let is_packed_atlas = !wrap_u && !wrap_v;
            if skip_pred(tex_id, is_packed_atlas) {
                continue;
            }
            if let Some(tex) = map_file.textures.remove(&tex_id) {
                work_items.push((m_idx, tex_id, is_packed_atlas, tex));
            }
        }
    }

    let use_pbr = quality.uses_pbr_normals();
    let prefer_neural = quality.prefers_neural_pbr();
    let pbr_loader = if use_pbr {
        let resolver = sh2_assets::AssetPathResolver::resolve();
        Some(TextureLoader::new(resolver.data_dir, resolver.sh2e_dir))
    } else {
        None
    };

    const MAX_MAP_TEX_PREP_WORKERS: usize = 4;
    let worker_count = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(MAX_MAP_TEX_PREP_WORKERS)
        .min(work_items.len().max(1));
    type MapTexWorkItem = (usize, u32, bool, sh2_assets::formats::map::MapTexture);
    let work_slots: Vec<Mutex<Option<MapTexWorkItem>>> = work_items
        .into_iter()
        .map(|it| Mutex::new(Some(it)))
        .collect();

    let next_idx = AtomicUsize::new(0);
    let prepared_map: Mutex<Vec<PreparedMapTexEntry>> =
        Mutex::new(Vec::with_capacity(work_slots.len()));

    let pbr_loader_ref = pbr_loader.as_ref();
    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| loop {
                let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                if idx >= work_slots.len() {
                    break;
                }
                let item = work_slots[idx].lock().ok().and_then(|mut g| g.take());
                if let Some((m_idx, tex_id, is_packed_atlas, tex)) = item {
                    let cutout_policy = if quality.uses_4k_albedo() {
                        sh2_renderer::MapCutoutMipPolicy::EnhancedCoveragePreserving
                    } else {
                        sh2_renderer::MapCutoutMipPolicy::VanillaPs2
                    };
                    if let Some(diffuse) =
                        sh2_renderer::prepare_map_texture_from_map_tex_with_policy(
                            tex,
                            supports_bc,
                            is_packed_atlas,
                            cutout_policy,
                        )
                    {
                        let normal = pbr_loader_ref.and_then(|tl| {
                            sh2_renderer::prepare_4k_map_normal_cpu(
                                tl,
                                tex_id,
                                prefer_neural,
                                supports_bc,
                                is_packed_atlas,
                            )
                        });
                        if let Ok(mut guard) = prepared_map.lock() {
                            guard.push(PreparedMapTexEntry {
                                m_idx,
                                tex_id,
                                diffuse,
                                normal,
                            });
                        }
                    }
                }
            });
        }
    });

    prepared_map.into_inner().unwrap_or_default()
}

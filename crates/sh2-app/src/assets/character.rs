//! Character, enemy, weapon, and Model Viewer `.mdl`/`.anm`/`.cls` asset loading (`SH2-181`).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use sh2_assets::formats::anm::{compute_bind_locals, parse_anm, AnimationFile, AnimationFrame};
use sh2_assets::formats::cls::{parse_cls, ClsFile};
use sh2_assets::formats::kg::{companion_shadow_kg1_path, parse_kg1, KgFile};
use sh2_assets::formats::mdls::{companion_texture_mdl_path, parse_mdl, ModelFile};
use sh2_core::config::WorldTextureQuality;
use sh2_core::{FootIkSolver, SecondaryBonePhysics};
use sh2_renderer::{GpuSkeletalMesh, RenderContext, SkeletalVertex};

use super::character_textures::{
    build_character_texture_bind_groups_for_quality, load_sh2e_model_textures,
    load_vanilla_model_textures, prepare_character_textures_cpu,
    upload_prepared_character_textures, PreparedCharacterTextureSlot,
};

/// Source metadata allowing [`CharacterAsset`] to reload ONLY its GPU texture bind groups on
/// demand when `WorldTextureQuality` changes, without keeping raw CPU `model.textures` or
/// inactive texture tiers resident in RAM/VRAM (`SH2-181`).
#[derive(Debug, Clone)]
pub(crate) struct CharacterTextureSource {
    pub chara_id: u32,
    pub base_root: PathBuf,
    pub mdl_rel_path: String,
    pub unique_tex_ids: Vec<u16>,
}

/// Loaded character asset representation (model hierarchy, bind locals, animation tracks, and facial clusters).
pub(crate) struct CharacterAsset {
    pub name: &'static str,
    pub gpu_mesh: GpuSkeletalMesh,
    pub model: ModelFile,
    /// Number of embedded textures originally present in `model.textures` before CPU drop (`SH2-181`).
    #[cfg_attr(not(feature = "dev-tools"), allow(dead_code))]
    pub texture_count: usize,
    pub bind_locals: Vec<[[f32; 4]; 4]>,
    pub pose_scratch: Vec<[[f32; 4]; 4]>,
    pub skin_scratch: Vec<[[f32; 4]; 4]>,
    pub frame_scratch_a: AnimationFrame,
    pub frame_scratch_b: AnimationFrame,
    pub anm: AnimationFile,
    /// Optional companion `.cls` facial morph cluster animation file (`SH2-63`).
    pub cls: Option<ClsFile>,
    /// Optional companion `.kg1` character stencil/drop shadow model (`sh2shd_shadow_model.c`, `SH2-268`).
    pub kg1: Option<KgFile>,
    /// Reusable scratch buffer for evaluated `.cls` facial cluster weights (`0..n_clusters`).
    pub cluster_weights_scratch: Vec<f32>,
    /// Reusable scratch buffer for morphed model-bind-space vertex positions.
    pub morphed_positions_scratch: Vec<[f32; 3]>,
    /// Reusable scratch buffer for GPU `SkeletalVertex` upload.
    pub gpu_vertex_scratch: Vec<SkeletalVertex>,
    /// Single-tier active GPU diffuse texture bind groups matching `loaded_texture_quality` (`SH2-181`).
    pub texture_bind_groups: Vec<Arc<wgpu::BindGroup>>,
    /// Estimated GPU VRAM bytes (geometry + active mip/normal textures) for byte-budgeted warm LRU (`SH2-456`).
    pub estimated_vram_bytes: usize,
    /// Active [`WorldTextureQuality`] tier currently resident in `texture_bind_groups` (`SH2-181`).
    pub loaded_texture_quality: WorldTextureQuality,
    /// Disk source metadata used to reload `texture_bind_groups` on demand when quality changes.
    pub texture_source: Option<CharacterTextureSource>,
    pub secondary_physics: SecondaryBonePhysics,
    pub head_look: sh2_core::HeadLookTracker,
    pub arms_pitch: sh2_core::BothArmsPitchTracker,
    pub foot_ik: FootIkSolver,
}

impl CharacterAsset {
    /// Reloads ONLY the active GPU diffuse texture bind groups for `quality` when it differs from
    /// [`Self::loaded_texture_quality`], avoiding keeping all 3 texture tiers resident in VRAM (`SH2-181`).
    pub fn reload_textures_for_quality(
        &mut self,
        ctx: &RenderContext,
        quality: WorldTextureQuality,
    ) {
        if self.loaded_texture_quality == quality {
            return;
        }
        let Some(ref src) = self.texture_source else {
            self.loaded_texture_quality = quality;
            return;
        };
        let van_textures = load_vanilla_model_textures(&src.base_root, &src.mdl_rel_path);
        self.texture_bind_groups = build_character_texture_bind_groups_for_quality(
            ctx,
            self.name,
            src.chara_id,
            &src.base_root,
            &src.mdl_rel_path,
            &src.unique_tex_ids,
            &van_textures,
            quality,
        );
        self.loaded_texture_quality = quality;
    }

    /// Uploads CPU-prepared texture slots onto the GPU and updates [`Self::loaded_texture_quality`]
    /// (`SH2-219`).
    pub fn apply_prepared_textures(
        &mut self,
        ctx: &RenderContext,
        quality: WorldTextureQuality,
        slots: &[PreparedCharacterTextureSlot],
    ) {
        self.texture_bind_groups = upload_prepared_character_textures(ctx, slots);
        self.estimated_vram_bytes = estimate_character_geometry_bytes(&self.model)
            .saturating_add(estimate_prepared_texture_slots_bytes(slots));
        self.loaded_texture_quality = quality;
    }
}

/// Estimates CPU/GPU byte footprint of a parsed model's vertex and strip index buffers (`SH2-456`).
pub(crate) fn estimate_character_geometry_bytes(model: &ModelFile) -> usize {
    let vert_bytes = model
        .vertices
        .positions
        .len()
        .saturating_mul(std::mem::size_of::<SkeletalVertex>());
    let idx_bytes: usize = model
        .primitives
        .iter()
        .map(|p| p.length.saturating_mul(std::mem::size_of::<u32>()))
        .sum();
    vert_bytes.saturating_add(idx_bytes)
}

/// Estimates GPU VRAM bytes occupied by prepared character texture slots (`SH2-456`).
pub(crate) fn estimate_prepared_texture_slots_bytes(
    slots: &[PreparedCharacterTextureSlot],
) -> usize {
    slots
        .iter()
        .map(|slot| match slot {
            PreparedCharacterTextureSlot::Default => 0,
            PreparedCharacterTextureSlot::Raw2d { rgba, .. } => rgba.len(),
            PreparedCharacterTextureSlot::MipmappedPbr {
                diffuse, normal, ..
            } => diffuse
                .estimated_bytes()
                .saturating_add(normal.as_ref().map_or(0, |n| n.estimated_bytes())),
        })
        .sum()
}

/// Pure-CPU prepared character asset ready for fast main-thread GPU upload (`SH2-219`).
pub(crate) struct PreparedCharacterAsset {
    pub name: &'static str,
    pub model: ModelFile,
    pub texture_count: usize,
    pub bind_locals: Vec<[[f32; 4]; 4]>,
    pub anm: AnimationFile,
    pub cls: Option<ClsFile>,
    pub kg1: Option<KgFile>,
    pub unique_tex_ids: Vec<u16>,
    pub prepared_textures: Vec<PreparedCharacterTextureSlot>,
    pub quality: WorldTextureQuality,
    pub texture_source: Option<CharacterTextureSource>,
}

impl PreparedCharacterAsset {
    /// Estimates total GPU VRAM bytes (geometry + prepared diffuse/normal textures) (`SH2-456`).
    #[must_use]
    pub fn estimated_vram_bytes(&self) -> usize {
        estimate_character_geometry_bytes(&self.model).saturating_add(
            estimate_prepared_texture_slots_bytes(&self.prepared_textures),
        )
    }

    /// Uploads the skeletal mesh buffers and pre-prepared textures to the GPU on the main thread.
    pub fn upload_to_gpu(mut self, ctx: &RenderContext) -> CharacterAsset {
        let model_name = self
            .texture_source
            .as_ref()
            .map(|s| s.mdl_rel_path.as_str())
            .unwrap_or(self.name);
        let estimated_vram_bytes = self.estimated_vram_bytes();
        let mut gpu_mesh = ctx.compile_skeletal_mesh_named(&self.model, model_name);
        // Release CPU texture payload buffers after `compile_skeletal_mesh_named` has inspected
        // `model.is_dxt4_texture` (`SH2-181`, `SH2-348`).
        self.model.textures.clear();
        self.model.textures.shrink_to_fit();
        let texture_bind_groups = upload_prepared_character_textures(ctx, &self.prepared_textures);

        for prim in &mut gpu_mesh.primitives {
            if let Ok(dense_slot) = self.unique_tex_ids.binary_search(&prim.texture_index) {
                prim.texture_index = dense_slot as u16;
            }
        }

        let secondary_physics = select_secondary_physics(self.name, model_name);
        let foot_ik = select_foot_ik(self.name, model_name);

        let pose_scratch = Vec::with_capacity(self.model.bone_count);
        let skin_scratch = Vec::with_capacity(self.model.bone_count);
        let frame_scratch_a = AnimationFrame {
            bones: Vec::with_capacity(self.model.bone_count),
        };
        let frame_scratch_b = AnimationFrame {
            bones: Vec::with_capacity(self.model.bone_count),
        };
        let cluster_weights_scratch = Vec::with_capacity(self.model.clusters.len());
        let morphed_positions_scratch = self.model.vertices.positions.clone();
        let gpu_vertex_scratch = Vec::with_capacity(self.model.vertices.positions.len());

        CharacterAsset {
            name: self.name,
            gpu_mesh,
            model: self.model,
            texture_count: self.texture_count,
            bind_locals: self.bind_locals,
            pose_scratch,
            skin_scratch,
            frame_scratch_a,
            frame_scratch_b,
            anm: self.anm,
            cls: self.cls,
            kg1: self.kg1,
            cluster_weights_scratch,
            morphed_positions_scratch,
            gpu_vertex_scratch,
            texture_bind_groups,
            estimated_vram_bytes,
            loaded_texture_quality: self.quality,
            texture_source: self.texture_source,
            secondary_physics,
            head_look: sh2_core::HeadLookTracker::default(),
            arms_pitch: sh2_core::BothArmsPitchTracker::default(),
            foot_ik,
        }
    }
}

/// Pure-CPU texture reload preparation for an existing [`CharacterTextureSource`] (`SH2-219`).
pub(crate) fn prepare_character_texture_reload_cpu(
    character_name: &'static str,
    src: &CharacterTextureSource,
    quality: WorldTextureQuality,
    supports_bc: bool,
) -> Vec<PreparedCharacterTextureSlot> {
    let van_textures = load_vanilla_model_textures(&src.base_root, &src.mdl_rel_path);
    prepare_character_textures_cpu(
        character_name,
        src.chara_id,
        &src.base_root,
        &src.mdl_rel_path,
        &src.unique_tex_ids,
        &van_textures,
        quality,
        supports_bc,
    )
}

/// Pure-CPU counterpart of [`load_character_asset`] that reads `.mdl`/`.anm`/`.cls` from disk
/// and prepares all textures in parallel without touching `wgpu` (`SH2-219`).
pub(crate) fn prepare_character_asset_cpu(
    character_name: &'static str,
    mdl_rel_paths: &[&str],
    anm_rel_paths: &[&str],
    quality: WorldTextureQuality,
    supports_bc: bool,
) -> Option<PreparedCharacterAsset> {
    prepare_character_asset_cpu_with_anm_offset(
        character_name,
        mdl_rel_paths,
        anm_rel_paths,
        0,
        quality,
        supports_bc,
    )
}

/// Pure-CPU character asset preparation with an explicit starting byte offset inside the `.anm`
/// file (e.g. `0x819c` for `data/demo/boat1/boat.anm`, `sh2pc.exe` `0x00540480` +
/// `DAT_008bb790[1]`, `SH2-428`).
pub(crate) fn prepare_character_asset_cpu_with_anm_offset(
    character_name: &'static str,
    mdl_rel_paths: &[&str],
    anm_rel_paths: &[&str],
    anm_byte_offset: usize,
    quality: WorldTextureQuality,
    supports_bc: bool,
) -> Option<PreparedCharacterAsset> {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let base_roots = [
        resolver.game_root.to_string_lossy().to_string(),
        "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2".to_string(),
    ];

    let mut mdl_bytes = None;
    let mut loaded_mdl_rel = None;
    let mut loaded_base_root = None;
    let mut anm_bytes = None;
    let mut cls_bytes = None;

    for base in &base_roots {
        for &mdl_sub in mdl_rel_paths {
            let p = PathBuf::from(base).join(mdl_sub);
            if let Ok(bytes) = std::fs::read(&p) {
                tracing::info!("Found model asset: {:?}", p);
                mdl_bytes = Some(bytes);
                loaded_mdl_rel = Some(mdl_sub);
                loaded_base_root = Some(PathBuf::from(base));

                // If caller passed an `sh2e/` path, prefer the vanilla `data/` `.mdl` as base
                // geometry/texture source so `OriginalPs2` and alpha-floor checks always use retail data.
                if let Some(stripped) = mdl_sub.strip_prefix("sh2e/") {
                    let data_cand = PathBuf::from(base).join("data").join(stripped);
                    if let Ok(van_b) = std::fs::read(&data_cand) {
                        mdl_bytes = Some(van_b);
                    }
                }
                break;
            }
        }
        if mdl_bytes.is_some() {
            break;
        }
    }

    for base in &base_roots {
        for anm_sub in anm_rel_paths {
            let p = PathBuf::from(base).join(anm_sub);
            if let Ok(bytes) = std::fs::read(&p) {
                if !bytes.is_empty() {
                    tracing::info!("Found animation asset: {:?}", p);
                    anm_bytes = Some(bytes);
                    if let Some(cls_rel) = anm_sub.strip_suffix(".anm").map(|s| format!("{s}.cls"))
                    {
                        let cls_p = PathBuf::from(base).join(&cls_rel);
                        if let Ok(c_bytes) = std::fs::read(&cls_p) {
                            if !c_bytes.is_empty() {
                                tracing::info!("Found companion facial cluster asset: {:?}", cls_p);
                                cls_bytes = Some(c_bytes);
                            }
                        }
                    }
                    break;
                }
            }
        }
        if anm_bytes.is_some() {
            break;
        }
    }

    let mdl_bytes = mdl_bytes?;
    let mut model = parse_mdl(&mdl_bytes).ok()?;

    // If this is a `no_tex = 1` reflection or untextured variant (e.g. `ragl.mdl`, `rhhh_edi.mdl`,
    // `rlau.mdl`, `rmry.mdl`), bind the embedded textures from its primary companion `.mdl`.
    if model.textures.is_empty() {
        if let (Some(mdl_rel), Some(base)) = (loaded_mdl_rel, loaded_base_root.as_ref()) {
            if let Some(comp_rel) = companion_texture_mdl_path(mdl_rel) {
                let comp_path = base.join(comp_rel);
                if let Ok(comp_bytes) = std::fs::read(&comp_path) {
                    if let Ok(comp_mdl) = parse_mdl(&comp_bytes) {
                        tracing::info!(
                            "Loaded {} externalized companion textures from '{}' for '{}'",
                            comp_mdl.textures.len(),
                            comp_rel,
                            mdl_rel
                        );
                        model.textures = comp_mdl.textures;
                    }
                }
            }
        }
    }

    // Parse animation if available and compatible, otherwise synthesize a 1-frame bind-pose track.
    // Slice at `anm_byte_offset` for retail cutscene `.anm` files that prepend a different-format
    // gameplay `.anm` header (e.g. `data/demo/boat1/boat.anm` at `0x819c`, `SH2-428`).
    let anm = anm_bytes
        .as_deref()
        .and_then(|bytes| bytes.get(anm_byte_offset..))
        .and_then(|bytes| parse_anm(bytes, model.bone_count, &model.parents).ok())
        .filter(|a| !a.frames.is_empty())
        .unwrap_or_else(|| AnimationFile {
            bone_count: model.bone_count,
            frames: vec![AnimationFrame {
                bones: vec![None; model.bone_count],
            }],
            keyframe_spans: vec![(0, 0)],
        });

    let cls = cls_bytes
        .as_deref()
        .and_then(|bytes| parse_cls(bytes).ok())
        .filter(|c| !c.blocks.is_empty());

    let kg1 = loaded_mdl_rel
        .zip(loaded_base_root.as_deref())
        .and_then(|(mdl_rel, base)| load_character_kg1(base, mdl_rel));

    let bind_locals = compute_bind_locals(&model.parents, &model.initial_matrices);

    // Compact unique sprite IDs (`model.primitives[*].texture_index`, e.g. 1239..1772)
    // into a dense 0..N slot array so we only allocate GPU bind groups for textures actually
    // used by this model instead of 1,700+ dummy bind groups.
    let mut unique_tex_ids: Vec<u16> = model.primitives.iter().map(|pr| pr.texture_index).collect();
    unique_tex_ids.sort_unstable();
    unique_tex_ids.dedup();

    let prepared_textures = match (loaded_base_root.as_deref(), loaded_mdl_rel) {
        (Some(base), Some(mdl_rel)) => prepare_character_textures_cpu(
            character_name,
            model.chara_id,
            base,
            mdl_rel,
            &unique_tex_ids,
            &model.textures,
            quality,
            supports_bc,
        ),
        _ => (0..unique_tex_ids.len())
            .map(|_| PreparedCharacterTextureSlot::Default)
            .collect(),
    };

    // Tag SH2:EE `D3DFMT_DXT4` hospital glass door textures (`b_d01.mdl`, `b_do4.mdl`, `b_dor.mdl`,
    // `FlashlightReflection.cpp:150`, `SH2-103`) ONLY when `quality != OriginalPs2` and `sh2e/`
    // provides a `DXT4` override; strictly clear in Vanilla PS2 mode (`SH2-256`).
    model.dxt4_texture_ids.clear();
    if quality != WorldTextureQuality::OriginalPs2 {
        if let (Some(base), Some(mdl_rel)) = (loaded_base_root.as_deref(), loaded_mdl_rel) {
            if let Some(sh2e_texs) = load_sh2e_model_textures(base, mdl_rel) {
                for (&tid, tex) in &sh2e_texs {
                    if tex.is_dxt4() {
                        model.dxt4_texture_ids.insert(tid);
                    }
                }
            }
        }
    }

    let texture_count = model.textures.len();
    // Retain `model.textures` until `PreparedCharacterAsset::upload_to_gpu` finishes
    // `compile_skeletal_mesh_named` so `is_dxt4_texture` metadata is available (`SH2-103`, `SH2-348`).

    tracing::info!(
        "Loaded model '{}' (tier={:?}): bones={}, primitives={}, vertices={}, textures={}, anm_frames={}",
        character_name,
        quality,
        model.bone_count,
        model.primitives.len(),
        model.vertices.positions.len(),
        texture_count,
        anm.frames.len()
    );

    let texture_source = loaded_base_root
        .zip(loaded_mdl_rel)
        .map(|(base_root, mdl_rel)| CharacterTextureSource {
            chara_id: model.chara_id,
            base_root,
            mdl_rel_path: mdl_rel.to_string(),
            unique_tex_ids: unique_tex_ids.clone(),
        });

    Some(PreparedCharacterAsset {
        name: character_name,
        model,
        texture_count,
        bind_locals,
        anm,
        cls,
        kg1,
        unique_tex_ids,
        prepared_textures,
        quality,
        texture_source,
    })
}

/// Selects the secondary cloth/soft-body rig explicitly by character identity (`James`/`_jms` or
/// `Maria`/`_mar`), returning an empty [`SecondaryBonePhysics::new`] for all enemies, NPCs, props,
/// and weapons so James's bone indices are never applied to unrelated skeletons (`SH2-415`).
pub(crate) fn select_secondary_physics(name: &str, model_name: &str) -> SecondaryBonePhysics {
    if name.contains("James") || model_name.contains("_jms") {
        SecondaryBonePhysics::for_james()
    } else if name.contains("Maria") || model_name.contains("_mar") {
        SecondaryBonePhysics::for_maria()
    } else {
        SecondaryBonePhysics::new()
    }
}

/// Selects the analytical 2-bone Foot IK rig explicitly by character identity (`James`/`_jms` or
/// `Maria`/`_mar`), returning an unconfigured no-op [`FootIkSolver::new`] for all enemies, NPCs,
/// props, and weapons so James's leg bone indices are never assigned to unrelated skeletons
/// (`SH2-422`).
pub(crate) fn select_foot_ik(name: &str, model_name: &str) -> FootIkSolver {
    if name.contains("James") || model_name.contains("_jms") {
        FootIkSolver::for_james()
    } else if name.contains("Maria") || model_name.contains("_mar") {
        FootIkSolver::for_maria()
    } else {
        FootIkSolver::new()
    }
}

#[cfg(test)]
#[path = "character_kg1_tests.rs"]
mod character_kg1_tests;

/// Loads a character's `.kg1` stencil/drop-shadow model from disk (`sh2shd_shadow_model.c`,
/// `SH2-268`, `SH2-438`).
///
/// Tries the direct `<stem>.kg1` sibling first (with `sh2e/` -> `data/` fallback), and when that
/// file is missing or a 0-byte retail placeholder (e.g. `hhl_jms.kg1`, `hll_jms.kg1`,
/// `lll_jms.kg1`, `lll_mar.kg1`), falls back to [`companion_shadow_kg1_path`] matching
/// `SLUS_202.28` `CharaDataLoadStage` (`0x00235fe0`) and `CharaDataLoadRoom` (`0x00236170`).
/// Intentionally shadowless 0-byte assets (`boat.kg1`, `bos.kg1`, `tyu.kg1`, `item/*.kg1`) and
/// mirror reflection models (`r*.mdl`) return `None`.
pub(crate) fn load_character_kg1(base: &Path, mdl_rel: &str) -> Option<KgFile> {
    let read_non_empty_kg1 = |rel: &str| -> Option<KgFile> {
        let bytes = std::fs::read(base.join(rel)).ok().or_else(|| {
            let stripped = rel.strip_prefix("sh2e/")?;
            std::fs::read(base.join("data").join(stripped)).ok()
        })?;
        parse_kg1(&bytes).ok().filter(|k| !k.parts.is_empty())
    };

    if let Some(kg_rel) = mdl_rel.strip_suffix(".mdl").map(|s| format!("{s}.kg1")) {
        if let Some(kg) = read_non_empty_kg1(&kg_rel) {
            return Some(kg);
        }
    }

    let companion_rel = companion_shadow_kg1_path(mdl_rel)?;
    let mut kg = read_non_empty_kg1(companion_rel)?;
    // Playable/companion 36-bone Maria rigs (`lll_mar.mdl` `0x105` and `lxx_mar.mdl` `0x10e`)
    // share 73-bone NPC Maria's `hhh_mar.kg1` (`0x106`, bone IDs `0..=41`); remap every part's
    // bone ID through `sh2shd_make_reftag_pool_char_p_maria` (`SLUS_202.28` `0x0018c420`,
    // `sh2shd/sh2shd_char_jms.c:257-325`) so max bone ID `41 -> 32 < 36`.
    let file_name = mdl_rel.rsplit(['/', '\\']).next().unwrap_or(mdl_rel);
    if file_name.eq_ignore_ascii_case("lll_mar.mdl")
        || file_name.eq_ignore_ascii_case("lxx_mar.mdl")
    {
        for part in &mut kg.parts {
            part.bone_or_object_id =
                sh2_renderer::shadow::sh2shd_remap_p_maria_bone_id(part.bone_or_object_id);
        }
    }
    Some(kg)
}

/// Locate authentic character, enemy, boss, or weapon model and animation on disk for the single
/// active [`WorldTextureQuality`] tier (`SH2-181`).
///
/// Supports static/rigid weapon and item models by synthesizing an identity bind-pose animation track
/// if no `.anm` file is present or compatible with the model's bone count. Drops `model.textures`
/// from CPU RAM immediately after GPU upload.
pub(crate) fn load_character_asset(
    ctx: &RenderContext,
    character_name: &'static str,
    mdl_rel_paths: &[&str],
    anm_rel_paths: &[&str],
    quality: WorldTextureQuality,
) -> Option<CharacterAsset> {
    load_character_asset_with_anm_offset(
        ctx,
        character_name,
        mdl_rel_paths,
        anm_rel_paths,
        0,
        quality,
    )
}

/// Variant of [`load_character_asset`] taking an explicit starting byte offset inside the `.anm`
/// file (`0x819c` for `data/demo/boat1/boat.anm`, `sh2pc.exe` `DAT_008bb790[1]`, `SH2-428`).
pub(crate) fn load_character_asset_with_anm_offset(
    ctx: &RenderContext,
    character_name: &'static str,
    mdl_rel_paths: &[&str],
    anm_rel_paths: &[&str],
    anm_byte_offset: usize,
    quality: WorldTextureQuality,
) -> Option<CharacterAsset> {
    prepare_character_asset_cpu_with_anm_offset(
        character_name,
        mdl_rel_paths,
        anm_rel_paths,
        anm_byte_offset,
        quality,
        ctx.supports_bc_compression(),
    )
    .map(|prepared| prepared.upload_to_gpu(ctx))
}

//! Clustered Forward+ GPU data structures, logarithmic Reverse-Z slice math, and CPU light
//! submission types (`SH2-11`).
//!
//! All distance falloff coefficients use Team Silent's exact PS2 linear attenuation formula
//! (`sh2gfw_setsp1para2LGT_blk` `0x0017ddd0` / `UpdateFParam` `0x00126170`):
//! `atten = clamp(linear_fa * dist_mm + linear_fb, 0.0, 1.0)`.

use bytemuck::{Pod, Zeroable};

use crate::light::compute_ps2_falloff_params;
use crate::shadow::atlas::{
    compute_spot_shadow_view_proj, ShadowAtlasAllocator, ShadowAtlasPassItem, ShadowAtlasSlotGpu,
    ShadowAtlasUniforms, ShadowTileSize, MAX_SHADOW_ATLAS_SLOTS, SHADOW_ATLAS_SIZE,
};

/// Horizontal cluster count dividing screen X (`16`, `native-upgrade` Clustered Forward+ `SH2-11`).
pub const CLUSTER_GRID_X: u32 = 16;
/// Vertical cluster count dividing screen Y (`9`, `native-upgrade` Clustered Forward+ `SH2-11`).
pub const CLUSTER_GRID_Y: u32 = 9;
/// Logarithmic depth slice count dividing `[z_near, z_far]` (`24`, `native-upgrade` `SH2-11`).
pub const CLUSTER_GRID_Z: u32 = 24;
/// Total 3D frustum clusters (`16 * 9 * 24 = 3456`, derived `native-upgrade` `SH2-11`).
pub const CLUSTER_TOTAL_COUNT: u32 = CLUSTER_GRID_X * CLUSTER_GRID_Y * CLUSTER_GRID_Z;
/// Maximum simultaneous dynamic/room lights in the Clustered Forward+ buffer (`256`, `native-upgrade` `SH2-11`, `SH2-513`).
/// `cluster_cull.wgsl` bounds iteration dynamically via `arrayLength(&cluster_lights)`.
pub const MAX_CLUSTER_LIGHTS: usize = 256;
/// `GpuClusterLight::meta[3]` bit 0 (`1u`): marks James's primary flashlight (shaded via the
/// dedicated primary spotlight path so clustered evaluation never double-counts it; `SH2-11`).
pub const CLUSTER_LIGHT_FLAG_PRIMARY_FLASHLIGHT: u32 = 1 << 0;
/// `GpuClusterLight::meta[3]` bit 1 (`2u`): marks character-only lights (`DrawEnvData::point_lights`
/// and `.dds` `DemoLightKind::Point` per `SLUS_202.28` `sh2gfw_Set_DemoPointLight` `0x0017d600`,
/// `sh2gfw_Get_DemoPointLight` `0x0017d680`, `sh2gfw_LightSet_ForBG` `0x0017daf0`, and
/// `sh2pc.exe` `FUN_0047b3c0` `0x0047b3c0`). Skipped by `.map` BG shading and volumetric fog (`SH2-513`).
pub const CLUSTER_LIGHT_FLAG_CHARACTER_ONLY: u32 = 1 << 1;
/// Fixed per-cluster light index stride (`32` lights per cluster, zero atomic contention, `native-upgrade` `SH2-11`).
pub const MAX_LIGHTS_PER_CLUSTER: u32 = 32;
/// Total entries in the flat GPU cluster light index buffer (`3456 * 32 = 110,592`, derived `native-upgrade` `SH2-11`).
pub const CLUSTER_INDEX_BUFFER_LEN: usize =
    (CLUSTER_TOTAL_COUNT as usize) * (MAX_LIGHTS_PER_CLUSTER as usize);
/// Sentinel shadow atlas slot index indicating an unshadowed light (`u32::MAX`, `native-upgrade` `SH2-11`).
pub const SHADOW_SLOT_NONE: u32 = u32::MAX;

/// Clustered Forward+ light emitter type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum ClusterLightKind {
    /// Omnidirectional room/cutscene/FX point light (`DrawEnvData` `+0xb0..+0x1af` / `.dds` / `SH2-100`).
    Point = 0,
    /// Directional cone spotlight (James flashlight, `DrawEnvData` BG spotlight, `.dds` spotlight).
    Spot = 1,
}

/// CPU-side dynamic light descriptor submitted to [`crate::RenderContext::update_clustered_lights`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClusteredLightInput {
    /// Point vs. Spotlight kind.
    pub kind: ClusterLightKind,
    /// World-space emitter position in PS2 mm (Y-down).
    pub position_mm: [f32; 3],
    /// Normalized world-space direction for spotlights (unused for point lights).
    pub direction: [f32; 3],
    /// Linear RGB color in raw `DrawEnvData` 1.0x units (`.map` applies `0.25`, characters `1.0`).
    pub color: [f32; 3],
    /// PS2 near falloff knee in mm (`UpdateFParam` `0x00126170`).
    pub near_mm: f32,
    /// PS2 far cutoff radius in mm (`UpdateFParam` `0x00126170`).
    pub far_mm: f32,
    /// Inner cone cosine (`1.0` for point lights).
    pub inner_cos: f32,
    /// Outer cone cosine (`-1.0` for point lights).
    pub outer_cos: f32,
    /// Whether this light should request a shadow tile in the `4096x4096` shadow atlas.
    pub casts_shadow: bool,
    /// Requested shadow tile size tier when `casts_shadow == true`.
    pub shadow_tile_size: ShadowTileSize,
    /// Shadow near clip distance in PS2 mm (e.g. `240.0` for James's flashlight, `100.0` for BG spots).
    pub shadow_near_mm: f32,
    /// Effective shadow opacity (`0.0..=1.0`, incorporating SH2:EE per-room opacity).
    pub shadow_opacity: f32,
    /// Whether skeletal meshes should cast shadows into this light's atlas tile.
    pub include_skeletal_shadows: bool,
    /// Optional skeletal mesh index to skip when rendering this light's shadow tile (e.g. `Some(0)`
    /// for James's chest-mounted flashlight so his own torso/arms never clip the near plane).
    pub skip_skeletal_index: Option<usize>,
    /// Whether this spotlight contributes to multi-light volumetric fog god rays.
    pub casts_volumetric: bool,
    /// Volumetric inscattering multiplier (`1.0` default).
    pub volumetric_gain: f32,
    /// Marks James's primary flashlight so `FogComputePipeline` uses the dedicated `512x512`
    /// near-field static shadow map (`near = 50 mm`) while secondary spotlights sample the atlas.
    pub is_primary_flashlight: bool,
    /// Marks character-only lights (`DrawEnvData::point_lights` / `.dds` `DemoLightKind::Point`)
    /// so BG `.map` geometry and volumetric fog skip them while `skinning_helpers.wgsl` evaluates
    /// them directly from the clustered grid (`CLUSTER_LIGHT_FLAG_CHARACTER_ONLY`, `SH2-513`).
    pub character_only: bool,
}

impl Default for ClusteredLightInput {
    fn default() -> Self {
        Self {
            kind: ClusterLightKind::Point,
            position_mm: [0.0; 3],
            direction: [0.0, 0.0, -1.0],
            color: [0.0; 3],
            near_mm: 500.0,
            far_mm: 5000.0,
            inner_cos: 0.90,
            outer_cos: 0.70,
            casts_shadow: false,
            shadow_tile_size: ShadowTileSize::Small512,
            shadow_near_mm: 100.0,
            shadow_opacity: 170.0 / 255.0,
            include_skeletal_shadows: true,
            skip_skeletal_index: None,
            casts_volumetric: false,
            volumetric_gain: 1.0,
            is_primary_flashlight: false,
            character_only: false,
        }
    }
}

/// GPU storage-buffer representation of one light in the Clustered Forward+ pipeline (`80` bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GpuClusterLight {
    /// `xyz` = world-space position in PS2 mm, `w` = `near_mm`.
    pub position_near: [f32; 4],
    /// `xyz` = normalized spotlight direction, `w` = `inner_cos`.
    pub direction_inner: [f32; 4],
    /// `xyz` = linear RGB color (`DrawEnvData` 1.0x units), `w` = `far_mm`.
    pub color_far: [f32; 4],
    /// `x` = `outer_cos`, `y` = PS2 `linear_fa`, `z` = PS2 `linear_fb`, `w` = `volumetric_gain`.
    pub spot_outer_and_falloff: [f32; 4],
    /// `[kind (0=Point, 1=Spot), shadow_slot (0..15 or u32::MAX), casts_volumetric (0/1), flags (bit 0 = primary flashlight, bit 1 = character-only)]`.
    pub meta: [u32; 4],
}

impl Default for GpuClusterLight {
    fn default() -> Self {
        Self {
            position_near: [0.0; 4],
            direction_inner: [0.0, 0.0, -1.0, 0.9],
            color_far: [0.0; 4],
            spot_outer_and_falloff: [0.7, 0.0, 1.0, 1.0],
            meta: [0, SHADOW_SLOT_NONE, 0, 0],
        }
    }
}

/// Uniform block driving `cluster_cull.wgsl` and fragment/fog cluster lookups (`160` bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct ClusterGridUniforms {
    /// Camera world-to-view matrix (`view = inv_proj * view_proj`).
    pub view: [[f32; 4]; 4],
    /// Camera inverse Reverse-Z projection matrix (`clip -> view`).
    pub inv_proj: [[f32; 4]; 4],
    /// `[width_px, height_px, z_near_mm, z_far_mm]`.
    pub screen_and_z: [f32; 4],
    /// `[active_light_count, enabled (0/1), cluster_x (16), cluster_y (9)]`.
    pub counts: [u32; 4],
}

impl Default for ClusterGridUniforms {
    fn default() -> Self {
        Self {
            view: glam::Mat4::IDENTITY.to_cols_array_2d(),
            inv_proj: glam::Mat4::IDENTITY.to_cols_array_2d(),
            screen_and_z: [1280.0, 720.0, 25.0, 50_000.0],
            counts: [0, 0, CLUSTER_GRID_X, CLUSTER_GRID_Y],
        }
    }
}

/// View-space AABB for one 3D frustum cluster (`32` bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable, Default)]
pub struct ClusterAabbGpu {
    pub min_pos: [f32; 4],
    pub max_pos: [f32; 4],
}

/// Per-cluster slice header in the light index buffer (`8` bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable, Default)]
pub struct ClusterGridCellGpu {
    pub offset: u32,
    pub count: u32,
}

/// Output of packing CPU [`ClusteredLightInput`]s into GPU cluster light structs + shadow atlas tiles.
#[derive(Debug, Clone)]
pub struct PackedClusteredFrame {
    /// Active GPU lights (length `<= MAX_CLUSTER_LIGHTS`).
    pub gpu_lights: Vec<GpuClusterLight>,
    /// Uniform block describing all allocated shadow atlas tiles (`1552` bytes).
    pub atlas_uniforms: ShadowAtlasUniforms,
    /// Per-tile depth-pass draw items (`<= MAX_SHADOW_ATLAS_SLOTS`).
    pub atlas_pass_items: Vec<ShadowAtlasPassItem>,
    /// True iff Shadow Atlas Slot 0 was allocated to the primary flashlight (`is_primary_flashlight`).
    pub hero_slot_is_primary: bool,
}

/// Packs active CPU lights into caller-provided scratch buffers (`gpu_lights`, `atlas_pass_items`)
/// and deterministically allocates `4096x4096` shadow atlas tiles for shadow-casting spotlights
/// without per-frame heap allocations (`SH2-11`, `SH2-296`).
///
/// Returns `(atlas_uniforms, hero_slot_is_primary)`. Short-circuits before allocating when
/// `enabled == false`.
#[must_use]
pub fn pack_clustered_lights_and_atlas_into(
    inputs: &[ClusteredLightInput],
    enabled: bool,
    gpu_lights: &mut Vec<GpuClusterLight>,
    atlas_pass_items: &mut Vec<ShadowAtlasPassItem>,
) -> (ShadowAtlasUniforms, bool) {
    gpu_lights.clear();
    atlas_pass_items.clear();
    let mut atlas_uniforms = ShadowAtlasUniforms::default();
    if !enabled {
        return (atlas_uniforms, false);
    }

    let mut allocator = ShadowAtlasAllocator::new(SHADOW_ATLAS_SIZE);
    let mut slot_idx = 0usize;
    let mut hero_slot_is_primary = false;

    for light in inputs {
        if gpu_lights.len() >= MAX_CLUSTER_LIGHTS {
            break;
        }
        let max_rgb = light.color[0].max(light.color[1]).max(light.color[2]);
        if max_rgb <= 1e-4 || light.far_mm <= 1.0 {
            continue;
        }
        let [linear_fa, linear_fb, _, _] = compute_ps2_falloff_params(light.near_mm, light.far_mm);
        let dir = glam::Vec3::from_array(light.direction).normalize_or(glam::Vec3::NEG_Z);

        let mut assigned_slot = SHADOW_SLOT_NONE;
        if light.casts_shadow
            && !light.character_only
            && light.kind == ClusterLightKind::Spot
            && slot_idx < MAX_SHADOW_ATLAS_SLOTS
        {
            if let Some(rect) = allocator.allocate(light.shadow_tile_size) {
                let vp = compute_spot_shadow_view_proj(
                    glam::Vec3::from_array(light.position_mm),
                    dir,
                    light.outer_cos,
                    light.shadow_near_mm,
                    light.far_mm.max(18_000.0),
                );
                atlas_uniforms.slots[slot_idx] = ShadowAtlasSlotGpu {
                    light_view_proj: vp.to_cols_array_2d(),
                    uv_rect: rect.uv_rect(SHADOW_ATLAS_SIZE),
                    params: [light.shadow_opacity.clamp(0.0, 1.0), 0.024, 1.0, 1.0],
                };
                atlas_pass_items.push(ShadowAtlasPassItem {
                    rect,
                    light_view_proj: vp,
                    include_skeletal: light.include_skeletal_shadows,
                    skip_skeletal_index: light.skip_skeletal_index,
                });
                assigned_slot = slot_idx as u32;
                if assigned_slot == 0 && light.is_primary_flashlight {
                    hero_slot_is_primary = true;
                }
                slot_idx += 1;
            }
        }

        let flags = (u32::from(light.is_primary_flashlight)
            * CLUSTER_LIGHT_FLAG_PRIMARY_FLASHLIGHT)
            | (u32::from(light.character_only) * CLUSTER_LIGHT_FLAG_CHARACTER_ONLY);
        gpu_lights.push(GpuClusterLight {
            position_near: [
                light.position_mm[0],
                light.position_mm[1],
                light.position_mm[2],
                light.near_mm,
            ],
            direction_inner: [dir.x, dir.y, dir.z, light.inner_cos],
            color_far: [light.color[0], light.color[1], light.color[2], light.far_mm],
            spot_outer_and_falloff: [light.outer_cos, linear_fa, linear_fb, light.volumetric_gain],
            meta: [
                light.kind as u32,
                assigned_slot,
                u32::from(light.casts_volumetric && !light.character_only),
                flags,
            ],
        });
    }

    atlas_uniforms.meta = [
        slot_idx as u32,
        SHADOW_ATLAS_SIZE,
        1,
        u32::from(hero_slot_is_primary),
    ];
    (atlas_uniforms, hero_slot_is_primary)
}

/// Packs active CPU lights into GPU [`GpuClusterLight`] entries and deterministically allocates
/// `4096x4096` shadow atlas tiles for shadow-casting spotlights.
#[must_use]
pub fn pack_clustered_lights_and_atlas(
    inputs: &[ClusteredLightInput],
    enabled: bool,
) -> PackedClusteredFrame {
    if !enabled {
        return PackedClusteredFrame {
            gpu_lights: Vec::new(),
            atlas_uniforms: ShadowAtlasUniforms::default(),
            atlas_pass_items: Vec::new(),
            hero_slot_is_primary: false,
        };
    }
    let mut gpu_lights = Vec::with_capacity(inputs.len().min(MAX_CLUSTER_LIGHTS));
    let mut atlas_pass_items = Vec::new();
    let (atlas_uniforms, hero_slot_is_primary) =
        pack_clustered_lights_and_atlas_into(inputs, true, &mut gpu_lights, &mut atlas_pass_items);
    PackedClusteredFrame {
        gpu_lights,
        atlas_uniforms,
        atlas_pass_items,
        hero_slot_is_primary,
    }
}

/// Computes the logarithmic depth slice index (`0..CLUSTER_GRID_Z`) matching `cluster_cull.wgsl`.
#[inline]
#[must_use]
pub fn cluster_z_slice(view_z_mm: f32, z_near_mm: f32, z_far_mm: f32) -> u32 {
    let zn = z_near_mm.max(1.0);
    let zf = z_far_mm.max(zn + 1.0);
    let z = view_z_mm.clamp(zn, zf);
    let t = (z / zn).ln() / (zf / zn).ln();
    ((t * (CLUSTER_GRID_Z as f32)).floor() as i32).clamp(0, (CLUSTER_GRID_Z as i32) - 1) as u32
}

/// Computes the near/far view-space Z bounds (positive mm) of logarithmic slice `cz`.
#[inline]
#[must_use]
pub fn cluster_z_bounds(cz: u32, z_near_mm: f32, z_far_mm: f32) -> (f32, f32) {
    let zn = z_near_mm.max(1.0);
    let zf = z_far_mm.max(zn + 1.0);
    let ratio = zf / zn;
    let inv_slices = 1.0 / (CLUSTER_GRID_Z as f32);
    let z0 = zn * ratio.powf((cz as f32) * inv_slices);
    let z1 = zn * ratio.powf(((cz + 1) as f32) * inv_slices);
    (z0, z1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_cluster_structs_match_wgsl_alignment() {
        assert_eq!(std::mem::size_of::<GpuClusterLight>(), 80);
        assert_eq!(std::mem::size_of::<ClusterGridUniforms>(), 160);
        assert_eq!(std::mem::size_of::<ClusterAabbGpu>(), 32);
        assert_eq!(std::mem::size_of::<ClusterGridCellGpu>(), 8);
    }

    #[test]
    fn logarithmic_z_slices_partition_frustum_monotonically() {
        let (zn, zf) = (25.0, 50_000.0);
        assert_eq!(cluster_z_slice(zn, zn, zf), 0);
        assert_eq!(cluster_z_slice(zf, zn, zf), CLUSTER_GRID_Z - 1);
        let mut prev_far = zn;
        for cz in 0..CLUSTER_GRID_Z {
            let (s_near, s_far) = cluster_z_bounds(cz, zn, zf);
            assert!((s_near - prev_far).abs() < 1e-2);
            assert!(s_far > s_near);
            let mid = 0.5 * (s_near + s_far);
            assert_eq!(cluster_z_slice(mid, zn, zf), cz);
            prev_far = s_far;
        }
        assert!((prev_far - zf).abs() < 1e-1);
    }

    #[test]
    fn pack_clustered_lights_disabled_produces_zero_atlas_tiles() {
        let light = ClusteredLightInput {
            kind: ClusterLightKind::Spot,
            color: [1.0, 1.0, 1.0],
            casts_shadow: true,
            shadow_tile_size: ShadowTileSize::Hero2048,
            ..Default::default()
        };
        let packed = pack_clustered_lights_and_atlas(&[light], false);
        assert!(packed.gpu_lights.is_empty());
        assert!(packed.atlas_pass_items.is_empty());
        assert_eq!(packed.atlas_uniforms.meta[2], 0);
    }

    #[test]
    fn pack_clustered_lights_assigns_hero_and_secondary_shadow_slots() {
        let lights = [
            ClusteredLightInput {
                kind: ClusterLightKind::Spot,
                position_mm: [0.0, -1500.0, 0.0],
                direction: [0.0, 0.0, -1.0],
                color: [1.18, 1.12, 0.96],
                near_mm: 1500.0,
                far_mm: 8500.0,
                casts_shadow: true,
                shadow_tile_size: ShadowTileSize::Hero2048,
                casts_volumetric: true,
                is_primary_flashlight: true,
                ..Default::default()
            },
            ClusteredLightInput {
                kind: ClusterLightKind::Spot,
                position_mm: [-20_000.0, -720.0, 20_000.0],
                direction: [0.0, 0.2, -1.0],
                color: [7.0, 7.0, 7.0],
                near_mm: 1500.0,
                far_mm: 5000.0,
                outer_cos: 0.642,
                casts_shadow: true,
                shadow_tile_size: ShadowTileSize::Medium1024,
                casts_volumetric: true,
                ..Default::default()
            },
            ClusteredLightInput {
                kind: ClusterLightKind::Point,
                position_mm: [1000.0, -2000.0, 1000.0],
                color: [1.0, 0.8, 0.6],
                near_mm: 500.0,
                far_mm: 4000.0,
                casts_shadow: false,
                ..Default::default()
            },
        ];
        let packed = pack_clustered_lights_and_atlas(&lights, true);
        assert_eq!(packed.gpu_lights.len(), 3);
        assert_eq!(packed.atlas_pass_items.len(), 2);
        assert_eq!(packed.gpu_lights[0].meta[1], 0);
        assert_eq!(packed.gpu_lights[1].meta[1], 1);
        assert_eq!(packed.gpu_lights[2].meta[1], SHADOW_SLOT_NONE);
        assert_eq!(packed.atlas_uniforms.meta[0], 2);
        assert_eq!(packed.atlas_uniforms.meta[2], 1);
        assert_eq!(packed.atlas_uniforms.meta[3], 1);
        assert!(packed.hero_slot_is_primary);
    }

    #[test]
    fn secondary_spotlight_in_slot_0_never_sets_primary_hero_flag() {
        let secondary_only = [ClusteredLightInput {
            kind: ClusterLightKind::Spot,
            position_mm: [-20_000.0, -720.0, 20_000.0],
            direction: [0.0, 0.2, -1.0],
            color: [7.0, 7.0, 7.0],
            near_mm: 1500.0,
            far_mm: 5000.0,
            outer_cos: 0.642,
            casts_shadow: true,
            shadow_tile_size: ShadowTileSize::Medium1024,
            is_primary_flashlight: false,
            ..Default::default()
        }];
        let packed = pack_clustered_lights_and_atlas(&secondary_only, true);
        assert_eq!(packed.atlas_pass_items.len(), 1);
        assert_eq!(packed.gpu_lights[0].meta[1], 0);
        assert_eq!(packed.atlas_uniforms.meta[0], 1);
        assert_eq!(packed.atlas_uniforms.meta[3], 0);
        assert!(!packed.hero_slot_is_primary);
    }

    #[test]
    fn sh2_296_clustered_light_disabled_short_circuit_and_scratch_reuse() {
        let light = ClusteredLightInput {
            kind: ClusterLightKind::Spot,
            position_mm: [0.0, -1500.0, 0.0],
            direction: [0.0, 0.0, -1.0],
            color: [1.0, 1.0, 1.0],
            casts_shadow: true,
            shadow_tile_size: ShadowTileSize::Hero2048,
            is_primary_flashlight: true,
            ..Default::default()
        };

        // Disabled wrapper must short-circuit BEFORE `Vec::with_capacity`.
        let disabled = pack_clustered_lights_and_atlas(&[light], false);
        assert_eq!(disabled.gpu_lights.capacity(), 0);
        assert_eq!(disabled.atlas_pass_items.capacity(), 0);
        assert_eq!(disabled.atlas_uniforms.meta[2], 0);

        // Scratch reuse path must preserve backing allocations across repeated frames.
        let mut gpu_lights = Vec::new();
        let mut atlas_items = Vec::new();
        let (u_off, hero_off) = pack_clustered_lights_and_atlas_into(
            &[light],
            false,
            &mut gpu_lights,
            &mut atlas_items,
        );
        assert_eq!(gpu_lights.capacity(), 0);
        assert_eq!(atlas_items.capacity(), 0);
        assert_eq!(u_off.meta[2], 0);
        assert!(!hero_off);

        let (u_on1, hero_on1) =
            pack_clustered_lights_and_atlas_into(&[light], true, &mut gpu_lights, &mut atlas_items);
        assert_eq!(gpu_lights.len(), 1);
        assert_eq!(atlas_items.len(), 1);
        assert_eq!(u_on1.meta[2], 1);
        assert!(hero_on1);
        let lights_ptr = gpu_lights.as_ptr();
        let atlas_ptr = atlas_items.as_ptr();

        let _ =
            pack_clustered_lights_and_atlas_into(&[light], true, &mut gpu_lights, &mut atlas_items);
        assert_eq!(gpu_lights.as_ptr(), lights_ptr);
        assert_eq!(atlas_items.as_ptr(), atlas_ptr);
    }
}

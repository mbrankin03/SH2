//! Clustered Forward+ compute pipelines (`cs_build_aabbs`, `cs_cull_lights`) and shared WGSL
//! fragment / volumetric fog cluster lookup helpers (`SH2-11`).

pub mod types;
pub use types::*;

/// Compute pipelines for building 3D Reverse-Z frustum cluster AABBs and culling lights per cluster.
pub struct ClusteredLightPipeline {
    /// Builds view-space AABBs for the `16 x 9 x 24` frustum clusters (`cs_build_aabbs`).
    pub aabb_pipeline: wgpu::ComputePipeline,
    /// Culls active lights against cluster AABBs up to `arrayLength(&cluster_lights)` (`MAX_CLUSTER_LIGHTS`, `cs_cull_lights`).
    pub cull_pipeline: wgpu::ComputePipeline,
    /// Shared group 0 bind group layout for both compute entry points.
    pub bind_group_layout: wgpu::BindGroupLayout,
}

impl ClusteredLightPipeline {
    /// Embedded WGSL source for `cs_build_aabbs` and `cs_cull_lights`.
    pub const WGSL_SHADER: &'static str = include_str!("cluster_cull.wgsl");

    /// Compiles both Clustered Forward+ compute pipelines.
    #[must_use]
    pub fn new(device: &wgpu::Device, cache: Option<&wgpu::PipelineCache>) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Clustered Forward+ Compute Shader (SH2-11)"),
            source: wgpu::ShaderSource::Wgsl(Self::WGSL_SHADER.into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Clustered Forward+ Compute Bind Group Layout"),
            entries: &[
                // binding 0: ClusterGridUniforms
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // binding 1: cluster_lights (read-only storage)
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // binding 2: cluster_aabbs (read_write storage)
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // binding 3: cluster_grid (read_write storage)
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // binding 4: cluster_light_indices (read_write storage)
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Clustered Forward+ Compute Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let aabb_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Clustered Forward+ AABB Build Pipeline"),
            layout: Some(&layout),
            module: &shader,
            entry_point: Some("cs_build_aabbs"),
            compilation_options: Default::default(),
            cache,
        });

        let cull_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Clustered Forward+ Light Cull Pipeline"),
            layout: Some(&layout),
            module: &shader,
            entry_point: Some("cs_cull_lights"),
            compilation_options: Default::default(),
            cache,
        });

        Self {
            aabb_pipeline,
            cull_pipeline,
            bind_group_layout,
        }
    }

    /// Encodes the AABB build (when `rebuild_aabbs == true`) and per-cluster light culling pass.
    pub fn encode_cull_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        bind_group: &wgpu::BindGroup,
        rebuild_aabbs: bool,
    ) {
        let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Clustered Forward+ Light Grid Compute Pass (SH2-11)"),
            timestamp_writes: None,
        });
        cpass.set_bind_group(0, bind_group, &[]);
        if rebuild_aabbs {
            cpass.set_pipeline(&self.aabb_pipeline);
            cpass.dispatch_workgroups(
                CLUSTER_GRID_X.div_ceil(8),
                CLUSTER_GRID_Y.div_ceil(8),
                CLUSTER_GRID_Z,
            );
        }
        cpass.set_pipeline(&self.cull_pipeline);
        cpass.dispatch_workgroups(CLUSTER_TOTAL_COUNT.div_ceil(64), 1, 1);
    }
}

/// Reusable WGSL Clustered Forward+ structs and fragment evaluation helpers (`SH2-11`).
///
/// Expects group 0 bindings:
/// - `@binding(7) var<uniform> cluster_u: ClusterGridUniforms;`
/// - `@binding(8) var<storage, read> cluster_lights: array<GpuClusterLight>;`
/// - `@binding(9) var<storage, read> cluster_grid: array<ClusterGridCellGpu>;`
/// - `@binding(10) var<uniform> shadow_atlas_u: ShadowAtlasUniforms;`
/// - `@binding(11) var shadow_atlas_tex: texture_depth_2d;`
/// - `@binding(12) var<storage, read> cluster_light_indices: array<u32>;`
pub const WGSL_CLUSTERED_LIGHT_FUNCTIONS: &str = r#"
struct ClusterGridUniforms {
    view: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    screen_and_z: vec4<f32>,
    counts: vec4<u32>,
};

struct GpuClusterLight {
    position_near: vec4<f32>,
    direction_inner: vec4<f32>,
    color_far: vec4<f32>,
    spot_outer_and_falloff: vec4<f32>,
    info: vec4<u32>,
};

struct ClusterGridCellGpu {
    offset: u32,
    count: u32,
};

fn cluster_index_from_screen_z(pixel_xy: vec2<f32>, view_z: f32) -> u32 {
    let w = max(cluster_u.screen_and_z.x, 1.0);
    let h = max(cluster_u.screen_and_z.y, 1.0);
    let cx = clamp(u32(floor((pixel_xy.x / w) * 16.0)), 0u, 15u);
    let cy = clamp(u32(floor((pixel_xy.y / h) * 9.0)), 0u, 8u);
    let zn = max(cluster_u.screen_and_z.z, 1.0);
    let zf = max(cluster_u.screen_and_z.w, zn + 1.0);
    let z_clamped = clamp(view_z, zn, zf);
    let z_t = log(z_clamped / zn) / max(log(zf / zn), 1e-4);
    let cz = clamp(u32(floor(z_t * 24.0)), 0u, 23u);
    return cx + cy * 16u + cz * 144u;
}

struct ClusteredLightResult {
    diffuse: vec3<f32>,
    specular: vec3<f32>,
};

// Evaluates all non-primary clustered point/spot lights affecting `world_pos` with exact PS2
// linear distance falloff (`sh2gfw_setsp1para2LGT_blk` 0x0017ddd0), shadow atlas PCSS, and
// optional Blinn-Phong specular (`NativeEnhanced` 4K PBR only when `compute_spec == true`, `SH2-442`).
fn evaluate_clustered_extra_lights_with_spec(
    pixel_xy: vec2<f32>,
    view_z: f32,
    world_pos: vec3<f32>,
    norm: vec3<f32>,
    geom_norm: vec3<f32>,
    has_normal: bool,
    view_dir: vec3<f32>,
    shininess: f32,
    compute_spec: bool,
    include_character_only: bool,
) -> ClusteredLightResult {
    if (cluster_u.counts.y == 0u || cluster_u.counts.x == 0u) {
        return ClusteredLightResult(vec3<f32>(0.0), vec3<f32>(0.0));
    }
    let c_idx = cluster_index_from_screen_z(pixel_xy, view_z);
    let cell = cluster_grid[c_idx];
    let count = min(cell.count, 32u);
    var accum_diff = vec3<f32>(0.0);
    var accum_spec = vec3<f32>(0.0);

    for (var i = 0u; i < count; i = i + 1u) {
        let li = cluster_light_indices[cell.offset + i];
        let l = cluster_lights[li];
        // Skip primary flashlight (already evaluated in the primary spotlight path so lighting is never doubled).
        if ((l.info.w & 1u) != 0u) {
            continue;
        }
        // Skip character-only lights (`DrawEnvData::point_lights` / `.dds` `DemoLightKind::Point`)
        // on `.map` BG geometry (`SLUS_202.28` `sh2gfw_LightSet_ForBG` `0x0017daf0`,
        // `sh2pc.exe` `FUN_0047b3c0` `0x0047b3c0`, `SH2-513`).
        if (!include_character_only && (l.info.w & 2u) != 0u) {
            continue;
        }
        let to_frag = world_pos - l.position_near.xyz;
        let dist = length(to_frag);
        if (dist <= 1e-4 || dist >= l.color_far.w) {
            continue;
        }
        let l_dir = to_frag / dist;
        var cone = 1.0;
        if (l.info.x == 1u) {
            let spot_dir = normalize(l.direction_inner.xyz);
            let cos_theta = dot(l_dir, spot_dir);
            let inner_cos = l.direction_inner.w;
            let outer_cos = l.spot_outer_and_falloff.x;
            cone = clamp((cos_theta - outer_cos) / max(inner_cos - outer_cos, 0.0001), 0.0, 1.0);
            if (cone <= 0.0) {
                continue;
            }
        }
        let atten = clamp(l.spot_outer_and_falloff.y * dist + l.spot_outer_and_falloff.z, 0.0, 1.0);
        if (atten <= 0.0) {
            continue;
        }
        let ndotl = select(1.0, max(dot(norm, -l_dir), 0.0), has_normal);
        if (ndotl <= 0.0) {
            continue;
        }
        var vis = 1.0;
        if (l.info.y < 16u) {
            vis = evaluate_atlas_pcss_visibility(l.info.y, world_pos, geom_norm, -l_dir);
        }
        let light_term = l.color_far.xyz * (cone * atten * vis);
        accum_diff = accum_diff + light_term * ndotl;
        if (compute_spec && has_normal) {
            let h_vec = -l_dir + view_dir;
            let h_len = length(h_vec);
            let half_dir = select(view_dir, h_vec / h_len, h_len > 1e-4);
            let spec_val = pow(max(dot(norm, half_dir), 0.0), shininess);
            // Clamp per-light incident PBR specular luminance to [0, 1] and damp by `ndotl`,
            // matching `skinning.wgsl` primary/parallel/point PBR lights (`SH2-446`).
            let spec_col = clamp(l.color_far.xyz, vec3<f32>(0.0), vec3<f32>(1.0));
            accum_spec = accum_spec + spec_col * (cone * atten * vis * ndotl * spec_val);
        }
    }
    return ClusteredLightResult(accum_diff, accum_spec);
}

fn evaluate_clustered_extra_lights(
    pixel_xy: vec2<f32>,
    view_z: f32,
    world_pos: vec3<f32>,
    norm: vec3<f32>,
    geom_norm: vec3<f32>,
    has_normal: bool,
) -> vec3<f32> {
    return evaluate_clustered_extra_lights_with_spec(
        pixel_xy,
        view_z,
        world_pos,
        norm,
        geom_norm,
        has_normal,
        vec3<f32>(0.0, 0.0, 1.0),
        16.0,
        false,
        false,
    ).diffuse;
}
"#;

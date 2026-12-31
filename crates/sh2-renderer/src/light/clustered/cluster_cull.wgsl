// Clustered Forward+ 3D Frustum AABB Builder & Light Culling Compute Shaders (`SH2-11`).
//
// Right-handed Reverse-Z `[0, 1]` projection (`z_ndc = 1.0` at `z_near`, `z_ndc = 0.0` at `z_far`,
// `view_pos.z < 0` in front of camera). Grid dimensions: 16 x 9 x 24 = 3,456 clusters, fixed stride
// of 32 light indices per cluster (zero atomic contention, deterministic light ordering).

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

struct ClusterAabbGpu {
    min_pos: vec4<f32>,
    max_pos: vec4<f32>,
};

struct ClusterGridCellGpu {
    offset: u32,
    count: u32,
};

// Clustered Forward+ 3D frustum grid dimensions (`native-upgrade`, `SH2-11`, mirrors
// `light/clustered/types.rs` `CLUSTER_GRID_X`/`Y`/`Z`, `CLUSTER_TOTAL_COUNT`,
// `MAX_LIGHTS_PER_CLUSTER`; no PS2/PC binary counterpart): 16 x 9 x 24 = 3,456 clusters,
// fixed stride of 32 light indices per cluster.
const CLUSTER_X: u32 = 16u;
const CLUSTER_Y: u32 = 9u;
const CLUSTER_Z: u32 = 24u;
const CLUSTER_TOTAL: u32 = 3456u;
const MAX_LIGHTS_PER_CLUSTER: u32 = 32u;

@group(0) @binding(0) var<uniform> cluster_u: ClusterGridUniforms;
@group(0) @binding(1) var<storage, read> cluster_lights: array<GpuClusterLight>;
@group(0) @binding(2) var<storage, read_write> cluster_aabbs: array<ClusterAabbGpu>;
@group(0) @binding(3) var<storage, read_write> cluster_grid: array<ClusterGridCellGpu>;
@group(0) @binding(4) var<storage, read_write> cluster_light_indices: array<u32>;

// Unprojects a normalized screen UV `[0, 1]^2` onto the Reverse-Z near plane (`z_ndc = 1.0`) in view space.
fn screen_uv_to_view_near(uv: vec2<f32>) -> vec3<f32> {
    let clip = vec4<f32>(uv.x * 2.0 - 1.0, (1.0 - uv.y) * 2.0 - 1.0, 1.0, 1.0);
    let view_h = cluster_u.inv_proj * clip;
    return view_h.xyz / select(1e-6, view_h.w, abs(view_h.w) > 1e-6);
}

// Intersects a view-space ray from the camera origin through `ray_point` with plane `z = -plane_z`.
fn ray_intersect_z_plane(ray_point: vec3<f32>, plane_z: f32) -> vec3<f32> {
    let denom = select(-1e-6, ray_point.z, abs(ray_point.z) > 1e-6);
    let t = -plane_z / denom;
    return ray_point * t;
}

@compute @workgroup_size(8, 8, 1)
fn cs_build_aabbs(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= CLUSTER_X || gid.y >= CLUSTER_Y || gid.z >= CLUSTER_Z) {
        return;
    }
    let idx = gid.x + gid.y * CLUSTER_X + gid.z * (CLUSTER_X * CLUSTER_Y);
    let z_near = max(cluster_u.screen_and_z.z, 1.0);
    let z_far = max(cluster_u.screen_and_z.w, z_near + 1.0);
    let ratio = z_far / z_near;
    let slice_near = z_near * pow(ratio, f32(gid.z) / f32(CLUSTER_Z));
    let slice_far = z_near * pow(ratio, f32(gid.z + 1u) / f32(CLUSTER_Z));

    let uv_min = vec2<f32>(f32(gid.x) / f32(CLUSTER_X), f32(gid.y) / f32(CLUSTER_Y));
    let uv_max = vec2<f32>(f32(gid.x + 1u) / f32(CLUSTER_X), f32(gid.y + 1u) / f32(CLUSTER_Y));

    let r00 = screen_uv_to_view_near(vec2<f32>(uv_min.x, uv_min.y));
    let r10 = screen_uv_to_view_near(vec2<f32>(uv_max.x, uv_min.y));
    let r01 = screen_uv_to_view_near(vec2<f32>(uv_min.x, uv_max.y));
    let r11 = screen_uv_to_view_near(vec2<f32>(uv_max.x, uv_max.y));

    let p0 = ray_intersect_z_plane(r00, slice_near);
    let p1 = ray_intersect_z_plane(r10, slice_near);
    let p2 = ray_intersect_z_plane(r01, slice_near);
    let p3 = ray_intersect_z_plane(r11, slice_near);
    let p4 = ray_intersect_z_plane(r00, slice_far);
    let p5 = ray_intersect_z_plane(r10, slice_far);
    let p6 = ray_intersect_z_plane(r01, slice_far);
    let p7 = ray_intersect_z_plane(r11, slice_far);

    let min_v = min(min(min(p0, p1), min(p2, p3)), min(min(p4, p5), min(p6, p7)));
    let max_v = max(max(max(p0, p1), max(p2, p3)), max(max(p4, p5), max(p6, p7)));
    cluster_aabbs[idx].min_pos = vec4<f32>(min_v, 0.0);
    cluster_aabbs[idx].max_pos = vec4<f32>(max_v, 0.0);
}

fn sq_dist_point_aabb(point: vec3<f32>, aabb_min: vec3<f32>, aabb_max: vec3<f32>) -> f32 {
    let clamped = clamp(point, aabb_min, aabb_max);
    let delta = point - clamped;
    return dot(delta, delta);
}

@compute @workgroup_size(64, 1, 1)
fn cs_cull_lights(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if (idx >= CLUSTER_TOTAL) {
        return;
    }
    let base_offset = idx * MAX_LIGHTS_PER_CLUSTER;
    if (cluster_u.counts.y == 0u || cluster_u.counts.x == 0u) {
        cluster_grid[idx] = ClusterGridCellGpu(base_offset, 0u);
        return;
    }

    let aabb_min = cluster_aabbs[idx].min_pos.xyz;
    let aabb_max = cluster_aabbs[idx].max_pos.xyz;
    let light_count = min(cluster_u.counts.x, arrayLength(&cluster_lights));
    var visible_count = 0u;

    for (var li = 0u; li < light_count; li = li + 1u) {
        let l = cluster_lights[li];
        let radius = l.color_far.w;
        if (radius <= 1.0) {
            continue;
        }
        let view_pos = (cluster_u.view * vec4<f32>(l.position_near.xyz, 1.0)).xyz;
        let sq_dist = sq_dist_point_aabb(view_pos, aabb_min, aabb_max);
        if (sq_dist <= radius * radius) {
            if (visible_count < MAX_LIGHTS_PER_CLUSTER) {
                cluster_light_indices[base_offset + visible_count] = li;
                visible_count = visible_count + 1u;
                if (visible_count == MAX_LIGHTS_PER_CLUSTER) {
                    break;
                }
            }
        }
    }

    cluster_grid[idx] = ClusterGridCellGpu(base_offset, visible_count);
}

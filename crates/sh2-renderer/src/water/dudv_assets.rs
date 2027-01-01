//! Clean-room procedural 128×128 DuDv distortion & Caustics utility textures (`SH2-104`, `SH2-256`).
//!
//! Vanilla retail `sh2pc` `data/` only ships flat/animated surface textures (`water00..40.tbn2`)
//! used by strict 1:1 Vanilla PS2 water (`WaterQualityMode::ClassicPs2`). For the opt-in
//! SH2:EE-inspired and Native Enhanced water shaders (`WaterQualityMode::EnhancedEdition` /
//! `NativeEnhanced`), this module generates seamless periodic 128×128 DuDv and Voronoi ridge
//! caustics textures procedurally in Rust so zero third-party binary assets are embedded in
//! the repository.

use std::f32::consts::TAU;

/// Width and height (in texels) of the procedural DuDv and caustics utility textures.
pub const WATER_UTILITY_TEX_SIZE: u32 = 128;

/// Generates a seamless, tileable 128×128 RGBA8 DuDv distortion map (`R = du`, `G = dv`,
/// centered at `128`) from the analytical gradient of a multi-octave periodic wave field.
#[must_use]
pub fn generate_procedural_dudv_128_rgba8() -> (u32, u32, Vec<u8>) {
    const N: usize = WATER_UTILITY_TEX_SIZE as usize;
    // Periodic integer wave-vector harmonics `(kx, ky, amplitude, phase)`.
    const HARMONICS: [(f32, f32, f32, f32); 8] = [
        (2.0, 1.0, 0.34, 0.3),
        (-1.0, 3.0, 0.28, 1.7),
        (3.0, -2.0, 0.22, 2.9),
        (-4.0, -1.0, 0.16, 4.1),
        (2.0, 5.0, 0.12, 0.8),
        (-5.0, 3.0, 0.10, 5.2),
        (6.0, -4.0, 0.08, 2.1),
        (-3.0, -6.0, 0.06, 3.6),
    ];

    let mut raw = Vec::with_capacity(N * N);
    let mut max_grad = 1e-6_f32;

    for y in 0..N {
        let v = (y as f32 / N as f32) * TAU;
        for x in 0..N {
            let u = (x as f32 / N as f32) * TAU;
            let mut du = 0.0_f32;
            let mut dv = 0.0_f32;
            for &(kx, ky, amp, phase) in &HARMONICS {
                let c = (kx * u + ky * v + phase).cos() * amp;
                du += kx * c;
                dv += ky * c;
            }
            max_grad = max_grad.max(du.abs()).max(dv.abs());
            raw.push((du, dv));
        }
    }

    let mut rgba = Vec::with_capacity(N * N * 4);
    for (du, dv) in raw {
        let r = ((du / max_grad) * 0.5 + 0.5).clamp(0.0, 1.0);
        let g = ((dv / max_grad) * 0.5 + 0.5).clamp(0.0, 1.0);
        rgba.push((r * 255.0).round() as u8);
        rgba.push((g * 255.0).round() as u8);
        rgba.push(255);
        rgba.push(255);
    }

    (WATER_UTILITY_TEX_SIZE, WATER_UTILITY_TEX_SIZE, rgba)
}

/// Generates a seamless, tileable 128×128 RGBA8 water caustics texture using periodic 2D
/// Worley/Voronoi cellular ridges (`1.0 - smoothstep(edge)`).
#[must_use]
pub fn generate_procedural_caustics_128_rgba8() -> (u32, u32, Vec<u8>) {
    const N: usize = WATER_UTILITY_TEX_SIZE as usize;
    const CELLS: usize = 8;

    // Deterministic jittered feature points on an 8×8 toroidal grid.
    let mut pts = [(0.0_f32, 0.0_f32); CELLS * CELLS];
    for cy in 0..CELLS {
        for cx in 0..CELLS {
            let seed = ((cy * CELLS + cx) as u32)
                .wrapping_mul(0x9E37_79B9)
                .wrapping_add(0x27D4_EB2D);
            let h1 = hash_u32(seed);
            let h2 = hash_u32(seed ^ 0x85EB_CA6B);
            let jx = (h1 as f32 / u32::MAX as f32) * 0.8 + 0.1;
            let jy = (h2 as f32 / u32::MAX as f32) * 0.8 + 0.1;
            pts[cy * CELLS + cx] = (cx as f32 + jx, cy as f32 + jy);
        }
    }

    let mut rgba = Vec::with_capacity(N * N * 4);
    for y in 0..N {
        let py = (y as f32 / N as f32) * CELLS as f32;
        let base_cy = py.floor() as isize;
        for x in 0..N {
            let px = (x as f32 / N as f32) * CELLS as f32;
            let base_cx = px.floor() as isize;

            let mut d1 = f32::MAX;
            let mut d2 = f32::MAX;

            for oy in -1..=1 {
                for ox in -1..=1 {
                    let nx = (base_cx + ox).rem_euclid(CELLS as isize) as usize;
                    let ny = (base_cy + oy).rem_euclid(CELLS as isize) as usize;
                    let (fx, fy) = pts[ny * CELLS + nx];

                    // Shortest toroidal delta in cell-grid space.
                    let mut dx = fx - px;
                    let mut dy = fy - py;
                    let half = CELLS as f32 * 0.5;
                    if dx > half {
                        dx -= CELLS as f32;
                    } else if dx < -half {
                        dx += CELLS as f32;
                    }
                    if dy > half {
                        dy -= CELLS as f32;
                    } else if dy < -half {
                        dy += CELLS as f32;
                    }

                    let dist = (dx * dx + dy * dy).sqrt();
                    if dist < d1 {
                        d2 = d1;
                        d1 = dist;
                    } else if dist < d2 {
                        d2 = dist;
                    }
                }
            }

            // Fine, subtle caustic filaments along Voronoi cell boundaries (`d2 - d1 -> 0`).
            let edge = (d2 - d1).clamp(0.0, 1.0);
            let ridge = (1.0 - (edge / 0.14).clamp(0.0, 1.0)).powf(3.2);
            let lum = ((ridge * 0.85).clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba.push(lum);
            rgba.push(lum);
            rgba.push(lum);
            rgba.push(255);
        }
    }

    (WATER_UTILITY_TEX_SIZE, WATER_UTILITY_TEX_SIZE, rgba)
}

#[inline]
const fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^ (x >> 16)
}

/// Utility GPU textures and samplers shared across all SH2:EE-inspired / Native water pipelines.
pub struct WaterUtilityTextures {
    /// 128×128 DuDv distortion map (`WATER_TEXTURE_SLOT_DUDV`, `AddressMode::Repeat`).
    pub dudv_texture: wgpu::Texture,
    /// Texture view for [`Self::dudv_texture`].
    pub dudv_view: wgpu::TextureView,
    /// 128×128 scrolling caustics map (`WATER_TEXTURE_SLOT_CAUSTICS`, `AddressMode::Repeat`).
    pub caustics_texture: wgpu::Texture,
    /// Texture view for [`Self::caustics_texture`].
    pub caustics_view: wgpu::TextureView,
    /// Linear wrapping sampler for DuDv, caustics, and tiled base water textures (`D3DTADDRESS_WRAP`).
    pub wrap_linear_sampler: wgpu::Sampler,
    /// Linear clamped sampler for screen refraction and planar reflection textures (`D3DTADDRESS_CLAMP`).
    pub clamp_linear_sampler: wgpu::Sampler,
}

impl WaterUtilityTextures {
    /// Generates clean-room procedural 128×128 DuDv and Caustics textures and uploads them to the GPU.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let (dudv_w, dudv_h, dudv_rgba) = generate_procedural_dudv_128_rgba8();
        let (caustics_w, caustics_h, caustics_rgba) = generate_procedural_caustics_128_rgba8();

        let (dudv_texture, dudv_view) = upload_rgba8_texture(
            device,
            queue,
            "Procedural Water DuDv 128x128 Texture",
            dudv_w,
            dudv_h,
            &dudv_rgba,
        );
        let (caustics_texture, caustics_view) = upload_rgba8_texture(
            device,
            queue,
            "Procedural Water Caustics 128x128 Texture",
            caustics_w,
            caustics_h,
            &caustics_rgba,
        );

        let wrap_linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Water Wrap Linear Sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            ..Default::default()
        });

        let clamp_linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Water Clamp Linear Sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        Self {
            dudv_texture,
            dudv_view,
            caustics_texture,
            caustics_view,
            wrap_linear_sampler,
            clamp_linear_sampler,
        }
    }
}

fn upload_rgba8_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> (wgpu::Texture, wgpu::TextureView) {
    let size = wgpu::Extent3d {
        width: width.max(1),
        height: height.max(1),
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * size.width),
            rows_per_image: Some(size.height),
        },
        size,
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

//! Embedded SH2:EE 128×128 DuDv distortion & Caustics utility textures (`SH2-104`).
//!
//! Extracted byte-for-byte from:
//! - `Silent-Hill-2-Enhancements/Patches/WaterEnhancement_dudv.h` (`DuDv_128x128_data`, 39,174 bytes)
//! - `Silent-Hill-2-Enhancements/Patches/WaterEnhancement_caustics.h` (`Caustics_128x128_data`, 19,295 bytes)

/// Exact SH2:EE `dudv128.png` bytes (`WaterEnhancement_dudv.h`, 39,174 bytes).
pub const DUDV_128_PNG: &[u8] = include_bytes!("../../assets/water_dudv_128.png");

/// Exact SH2:EE `caustics128.png` bytes (`WaterEnhancement_caustics.h`, 19,295 bytes).
pub const CAUSTICS_128_PNG: &[u8] = include_bytes!("../../assets/water_caustics_128.png");

/// Utility GPU textures and samplers shared across all SH2:EE / Native water pipelines.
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
    /// Decodes the embedded SH2:EE 128×128 DuDv and Caustics PNGs and uploads them to the GPU.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let (dudv_w, dudv_h, dudv_rgba) = decode_embedded_png_rgba8(DUDV_128_PNG);
        let (caustics_w, caustics_h, caustics_rgba) = decode_embedded_png_rgba8(CAUSTICS_128_PNG);

        let (dudv_texture, dudv_view) = upload_rgba8_texture(
            device,
            queue,
            "SH2:EE Water DuDv 128x128 Texture",
            dudv_w,
            dudv_h,
            &dudv_rgba,
        );
        let (caustics_texture, caustics_view) = upload_rgba8_texture(
            device,
            queue,
            "SH2:EE Water Caustics 128x128 Texture",
            caustics_w,
            caustics_h,
            &caustics_rgba,
        );

        let wrap_linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Water Wrap Linear Sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            ..Default::default()
        });

        let clamp_linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Water Clamp Linear Sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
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

/// Decodes an embedded PNG into `(width, height, rgba8)` with a neutral fallback if decoding fails.
pub fn decode_embedded_png_rgba8(png_bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    match image::load_from_memory_with_format(png_bytes, image::ImageFormat::Png) {
        Ok(img) => {
            let rgba = img.to_rgba8();
            (rgba.width(), rgba.height(), rgba.into_raw())
        }
        Err(_) => (1, 1, vec![128, 128, 255, 255]),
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
    });
    queue.write_texture(
        wgpu::ImageCopyTexture {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::ImageDataLayout {
            offset: 0,
            bytes_per_row: Some(4 * size.width),
            rows_per_image: Some(size.height),
        },
        size,
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

//! Shared headless 4K `wgpu` harness for `SH2-543` CPU-vs-GPU side-by-side visual proof tests.

use std::path::PathBuf;

use sh2_assets::formats::TextureLoader;
use sh2_assets::AssetPathResolver;
use sh2_renderer::ui_2d::{Ui2dRawQuad, Ui2dRawTri};
use sh2_renderer::{SurfaceBlitter, Ui2dDrawBatch, Ui2dRenderer};

pub fn load_retail_tex(path: &str, prefer_sh2ee: bool) -> Option<(usize, usize, Vec<u8>)> {
    let resolver = AssetPathResolver::resolve();
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    loader
        .load_texture_for_quality(path, prefer_sh2ee, false)
        .ok()
        .map(|t| (t.width, t.height, t.rgba))
}

pub const PROOF_W: u32 = 3840;
pub const PROOF_H: u32 = 2160;
pub const TARGET_FMT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

pub struct HeadlessUiGpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub blitter: SurfaceBlitter,
    pub ui_2d: Ui2dRenderer,
    pub target_tex: wgpu::Texture,
    pub target_view: wgpu::TextureView,
}

impl HeadlessUiGpu {
    pub fn new(w: u32, h: u32) -> Option<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .ok()?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("SH2-543 Proof Device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
            default_queue: wgpu::QueueDescriptor::default(),
        }))
        .ok()?;
        let blitter = SurfaceBlitter::new(&device, TARGET_FMT);
        let ui_2d = Ui2dRenderer::new(&device, &queue, TARGET_FMT, None);
        let target_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("SH2-543 4K Proof Target"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TARGET_FMT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let target_view = target_tex.create_view(&wgpu::TextureViewDescriptor::default());
        Some(Self {
            device,
            queue,
            blitter,
            ui_2d,
            target_tex,
            target_view,
        })
    }

    pub fn upload_overlay_bind_group(
        &self,
        w: u32,
        h: u32,
        rgba: &[u8],
    ) -> (wgpu::Texture, wgpu::BindGroup) {
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("SH2-543 Overlay Tex"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        let bg = self.blitter.create_bind_group(&self.device, &view);
        (tex, bg)
    }

    pub fn readback(&self, w: u32, h: u32) -> Vec<u8> {
        let unpadded = w * 4;
        let padded = unpadded.div_ceil(256) * 256;
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("SH2-543 Staging"),
            size: u64::from(padded * h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("SH2-543 Readback"),
            });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.target_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout {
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
        self.queue.submit(Some(enc.finish()));
        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        rx.recv().unwrap().unwrap();
        let mapped = slice.get_mapped_range().expect("mapped range");
        let mut out = vec![0u8; (unpadded * h) as usize];
        for row in 0..h as usize {
            let src = row * padded as usize;
            let dst = row * unpadded as usize;
            out[dst..dst + unpadded as usize]
                .copy_from_slice(&mapped[src..src + unpadded as usize]);
        }
        drop(mapped);
        staging.unmap();
        out
    }

    pub fn draw_solid_quads(
        &mut self,
        enc: &mut wgpu::CommandEncoder,
        load_op: wgpu::LoadOp<wgpu::Color>,
        vp: (f32, f32, f32, f32),
        logical: (f32, f32),
        quads: &[Ui2dRawQuad],
        tris: &[Ui2dRawTri],
    ) {
        let batch = [Ui2dDrawBatch {
            texture: None,
            quads,
            tris,
        }];
        self.ui_2d.draw_batches(
            &self.device,
            &self.queue,
            enc,
            &self.target_view,
            load_op,
            vp,
            logical,
            &batch,
        );
    }
}

pub fn proof_out_dir() -> Option<PathBuf> {
    std::env::var_os("SH2_543_PROOF_DIR").map(PathBuf::from)
}

/// Computes Mean Absolute Error (MAE, in `0..=255` RGB units) between two same-size RGBA8 images.
pub fn mean_abs_rgb_diff(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    let mut sum: u64 = 0;
    let pixels = a.len() / 4;
    for i in 0..pixels {
        let o = i * 4;
        sum += a[o].abs_diff(b[o]) as u64
            + a[o + 1].abs_diff(b[o + 1]) as u64
            + a[o + 2].abs_diff(b[o + 2]) as u64;
    }
    sum as f64 / (pixels as f64 * 3.0)
}

/// Saves a side-by-side comparison PNG (`left = CPU 4K`, `right = GPU 4K`) downscaled 2x each
/// into a crisp `3840x1080` comparison sheet with a 4px divider line when `SH2_543_PROOF_DIR` is set.
pub fn save_side_by_side_if_requested(
    name: &str,
    w: u32,
    h: u32,
    cpu_rgba: &[u8],
    gpu_rgba: &[u8],
) {
    let Some(dir) = proof_out_dir() else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let half_w = w / 2;
    let half_h = h / 2;
    let out_w = half_w * 2;
    let out_h = half_h;
    let mut buf = vec![0u8; (out_w * out_h * 4) as usize];
    for y in 0..half_h {
        let sy = (y * 2) as usize;
        for x in 0..half_w {
            let sx = (x * 2) as usize;
            let si = (sy * w as usize + sx) * 4;
            let di_l = (y as usize * out_w as usize + x as usize) * 4;
            let di_r = (y as usize * out_w as usize + (x + half_w) as usize) * 4;
            buf[di_l..di_l + 4].copy_from_slice(&cpu_rgba[si..si + 4]);
            buf[di_l + 3] = 255;
            buf[di_r..di_r + 4].copy_from_slice(&gpu_rgba[si..si + 4]);
            buf[di_r + 3] = 255;
        }
        // 4px cyan divider at center
        for dx in 0..4 {
            let cx = (half_w.saturating_sub(2) + dx).min(out_w - 1) as usize;
            let di = (y as usize * out_w as usize + cx) * 4;
            buf[di..di + 4].copy_from_slice(&[0, 220, 255, 255]);
        }
    }
    let img = image::RgbaImage::from_raw(out_w, out_h, buf).expect("valid side-by-side buffer");
    img.save(dir.join(name)).expect("write side-by-side png");
}

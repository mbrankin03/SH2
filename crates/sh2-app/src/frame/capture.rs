//! Shared GPU swapchain framebuffer readback and save-thumbnail downscaling
//! (`SH2-43` bug reports, `SH2-89` Photo Mode screenshots, `SH2-288` save slot thumbnails).

/// Target width for downscaled `CampaignSaveSnapshot::thumbnail_rgba` previews (`16:9` aspect).
pub(crate) const SAVE_THUMBNAIL_WIDTH: u16 = 160;

/// Target height for downscaled `CampaignSaveSnapshot::thumbnail_rgba` previews (`16:9` aspect).
pub(crate) const SAVE_THUMBNAIL_HEIGHT: u16 = 90;

/// Raw RGBA8 screenshot captured from the swapchain prior to drawing modal/menu overlays.
#[derive(Debug, Clone)]
pub(crate) struct CapturedFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// In-flight GPU-to-CPU staging buffer readback encoded on the frame's `CommandEncoder`.
pub(crate) struct PendingFrameCapture {
    pub width: u32,
    pub height: u32,
    pub padded_bytes_per_row: u32,
    pub is_bgra: bool,
    pub buffer: wgpu::Buffer,
}

#[must_use]
fn classify_capture_format(format: wgpu::TextureFormat) -> Option<bool> {
    match format {
        wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba8UnormSrgb => Some(false),
        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb => Some(true),
        _ => None,
    }
}

/// Encodes a copy from `texture` into a newly allocated staging buffer on `encoder`.
///
/// Caller must have configured the texture with [`wgpu::TextureUsages::COPY_SRC`].
pub(crate) fn encode_texture_capture(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    texture: &wgpu::Texture,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> Option<PendingFrameCapture> {
    if width == 0 || height == 0 {
        return None;
    }
    let is_bgra = classify_capture_format(format)?;
    let unpadded_bytes_per_row = width.checked_mul(4)?;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;
    let buffer_size = u64::from(padded_bytes_per_row).checked_mul(u64::from(height))?;

    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("SH2 Swapchain Readback Buffer"),
        size: buffer_size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bytes_per_row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );

    Some(PendingFrameCapture {
        width,
        height,
        padded_bytes_per_row,
        is_bgra,
        buffer,
    })
}

/// Maps the staging buffer after `queue.submit(...)`, strips row alignment padding, swizzles
/// BGRA -> RGBA when needed, and returns the resulting [`CapturedFrame`].
pub(crate) fn finish_texture_capture(
    device: &wgpu::Device,
    pending: PendingFrameCapture,
) -> Option<CapturedFrame> {
    let slice = pending.buffer.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    if let Err(err) = device.poll(wgpu::PollType::wait_indefinitely()) {
        tracing::warn!("GPU poll failed during frame capture: {err}");
        return None;
    }
    if !matches!(rx.recv(), Ok(Ok(()))) {
        return None;
    }

    let mapped = match slice.get_mapped_range() {
        Ok(view) => view,
        Err(err) => {
            tracing::warn!("GPU frame capture get_mapped_range failed: {err}");
            pending.buffer.unmap();
            return None;
        }
    };
    let row_bytes = (pending.width as usize) * 4;
    let padded_stride = pending.padded_bytes_per_row as usize;
    let mut rgba = Vec::with_capacity(row_bytes * (pending.height as usize));

    for row in 0..(pending.height as usize) {
        let start = row * padded_stride;
        let end = start + row_bytes;
        if end > mapped.len() {
            break;
        }
        let src_row = &mapped[start..end];
        if pending.is_bgra {
            for px in src_row.as_chunks::<4>().0 {
                rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
            }
        } else {
            for px in src_row.as_chunks::<4>().0 {
                rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
        }
    }
    drop(mapped);
    pending.buffer.unmap();

    Some(CapturedFrame {
        width: pending.width,
        height: pending.height,
        rgba,
    })
}

/// Area-averages an RGBA8 framebuffer `(src_w × src_h)` into a compact `(dst_w × dst_h)` RGBA8
/// thumbnail suitable for [`sh2_core::campaign::CampaignSaveSnapshot::thumbnail_rgba`].
#[must_use]
pub(crate) fn downscale_rgba_thumbnail(
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    dst_w: u16,
    dst_h: u16,
) -> Option<(u16, u16, Vec<u8>)> {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return None;
    }
    let expected = (src_w as usize)
        .checked_mul(src_h as usize)?
        .checked_mul(4)?;
    if src_rgba.len() < expected {
        return None;
    }
    let dw = usize::from(dst_w);
    let dh = usize::from(dst_h);
    let sw = src_w as usize;
    let sh = src_h as usize;
    let mut out = Vec::with_capacity(dw * dh * 4);

    for dy in 0..dh {
        let y0 = (dy * sh) / dh;
        let y1 = (((dy + 1) * sh) / dh).max(y0 + 1).min(sh);
        for dx in 0..dw {
            let x0 = (dx * sw) / dw;
            let x1 = (((dx + 1) * sw) / dw).max(x0 + 1).min(sw);
            let mut r_acc = 0u64;
            let mut g_acc = 0u64;
            let mut b_acc = 0u64;
            let mut count = 0u64;
            for sy in y0..y1 {
                let row = sy * sw * 4;
                for sx in x0..x1 {
                    let idx = row + sx * 4;
                    r_acc += u64::from(src_rgba[idx]);
                    g_acc += u64::from(src_rgba[idx + 1]);
                    b_acc += u64::from(src_rgba[idx + 2]);
                    count += 1;
                }
            }
            let c = count.max(1);
            out.push((r_acc / c) as u8);
            out.push((g_acc / c) as u8);
            out.push((b_acc / c) as u8);
            out.push(255);
        }
    }
    Some((dst_w, dst_h, out))
}

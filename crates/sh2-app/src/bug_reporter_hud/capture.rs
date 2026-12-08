//! JPEG encoding and swapchain readback re-exports for `SH2-43` bug reports.

use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, ImageEncoder};

pub(crate) use crate::frame::capture::{
    encode_texture_capture, finish_texture_capture, CapturedFrame,
};

/// Default JPEG encoding quality (`88` — ~25-30x smaller than 4K lossless PNG with film grain
/// while preserving crisp visual detail for debugging; native-upgrade dev tool).
pub(crate) const BUG_REPORT_JPEG_QUALITY: u8 = 88;

/// Encodes a [`CapturedFrame`] into JPEG bytes in memory (stripping the opaque alpha channel).
pub(crate) fn encode_frame_jpeg(frame: &CapturedFrame, quality: u8) -> Result<Vec<u8>, String> {
    let mut rgb = Vec::with_capacity((frame.width as usize) * (frame.height as usize) * 3);
    for px in frame.rgba.as_chunks::<4>().0 {
        rgb.extend_from_slice(&[px[0], px[1], px[2]]);
    }
    let mut out = Vec::new();
    let encoder = JpegEncoder::new_with_quality(&mut out, quality);
    encoder
        .write_image(&rgb, frame.width, frame.height, ExtendedColorType::Rgb8)
        .map_err(|err| err.to_string())?;
    Ok(out)
}

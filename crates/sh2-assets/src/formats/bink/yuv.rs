//! Planar YUV420p (`I420`) video frame types and BT.601 RGBA conversion.

/// Borrowed zero-copy view of a planar YUV420p (`I420`) video frame backed directly by
/// [`BinkVideoStream`]'s internal decode buffer (`SH2-179`).
#[derive(Debug, Clone, Copy)]
pub struct Yuv420FrameRef<'a> {
    /// Video frame width in pixels.
    pub width: u32,
    /// Video frame height in pixels.
    pub height: u32,
    /// Zero-based sequential frame index.
    pub frame_index: u32,
    /// Luma (`Y`) plane bytes (`width * height`).
    pub y_plane: &'a [u8],
    /// Blue-difference chroma (`U` / `Cb`) plane bytes (`(width / 2) * (height / 2)`).
    pub u_plane: &'a [u8],
    /// Red-difference chroma (`V` / `Cr`) plane bytes (`(width / 2) * (height / 2)`).
    pub v_plane: &'a [u8],
}

/// Planar YUV420p (`I420`) video frame ready for direct upload to 3 single-channel `R8Unorm` GPU textures.
#[derive(Debug, Clone)]
pub struct Yuv420Frame {
    /// Video frame width in pixels.
    pub width: u32,
    /// Video frame height in pixels.
    pub height: u32,
    /// Zero-based sequential frame index.
    pub frame_index: u32,
    /// Luma (`Y`) plane bytes (`width * height`).
    pub y_plane: Vec<u8>,
    /// Blue-difference chroma (`U` / `Cb`) plane bytes (`(width / 2) * (height / 2)`).
    pub u_plane: Vec<u8>,
    /// Red-difference chroma (`V` / `Cr`) plane bytes (`(width / 2) * (height / 2)`).
    pub v_plane: Vec<u8>,
}

impl Yuv420Frame {
    /// Borrows this owned frame as a zero-copy [`Yuv420FrameRef`] (`SH2-179`).
    #[inline]
    #[must_use]
    pub fn as_ref(&self) -> Yuv420FrameRef<'_> {
        Yuv420FrameRef {
            width: self.width,
            height: self.height,
            frame_index: self.frame_index,
            y_plane: &self.y_plane,
            u_plane: &self.u_plane,
            v_plane: &self.v_plane,
        }
    }

    /// Constructs a frame by taking ownership of pre-allocated plane buffers.
    pub fn new_reused(
        width: u32,
        height: u32,
        frame_index: u32,
        y_plane: Vec<u8>,
        u_plane: Vec<u8>,
        v_plane: Vec<u8>,
    ) -> Self {
        Self {
            width,
            height,
            frame_index,
            y_plane,
            u_plane,
            v_plane,
        }
    }

    /// Copies planar data directly into existing target planes, avoiding new heap allocations.
    pub fn copy_into(
        &self,
        target_y: &mut Vec<u8>,
        target_u: &mut Vec<u8>,
        target_v: &mut Vec<u8>,
    ) {
        target_y.clear();
        target_y.extend_from_slice(&self.y_plane);
        target_u.clear();
        target_u.extend_from_slice(&self.u_plane);
        target_v.clear();
        target_v.extend_from_slice(&self.v_plane);
    }

    /// Expected total byte size of a packed planar YUV420p frame (`width * height * 3 / 2`).
    pub const fn expected_byte_len(width: u32, height: u32) -> usize {
        let w = width as usize;
        let h = height as usize;
        let cw = w.div_ceil(2);
        let ch = h.div_ceil(2);
        w * h + 2 * (cw * ch)
    }

    /// Generates a calibrated SMPTE color-bar & animated sweep test frame in YUV420p format.
    ///
    /// Used both for headless CI verification and as a deterministic software fallback when external
    /// codec binaries are unavailable.
    pub fn generate_synthetic_test_frame(width: u32, height: u32, frame_index: u32) -> Self {
        let w = width.max(2) as usize;
        let h = height.max(2) as usize;
        let cw = w.div_ceil(2);
        let ch = h.div_ceil(2);

        let mut y_plane = vec![16u8; w * h];
        let mut u_plane = vec![128u8; cw * ch];
        let mut v_plane = vec![128u8; cw * ch];

        // Standard BT.601 studio-swing YUV values for 8 vertical color bars:
        // White, Yellow, Cyan, Green, Magenta, Red, Blue, Black
        const BARS_YUV: [[u8; 3]; 8] = [
            [235, 128, 128], // White
            [210, 16, 146],  // Yellow
            [170, 166, 16],  // Cyan
            [145, 54, 34],   // Green
            [106, 202, 222], // Magenta
            [81, 90, 240],   // Red
            [41, 240, 110],  // Blue
            [16, 128, 128],  // Black
        ];

        let sweep_x = ((frame_index as usize) * 8) % w;

        for y in 0..h {
            let is_lower_band = y >= (h * 3) / 4;
            for x in 0..w {
                let bar_idx = (x * 8) / w;
                let [mut y_val, _, _] = BARS_YUV[bar_idx.min(7)];
                if is_lower_band {
                    // Smooth luma gradient ramp + animated scanbar at bottom quarter
                    y_val = (16 + ((x * 219) / w.max(1))) as u8;
                }
                if x.abs_diff(sweep_x) <= 4 {
                    y_val = 235;
                }
                y_plane[y * w + x] = y_val;
            }
        }

        for cy in 0..ch {
            let y = cy * 2;
            let is_lower_band = y >= (h * 3) / 4;
            for cx in 0..cw {
                let x = cx * 2;
                let bar_idx = (x * 8) / w;
                let [_, u_val, v_val] = if is_lower_band {
                    [128, 128, 128]
                } else {
                    BARS_YUV[bar_idx.min(7)]
                };
                u_plane[cy * cw + cx] = u_val;
                v_plane[cy * cw + cx] = v_val;
            }
        }

        Self {
            width: w as u32,
            height: h as u32,
            frame_index,
            y_plane,
            u_plane,
            v_plane,
        }
    }

    /// Converts a single pixel `(x, y)` from BT.601 studio-swing (`tv` range) YUV420p to `RGBA8`
    /// on the CPU (used for unit-testing shader color accuracy).
    pub fn sample_rgba_bt601(&self, x: u32, y: u32) -> [u8; 4] {
        let w = self.width as usize;
        let h = self.height as usize;
        let cw = w.div_ceil(2);
        let px = (x as usize).min(w.saturating_sub(1));
        let py = (y as usize).min(h.saturating_sub(1));

        let y_raw = self.y_plane[py * w + px] as f32;
        let u_raw = self.u_plane[(py / 2) * cw + (px / 2)] as f32;
        let v_raw = self.v_plane[(py / 2) * cw + (px / 2)] as f32;

        let c = (y_raw - 16.0).max(0.0) * (255.0 / 219.0);
        let d = u_raw - 128.0;
        let e = v_raw - 128.0;

        let r = (c + 1.402 * e).round().clamp(0.0, 255.0) as u8;
        let g = (c - 0.344136 * d - 0.714136 * e).round().clamp(0.0, 255.0) as u8;
        let b = (c + 1.772 * d).round().clamp(0.0, 255.0) as u8;
        [r, g, b, 255]
    }
}

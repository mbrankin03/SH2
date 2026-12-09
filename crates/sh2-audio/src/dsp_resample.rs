//! Sample conversion, Catmull-Rom cubic upsampling, Butterworth anti-imaging filtering,
//! and sample-accurate loop-boundary crossfade preparation (`SH2-55`, `SH2-297`).

use std::sync::Arc;

use crate::looping::{
    apply_loop_boundary_crossfade, LoopRegionSamples, DEFAULT_LOOP_CROSSFADE_SAMPLES_48K,
};
use kira::Frame;
use sh2_assets::{DecodedAdx, WavEntry};

/// Pre-resampled 48 kHz stereo PCM buffer ready for zero-copy `Arc::clone` SFX playback (`SH2-179`).
#[derive(Debug, Clone)]
pub struct PreparedSfx {
    /// Target playback sample rate in Hz (typically `48_000`).
    pub sample_rate: u32,
    /// Shared stereo PCM frames (`Arc::clone` on each trigger avoids per-play resampling/allocation).
    pub frames: Arc<[Frame]>,
    /// Precomputed sample-accurate loop region in `frames` coordinates, if the waveform loops.
    pub loop_region: Option<LoopRegionSamples>,
}

/// Converts and upsamples a [`WavEntry`] to 48 kHz stereo [`Frame`]s once and packages it into a
/// reusable [`PreparedSfx`] (`Arc<[Frame]>`) with precomputed loop-region bounds (`SH2-179`).
pub fn prepare_wav_entry_48k(wav: &WavEntry) -> PreparedSfx {
    let (sample_rate, frames_vec) = wav_entry_to_frames_48k(wav);
    let src_rate = wav.sample_rate.max(8000);
    let loop_region = if wav.loops {
        LoopRegionSamples::from_source_samples(
            wav.loop_start,
            wav.loop_end,
            src_rate,
            sample_rate,
            frames_vec.len(),
        )
    } else {
        None
    };
    PreparedSfx {
        sample_rate,
        frames: Arc::from(frames_vec),
        loop_region,
    }
}

/// Decodes a single stereo [`Frame`] at `frame_idx` directly from 16-bit LE PCM bytes.
#[inline]
fn decode_pcm_s16le_frame(data: &[u8], channels: usize, frame_idx: usize) -> Frame {
    let byte_count = data.len();
    let left_byte_idx = frame_idx * channels * 2;
    let left_val = if left_byte_idx + 2 <= byte_count {
        i16::from_le_bytes([data[left_byte_idx], data[left_byte_idx + 1]]) as f32 / 32768.0
    } else {
        0.0
    };
    let right_val = if channels > 1 {
        let right_byte_idx = left_byte_idx + 2;
        if right_byte_idx + 2 <= byte_count {
            i16::from_le_bytes([data[right_byte_idx], data[right_byte_idx + 1]]) as f32 / 32768.0
        } else {
            left_val
        }
    } else {
        left_val
    };
    Frame::new(left_val, right_val)
}

/// Normalized 2nd-order Butterworth low-pass biquad coefficients.
#[derive(Debug, Clone, Copy)]
struct LowpassBiquadCoeffs {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

impl LowpassBiquadCoeffs {
    #[inline]
    fn new(fs: f32, fc: f32, q: f32) -> Self {
        let omega = 2.0 * std::f32::consts::PI * (fc / fs).clamp(0.001, 0.49);
        let sin_w = omega.sin();
        let cos_w = omega.cos();
        let alpha = sin_w / (2.0 * q);

        let b0 = (1.0 - cos_w) * 0.5;
        let b1 = 1.0 - cos_w;
        let b2 = (1.0 - cos_w) * 0.5;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos_w;
        let a2 = 1.0 - alpha;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }
}

/// Delay-line state for one stereo biquad filter stage.
#[derive(Debug, Clone, Copy, Default)]
struct StereoBiquadStage {
    x1_l: f32,
    x2_l: f32,
    y1_l: f32,
    y2_l: f32,
    x1_r: f32,
    x2_r: f32,
    y1_r: f32,
    y2_r: f32,
}

impl StereoBiquadStage {
    #[inline]
    fn process(&mut self, c: &LowpassBiquadCoeffs, frame: Frame) -> Frame {
        let xl = frame.left;
        let yl =
            c.b0 * xl + c.b1 * self.x1_l + c.b2 * self.x2_l - c.a1 * self.y1_l - c.a2 * self.y2_l;
        self.x2_l = self.x1_l;
        self.x1_l = xl;
        self.y2_l = self.y1_l;
        self.y1_l = yl;

        let xr = frame.right;
        let yr =
            c.b0 * xr + c.b1 * self.x1_r + c.b2 * self.x2_r - c.a1 * self.y1_r - c.a2 * self.y2_r;
        self.x2_r = self.x1_r;
        self.x1_r = xr;
        self.y2_r = self.y1_r;
        self.y1_r = yr;

        Frame::new(yl.clamp(-1.0, 1.0), yr.clamp(-1.0, 1.0))
    }
}

#[inline]
fn catmull_rom(y0: f32, y1: f32, y2: f32, y3: f32, t: f32, t2: f32, t3: f32) -> f32 {
    0.5 * ((2.0 * y1)
        + (-y0 + y2) * t
        + (2.0 * y0 - 5.0 * y1 + 4.0 * y2 - y3) * t2
        + (-y0 + 3.0 * y1 - 3.0 * y2 + y3) * t3)
}

/// Converts uncompressed 16-bit PCM bytes from a `WavEntry` into Kira `Frame` samples.
pub fn wav_entry_to_frames(wav: &WavEntry) -> Vec<Frame> {
    let channels = wav.channels.max(1) as usize;
    let num_frames = (wav.data.len() / 2) / channels;
    let mut frames = Vec::with_capacity(num_frames);
    for f in 0..num_frames {
        frames.push(decode_pcm_s16le_frame(&wav.data, channels, f));
    }
    frames
}

/// Resamples 16-bit signed LE PCM bytes directly into a single preallocated 48 kHz stereo
/// `Vec<Frame>` with fused 4-point Catmull-Rom interpolation and 2-stage Butterworth low-pass
/// filtering (`SH2-297`), eliminating the intermediate `raw_frames` allocation and extra passes.
pub fn upsample_pcm_s16le_48k(
    data: &[u8],
    channels: u16,
    src_rate: u32,
    gain_trim: f32,
) -> (u32, Vec<Frame>) {
    const TARGET_RATE: u32 = 48_000;
    let ch = channels.max(1) as usize;
    let in_len = (data.len() / 2) / ch;

    if src_rate >= 44_100 || in_len < 4 {
        let mut frames = Vec::with_capacity(in_len);
        for f in 0..in_len {
            frames.push(decode_pcm_s16le_frame(data, ch, f));
        }
        return (src_rate, frames);
    }

    let ratio = src_rate as f64 / TARGET_RATE as f64;
    let out_len = ((in_len as f64) / ratio).ceil() as usize;
    let mut upsampled = Vec::with_capacity(out_len);

    let cutoff_hz = (src_rate as f32 * 0.40).clamp(3200.0, 6200.0);
    let coeffs = LowpassBiquadCoeffs::new(TARGET_RATE as f32, cutoff_hz, 0.70710677);
    let mut stage1 = StereoBiquadStage::default();
    let mut stage2 = StereoBiquadStage::default();
    let max_idx = in_len as isize - 1;

    for i in 0..out_len {
        let src_pos = i as f64 * ratio;
        let idx = src_pos.floor() as isize;
        let t = (src_pos - idx as f64) as f32;
        let t2 = t * t;
        let t3 = t2 * t;

        let p0 = decode_pcm_s16le_frame(data, ch, (idx - 1).clamp(0, max_idx) as usize);
        let p1 = decode_pcm_s16le_frame(data, ch, idx.clamp(0, max_idx) as usize);
        let p2 = decode_pcm_s16le_frame(data, ch, (idx + 1).clamp(0, max_idx) as usize);
        let p3 = decode_pcm_s16le_frame(data, ch, (idx + 2).clamp(0, max_idx) as usize);

        let l = catmull_rom(p0.left, p1.left, p2.left, p3.left, t, t2, t3) * gain_trim;
        let r = catmull_rom(p0.right, p1.right, p2.right, p3.right, t, t2, t3) * gain_trim;
        let f1 = stage1.process(&coeffs, Frame::new(l, r));
        let f2 = stage2.process(&coeffs, f1);
        upsampled.push(f2);
    }

    (TARGET_RATE, upsampled)
}

/// Converts a `WavEntry` into Kira `Frame` samples and upsamples low-sample-rate
/// original PS2/PC SFX (`< 44,100 Hz`, typically `13,000–16,000 Hz`) to `48,000 Hz`
/// using 4-point Catmull-Rom cubic interpolation and a fused 2-stage Butterworth low-pass
/// reconstruction filter to eliminate ultrasonic stair-step aliasing and harshness.
///
/// When `wav.loops == true`, also applies sample-accurate raised-cosine loop-boundary
/// crossfading (`SH2-55`) so looping SFX wrap without clicks or pops at `44.1 kHz / 48 kHz`.
pub fn wav_entry_to_frames_48k(wav: &WavEntry) -> (u32, Vec<Frame>) {
    let src_rate = wav.sample_rate.max(8000);
    // Original PC/PS2 `data/sound/sddata.bin` SFX are mastered ~3.5 dB hotter than `sh2e/sound/sddata.bin`
    let (dst_rate, mut frames) = upsample_pcm_s16le_48k(&wav.data, wav.channels, src_rate, 0.65);

    if wav.loops {
        if let Some(region) = LoopRegionSamples::from_source_samples(
            wav.loop_start,
            wav.loop_end,
            src_rate,
            dst_rate,
            frames.len(),
        ) {
            apply_loop_boundary_crossfade(&mut frames, region, DEFAULT_LOOP_CROSSFADE_SAMPLES_48K);
        }
    }

    (dst_rate, frames)
}

/// Converts a `DecodedAdx` stream into Kira `Frame` samples and upsamples low-sample-rate
/// original PS2/PC ADX/AIX streams (`< 44,100 Hz`, typically `22,050–24,000 Hz`) to `48,000 Hz`
/// with anti-imaging reconstruction filtering and level matching.
///
/// When `adx.header.has_loop == true`, also applies sample-accurate raised-cosine loop-boundary
/// crossfading (`SH2-55`) to prevent loop clicks or pops at `44.1 kHz / 48 kHz`.
pub fn adx_to_frames_48k(adx: &DecodedAdx) -> (u32, Vec<Frame>) {
    let raw_frames: Vec<Frame> = adx.frames.iter().map(|&(l, r)| Frame::new(l, r)).collect();
    let src_rate = adx.header.sample_rate.max(8000);
    let (dst_rate, mut frames) = upsample_and_warm_filter_48k(raw_frames, src_rate, 0.78);

    if adx.header.has_loop && adx.header.loop_end_sample > adx.header.loop_start_sample {
        if let Some(region) = LoopRegionSamples::from_source_samples(
            adx.header.loop_start_sample,
            adx.header.loop_end_sample,
            src_rate,
            dst_rate,
            frames.len(),
        ) {
            apply_loop_boundary_crossfade(&mut frames, region, DEFAULT_LOOP_CROSSFADE_SAMPLES_48K);
        }
    }

    (dst_rate, frames)
}

/// Upsamples low-rate (`< 44,100 Hz`) audio buffers to `48,000 Hz` using 4-point Catmull-Rom
/// cubic spline interpolation followed by a fused 2-stage cascaded 2nd-order Butterworth low-pass
/// filter (`24 dB/oct` roll-off below Nyquist) to emulate the PS2 SPU2 Gaussian DAC and remove
/// high-frequency linear interpolation imaging ("tinny" metallic harshness).
pub fn upsample_and_warm_filter_48k(
    frames: Vec<Frame>,
    src_rate: u32,
    gain_trim: f32,
) -> (u32, Vec<Frame>) {
    const TARGET_RATE: u32 = 48_000;
    if src_rate >= 44_100 || frames.len() < 4 {
        return (src_rate, frames);
    }

    let in_len = frames.len();
    let ratio = src_rate as f64 / TARGET_RATE as f64;
    let out_len = ((in_len as f64) / ratio).ceil() as usize;
    let mut upsampled = Vec::with_capacity(out_len);

    let cutoff_hz = (src_rate as f32 * 0.40).clamp(3200.0, 6200.0);
    let coeffs = LowpassBiquadCoeffs::new(TARGET_RATE as f32, cutoff_hz, 0.70710677);
    let mut stage1 = StereoBiquadStage::default();
    let mut stage2 = StereoBiquadStage::default();
    let max_idx = in_len as isize - 1;

    for i in 0..out_len {
        let src_pos = i as f64 * ratio;
        let idx = src_pos.floor() as isize;
        let t = (src_pos - idx as f64) as f32;
        let t2 = t * t;
        let t3 = t2 * t;

        let p0 = frames[(idx - 1).clamp(0, max_idx) as usize];
        let p1 = frames[idx.clamp(0, max_idx) as usize];
        let p2 = frames[(idx + 1).clamp(0, max_idx) as usize];
        let p3 = frames[(idx + 2).clamp(0, max_idx) as usize];

        let l = catmull_rom(p0.left, p1.left, p2.left, p3.left, t, t2, t3) * gain_trim;
        let r = catmull_rom(p0.right, p1.right, p2.right, p3.right, t, t2, t3) * gain_trim;
        let f1 = stage1.process(&coeffs, Frame::new(l, r));
        let f2 = stage2.process(&coeffs, f1);
        upsampled.push(f2);
    }

    (TARGET_RATE, upsampled)
}

/// Applies an in-place 2nd-order Butterworth low-pass biquad filter to stereo `Frame` samples.
pub fn apply_stereo_lowpass_biquad(frames: &mut [Frame], fs: f32, fc: f32, q: f32) {
    let coeffs = LowpassBiquadCoeffs::new(fs, fc, q);
    let mut stage = StereoBiquadStage::default();
    for frame in frames.iter_mut() {
        *frame = stage.process(&coeffs, *frame);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference_two_pass_upsample(wav: &WavEntry, gain_trim: f32) -> (u32, Vec<Frame>) {
        let frames = wav_entry_to_frames(wav);
        let src_rate = wav.sample_rate.max(8000);
        if src_rate >= 44_100 || frames.len() < 4 {
            return (src_rate, frames);
        }
        let in_len = frames.len();
        let ratio = src_rate as f64 / 48_000.0;
        let out_len = ((in_len as f64) / ratio).ceil() as usize;
        let mut upsampled = Vec::with_capacity(out_len);
        for i in 0..out_len {
            let src_pos = i as f64 * ratio;
            let idx = src_pos.floor() as isize;
            let t = (src_pos - idx as f64) as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            let p0 = frames[(idx - 1).clamp(0, in_len as isize - 1) as usize];
            let p1 = frames[idx.clamp(0, in_len as isize - 1) as usize];
            let p2 = frames[(idx + 1).clamp(0, in_len as isize - 1) as usize];
            let p3 = frames[(idx + 2).clamp(0, in_len as isize - 1) as usize];
            let l = catmull_rom(p0.left, p1.left, p2.left, p3.left, t, t2, t3) * gain_trim;
            let r = catmull_rom(p0.right, p1.right, p2.right, p3.right, t, t2, t3) * gain_trim;
            upsampled.push(Frame::new(l, r));
        }
        let cutoff_hz = (src_rate as f32 * 0.40).clamp(3200.0, 6200.0);
        for _ in 0..2 {
            apply_stereo_lowpass_biquad(&mut upsampled, 48_000.0, cutoff_hz, 0.70710677);
        }
        (48_000, upsampled)
    }

    #[test]
    fn direct_pcm_single_pass_resampler_matches_two_pass_reference_bit_exact() {
        for &(channels, sample_rate) in &[(1u16, 16_000u32), (2, 22_050), (2, 48_000)] {
            let mut data = Vec::with_capacity(256 * channels as usize * 2);
            for i in 0..256usize {
                let s_l = ((i as f32 * 0.17).sin() * 26000.0) as i16;
                data.extend_from_slice(&s_l.to_le_bytes());
                if channels == 2 {
                    let s_r = ((i as f32 * 0.29).cos() * 24000.0) as i16;
                    data.extend_from_slice(&s_r.to_le_bytes());
                }
            }
            let wav = WavEntry {
                id: 1,
                channels,
                sample_rate,
                bits_per_sample: 16,
                loops: false,
                loop_start: 0,
                loop_end: 0,
                data,
            };

            let (ref_rate, ref_frames) = reference_two_pass_upsample(&wav, 0.65);
            let (fast_rate, fast_frames) = wav_entry_to_frames_48k(&wav);
            assert_eq!(fast_rate, ref_rate);
            assert_eq!(fast_frames.len(), ref_frames.len());
            for (idx, (a, b)) in fast_frames.iter().zip(ref_frames.iter()).enumerate() {
                assert_eq!(
                    a.left.to_bits(),
                    b.left.to_bits(),
                    "left mismatch at frame {idx} ({channels}ch @ {sample_rate}Hz)"
                );
                assert_eq!(
                    a.right.to_bits(),
                    b.right.to_bits(),
                    "right mismatch at frame {idx} ({channels}ch @ {sample_rate}Hz)"
                );
            }
        }
    }
}

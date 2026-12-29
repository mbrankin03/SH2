//! Ringbuffer-backed streaming FMV audio Kira [`Sound`] & [`SoundData`] (`SH2-180`).
//!
//! Streams 48 kHz stereo PCM chunks directly from [`BinkAudioStream`] (`ffmpeg` stdout) through a
//! bounded lock-free [`AudioRingBuffer`] (~256 KiB RAM), eliminating the ~150–250 MiB transient
//! 3-copy PCM spike and startup hitch while guaranteeing `ffmpeg` child termination on stop/drop.

use std::convert::Infallible;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use kira::{
    clock::clock_info::ClockInfoProvider,
    modulator::value_provider::ModulatorValueProvider,
    sound::{Sound, SoundData},
    track::TrackId,
    Frame, OutputDestination,
};
use sh2_assets::BinkAudioStream;

use crate::ringbuffer::AudioRingBuffer;

use super::{load_f32, store_f32};

/// Ringbuffer capacity for streaming FMV audio (`32,768` stereo frames ≈ `682 ms` at `48 kHz`, `256 KiB`).
pub const FMV_STREAM_RINGBUFFER_FRAMES: usize = 32_768;

/// Chunk size read per background reader iteration (`1024` stereo frames = `4 KiB` of s16le PCM).
const FMV_READ_CHUNK_FRAMES: usize = 1024;

/// Local zero-allocation callback pop batch size.
const FMV_CALLBACK_BATCH: usize = 64;

/// Lock-free atomic control block shared between [`StreamingFmvHandle`], the background `ffmpeg`
/// reader thread, and the real-time Kira [`Sound`] callback (`SH2-180`).
#[derive(Debug)]
pub struct StreamingFmvControl {
    sample_rate: u32,
    frames_consumed: AtomicU64,
    volume: AtomicU32,
    paused: AtomicBool,
    stop_requested: AtomicBool,
    stop_fade_secs: AtomicU32,
    reader_stop: AtomicBool,
    eof_reached: AtomicBool,
    finished: AtomicBool,
}

impl StreamingFmvControl {
    fn new(sample_rate: u32, volume: f32) -> Arc<Self> {
        Arc::new(Self {
            sample_rate,
            frames_consumed: AtomicU64::new(0),
            volume: AtomicU32::new(volume.max(0.0).to_bits()),
            paused: AtomicBool::new(false),
            stop_requested: AtomicBool::new(false),
            stop_fade_secs: AtomicU32::new(0.05f32.to_bits()),
            reader_stop: AtomicBool::new(false),
            eof_reached: AtomicBool::new(false),
            finished: AtomicBool::new(false),
        })
    }

    /// Updates linear volume multiplier atomically.
    #[inline]
    pub fn set_volume(&self, volume: f32) {
        store_f32(&self.volume, volume.max(0.0));
    }

    /// Pauses or resumes FMV audio playback atomically.
    #[inline]
    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    /// Requests a smooth fade-out; the background `ffmpeg` reader remains alive until the audio
    /// callback completes the fade-out and marks `finished` / `reader_stop`.
    #[inline]
    pub fn request_stop(&self, fade_out: Duration) {
        store_f32(&self.stop_fade_secs, fade_out.as_secs_f32().max(0.0));
        self.stop_requested.store(true, Ordering::Release);
    }

    /// Returns `true` once FMV audio playback has finished or faded out.
    #[inline]
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.finished.load(Ordering::Acquire)
    }

    /// Returns elapsed FMV audio playback time in seconds from stereo source frames popped by
    /// the audio callback, or `None` when finished or `sample_rate == 0`.
    /// Freezes while paused and keeps advancing while muted (`volume == 0.0`).
    ///
    /// Aligns with `SLUS_202.28` `MovieMain` (`0x002877b0`), `readMpeg` (`0x0028b130`),
    /// `pssMpegPlayStart` (`0x0028b540`), `audioDecIsPreset` (`0x00288130`), `audioDecPause`
    /// (`0x00287d80`), `vblankHandler` (`0x00289dd0`), and `sh2pc.exe` `FUN_0043dd10`
    /// (`0x0043dd10`, `sh2pc_00430000.c:7750, 7786, 7791`) calling `_BinkWait@4` (`0x0056fc76`,
    /// IAT `0x024a6bd0`) and `_BinkDoFrame@4` (`0x0056fc70`, IAT `0x024a6bcc`).
    ///
    /// Note on startup priming: on the first output sample, `!has_started` pops frame 0
    /// (`frames_consumed = 1`) and `sample_phase >= 1.0` pops frame 1 (`frames_consumed = 2`)
    /// at matching source/output sample rates — a constant `+1`-sample (`~0.02 ms` at 48 kHz)
    /// priming lead that does not accumulate over playback.
    #[inline]
    #[must_use]
    pub fn elapsed_secs(&self) -> Option<f64> {
        if self.is_finished() || self.sample_rate == 0 {
            return None;
        }
        Some(self.frames_consumed.load(Ordering::Acquire) as f64 / self.sample_rate as f64)
    }

    #[inline]
    fn mark_finished(&self) {
        self.finished.store(true, Ordering::Release);
        self.reader_stop.store(true, Ordering::Release);
    }
}

/// Handle controlling an active streaming FMV audio session (`SH2-180`).
///
/// Dropping the handle signals the background reader thread to exit immediately, which drops the
/// owned [`BinkAudioStream`] and kills/reaps `ffmpeg` so no zombie processes ever leak.
pub struct StreamingFmvHandle {
    control: Arc<StreamingFmvControl>,
    _worker: Option<JoinHandle<()>>,
}

impl StreamingFmvHandle {
    /// Updates linear amplitude volume.
    #[inline]
    pub fn set_volume(&self, volume: f32) {
        self.control.set_volume(volume);
    }

    /// Pauses or resumes playback.
    #[inline]
    pub fn set_paused(&self, paused: bool) {
        self.control.set_paused(paused);
    }

    /// Stops playback with a linear fade-out and shuts down the background reader / `ffmpeg` process.
    #[inline]
    pub fn stop(&self, fade_out: Duration) {
        self.control.request_stop(fade_out);
    }

    /// Returns `true` if the FMV audio stream has finished playing.
    #[inline]
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.control.is_finished()
    }

    /// Returns elapsed FMV audio playback time in seconds, or `None` once finished.
    #[inline]
    #[must_use]
    pub fn elapsed_secs(&self) -> Option<f64> {
        self.control.elapsed_secs()
    }
}

impl Drop for StreamingFmvHandle {
    fn drop(&mut self) {
        if !self.control.stop_requested.load(Ordering::Acquire) {
            self.control.request_stop(Duration::ZERO);
        }
    }
}

type CustomFmvReadFn = Box<dyn FnMut(&mut [(f32, f32)]) -> usize + Send>;

/// Backing producer for [`StreamingFmvSoundData`].
enum FmvProducer {
    Bink(BinkAudioStream),
    Custom(CustomFmvReadFn),
}

impl FmvProducer {
    fn read_frames(&mut self, out: &mut [(f32, f32)]) -> usize {
        match self {
            Self::Bink(stream) => stream.read_frames(out),
            Self::Custom(f) => f(out),
        }
    }
}

/// Kira [`SoundData`] descriptor for ringbuffer-backed streaming FMV cutscene audio (`SH2-180`).
pub struct StreamingFmvSoundData {
    sample_rate: u32,
    volume: f32,
    destination: TrackId,
    producer: FmvProducer,
}

impl StreamingFmvSoundData {
    /// Creates a streaming FMV sound backed by a live [`BinkAudioStream`] (`ffmpeg` stdout).
    #[must_use]
    pub fn from_bink_stream(stream: BinkAudioStream, volume: f32, destination: TrackId) -> Self {
        let sample_rate = stream.sample_rate().max(8_000);
        Self {
            sample_rate,
            volume,
            destination,
            producer: FmvProducer::Bink(stream),
        }
    }

    /// Creates a streaming FMV sound backed by a custom frame producer closure (for unit tests).
    #[must_use]
    pub fn from_custom_producer<F>(
        sample_rate: u32,
        volume: f32,
        destination: TrackId,
        producer: F,
    ) -> Self
    where
        F: FnMut(&mut [(f32, f32)]) -> usize + Send + 'static,
    {
        Self {
            sample_rate: sample_rate.max(8_000),
            volume,
            destination,
            producer: FmvProducer::Custom(Box::new(producer)),
        }
    }
}

impl SoundData for StreamingFmvSoundData {
    type Error = Infallible;
    type Handle = StreamingFmvHandle;

    fn into_sound(self) -> Result<(Box<dyn Sound>, Self::Handle), Self::Error> {
        let control = StreamingFmvControl::new(self.sample_rate, self.volume);
        let ringbuffer = Arc::new(AudioRingBuffer::with_capacity(FMV_STREAM_RINGBUFFER_FRAMES));

        let worker_rb = Arc::clone(&ringbuffer);
        let worker_control = Arc::clone(&control);
        let mut producer = self.producer;
        let worker = match thread::Builder::new()
            .name("sh2-fmv-audio-reader".to_string())
            .spawn(move || {
                let mut raw = vec![(0.0f32, 0.0f32); FMV_READ_CHUNK_FRAMES];
                let mut frames = Vec::with_capacity(FMV_READ_CHUNK_FRAMES);

                while !worker_control.reader_stop.load(Ordering::Acquire) {
                    if worker_rb.available_write() < FMV_READ_CHUNK_FRAMES {
                        thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    let n = producer.read_frames(&mut raw);
                    if n == 0 {
                        worker_control.eof_reached.store(true, Ordering::Release);
                        break;
                    }

                    frames.clear();
                    for &(l, r) in &raw[..n] {
                        frames.push(Frame::new(l, r));
                    }

                    let mut offset = 0usize;
                    while offset < frames.len()
                        && !worker_control.reader_stop.load(Ordering::Acquire)
                    {
                        let pushed = worker_rb.push_frames(&frames[offset..]);
                        if pushed == 0 {
                            thread::sleep(Duration::from_millis(2));
                        } else {
                            offset += pushed;
                        }
                    }
                }
                // `producer` (and its `BinkAudioStream` / `ffmpeg` child) drops cleanly here.
            }) {
            Ok(handle) => Some(handle),
            Err(e) => {
                tracing::warn!(
                    "Failed to spawn sh2-fmv-audio-reader thread; falling back to video clock: {e}"
                );
                control.eof_reached.store(true, Ordering::Release);
                control.mark_finished();
                None
            }
        };

        let sound = StreamingFmvSound {
            ringbuffer,
            sample_rate: self.sample_rate,
            control: Arc::clone(&control),
            destination: OutputDestination::Track(self.destination),
            stop_envelope: 1.0,
            local_batch: [Frame::ZERO; FMV_CALLBACK_BATCH],
            batch_cursor: 0,
            batch_len: 0,
            prev_frame: Frame::ZERO,
            curr_frame: Frame::ZERO,
            has_started: false,
            sample_phase: 0.0,
            frames_consumed: 0,
            is_finished: false,
        };

        let handle = StreamingFmvHandle {
            control,
            _worker: worker,
        };
        Ok((Box::new(sound), handle))
    }
}

struct StreamingFmvSound {
    ringbuffer: Arc<AudioRingBuffer>,
    sample_rate: u32,
    control: Arc<StreamingFmvControl>,
    destination: OutputDestination,
    stop_envelope: f32,
    local_batch: [Frame; FMV_CALLBACK_BATCH],
    batch_cursor: usize,
    batch_len: usize,
    prev_frame: Frame,
    curr_frame: Frame,
    has_started: bool,
    sample_phase: f64,
    frames_consumed: u64,
    is_finished: bool,
}

impl Drop for StreamingFmvSound {
    fn drop(&mut self) {
        self.control.mark_finished();
    }
}

impl StreamingFmvSound {
    fn pop_next_frame(&mut self) -> bool {
        if self.batch_cursor >= self.batch_len {
            let avail = self.ringbuffer.available_read();
            if avail == 0 {
                return false;
            }
            let take = avail.min(FMV_CALLBACK_BATCH);
            self.ringbuffer.pop_frames(&mut self.local_batch[..take]);
            self.batch_cursor = 0;
            self.batch_len = take;
        }
        self.prev_frame = self.curr_frame;
        self.curr_frame = self.local_batch[self.batch_cursor];
        self.batch_cursor += 1;
        self.frames_consumed += 1;
        true
    }

    #[inline]
    fn finish_now(&mut self) {
        self.is_finished = true;
        self.control.mark_finished();
    }
}

impl Sound for StreamingFmvSound {
    fn output_destination(&mut self) -> OutputDestination {
        self.destination
    }

    fn process(
        &mut self,
        dt: f64,
        _clock_info_provider: &ClockInfoProvider,
        _modulator_value_provider: &ModulatorValueProvider,
    ) -> Frame {
        if self.is_finished {
            return Frame::ZERO;
        }

        let dt_clean = if dt.is_finite() && dt > 0.0 {
            dt
        } else {
            1.0 / self.sample_rate.max(1) as f64
        };
        let dt_f32 = dt_clean as f32;

        let stop_req = self.control.stop_requested.load(Ordering::Acquire);
        if self.control.paused.load(Ordering::Relaxed) && !stop_req {
            return Frame::ZERO;
        }

        if stop_req {
            let fade_secs = load_f32(&self.control.stop_fade_secs);
            if fade_secs <= 1e-4 {
                self.stop_envelope = 0.0;
            } else {
                self.stop_envelope = (self.stop_envelope - dt_f32 / fade_secs).max(0.0);
            }
            if self.stop_envelope <= 0.0 {
                self.finish_now();
                return Frame::ZERO;
            }
        }

        let prev_consumed = self.frames_consumed;
        if !self.has_started {
            if !self.pop_next_frame() {
                if self.control.eof_reached.load(Ordering::Acquire) {
                    self.finish_now();
                }
                return Frame::ZERO;
            }
            self.prev_frame = self.curr_frame;
            self.has_started = true;
        }

        let prev_phase = self.sample_phase;
        self.sample_phase += dt_clean * self.sample_rate as f64;
        while self.sample_phase >= 1.0 {
            if self.pop_next_frame() {
                self.sample_phase -= 1.0;
            } else {
                if self.control.eof_reached.load(Ordering::Acquire) {
                    self.finish_now();
                } else {
                    if self.frames_consumed != prev_consumed {
                        self.control
                            .frames_consumed
                            .store(self.frames_consumed, Ordering::Release);
                    }
                    // Preserve fractional resampling phase across underruns so source/output
                    // timing does not drift when the ringbuffer refills.
                    self.sample_phase = if self.frames_consumed == prev_consumed {
                        prev_phase
                    } else {
                        self.sample_phase.fract()
                    };
                }
                return Frame::ZERO;
            }
        }

        if self.frames_consumed != prev_consumed {
            self.control
                .frames_consumed
                .store(self.frames_consumed, Ordering::Release);
        }

        let frac = self.sample_phase as f32;
        let l = self.prev_frame.left + (self.curr_frame.left - self.prev_frame.left) * frac;
        let r = self.prev_frame.right + (self.curr_frame.right - self.prev_frame.right) * frac;
        let gain = load_f32(&self.control.volume) * self.stop_envelope;
        Frame::new(l * gain, r * gain)
    }

    fn finished(&self) -> bool {
        self.is_finished
    }
}

#[cfg(test)]
#[path = "fmv_tests.rs"]
mod tests;

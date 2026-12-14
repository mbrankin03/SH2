//! Streaming Bink / MP4 video frame decoder yielding planar `YUV420p` frames.

use super::header::{parse_bink_file_header, BinkHeader};
use super::yuv::{Yuv420Frame, Yuv420FrameRef};
use crate::error::AssetError;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread::{self, JoinHandle};

/// Streaming Bink video frame decoder yielding planar `YUV420p` frames sequentially.
pub struct BinkVideoStream {
    /// Resolved path to the `.bik` file on disk (if backed by a file).
    pub path: Option<PathBuf>,
    /// Parsed Bink header metadata.
    pub header: BinkHeader,
    /// Current sequential frame index `(0..header.frame_count)`.
    pub current_frame_index: u32,
    child: Option<Child>,
    frame_rx: Option<Receiver<Vec<u8>>>,
    recycle_tx: Option<SyncSender<Vec<u8>>>,
    reader_thread: Option<JoinHandle<()>>,
    has_decoder: bool,
    pub(super) scratch_buf: Vec<u8>,
    scratch_frame_index: Option<u32>,
    pub(super) current_frame: Option<Yuv420Frame>,
}

impl BinkVideoStream {
    /// Opens a `.bik` file from disk, parses its `BinkHeader`, and starts an on-demand YUV420p stream.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, AssetError> {
        let path_buf = path.as_ref().to_path_buf();
        let header = parse_bink_file_header(&path_buf)?;
        let mut stream = Self {
            path: Some(path_buf),
            header,
            current_frame_index: 0,
            child: None,
            frame_rx: None,
            recycle_tx: None,
            reader_thread: None,
            has_decoder: false,
            scratch_buf: Vec::new(),
            scratch_frame_index: None,
            current_frame: None,
        };
        stream.spawn_decoder(0.0);
        Ok(stream)
    }

    /// Creates a purely synthetic in-memory Bink video stream (for headless CI tests without `.bik` files).
    pub fn new_synthetic(header: BinkHeader) -> Self {
        Self {
            path: None,
            header,
            current_frame_index: 0,
            child: None,
            frame_rx: None,
            recycle_tx: None,
            reader_thread: None,
            has_decoder: false,
            scratch_buf: Vec::new(),
            scratch_frame_index: None,
            current_frame: None,
        }
    }

    /// Returns `true` when this stream is actively backed by a live `ffmpeg` subprocess decoder
    /// (rather than the synthetic color-bar fallback or a drained/closed stream).
    #[inline]
    #[must_use]
    pub fn is_ffmpeg_backed(&self) -> bool {
        self.has_decoder
    }

    fn spawn_decoder(&mut self, start_seconds: f64) {
        self.kill_decoder();
        let Some(ref path) = self.path else {
            return;
        };

        let mut cmd = Command::new("ffmpeg");
        cmd.arg("-v").arg("error");
        if start_seconds > 0.05 {
            cmd.arg("-ss").arg(format!("{start_seconds:.3}"));
        }
        cmd.args([
            "-i",
            &path.to_string_lossy(),
            "-an",
            "-sn",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "yuv420p",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

        if let Ok(mut child) = cmd.spawn() {
            if let Some(mut stdout) = child.stdout.take() {
                let total_len =
                    Yuv420Frame::expected_byte_len(self.header.width, self.header.height);
                const PREBUFFER_FRAMES: usize = 4;
                let (frame_tx, frame_rx) = mpsc::sync_channel::<Vec<u8>>(PREBUFFER_FRAMES);
                let (recycle_tx, recycle_rx) = mpsc::sync_channel::<Vec<u8>>(PREBUFFER_FRAMES);
                for _ in 0..PREBUFFER_FRAMES {
                    let _ = recycle_tx.try_send(vec![0u8; total_len]);
                }
                let handle = thread::spawn(move || loop {
                    let mut buf = recycle_rx
                        .try_recv()
                        .unwrap_or_else(|_| vec![0u8; total_len]);
                    if buf.len() != total_len {
                        buf.resize(total_len, 0);
                    }
                    if stdout.read_exact(&mut buf).is_err() {
                        break;
                    }
                    if frame_tx.send(buf).is_err() {
                        break;
                    }
                });
                self.child = Some(child);
                self.frame_rx = Some(frame_rx);
                self.recycle_tx = Some(recycle_tx);
                self.reader_thread = Some(handle);
                self.has_decoder = true;
            } else {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    fn kill_decoder(&mut self) {
        // Drop channels first so the reader thread unblocks if waiting to send.
        self.frame_rx = None;
        self.recycle_tx = None;
        self.has_decoder = false;
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(handle) = self.reader_thread.take() {
            let _ = handle.join();
        }
    }

    /// Returns the most recently decoded frame as a zero-copy [`Yuv420FrameRef`] borrowing
    /// directly from `scratch_buf` (avoiding copying 12.4 MB/frame at 4K) or the synthetic fallback (`SH2-179`).
    #[must_use]
    pub fn current_frame_ref(&self) -> Option<Yuv420FrameRef<'_>> {
        if let Some(frame_idx) = self.scratch_frame_index {
            let w = self.header.width;
            let h = self.header.height;
            let y_len = (w as usize) * (h as usize);
            let cw = (w as usize).div_ceil(2);
            let ch = (h as usize).div_ceil(2);
            let uv_len = cw * ch;
            let total_len = y_len + 2 * uv_len;
            if self.scratch_buf.len() >= total_len {
                return Some(Yuv420FrameRef {
                    width: w,
                    height: h,
                    frame_index: frame_idx,
                    y_plane: &self.scratch_buf[0..y_len],
                    u_plane: &self.scratch_buf[y_len..y_len + uv_len],
                    v_plane: &self.scratch_buf[y_len + uv_len..total_len],
                });
            }
        }
        self.current_frame.as_ref().map(Yuv420Frame::as_ref)
    }

    /// Advances the stream and returns a zero-copy [`Yuv420FrameRef`] borrowing directly from
    /// `scratch_buf` without copying the decoded planes into a secondary `Yuv420Frame` (`SH2-179`).
    pub fn next_frame_ref(&mut self) -> Option<Yuv420FrameRef<'_>> {
        if self.current_frame_index >= self.header.frame_count {
            self.scratch_frame_index = None;
            self.current_frame = None;
            return None;
        }

        let w = self.header.width;
        let h = self.header.height;
        let total_len = Yuv420Frame::expected_byte_len(w, h);

        if self.has_decoder {
            let decoded_buf = self.frame_rx.as_ref().and_then(|rx| rx.recv().ok());
            if let Some(buf) = decoded_buf {
                let frame_idx = self.current_frame_index;
                self.current_frame_index += 1;

                let old_buf = std::mem::replace(&mut self.scratch_buf, buf);
                if old_buf.len() == total_len {
                    if let Some(ref tx) = self.recycle_tx {
                        let _ = tx.try_send(old_buf);
                    }
                }
                self.scratch_frame_index = Some(frame_idx);
                return self.current_frame_ref();
            }

            self.kill_decoder();
            self.scratch_frame_index = None;
            self.current_frame = None;
            return None;
        }

        let frame_idx = self.current_frame_index;
        self.current_frame_index += 1;
        self.scratch_frame_index = None;
        self.current_frame = Some(Yuv420Frame::generate_synthetic_test_frame(w, h, frame_idx));
        self.current_frame_ref()
    }

    /// Returns the most recently decoded `Yuv420Frame` without advancing the stream.
    #[must_use]
    pub fn current_frame(&self) -> Option<&Yuv420Frame> {
        self.current_frame.as_ref()
    }

    /// Reads the next sequential `Yuv420Frame` borrowing its internal buffers, or `None` if the stream has reached `frame_count` or EOF.
    pub fn next_frame(&mut self) -> Option<&Yuv420Frame> {
        if self.current_frame_index >= self.header.frame_count {
            self.scratch_frame_index = None;
            self.current_frame = None;
            return None;
        }

        let w = self.header.width;
        let h = self.header.height;
        let y_len = (w as usize) * (h as usize);
        let cw = (w as usize).div_ceil(2);
        let ch = (h as usize).div_ceil(2);
        let uv_len = cw * ch;
        let total_len = y_len + 2 * uv_len;

        if self.has_decoder {
            let decoded_buf = self.frame_rx.as_ref().and_then(|rx| rx.recv().ok());
            if let Some(buf) = decoded_buf {
                let frame_idx = self.current_frame_index;
                self.current_frame_index += 1;

                let old_buf = std::mem::replace(&mut self.scratch_buf, buf);
                if old_buf.len() == total_len {
                    if let Some(ref tx) = self.recycle_tx {
                        let _ = tx.try_send(old_buf);
                    }
                }
                self.scratch_frame_index = Some(frame_idx);

                // Update current_frame in-place or construct it using pre-reserved plane buffers
                if let Some(ref mut frame) = self.current_frame {
                    frame.width = w;
                    frame.height = h;
                    frame.frame_index = frame_idx;

                    if frame.y_plane.capacity() < y_len {
                        frame.y_plane.reserve_exact(y_len - frame.y_plane.len());
                    }
                    frame.y_plane.clear();
                    frame.y_plane.extend_from_slice(&self.scratch_buf[0..y_len]);

                    if frame.u_plane.capacity() < uv_len {
                        frame.u_plane.reserve_exact(uv_len - frame.u_plane.len());
                    }
                    frame.u_plane.clear();
                    frame
                        .u_plane
                        .extend_from_slice(&self.scratch_buf[y_len..y_len + uv_len]);

                    if frame.v_plane.capacity() < uv_len {
                        frame.v_plane.reserve_exact(uv_len - frame.v_plane.len());
                    }
                    frame.v_plane.clear();
                    frame
                        .v_plane
                        .extend_from_slice(&self.scratch_buf[y_len + uv_len..total_len]);
                } else {
                    let mut y_plane = Vec::with_capacity(y_len);
                    y_plane.extend_from_slice(&self.scratch_buf[0..y_len]);
                    let mut u_plane = Vec::with_capacity(uv_len);
                    u_plane.extend_from_slice(&self.scratch_buf[y_len..y_len + uv_len]);
                    let mut v_plane = Vec::with_capacity(uv_len);
                    v_plane.extend_from_slice(&self.scratch_buf[y_len + uv_len..total_len]);

                    self.current_frame = Some(Yuv420Frame {
                        width: w,
                        height: h,
                        frame_index: frame_idx,
                        y_plane,
                        u_plane,
                        v_plane,
                    });
                }

                return self.current_frame.as_ref();
            }

            // Real ffmpeg stream reached EOF: clean up and signal completion without
            // falling through to CPU-heavy synthetic test-pattern generation.
            self.kill_decoder();
            self.scratch_frame_index = None;
            self.current_frame = None;
            return None;
        }

        let frame_idx = self.current_frame_index;
        self.current_frame_index += 1;
        self.scratch_frame_index = None;

        // Deterministic synthetic test pattern fallback when ffmpeg is unavailable or in headless CI
        self.current_frame = Some(Yuv420Frame::generate_synthetic_test_frame(w, h, frame_idx));
        self.current_frame.as_ref()
    }

    /// Restarts the video stream from frame 0.
    pub fn restart(&mut self) {
        self.current_frame_index = 0;
        self.scratch_frame_index = None;
        self.spawn_decoder(0.0);
    }

    /// Seeks the stream to a target time in seconds.
    pub fn seek_seconds(&mut self, target_seconds: f64) {
        let clamped = target_seconds.clamp(0.0, self.header.duration_secs());
        let target_frame = ((clamped * self.header.fps()).floor() as u32)
            .min(self.header.frame_count.saturating_sub(1));
        self.current_frame_index = target_frame;
        self.scratch_frame_index = None;
        self.spawn_decoder(clamped);
    }
}

impl Drop for BinkVideoStream {
    fn drop(&mut self) {
        self.kill_decoder();
    }
}

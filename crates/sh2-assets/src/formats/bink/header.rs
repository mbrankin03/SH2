//! Bink / MP4 container header parsing and `ffprobe` metadata probing.

use crate::error::AssetError;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

/// Supported Bink Video 4-byte magic signatures (`BIKf`, `BIKg`, `BIKh`, `BIKi`).
pub const BINK_MAGICS: [&[u8; 4]; 4] = [b"BIKf", b"BIKg", b"BIKh", b"BIKi"];

/// Supported MP4 / QuickTime 4-byte brand signatures (`ftyp`).
pub const MP4_FTYP_MAGIC: &[u8; 4] = b"ftyp";

/// Checks if buffer begins with an MP4 / MOV container signature (`....ftyp`).
pub fn is_mp4_header(data: &[u8]) -> bool {
    data.len() >= 8 && &data[4..8] == MP4_FTYP_MAGIC
}

/// Parses `ffprobe -show_entries stream=codec_type,width,height,r_frame_rate,nb_frames,sample_rate,channels:format=duration`
/// output into a [`BinkHeader`].
///
/// Only the first video stream's `width`, `height`, `r_frame_rate`, and `nb_frames` are recorded;
/// audio stream `nb_frames` (e.g. `503` FLAC packets vs `602` video frames in `toilet_4k_master.mp4`)
/// must not overwrite the video frame count (`sh2pc.exe` `_BinkOpen@8` `0x0056fc46`, `HBINK::Frames`
/// at `+0x08` vs `FrameNum` at `+0x0c` in `sh2pc_00430000.c`).
pub fn parse_ffprobe_output(text: &str) -> BinkHeader {
    let mut width = 1920u32;
    let mut height = 1080u32;
    let mut fps_num = 30u32;
    let mut fps_den = 1u32;
    let mut nb_frames = 0u32;
    let mut duration_secs = 0.0f64;
    let mut audio_tracks = Vec::new();

    let mut in_video = false;
    let mut video_found = false;
    let mut in_audio = false;
    let mut cur_ar = 48000u32;
    let mut cur_ch = 2u8;

    for line in text.lines() {
        let line = line.trim();
        if let Some((k, v)) = line.split_once('=') {
            match k {
                "codec_type" => {
                    if in_audio {
                        let tid = audio_tracks.len() as u32;
                        audio_tracks.push(BinkAudioTrack {
                            track_id: tid,
                            sample_rate: cur_ar,
                            channels: cur_ch,
                            is_dct: true,
                            raw_flags: 0,
                        });
                    }
                    if v == "video" && !video_found {
                        in_video = true;
                        video_found = true;
                        in_audio = false;
                    } else if v == "audio" {
                        in_video = false;
                        in_audio = true;
                    } else {
                        in_video = false;
                        in_audio = false;
                    }
                    cur_ar = 48000;
                    cur_ch = 2;
                }
                "width" if in_video => {
                    if let Ok(w) = v.parse::<u32>() {
                        width = w;
                    }
                }
                "height" if in_video => {
                    if let Ok(h) = v.parse::<u32>() {
                        height = h;
                    }
                }
                "r_frame_rate" if in_video => {
                    if let Some((num_s, den_s)) = v.split_once('/') {
                        let num: u32 = num_s.parse().unwrap_or(30);
                        let den: u32 = den_s.parse().unwrap_or(1);
                        if num > 0 && den > 0 {
                            fps_num = num;
                            fps_den = den;
                        }
                    }
                }
                "nb_frames" if in_video => {
                    if let Ok(n) = v.parse::<u32>() {
                        nb_frames = n;
                    }
                }
                "sample_rate" if in_audio => {
                    if let Ok(sr) = v.parse::<u32>() {
                        cur_ar = sr;
                    }
                }
                "channels" if in_audio => {
                    if let Ok(c) = v.parse::<u8>() {
                        cur_ch = c;
                    }
                }
                "duration" => {
                    if let Ok(d) = v.parse::<f64>() {
                        duration_secs = d;
                    }
                }
                _ => {}
            }
        }
    }

    if in_audio {
        let tid = audio_tracks.len() as u32;
        audio_tracks.push(BinkAudioTrack {
            track_id: tid,
            sample_rate: cur_ar,
            channels: cur_ch,
            is_dct: true,
            raw_flags: 0,
        });
    }

    if nb_frames == 0 && duration_secs > 0.0 {
        let fps = fps_num as f64 / fps_den as f64;
        nb_frames = (duration_secs * fps).round() as u32;
    }
    if nb_frames == 0 {
        nb_frames = 600;
    }

    BinkHeader {
        magic: *b"MP4v",
        file_size: (width as u64 * height as u64 * 2) * nb_frames.max(1) as u64,
        frame_count: nb_frames.max(1),
        largest_frame_size: 65536,
        width,
        height,
        fps_num,
        fps_den,
        video_flags: 0,
        audio_tracks,
        indexed_frames: nb_frames as usize,
    }
}

/// Probes an MP4 or Bink file using `ffprobe` to extract dimension, framerate, and duration metadata.
pub fn probe_video_container(path: impl AsRef<Path>) -> Result<BinkHeader, AssetError> {
    let path_ref = path.as_ref();
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,width,height,r_frame_rate,nb_frames,sample_rate,channels:format=duration",
            "-of",
            "default=noprint_wrappers=1",
            &path_ref.to_string_lossy(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output();

    let output =
        out.map_err(|e| AssetError::InvalidData(format!("Failed to execute ffprobe: {e}")))?;
    if !output.status.success() {
        return Err(AssetError::InvalidData(format!(
            "ffprobe exited with failure on {}",
            path_ref.display()
        )));
    }

    let text = String::from_utf8_lossy(&output.stdout);
    Ok(parse_ffprobe_output(&text))
}

/// Metadata for an audio stream embedded inside a `.bik` container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinkAudioTrack {
    /// Track identifier (e.g. `0`, `1`, `2`, `3`).
    pub track_id: u32,
    /// Audio sample rate in Hz (typically `48000` or `44100`).
    pub sample_rate: u32,
    /// Number of audio channels (`1` = mono, `2` = stereo).
    pub channels: u8,
    /// Whether Bink Audio DCT (vs RDFT) encoding is enabled (`flags & 0x1000 != 0`).
    pub is_dct: bool,
    /// Raw 16-bit audio flags word from the Bink header.
    pub raw_flags: u16,
}

/// Parsed Bink Video (`.bik`) header metadata and frame offset index.
#[derive(Debug, Clone, PartialEq)]
pub struct BinkHeader {
    /// 4-byte magic identifier (typically `*b"BIKi"` in Silent Hill 2).
    pub magic: [u8; 4],
    /// Total file size in bytes (header `file_size + 8`).
    pub file_size: u64,
    /// Total number of video frames in the cutscene.
    pub frame_count: u32,
    /// Largest frame payload size in bytes.
    pub largest_frame_size: u32,
    /// Coded video width in pixels (e.g. `640`, `704`, or `1920`).
    pub width: u32,
    /// Coded video height in pixels (e.g. `384`, `480`, `1080`, or `1230`).
    pub height: u32,
    /// Video framerate numerator.
    pub fps_num: u32,
    /// Video framerate denominator.
    pub fps_den: u32,
    /// Bink video bitflags.
    pub video_flags: u32,
    /// Embedded Bink audio track descriptors.
    pub audio_tracks: Vec<BinkAudioTrack>,
    /// Number of frame offsets parsed from the seek table.
    pub indexed_frames: usize,
}

impl BinkHeader {
    /// Returns the exact floating-point framerate in frames per second (e.g. `59.94006` or `29.97003`).
    pub fn fps(&self) -> f64 {
        if self.fps_den == 0 {
            29.97
        } else {
            self.fps_num as f64 / self.fps_den as f64
        }
    }

    /// Returns the total cutscene playback duration in seconds.
    pub fn duration_secs(&self) -> f64 {
        let fps = self.fps();
        if fps <= 0.0 {
            0.0
        } else {
            self.frame_count as f64 / fps
        }
    }

    /// Returns `true` if this Bink file is an SH2:EE 1080p (`1920x1080` or `1920x1230`) high-definition FMV.
    pub fn is_hd_enhanced(&self) -> bool {
        self.width >= 1280 || self.fps() >= 50.0
    }

    /// Returns the active vertical crop region `(y_offset_px, active_height_px)` for presentation.
    ///
    /// SH2:EE encodes several 16:9 widescreen FMVs at `1920x1230` (where the active 16:9 image
    /// occupies the center `1920x1080` band and the top/bottom 75px bands are reserved for
    /// below-frame subtitle rendering). Similarly, vanilla PC encodes 16:9 FMVs inside `640x384`
    /// or `640x480` frames.
    pub fn active_16_9_crop(&self) -> (u32, u32) {
        if self.width == 1920 && self.height == 1230 {
            let active_h = 1080;
            let y_off = (self.height - active_h) / 2; // 75px top and bottom
            (y_off, active_h)
        } else {
            (0, self.height)
        }
    }

    /// Converts an active video frame index into the equivalent NTSC `29.97` FPS base frame index
    /// used by Silent Hill 2's subtitle timing tables (`Patches/FmvSubtitles.cpp`:
    /// `subtitle_frame = frame_index * (29.97 / video_fps)`).
    pub fn subtitle_ntsc_frame(&self, video_frame: u32) -> u32 {
        const NTSC_BASE_FPS: f64 = 29.97;
        let fps = self.fps();
        if fps <= 0.0 {
            return video_frame;
        }
        ((video_frame as f64) * (NTSC_BASE_FPS / fps)).round() as u32
    }
}

/// Parses a Bink Video (`.bik`) header and audio track table from the leading bytes of a file or buffer.
pub fn parse_bink_header(data: &[u8]) -> Result<BinkHeader, AssetError> {
    if data.len() < 44 {
        return Err(AssetError::BufferUnderflow {
            required: 44,
            available: data.len(),
        });
    }

    let magic: [u8; 4] = [data[0], data[1], data[2], data[3]];
    if !BINK_MAGICS.contains(&&magic) {
        return Err(AssetError::InvalidMagic {
            expected: b"BIKi",
            found: magic.to_vec(),
        });
    }

    let file_size = u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as u64 + 8;
    let frame_count = u32::from_le_bytes([data[8], data[9], data[10], data[11]]);
    let largest_frame_size = u32::from_le_bytes([data[12], data[13], data[14], data[15]]);
    let width = u32::from_le_bytes([data[20], data[21], data[22], data[23]]);
    let height = u32::from_le_bytes([data[24], data[25], data[26], data[27]]);
    let fps_num = u32::from_le_bytes([data[28], data[29], data[30], data[31]]);
    let fps_den = u32::from_le_bytes([data[32], data[33], data[34], data[35]]);
    let video_flags = u32::from_le_bytes([data[36], data[37], data[38], data[39]]);
    let audio_track_count = u32::from_le_bytes([data[40], data[41], data[42], data[43]]) as usize;

    if width == 0 || height == 0 || frame_count == 0 || fps_num == 0 || fps_den == 0 {
        return Err(AssetError::MalformedHeader(
            "Bink header contains zero dimensions, frame count, or framerate",
        ));
    }

    if audio_track_count > 32 {
        return Err(AssetError::MalformedHeader(
            "Bink header audio_track_count exceeds sanity limit (32)",
        ));
    }

    let tracks_meta_end = 44 + audio_track_count * 12;
    let mut audio_tracks = Vec::with_capacity(audio_track_count);

    if data.len() >= tracks_meta_end {
        let sr_flags_base = 44 + audio_track_count * 4;
        let ids_base = 44 + audio_track_count * 8;

        for i in 0..audio_track_count {
            let sf_ofs = sr_flags_base + i * 4;
            let id_ofs = ids_base + i * 4;
            let sample_rate = u16::from_le_bytes([data[sf_ofs], data[sf_ofs + 1]]) as u32;
            let raw_flags = u16::from_le_bytes([data[sf_ofs + 2], data[sf_ofs + 3]]);
            let track_id = u32::from_le_bytes([
                data[id_ofs],
                data[id_ofs + 1],
                data[id_ofs + 2],
                data[id_ofs + 3],
            ]);

            let channels = if (raw_flags & 0x2000) != 0 { 2 } else { 1 };
            let is_dct = (raw_flags & 0x1000) != 0;

            audio_tracks.push(BinkAudioTrack {
                track_id,
                sample_rate,
                channels,
                is_dct,
                raw_flags,
            });
        }
    }

    let index_table_bytes = (frame_count as usize + 1) * 4;
    let indexed_frames = if data.len() >= tracks_meta_end + index_table_bytes {
        frame_count as usize
    } else {
        data.len().saturating_sub(tracks_meta_end) / 4
    };

    Ok(BinkHeader {
        magic,
        file_size,
        frame_count,
        largest_frame_size,
        width,
        height,
        fps_num,
        fps_den,
        video_flags,
        audio_tracks,
        indexed_frames,
    })
}

/// Reads and parses the video header from a `.bik` or `.mp4` file on disk.
pub fn parse_bink_file_header(path: impl AsRef<Path>) -> Result<BinkHeader, AssetError> {
    let path_ref = path.as_ref();
    let mut file = fs::File::open(path_ref)?;
    let mut buf = vec![0u8; 65536];
    let n = file.read(&mut buf)?;
    buf.truncate(n);

    if is_mp4_header(&buf)
        || path_ref
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("mp4"))
    {
        return probe_video_container(path_ref);
    }

    parse_bink_header(&buf)
}

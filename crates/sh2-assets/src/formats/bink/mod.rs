//! Bink Video (`.bik`) container header parser, subtitle table, and FMV stream decoder.
//!
//! # Bink Video (`BIKi` / `BIKf` / `BIKg` / `BIKh`) Binary Header Layout
//! Silent Hill 2 (both Vanilla PC Restless Dreams in `data/movie/*.bik` and SH2:EE 1080p60 packs
//! in `sh2e/movie/*.bik`) uses RAD Game Tools Bink Video containers.
//!
//! | Offset | Type | Field | Description |
//! |--------|------|-------|-------------|
//! | `0x00` | `[u8; 4]` | `magic` | `"BIKf"`, `"BIKg"`, `"BIKh"`, or `"BIKi"` |
//! | `0x04` | `u32` | `file_size` | File size in bytes minus 8 |
//! | `0x08` | `u32` | `frame_count` | Total number of video frames |
//! | `0x0C` | `u32` | `largest_frame_size` | Largest single frame payload in bytes |
//! | `0x10` | `u32` | `internal_frame_count` | Duplicate / internal frame count |
//! | `0x14` | `u32` | `width` | Video frame width in pixels (e.g. `640` or `1920`) |
//! | `0x18` | `u32` | `height` | Video frame height in pixels (e.g. `384`, `480`, `1080`, `1230`) |
//! | `0x1C` | `u32` | `fps_num` | Framerate numerator (e.g. `2997` for 59.94/29.97 fps) |
//! | `0x20` | `u32` | `fps_den` | Framerate denominator (e.g. `50` for 59.94 fps, `100` for 29.97 fps) |
//! | `0x24` | `u32` | `video_flags` | Bink video flags (alpha, interlacing, etc.) |
//! | `0x28` | `u32` | `audio_track_count` | Number of embedded Bink Audio (`binkaudio_dct` / `binkaudio_rdft`) tracks |
//!
//! Followed by `audio_track_count` audio descriptor blocks (`4 * N` bytes max packet lengths,
//! `4 * N` bytes `(u16 sample_rate, u16 flags)`, and `4 * N` bytes track IDs) and the frame offset index table.

mod audio;
mod header;
mod subtitles_retail;
mod subtitles_static;
mod video;
mod yuv;

#[cfg(test)]
mod tests;

pub use audio::{decode_bink_audio_pcm, decode_bink_audio_track, BinkAudioStream, DecodedFmvAudio};
pub use header::{
    is_mp4_header, parse_bink_file_header, parse_bink_header, parse_ffprobe_output,
    probe_video_container, BinkAudioTrack, BinkHeader, BINK_MAGICS, MP4_FTYP_MAGIC,
};
pub use subtitles_retail::{
    active_subtitle_text, active_subtitle_text_for_language,
    active_subtitle_text_for_language_with_sh2ee, game_root_from_movie_path, load_retail_subtitles,
    load_retail_subtitles_for_language, load_retail_subtitles_for_language_with_sh2ee,
    parse_mes_messages, retail_messages_available, RetailSubtitleCue, RetailSubtitleTable,
    RETAIL_FMV_SUBTITLES,
};
pub use subtitles_static::{active_subtitle_for_frame, fmv_subtitles_for_movie, FmvSubtitleCue};
pub use video::BinkVideoStream;
pub use yuv::{Yuv420Frame, Yuv420FrameRef};

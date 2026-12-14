//! Headless sweep of all 21 retail `.bik` FMV files, multi-track `BinkAudioStream` probing,
//! and all 9×6 `RETAIL_FMV_SUBTITLES` (`SH2-291`).
//!
//! - Fast-path (default): verifies `is_ffmpeg_backed() == true`, decodes frame `0`, seeks to
//!   `duration - 1.0s`, and drains to clean EOF (`None`), plus probes all audio tracks.
//! - Nightly full-decode path (`SH2_SWEEP_FULL_BIK=1`): decodes every frame of all 21 `.bik`
//!   files to exact EOF.

use std::path::{Path, PathBuf};
use std::time::Instant;

use sh2_assets::formats::bink::{
    active_subtitle_text_for_language, load_retail_subtitles_for_language, parse_bink_file_header,
    BinkAudioStream, BinkVideoStream, Yuv420Frame, RETAIL_FMV_SUBTITLES,
};
use sh2_debug::FMV_CATALOG;

use crate::{is_full_bik_sweep, require_retail_root, RETAIL_LANGUAGES};

fn resolve_bik_path(root: &Path, filename: &str) -> PathBuf {
    let data_path = root.join("data/movie").join(filename);
    if data_path.is_file() {
        return data_path;
    }
    let ee_path = root.join("sh2e/movie").join(filename);
    if ee_path.is_file() {
        return ee_path;
    }
    panic!("Retail .bik file not found: {filename} under data/movie or sh2e/movie");
}

#[test]
fn sweep_all_retail_bik_fmvs_video_audio_and_subtitles() {
    let Some(root) = require_retail_root() else {
        return;
    };
    let t0 = Instant::now();
    let full_decode = is_full_bik_sweep();

    assert_eq!(FMV_CATALOG.len(), 21, "Expected 21 cataloged .bik FMVs");

    let mut total_frames_decoded = 0usize;
    let mut total_audio_tracks_probed = 0usize;

    for entry in FMV_CATALOG {
        let bik_path = resolve_bik_path(&root, entry.filename);
        let mut stream = BinkVideoStream::open(&bik_path)
            .unwrap_or_else(|e| panic!("BinkVideoStream::open({}) failed: {e}", entry.filename));

        assert!(
            stream.is_ffmpeg_backed(),
            "{}: BinkVideoStream fell back to synthetic color bars (ffmpeg missing or failed)",
            entry.filename
        );

        let header = stream.header.clone();
        assert!(
            header.width > 0 && header.height > 0 && header.frame_count > 0 && header.fps() > 0.0,
            "{}: invalid BinkHeader {:?}",
            entry.filename,
            header
        );

        let expected_y = (header.width as usize) * (header.height as usize);
        let expected_uv =
            (header.width as usize).div_ceil(2) * (header.height as usize).div_ceil(2);
        assert_eq!(
            Yuv420Frame::expected_byte_len(header.width, header.height),
            expected_y + 2 * expected_uv
        );

        if full_decode {
            let mut decoded = 0u32;
            while let Some(frame) = stream.next_frame_ref() {
                assert_eq!(frame.y_plane.len(), expected_y);
                assert_eq!(frame.u_plane.len(), expected_uv);
                assert_eq!(frame.v_plane.len(), expected_uv);
                decoded += 1;
                if decoded > header.frame_count + 16 {
                    panic!(
                        "{}: exceeded frame_count ({}) without EOF",
                        entry.filename, header.frame_count
                    );
                }
            }
            assert!(
                decoded > 0,
                "{}: full decode yielded 0 frames",
                entry.filename
            );
            total_frames_decoded += decoded as usize;
        } else {
            // Fast-path: decode frame 0, then tail-seek to (duration - 1.0s) and drain to clean EOF.
            let frame0 = stream
                .next_frame_ref()
                .unwrap_or_else(|| panic!("{}: failed to decode frame 0", entry.filename));
            assert_eq!(frame0.y_plane.len(), expected_y);
            assert_eq!(frame0.u_plane.len(), expected_uv);
            assert_eq!(frame0.v_plane.len(), expected_uv);
            total_frames_decoded += 1;

            let tail_sec = (header.duration_secs() - 1.0).max(0.0);
            stream.seek_seconds(tail_sec);
            assert!(
                stream.is_ffmpeg_backed(),
                "{}: seek_seconds({tail_sec:.2}) lost ffmpeg backing",
                entry.filename
            );

            let max_tail_frames = (header.fps().ceil() as u32) * 3 + 32;
            let mut tail_decoded = 0u32;
            while let Some(frame) = stream.next_frame_ref() {
                assert_eq!(frame.y_plane.len(), expected_y);
                assert_eq!(frame.u_plane.len(), expected_uv);
                assert_eq!(frame.v_plane.len(), expected_uv);
                tail_decoded += 1;
                if tail_decoded > max_tail_frames {
                    panic!(
                        "{}: tail drain exceeded {max_tail_frames} frames without clean EOF",
                        entry.filename
                    );
                }
            }
            assert!(
                tail_decoded > 0,
                "{}: tail seek to {tail_sec:.2}s yielded 0 frames before EOF",
                entry.filename
            );
            total_frames_decoded += tail_decoded as usize;
        }

        // Probe every audio track via BinkAudioStream (covers multi-track end/end_dog/open/murder).
        for track_idx in 0..header.audio_tracks.len() {
            let mut audio =
                BinkAudioStream::open(&bik_path, &header, track_idx).unwrap_or_else(|e| {
                    panic!(
                        "{} track {track_idx}: BinkAudioStream::open failed: {e}",
                        entry.filename
                    )
                });
            assert!(
                audio.sample_rate() >= 44_100,
                "{} track {track_idx}: unexpected sample_rate {}",
                entry.filename,
                audio.sample_rate()
            );
            let mut pcm = [(0.0f32, 0.0f32); 1024];
            let read_n = audio.read_frames(&mut pcm);
            assert!(
                read_n > 0,
                "{} track {track_idx}: BinkAudioStream yielded 0 PCM frames",
                entry.filename
            );
            assert!(
                pcm[..read_n]
                    .iter()
                    .all(|&(l, r)| l.is_finite() && r.is_finite()),
                "{} track {track_idx}: non-finite PCM sample",
                entry.filename
            );
            audio.close();
            total_audio_tracks_probed += 1;
        }
    }

    // Verify all 9 RETAIL_FMV_SUBTITLES × 6 languages.
    assert_eq!(
        RETAIL_FMV_SUBTITLES.len(),
        9,
        "Expected 9 retail FMV subtitle tables"
    );
    let mut total_cues_verified = 0usize;
    for table in RETAIL_FMV_SUBTITLES {
        let bik_path = resolve_bik_path(&root, &format!("{}.bik", table.movie));
        let header = parse_bink_file_header(&bik_path)
            .unwrap_or_else(|e| panic!("parse {}.bik header: {e}", table.movie));
        for lang in RETAIL_LANGUAGES {
            let cues =
                load_retail_subtitles_for_language(&root, table.movie, lang).unwrap_or_else(|| {
                    panic!(
                        "RETAIL_FMV_SUBTITLES '{}': missing cues for language '{lang}'",
                        table.movie
                    )
                });
            assert_eq!(
                cues.len(),
                table.frames.len(),
                "'{}' lang '{lang}': cue count mismatch",
                table.movie
            );
            for cue in &cues {
                assert!(
                    !cue.text.trim().is_empty(),
                    "'{}' lang '{lang}': empty subtitle cue at {}..{}",
                    table.movie,
                    cue.start_ntsc_frame,
                    cue.end_ntsc_frame
                );
                assert!(cue.start_ntsc_frame < cue.end_ntsc_frame);
            }
            // Verify midpoint lookup of first cue via active_subtitle_text_for_language.
            let first = &cues[0];
            let mid_ntsc = (first.start_ntsc_frame + first.end_ntsc_frame) / 2 + 1;
            let video_frame = ((mid_ntsc as f64) * (header.fps() / 29.97)).round() as u32;
            let active = active_subtitle_text_for_language(
                table.movie,
                &header,
                video_frame,
                Some(&bik_path),
                lang,
            );
            assert_eq!(
                active.as_deref(),
                Some(first.text.as_str()),
                "'{}' lang '{lang}': active_subtitle_text_for_language mismatch at ntsc={mid_ntsc}",
                table.movie
            );
            total_cues_verified += cues.len();
        }
    }

    eprintln!(
        "[SH2-291 .bik] Verified 21 FMVs (full_decode={full_decode}, frames={total_frames_decoded}, \
         audio_tracks={total_audio_tracks_probed}, subtitle_cues={total_cues_verified}) in {:.2}s",
        t0.elapsed().as_secs_f64()
    );
}

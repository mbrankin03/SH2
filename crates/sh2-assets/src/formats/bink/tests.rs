use super::*;
use std::path::Path;

#[test]
fn test_parse_synthetic_bink_header_and_subtitle_scaling() {
    let mut raw = vec![0u8; 128];
    raw[0..4].copy_from_slice(b"BIKi");
    raw[4..8].copy_from_slice(&6310272u32.to_le_bytes()); // file_size - 8
    raw[8..12].copy_from_slice(&261u32.to_le_bytes()); // 261 frames
    raw[12..16].copy_from_slice(&40000u32.to_le_bytes());
    raw[16..20].copy_from_slice(&261u32.to_le_bytes());
    raw[20..24].copy_from_slice(&1920u32.to_le_bytes()); // width = 1920
    raw[24..28].copy_from_slice(&1230u32.to_le_bytes()); // height = 1230
    raw[28..32].copy_from_slice(&2997u32.to_le_bytes()); // fps_num = 2997
    raw[32..36].copy_from_slice(&50u32.to_le_bytes()); // fps_den = 50 (59.94 fps)
    raw[36..40].copy_from_slice(&0u32.to_le_bytes());
    raw[40..44].copy_from_slice(&1u32.to_le_bytes()); // 1 audio track
    raw[44..48].copy_from_slice(&145920u32.to_le_bytes()); // max packet
    raw[48..50].copy_from_slice(&48000u16.to_le_bytes()); // 48000 Hz
    raw[50..52].copy_from_slice(&0x7000u16.to_le_bytes()); // stereo + DCT
    raw[52..56].copy_from_slice(&0u32.to_le_bytes()); // track ID 0

    let hdr = parse_bink_header(&raw).expect("Should parse valid BIKi header");
    assert_eq!(hdr.magic, *b"BIKi");
    assert_eq!(hdr.width, 1920);
    assert_eq!(hdr.height, 1230);
    assert_eq!(hdr.frame_count, 261);
    assert!((hdr.fps() - 59.94).abs() < 0.01);
    assert!(hdr.is_hd_enhanced());
    assert_eq!(hdr.active_16_9_crop(), (75, 1080));
    assert_eq!(hdr.audio_tracks.len(), 1);
    assert_eq!(hdr.audio_tracks[0].sample_rate, 48000);
    assert_eq!(hdr.audio_tracks[0].channels, 2);
    assert!(hdr.audio_tracks[0].is_dct);

    // At 59.94 FPS, frame 200 corresponds to frame 100 in NTSC 29.97 FPS subtitle timing
    assert_eq!(hdr.subtitle_ntsc_frame(200), 100);
    assert_eq!(
        active_subtitle_for_frame("murder", &hdr, 200),
        Some("Are you taping again?\nC'mon...")
    );
}

#[test]
fn test_synthetic_yuv420_frame_bt601_color_bars() {
    let frame = Yuv420Frame::generate_synthetic_test_frame(640, 480, 0);
    assert_eq!(frame.y_plane.len(), 640 * 480);
    assert_eq!(frame.u_plane.len(), 320 * 240);
    assert_eq!(frame.v_plane.len(), 320 * 240);

    // Bar 0 (leftmost, x=20, y=50) is White (255, 255, 255)
    let white_px = frame.sample_rgba_bt601(20, 50);
    assert!(white_px[0] > 245 && white_px[1] > 245 && white_px[2] > 245);

    // Bar 7 (rightmost, x=620, y=50) is Black (0, 0, 0)
    let black_px = frame.sample_rgba_bt601(620, 50);
    assert!(black_px[0] < 10 && black_px[1] < 10 && black_px[2] < 10);
}

#[test]
fn test_synthetic_bink_stream_reports_not_ffmpeg_backed() {
    let header = BinkHeader {
        magic: *b"BIKi",
        file_size: 0,
        frame_count: 10,
        largest_frame_size: 0,
        indexed_frames: 10,
        width: 640,
        height: 480,
        fps_num: 30,
        fps_den: 1,
        video_flags: 0,
        audio_tracks: Vec::new(),
    };
    let stream = BinkVideoStream::new_synthetic(header);
    assert!(!stream.is_ffmpeg_backed());
}

#[test]
fn test_parse_mes_synthetic() {
    // 1 message at word offset 2: control word, "Hi" (0x28 0x49 -> 'H','i'), ff fd, "A", ff ff
    let mut d = vec![1, 0, 2, 0, 0x00, 0x80];
    d.extend_from_slice(&[0x28, 0x49, 0xff, 0xfd, 0x21, 0xff, 0xff, 0x00]);
    assert_eq!(parse_mes_messages(&d), vec!["Hi\nA".to_string()]);
}

#[test]
fn test_retail_tables_are_sorted_and_nonempty() {
    for t in RETAIL_FMV_SUBTITLES {
        assert!(!t.frames.is_empty());
        assert!(t.frames.iter().all(|&(s, e)| s < e));
        assert!(t.frames.windows(2).all(|w| w[0].1 <= w[1].0));
    }
}

#[test]
fn test_retail_subtitles_when_rip_present() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    if !retail_messages_available(&root) {
        return; // retail assets absent (CI)
    }
    let cues = load_retail_subtitles(&root, "deai").expect("deai cues");
    assert_eq!(cues.len(), 9);
    assert_eq!(cues[0].text, "Mary?");
    assert_eq!(cues[7].text, "My name... is Maria.");
    assert!(load_retail_subtitles(&root, "toilet").is_none());

    // `SH2-544`: strict Vanilla (`prefer_sh2ee = false`) still loads retail `data/etc/message`
    // without consulting `sh2e/etc/message`.
    let vanilla_cues = load_retail_subtitles_for_language_with_sh2ee(&root, "deai", 'e', false)
        .expect("vanilla deai cues");
    assert_eq!(vanilla_cues.len(), 9);
}

#[test]
fn test_parse_ffprobe_output_ignores_audio_nb_frames_regression_sh2_148() {
    // Exact ffprobe output structure from `toilet_4k_master.mp4` where the audio
    // stream's `nb_frames=503` (FLAC packets) previously overwrote video `nb_frames=602`.
    let ffprobe_text = "\
codec_type=video
width=3840
height=2160
r_frame_rate=2997/100
nb_frames=602
codec_type=audio
sample_rate=48000
channels=2
r_frame_rate=0/0
nb_frames=503
duration=20.120000
";
    let hdr = parse_ffprobe_output(ffprobe_text);
    assert_eq!(hdr.width, 3840);
    assert_eq!(hdr.height, 2160);
    assert_eq!(hdr.fps_num, 2997);
    assert_eq!(hdr.fps_den, 100);
    assert_eq!(hdr.frame_count, 602);
    assert_eq!(hdr.indexed_frames, 602);
    assert_eq!(hdr.audio_tracks.len(), 1);
    assert_eq!(hdr.audio_tracks[0].sample_rate, 48000);
    assert_eq!(hdr.audio_tracks[0].channels, 2);
}

#[test]
fn test_bink_yuv420_frame_ref_zero_copy_synthetic_and_retail() {
    let synth_hdr = BinkHeader {
        magic: *b"BIKi",
        file_size: 64 * 64 * 3,
        frame_count: 3,
        largest_frame_size: 4096,
        width: 64,
        height: 64,
        fps_num: 30,
        fps_den: 1,
        video_flags: 0,
        audio_tracks: Vec::new(),
        indexed_frames: 3,
    };
    let mut synth = BinkVideoStream::new_synthetic(synth_hdr);
    let f0 = synth.next_frame_ref().expect("synthetic frame 0");
    assert_eq!((f0.width, f0.height, f0.frame_index), (64, 64, 0));
    assert_eq!(f0.y_plane.len(), 64 * 64);
    assert_eq!(f0.u_plane.len(), 32 * 32);
    assert_eq!(f0.v_plane.len(), 32 * 32);
    let cur = synth.current_frame_ref().expect("current_frame_ref");
    assert_eq!(cur.frame_index, 0);

    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    let vanilla_toilet = root.join("data/movie/toilet.bik");
    if vanilla_toilet.exists() {
        let mut stream =
            BinkVideoStream::open(&vanilla_toilet).expect("Failed to open data/movie/toilet.bik");
        let w = stream.header.width as usize;
        let h = stream.header.height as usize;
        let cw = w.div_ceil(2);
        let ch = h.div_ceil(2);
        let y_ptr = {
            let frame_ref = stream
                .next_frame_ref()
                .expect("first frame_ref from retail toilet.bik");
            assert_eq!(frame_ref.frame_index, 0);
            assert_eq!(frame_ref.y_plane.len(), w * h);
            assert_eq!(frame_ref.u_plane.len(), cw * ch);
            assert_eq!(frame_ref.v_plane.len(), cw * ch);
            frame_ref.y_plane.as_ptr()
        };
        // Zero-copy guarantee: Y plane points directly into `scratch_buf`, and `current_frame` is never allocated.
        assert!(std::ptr::eq(y_ptr, stream.scratch_buf.as_ptr()));
        assert!(stream.current_frame.is_none());
    }
}

#[test]
fn test_toilet_bik_decodes_all_frames_to_true_eof() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    let vanilla_toilet = root.join("data/movie/toilet.bik");
    if vanilla_toilet.exists() {
        let mut stream =
            BinkVideoStream::open(&vanilla_toilet).expect("Failed to open data/movie/toilet.bik");
        assert_eq!(stream.header.frame_count, 601);
        let mut count = 0u32;
        while let Some(frame) = stream.next_frame() {
            assert_eq!(frame.frame_index, count);
            count += 1;
        }
        assert_eq!(
            count, 601,
            "data/movie/toilet.bik must decode all 601 frames"
        );
        assert!(stream.next_frame().is_none());
    }

    let sh2ee_toilet = root.join("sh2e/movie/toilet.bik");
    if sh2ee_toilet.exists() {
        let mut stream =
            BinkVideoStream::open(&sh2ee_toilet).expect("Failed to open sh2e/movie/toilet.bik");
        assert_eq!(stream.header.frame_count, 1203);
        let mut count = 0u32;
        while let Some(frame) = stream.next_frame() {
            assert_eq!(frame.frame_index, count);
            count += 1;
        }
        assert_eq!(
            count, 1203,
            "sh2e/movie/toilet.bik must decode all 1203 frames"
        );
        assert!(stream.next_frame().is_none());
    }

    let vsr_toilet = std::env::var_os("SH2_4K_FMV_DIR")
        .map(|dir| std::path::PathBuf::from(dir).join("toilet_4k_master.mp4"))
        .into_iter()
        .chain([
            std::path::PathBuf::from("mods/4k_vsr_fmvs/toilet_4k_master.mp4"),
            std::path::PathBuf::from("../../mods/4k_vsr_fmvs/toilet_4k_master.mp4"),
            std::path::PathBuf::from(
                "../../../../Documents/SH2-Port/tools/vsr_pipeline/output/toilet_4k_master.mp4",
            ),
        ])
        .find(|p| p.is_file());
    if let Some(vsr_toilet) = vsr_toilet {
        let hdr =
            parse_bink_file_header(&vsr_toilet).expect("Failed to probe toilet_4k_master.mp4");
        assert_eq!(hdr.width, 3840);
        assert_eq!(hdr.height, 2160);
        assert_eq!(
            hdr.frame_count, 602,
            "toilet_4k_master.mp4 must report 602 video frames"
        );
    }
}

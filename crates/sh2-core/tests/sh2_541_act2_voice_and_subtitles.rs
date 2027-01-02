//! Golden-vector and retail-asset regression tests for `SH2-541`:
//! - All 16 Act 2A + `fukatsu_d` `voice.afs` `stream_no`/`stream_start`/`msg_start` bindings
//!   verified 1:1 against `sh2pc.exe` `.data` (`0x008cc990..0x008d4690`).
//! - All 7 newly wired Act 2 `adr_msg_time` subtitle tables (`edi_korosu_c`, `edi_korosu_e`,
//!   `mar_2dead`, `killer_edi_3`, `killer_edi_4`, `boat2`, `fukatsu_d`).
//! - 5-step `SEQ_EDI_KOROSU` (`edi_korosu_a` silent -> `korosu_a.bik` -> `edi_korosu_c` `60008`
//!   -> `korosu_b.bik` -> `edi_korosu_e` `60009`) and `demo_no = 97` (`fukatsu_d`) deduplication.
//! - Retail `voice.afs` non-empty stream resolution and `.mes` bounds verification across all
//!   `ACT2A_DRAMA_DEMO_CATALOG` and `ACT2B_DRAMA_DEMO_CATALOG` entries.

use std::path::PathBuf;

use sh2_assets::formats::mes::parse_mes;
use sh2_assets::formats::sound::parse_afs_index;
use sh2_core::cutscene::{
    drama_demo_catalog_get, drama_demo_catalog_len, find_drama_demo_by_id,
    sequence_chain_for_demo_no, CutsceneSequenceStep, ACT2A_DRAMA_DEMO_CATALOG,
    ACT2B_DRAMA_DEMO_CATALOG,
};

fn retail_root() -> Option<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir.parent()?.parent()?;
    let root = workspace_root.join("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    root.exists().then_some(root)
}

#[test]
fn sh2_541_act2_stream_bindings_and_subtitles_match_sh2pc_data() {
    // `(id, demo_no, stream_no, stream_start, msg_start, subtitle_len, anm_frame_offset)`
    let expected: &[(&str, u16, i32, i16, u16, usize, u16)] = &[
        ("jump1", 53, 60062, 0, 0, 0, 0),
        ("ido", 54, 0, 0, 0, 0, 0),
        ("jump2", 55, 60063, 0, 0, 0, 0),
        ("edi_korosu", 56, 0, 0, 0, 0, 0),
        ("edi_korosu_c", 56, 60008, 0, 15, 10, 491),
        ("edi_korosu_e", 56, 60009, 0, 33, 5, 1302),
        ("jump3", 57, 60064, 0, 0, 0, 0),
        ("5f_start", 58, 0, 0, 0, 0, 0),
        ("jump4", 59, 60065, 0, 0, 0, 0),
        ("6f_start", 60, 0, 0, 0, 0, 0),
        ("jump5", 61, 60066, 0, 0, 0, 0),
        ("7f_start", 62, 0, 0, 0, 0, 0),
        ("ikiteruka_1", 63, 60092, 278, 3, 10, 0),
        ("ikiteruka_2", 64, 60093, 6, 31, 6, 1218),
        ("harigane", 65, 60056, 0, 0, 0, 0),
        ("agl_himei", 66, 0, 0, 0, 0, 0),
        ("kubitsuri", 69, 60077, 38, 0, 0, 0),
        ("kaiten", 70, 60121, 0, 0, 0, 0),
        ("mar_2dead", 71, 60096, 88, 21, 6, 0),
        ("killer_edi_2", 73, 60071, 0, 0, 0, 0),
        ("killer_edi_3", 74, 60072, 0, 22, 18, 0),
        ("killer_edi_4", 75, 60073, 18, 40, 5, 0),
        ("boat1", 76, 60133, 0, 0, 0, 0),
        ("boat2", 77, 60134, 0, 0, 1, 0),
        ("fukatsu_d", 97, 60012, 0, 2, 9, 0),
    ];

    for &(id, demo_no, stream_no, stream_start, msg_start, sub_len, anm_off) in expected {
        let info = find_drama_demo_by_id(id)
            .unwrap_or_else(|| panic!("expected catalog entry `{id}` (demo {demo_no})"));
        assert_eq!(info.demo_no, demo_no, "{id}: demo_no");
        assert_eq!(info.stream_no, stream_no, "{id}: stream_no");
        assert_eq!(info.stream_start, stream_start, "{id}: stream_start");
        assert_eq!(info.msg_start, msg_start, "{id}: msg_start");
        assert_eq!(info.subtitle_windows.len(), sub_len, "{id}: subtitle_len");
        assert_eq!(info.anm_frame_offset, anm_off, "{id}: anm_frame_offset");
        for (i, w) in info.subtitle_windows.iter().enumerate() {
            assert_eq!(w.msg_offset, i as u16, "{id} window {i} msg_offset");
            assert!(
                w.start_frame < w.end_frame,
                "{id} window {i} invalid range [{}, {})",
                w.start_frame,
                w.end_frame
            );
        }
    }
}

#[test]
fn sh2_541_seq_edi_korosu_five_step_and_fukatsu_d_deduplicated() {
    assert_eq!(
        sequence_chain_for_demo_no(56),
        &[
            CutsceneSequenceStep::InEngineDemo { demo_no: 56 },
            CutsceneSequenceStep::FmvMovie {
                movie_id: "korosu_a",
            },
            CutsceneSequenceStep::InEngineDemoById {
                demo_no: 56,
                id: "edi_korosu_c",
            },
            CutsceneSequenceStep::FmvMovie {
                movie_id: "korosu_b",
            },
            CutsceneSequenceStep::InEngineDemoById {
                demo_no: 56,
                id: "edi_korosu_e",
            },
        ]
    );

    // `demo_no = 97` (`fukatsu_d`) must live solely in `ACT2B_DRAMA_DEMO_CATALOG` (zero duplicate in Act 2A).
    assert!(
        ACT2A_DRAMA_DEMO_CATALOG.iter().all(|d| d.demo_no != 97),
        "demo_no = 97 (fukatsu_d) must not be duplicated in ACT2A_DRAMA_DEMO_CATALOG"
    );
    let total_fukatsu = (0..drama_demo_catalog_len())
        .filter_map(drama_demo_catalog_get)
        .filter(|d| d.demo_no == 97)
        .count();
    assert_eq!(
        total_fukatsu, 1,
        "demo_no = 97 (fukatsu_d) must appear exactly once in unified catalog"
    );
}

#[test]
fn sh2_541_retail_act2_voice_afs_and_mes_bounds() {
    let Some(root) = retail_root() else {
        return;
    };
    let afs_bytes =
        std::fs::read(root.join("data/sound/adx/voice/voice.afs")).expect("read retail voice.afs");
    let afs = parse_afs_index(&afs_bytes).expect("parse retail voice.afs");

    for entry in ACT2A_DRAMA_DEMO_CATALOG
        .iter()
        .chain(ACT2B_DRAMA_DEMO_CATALOG.iter())
    {
        if entry.stream_no != 0 {
            let idx = entry.voice_afs_index().unwrap_or_else(|| {
                panic!(
                    "{} (demo {}) has non-zero stream_no={} < 60000",
                    entry.id, entry.demo_no, entry.stream_no
                )
            });
            let afs_entry = afs.entries.get(idx).unwrap_or_else(|| {
                panic!(
                    "{} (demo {}): voice.afs[{}] out of bounds (len={})",
                    entry.id,
                    entry.demo_no,
                    idx,
                    afs.entries.len()
                )
            });
            assert!(
                afs_entry.length > 0,
                "{} (demo {}): voice.afs[{}] is empty",
                entry.id,
                entry.demo_no,
                idx
            );
        }

        if !entry.subtitle_windows.is_empty() {
            let mes_bytes = std::fs::read(root.join(entry.mes_path))
                .unwrap_or_else(|e| panic!("{}: missing {}: {e}", entry.id, entry.mes_path));
            let mes = parse_mes(&mes_bytes).unwrap_or_else(|e| {
                panic!("{}: failed to parse {}: {e}", entry.id, entry.mes_path)
            });
            let max_msg_idx = usize::from(entry.msg_start) + entry.subtitle_windows.len();
            assert!(
                max_msg_idx <= mes.messages.len(),
                "{} (demo {}): msg_start={} + {} windows = {} exceeds {} entries in {}",
                entry.id,
                entry.demo_no,
                entry.msg_start,
                entry.subtitle_windows.len(),
                max_msg_idx,
                mes.messages.len(),
                entry.mes_path
            );
        }
    }
}

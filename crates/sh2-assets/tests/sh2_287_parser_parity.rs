//! Deterministic & retail-asset integration tests for `SH2-287`:
//! - `.map` 32B mesh/decal culling bounds (`sh2pc.exe` `FUN_005b4870` `0x005b4870`)
//! - `.mdl` `pcms_ofs` pair matrices (`SLUS_202.28` `model3_vu0_n.c` `0x001297a0:330-335`)
//! - `.mes` `end_ctrl` auto-advance & layout opcodes (`fontNextMessage` `0x001b9cb0`, `fontPrintStrMain` `0x001b4a10`)

use sh2_assets::formats::map::{parse_map, BatchGroup};
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::formats::mes::{parse_mes, MesLayoutOp};
use std::path::{Path, PathBuf};

fn retail_asset_path(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2")
        .join(rel)
}

#[test]
fn mes_end_ctrl_auto_advance_and_layout_opcodes_match_ps2_decomp() {
    // Build a 1-message synthetic `.mes` stream:
    // Header: count=1 (2B), offset[0]=2 words (byte 4).
    // Page 0 (word mode): 0xFFFB (AlignCenter), 0xFA10 (SetX(16)), 0xF820 (SetY(32)),
    //   0x0021 ('A'), 0xFFFF (end page), 0x2078 (end_mode=2, auto_advance=120 frames, not last).
    // Page 1 (byte-packed): 0x8000, 0xFF 0xF5 (YesNoPrompt default_no=true), 0xFE 0x14 (HorizontalRule(20)),
    //   0x22 ('B'), 0xFF 0xFF (end page), align, 0x8000 (end_mode=0, is_last_page=true).
    let mut bytes = Vec::new();
    // Header
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    // Page 0
    for w in [0xFFFBu16, 0xFA10, 0xF820, 0x0021, 0xFFFF, 0x2078] {
        bytes.extend_from_slice(&w.to_le_bytes());
    }
    // Page 1 (byte-packed)
    bytes.extend_from_slice(&0x8000u16.to_le_bytes());
    bytes.extend_from_slice(&[0xFF, 0xF5, 0xFE, 0x14, 0x22, 0xFF, 0xFF]);
    // Pad to 16-bit alignment before end_ctrl
    if !bytes.len().is_multiple_of(2) {
        bytes.push(0x00);
    }
    bytes.extend_from_slice(&0x8000u16.to_le_bytes());

    let table = parse_mes(&bytes).expect("synthetic .mes should parse");
    assert_eq!(table.messages.len(), 1);
    let msg = &table.messages[0];
    assert_eq!(msg.pages.len(), 2);
    assert_eq!(msg.page_meta.len(), 2);

    // Page 0: mode 2, 120-frame auto-advance, not last page
    let m0 = &msg.page_meta[0];
    assert_eq!(m0.end_ctrl, 0x2078);
    assert_eq!(m0.end_mode, 2);
    assert!(!m0.is_last_page);
    assert_eq!(m0.auto_advance_frames, Some(120));
    assert_eq!(
        m0.layout_ops,
        vec![
            MesLayoutOp::AlignCenter,
            MesLayoutOp::SetX(16),
            MesLayoutOp::SetY(32),
        ]
    );

    // Page 1: mode 0 (wait confirm), last page, YesNoPrompt + HorizontalRule
    let m1 = &msg.page_meta[1];
    assert_eq!(m1.end_ctrl, 0x8000);
    assert_eq!(m1.end_mode, 0);
    assert!(m1.is_last_page);
    assert_eq!(m1.auto_advance_frames, None);
    assert_eq!(
        m1.layout_ops,
        vec![
            MesLayoutOp::YesNoPrompt { default_no: true },
            MesLayoutOp::HorizontalRule(20),
        ]
    );
}

#[test]
fn retail_er01_map_parses_32b_mesh_and_decal_culling_bounds() {
    let path = retail_asset_path("data/bg/er/er01.map");
    if !path.exists() {
        return;
    }
    let data = std::fs::read(&path).expect("read er01.map");
    let map = parse_map(&data, "er01").expect("parse er01.map");

    let opaque = map
        .batches
        .iter()
        .find(|b| b.group == BatchGroup::Opaque)
        .expect("er01 opaque batch");
    assert!((opaque.bounds_min[0] - (-22119.09)).abs() < 0.05);
    assert!((opaque.bounds_min[1] - (-1560.34)).abs() < 0.05);
    assert!((opaque.bounds_min[2] - 18487.24).abs() < 0.05);
    assert!((opaque.bounds_max[0] - (-17882.22)).abs() < 0.05);
    assert!((opaque.bounds_max[1] - 3.06).abs() < 0.05);
    assert!((opaque.bounds_max[2] - 21506.72).abs() < 0.05);

    let decal = map
        .batches
        .iter()
        .find(|b| b.group == BatchGroup::Decal)
        .expect("er01 decal batch");
    assert!((decal.bounds_min[0] - (-20000.0)).abs() < 0.05);
    assert!((decal.bounds_max[2] - 20569.29).abs() < 0.05);
}

#[test]
fn retail_hll_jms_mdl_parses_pcms_ofs_pair_matrices() {
    let path = retail_asset_path("data/chr/jms/hll_jms.mdl");
    if !path.exists() {
        return;
    }
    let data = std::fs::read(&path).expect("read hll_jms.mdl");
    let mdl = parse_mdl(&data).expect("parse hll_jms.mdl");

    assert_eq!(mdl.pairs.len(), 57);
    assert_eq!(mdl.pair_matrices.len(), 57);
    // pair[1] = (0, 2): row-major translation column `[0][3], [1][3], [2][3], [3][3]`
    let m1 = mdl.pair_matrices[1];
    assert!((m1[0][3] - (-48.307)).abs() < 0.01);
    assert!(m1[1][3].abs() < 0.01);
    assert!((m1[2][3] - 22.648).abs() < 0.01);
    assert!((m1[3][3] - 1.0).abs() < 1e-5);
}

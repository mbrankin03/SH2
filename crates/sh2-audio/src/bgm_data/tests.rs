//! Unit tests for decoded retail `_SOUND_DATA` tables and FNV-1a-64 checksum parity.

use super::lookup::{stage_sound_data, STAGE_SOUND_DATA};
use super::tables::{
    SoundDataRecord, BGM_SOUND_DATA_RECORD_BYTES, BGM_SOUND_DATA_TOTAL_RECORDS,
    STAGE_SOUND_DATA_RANGES,
};

fn encode_sound_data_record(rec: &SoundDataRecord) -> [u8; BGM_SOUND_DATA_RECORD_BYTES] {
    let mut buf = [0u8; BGM_SOUND_DATA_RECORD_BYTES];
    buf[0..4].copy_from_slice(&rec.x0.to_le_bytes());
    buf[4..8].copy_from_slice(&rec.z0.to_le_bytes());
    buf[8..12].copy_from_slice(&rec.x1.to_le_bytes());
    buf[12..16].copy_from_slice(&rec.z1.to_le_bytes());
    buf[16..20].copy_from_slice(&rec.x2.to_le_bytes());
    buf[20..24].copy_from_slice(&rec.z2.to_le_bytes());
    buf[24..28].copy_from_slice(&rec.max_y.to_le_bytes());
    buf[28..32].copy_from_slice(&rec.min_y.to_le_bytes());
    buf[32..36].copy_from_slice(&rec.flags.to_le_bytes());
    for (i, &c) in rec.chanstat.iter().enumerate() {
        buf[36 + i * 4..40 + i * 4].copy_from_slice(&c.to_le_bytes());
    }
    buf
}

#[test]
fn stage_sound_data_counts_and_stage_lengths_match_sh2pc() {
    assert_eq!(STAGE_SOUND_DATA.len(), 59);
    assert_eq!(stage_sound_data(59), &[]);

    let mut total = 0usize;
    for (stage_idx, &(_start, expected_len)) in STAGE_SOUND_DATA_RANGES.iter().enumerate() {
        let slice = stage_sound_data(stage_idx);
        assert_eq!(
            slice.len(),
            expected_len,
            "stage {stage_idx} length mismatch"
        );
        total += slice.len();
    }
    assert_eq!(total, BGM_SOUND_DATA_TOTAL_RECORDS);
}

#[test]
fn stage_sound_data_boundary_records_and_fnv1a_parity() {
    // First record in blob: Stage 0, Record 0
    let s0_r0 = &stage_sound_data(0)[0];
    assert_eq!(s0_r0.x0, 9_900_000_256.0_f32);
    assert_eq!(s0_r0.min_y, 9_900_000_256.0_f32);
    assert_eq!(s0_r0.flags, 1_073_741_824);
    assert_eq!(s0_r0.chanstat, [0; 7]);

    // Representative middle record: Stage 40 (Lakeview Hotel 1F), Record 19 (1F Lobby)
    let s40_r19 = &stage_sound_data(40)[19];
    assert_eq!(s40_r19.x0, -20_000.0);
    assert_eq!(s40_r19.z0, 61_000.0);
    assert_eq!(s40_r19.x2, -19_200.0);
    assert_eq!(s40_r19.z2, 59_600.0);
    assert_eq!(s40_r19.max_y, 50.0);
    assert_eq!(s40_r19.min_y, -2_100.0);
    assert_eq!(s40_r19.flags, 1_073_741_841);
    assert_eq!(
        s40_r19.chanstat,
        [0x0, 0x0, 0x0, 0x0, 0x0010_0000, 0x0000_0001, 0x0]
    );

    // Last record in blob: Stage 58, Record 25
    let s58 = stage_sound_data(58);
    let last = &s58[s58.len() - 1];
    assert_eq!(last.x0, 97_525.0);
    assert_eq!(last.z0, -16_850.0);
    assert_eq!(last.x2, 98_725.0);
    assert_eq!(last.z2, -18_050.0);
    assert_eq!(last.max_y, 50.0);
    assert_eq!(last.min_y, -1_450.0);
    assert_eq!(last.flags, 1_073_741_833);
    assert_eq!(last.chanstat, [0x15, 0x15, 0x8000, 0x0, 0x8000, 0x0, 0x0]);

    // Bit-for-bit FNV-1a-64 checksum across all 1,128 decoded records matching original Rust table
    let mut h: u64 = 0xCBF2_9CE4_8422_2325;
    for stage in STAGE_SOUND_DATA.iter() {
        for rec in *stage {
            for b in encode_sound_data_record(rec) {
                h ^= u64::from(b);
                h = h.wrapping_mul(0x0000_0100_0000_01B3);
            }
        }
    }
    assert_eq!(h, 0x4561_9D9F_3A90_3526);
}

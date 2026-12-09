use super::*;

fn build_minimal_riff_wav(
    sample_rate: u32,
    pcm: &[u8],
    riff_size_override: Option<u32>,
) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(b"WAVE");
    // fmt chunk (16 bytes)
    body.extend_from_slice(b"fmt ");
    body.extend_from_slice(&16u32.to_le_bytes());
    body.extend_from_slice(&1u16.to_le_bytes()); // PCM
    body.extend_from_slice(&1u16.to_le_bytes()); // mono
    body.extend_from_slice(&sample_rate.to_le_bytes());
    body.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    body.extend_from_slice(&2u16.to_le_bytes());
    body.extend_from_slice(&16u16.to_le_bytes());
    // data chunk
    body.extend_from_slice(b"data");
    body.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    body.extend_from_slice(pcm);

    let riff_size = riff_size_override.unwrap_or(body.len() as u32);
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(&body);
    out
}

#[test]
fn parse_sddata_chunk_stepped_handles_trailing_loop_bytes_and_malformed_size() {
    let mut blob = Vec::new();
    // Entry 0: normal RIFF + 2-byte Konami loop flag (`[0, 1]`)
    blob.extend_from_slice(&build_minimal_riff_wav(16000, &[1, 2, 3, 4], None));
    blob.extend_from_slice(&[0x00, 0x01]);
    // Entry 1: malformed oversized riff_size -> must fall back safely without skipping entry 2
    blob.extend_from_slice(&build_minimal_riff_wav(
        22050,
        &[5, 6, 7, 8],
        Some(0x7FFF_FFFF),
    ));
    blob.extend_from_slice(&[0x00, 0x00]);
    // Entry 2: normal RIFF following malformed entry
    blob.extend_from_slice(&build_minimal_riff_wav(48000, &[9, 10, 11, 12], None));

    let bank = parse_sddata(&blob).expect("parse_sddata must succeed");
    assert_eq!(bank.entries.len(), 3);
    assert_eq!(bank.entries[0].sample_rate, 16000);
    assert!(bank.entries[0].loops);
    assert_eq!(bank.entries[1].sample_rate, 22050);
    assert!(!bank.entries[1].loops);
    assert_eq!(bank.entries[2].sample_rate, 48000);
    assert_eq!(bank.entries[2].data, vec![9, 10, 11, 12]);
}

#[test]
fn parse_sddata_chunk_stepped_matches_retail_sddata_bins() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    for rel in ["data/sound/sddata.bin", "sh2e/sound/sddata.bin"] {
        let path = root.join(rel);
        if !path.is_file() {
            continue;
        }
        let bytes = std::fs::read(&path).expect("read retail sddata.bin");
        let bank = parse_sddata(&bytes).expect("parse retail sddata.bin");
        assert_eq!(
            bank.entries.len(),
            417,
            "{rel} must yield all 417 retail WAV entries"
        );
        assert!(
            bank.entries[352].loops,
            "{rel}[352] chainsaw idle must loop"
        );
        assert!(bank.entries[360].loops, "{rel}[360] radio static must loop");

        // Verify streaming offset indexer (`SH2-297`) matches `parse_sddata` across all 417 entries.
        let indexed = index_sddata_file(&path).expect("index retail sddata.bin");
        assert_eq!(indexed.len(), bank.entries.len());
        let mut f = std::fs::File::open(&path).expect("open retail sddata.bin");
        for (idx, (meta, full)) in indexed.iter().zip(bank.entries.iter()).enumerate() {
            assert_eq!(meta.sample_rate, full.sample_rate, "{rel}[{idx}] rate");
            assert_eq!(meta.channels, full.channels, "{rel}[{idx}] channels");
            assert_eq!(meta.loops, full.loops, "{rel}[{idx}] loops");
            assert_eq!(meta.loop_start, full.loop_start, "{rel}[{idx}] loop_start");
            assert_eq!(meta.loop_end, full.loop_end, "{rel}[{idx}] loop_end");
            assert_eq!(
                meta.pcm_byte_len as usize,
                full.data.len(),
                "{rel}[{idx}] len"
            );
            if idx == 0 || idx == 293 || idx == 352 || idx == 360 || idx == 416 {
                let loaded = read_sddata_entry_from_reader(&mut f, meta).expect("read entry");
                assert_eq!(loaded.data, full.data, "{rel}[{idx}] PCM bytes");
            }
        }
    }
}

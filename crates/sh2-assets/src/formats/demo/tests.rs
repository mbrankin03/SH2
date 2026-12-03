use super::*;

#[test]
fn test_dds_f16_to_f32_ground_truth() {
    assert_eq!(dds_f16_to_f32(0x0000).to_bits(), 0x3800_0000);
    assert_eq!(dds_f16_to_f32(0x3C00), 1.0);
    assert_eq!(dds_f16_to_f32(0xC000), -2.0);
}

#[test]
fn test_parse_and_evaluate_synthetic_demo_dds() {
    let mut buf = Vec::new();
    buf.extend_from_slice(b"dds\0");
    buf.extend_from_slice(&0.61f32.to_le_bytes());
    buf.extend_from_slice(&0.61f32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&60i16.to_le_bytes());
    buf.extend_from_slice(&3i16.to_le_bytes());
    buf.push(1);
    buf.push(0);
    buf.push(0);
    buf.push(0);
    buf.push(1);
    let mut cname = [0u8; 16];
    cname[..11].copy_from_slice(b"hhh_jms_pos");
    buf.extend_from_slice(&cname);

    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.push(0);
    buf.push(0x10);
    buf.push(0x11);
    buf.push(0x0B);
    buf.push(1);
    buf.push(3);
    buf.extend_from_slice(&100.0f32.to_le_bytes());
    buf.extend_from_slice(&(-1500.0f32).to_le_bytes());
    buf.extend_from_slice(&200.0f32.to_le_bytes());
    buf.push(4);
    buf.extend_from_slice(&0.0f32.to_le_bytes());
    buf.extend_from_slice(&(-1400.0f32).to_le_bytes());
    buf.extend_from_slice(&0.0f32.to_le_bytes());
    buf.push(7);
    buf.extend_from_slice(&320.0f32.to_le_bytes());
    buf.push(0x0B);
    buf.push(3);
    buf.push(1);
    buf.push(3);
    buf.extend_from_slice(&10.0f32.to_le_bytes());
    buf.extend_from_slice(&0.0f32.to_le_bytes());
    buf.extend_from_slice(&20.0f32.to_le_bytes());
    buf.push(0x0B);
    buf.push(0xFF);

    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.push(1);
    buf.push(3);
    buf.extend_from_slice(&0x3C00u16.to_le_bytes());
    buf.extend_from_slice(&0x3C00u16.to_le_bytes());
    buf.extend_from_slice(&0x3C00u16.to_le_bytes());
    buf.push(0x0B);
    buf.push(0xFF);

    buf.extend_from_slice(&0xFFFFu16.to_le_bytes());

    let parsed = parse_demo_dds(&buf).expect("valid synthetic .dds");
    assert_eq!(parsed.header.total_frames, 60);
    assert_eq!(parsed.header.character_names, vec!["hhh_jms_pos"]);
    assert_eq!(parsed.animation_trigger_frames, vec![0]);

    let mut eval = DemoDdsEvaluator::new(parsed);
    let (st, _) = eval.sample_at(0.5, 0.0, 0.0);
    assert!((st.camera_pos[0] - 100.5).abs() < 1e-3);
    assert!(st.char_visible[0]);
    assert!((st.char_positions[0][0] - 10.0).abs() < 1e-3);
}

#[test]
fn test_demo_keyframe_state_default_is_zero_initialized() {
    let state = DemoKeyframeState::default();
    assert_eq!(state.camera_pos, [0.0; 3]);
    assert_eq!(state.camera_interest, [0.0; 3]);
    assert_eq!(state.camera_roll, 0.0);
    assert_eq!(state.camera_plane, 0.0);
    assert_eq!(state.char_positions, [[0.0; 3]; DEMO_MAX_CHARS]);
    assert_eq!(state.char_visible, [false; DEMO_MAX_CHARS]);
}

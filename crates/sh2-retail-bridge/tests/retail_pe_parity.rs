//! Integration tests verifying `sh2-retail-bridge` against the real on-disk retail `sh2pc.exe`
//! (`SH2V_10`) and deterministic `MockMemory` polling + Golden Trace (`JSONL`) roundtrips.

use std::collections::BTreeMap;
use std::path::PathBuf;

use sh2_retail_bridge::env::{load_d3d8_ini_next_to, RetailEnvironmentInfo};
use sh2_retail_bridge::pe::PeImage;
use sh2_retail_bridge::poller::RetailPoller;
use sh2_retail_bridge::process::MockMemory;
use sh2_retail_bridge::schema::{
    GoldenTraceFrame, GoldenTraceHeader, GoldenTraceWriter, RETAIL_BRIDGE_SCHEMA_VERSION,
};
use sh2_retail_bridge::signatures::{
    resolve_addresses, GameVersion, ResolvedAddresses, SE_2D_SLOTS, SE_2D_STRIDE, SE_3D_SLOTS,
    SE_3D_STRIDE, SH2PC_V10_MD5, SUBCHAR_OFF_DAMAGE, SUBCHAR_OFF_HP, SUBCHAR_OFF_INDEX,
    SUBCHAR_OFF_KIND, SUBCHAR_OFF_NEXT, SUBCHAR_OFF_POS, SUBCHAR_OFF_ROT, SUBCHAR_OFF_STATUS,
    SUBCHAR_POOL_SLOTS, SUBCHAR_STRIDE,
};

fn retail_sh2pc_path() -> Option<PathBuf> {
    if let Ok(env_path) = std::env::var("SH2PC_EXE_PATH") {
        let p = PathBuf::from(env_path);
        if p.is_file() {
            return Some(p);
        }
    }
    let workspace_rip = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/sh2pc.exe");
    workspace_rip.is_file().then_some(workspace_rip)
}

fn phase0_v10_reference_addrs() -> ResolvedAddresses {
    ResolvedAddresses {
        version: GameVersion::V10,
        binary_md5: SH2PC_V10_MD5.to_string(),
        stage_id: 0x01DB_BF80,
        room_id: 0x01FB_7DAC,
        event_index: 0x0093_2178,
        stage_load_substep: 0x0093_217C,
        warp_spawn_pos: 0x01DB_9610,
        warp_spawn_yaw: 0x01DB_961C,
        transition_state: 0x01F7_D490,
        chapter_id: 0x01DB_C00C,
        action_difficulty: 0x01DB_BFF4,
        riddle_difficulty: 0x01DB_BFF5,
        cutscene_id: 0x01F7_A7C4,
        cutscene_pos: 0x0094_E064,
        cutscene_timer: 0x01F7_A7B8,
        flashlight_switch: 0x01F7_A806,
        inventory_status: 0x0094_23C0,
        item_flag_bitfield: 0x01F7_A7E0,
        game_flag_bitfield: 0x01F7_A9E0,
        enemy_dead_flag_bitfield: 0x01F7_ADE0,
        subchar_pool_base: 0x01FB_1000,
        subchar_free_head: 0x01FB_6980,
        subchar_active_head: 0x01FB_6984,
        subchar_active_count: 0x01FB_698C,
        player_ptr: 0x01FB_7C80,
        player_is_dying: 0x01FB_8117,
        player_analog_x: 0x01FB_7F18,
        camera_fov: 0x01F8_0FC0,
        camera_eye_xyz: 0x01F8_123C,
        camera_target_xyz: 0x01F8_1278,
        camera_angles_xy: 0x01F8_1290,
        fog_near: 0x0094_2C34,
        fog_far: 0x0094_2C30,
        new_env_fog_rgb: 0x0094_2C20,
        original_env_fog_rgb: 0x01F7_D634,
        fog_speed: 0x01F7_A68C,
        se_3d_channel_data: 0x01D7_E9B8,
        se_2d_manage_data: 0x01D7_EBD8,
        se_3d_channel_max: 0x01F8_0BA0,
        se_3d_channel_number: 0x01D7_EABC,
        bgm_current_id: 0x01F8_0BC0,
        effect2_object_group_info: 0x0096_35B0,
        effect2_hierarchy_heads: 0x0096_34C8,
        effect2_instance_table: 0x0095_62F8,
    }
}

#[test]
fn resolves_all_phase0_addresses_from_retail_sh2pc_exe() {
    let Some(path) = retail_sh2pc_path() else {
        eprintln!("skipping retail sh2pc.exe PE test: binary not present on disk");
        return;
    };
    let bytes = std::fs::read(&path).expect("read retail sh2pc.exe");
    let pe = PeImage::parse(bytes).expect("parse retail PE32");
    assert_eq!(pe.image_base(), 0x0040_0000);

    let resolved = resolve_addresses(&pe).expect("resolve all Phase-0 .text signatures");
    let expected = phase0_v10_reference_addrs();
    assert_eq!(resolved, expected);
}

#[test]
fn parses_retail_d3d8_ini_parity_flags() {
    let Some(path) = retail_sh2pc_path() else {
        return;
    };
    let flags = load_d3d8_ini_next_to(&path);
    assert!(
        !flags.is_empty(),
        "expected parity-sensitive SH2:EE flags from retail d3d8.ini"
    );
    assert!(flags.contains_key("RoomLightingFix"));
}

#[test]
fn polls_mock_sh2pc_memory_and_writes_jsonl_trace() {
    let addrs = phase0_v10_reference_addrs();
    let mut mem = build_populated_mock_memory(&addrs);

    // Populate James (slot 0) -> Lying Figure (slot 1) -> NULL
    let james_va = addrs.subchar_pool_base;
    let enemy_va = addrs.subchar_pool_base + SUBCHAR_STRIDE;
    mem.write_u32(addrs.player_ptr, james_va);
    mem.write_u32(addrs.subchar_active_head, james_va);

    mem.write_u32(james_va + SUBCHAR_OFF_INDEX, 0);
    mem.write_u32(james_va + SUBCHAR_OFF_STATUS, 0x01);
    mem.write_bytes(james_va + SUBCHAR_OFF_KIND, &0x0100i16.to_le_bytes());
    mem.write_f32(james_va + SUBCHAR_OFF_POS, -1250.5);
    mem.write_f32(james_va + SUBCHAR_OFF_POS + 4, 0.0);
    mem.write_f32(james_va + SUBCHAR_OFF_POS + 8, 4320.25);
    mem.write_f32(james_va + SUBCHAR_OFF_ROT + 4, 1.57);
    mem.write_f32(james_va + SUBCHAR_OFF_HP, 98.5);
    mem.write_f32(james_va + SUBCHAR_OFF_DAMAGE, 0.0);
    mem.write_u32(james_va + SUBCHAR_OFF_NEXT, enemy_va);

    mem.write_u32(enemy_va + SUBCHAR_OFF_INDEX, 1);
    mem.write_u32(enemy_va + SUBCHAR_OFF_STATUS, 0x03);
    mem.write_bytes(enemy_va + SUBCHAR_OFF_KIND, &0x0200i16.to_le_bytes());
    mem.write_f32(enemy_va + SUBCHAR_OFF_POS, 500.0);
    mem.write_f32(enemy_va + SUBCHAR_OFF_POS + 4, 0.0);
    mem.write_f32(enemy_va + SUBCHAR_OFF_POS + 8, 6000.0);
    mem.write_f32(enemy_va + SUBCHAR_OFF_ROT + 4, -0.5);
    mem.write_f32(enemy_va + SUBCHAR_OFF_HP, 350.0);
    mem.write_f32(enemy_va + SUBCHAR_OFF_DAMAGE, 12.0);
    mem.write_u32(enemy_va + SUBCHAR_OFF_NEXT, 0);

    // Populate one 3D SFX, one 2D SFX, active BGM ID, and player input block (`0x01FB7F0C..2B`)
    mem.write_u32(addrs.bgm_current_id, 47);
    let input_base = addrs.player_analog_x.wrapping_sub(0x0C);
    mem.write_bytes(input_base + 0x01, &[1]); // run_held
    mem.write_bytes(input_base + 0x0D, &[(-100i8) as u8]); // stick_y forward
    mem.write_u32(addrs.se_3d_channel_number, 1);
    mem.write_u32(addrs.se_3d_channel_data, 10042);
    mem.write_f32(addrs.se_3d_channel_data + 0x0C, 100.0);
    mem.write_f32(addrs.se_3d_channel_data + 0x10, 200.0);
    mem.write_f32(addrs.se_3d_channel_data + 0x14, 300.0);
    mem.write_f32(addrs.se_3d_channel_data + 0x1C, 0.75);
    mem.write_u32(addrs.se_2d_manage_data, 20001);
    mem.write_f32(addrs.se_2d_manage_data + 0x20, 1.0);

    let poller = RetailPoller::new(addrs.clone());
    let snap = poller
        .poll_snapshot(&mem, 7, 116)
        .expect("poll mock memory");

    assert_eq!(snap.room_id, 0x1A);
    assert_eq!(snap.actors.len(), 2);
    let player = snap.player.as_ref().expect("player snapshot");
    assert_eq!(player.pos_mm, [-1250.5, 0.0, 4320.25]);
    assert_eq!(player.hp, 98.5);
    assert_eq!(snap.actors[1].kind, 0x0200);
    assert_eq!(snap.actors[1].pending_damage, 12.0);
    assert_eq!(snap.camera.fov, 43.0);
    assert_eq!(snap.fog.near, 800.0);
    assert_eq!(snap.fog.far, 18000.0);
    assert_eq!(snap.audio.bgm_id, 47);
    assert_eq!(snap.audio.se_3d_channels.len(), 1);
    assert_eq!(snap.audio.se_3d_channels[0].se_id, 10042);
    assert_eq!(snap.audio.se_2d_channels.len(), 1);
    assert_eq!(snap.audio.se_2d_channels[0].se_id, 20001);
    let inp = snap.input.expect("polled 32-byte input block");
    assert!(inp.run_held);
    assert_eq!(inp.stick_y, -100);

    // Roundtrip through GoldenTraceWriter JSONL
    let mut buf = Vec::new();
    let header = GoldenTraceHeader {
        record_type: "header".to_string(),
        schema_version: RETAIL_BRIDGE_SCHEMA_VERSION,
        game_version: GameVersion::V10,
        binary_md5: SH2PC_V10_MD5.to_string(),
        sample_hz: 60,
        environment: RetailEnvironmentInfo {
            pid: Some(1234),
            exe_path: PathBuf::from("sh2pc.exe"),
            sh2ee_loaded: false,
            sh2ee_flags: BTreeMap::new(),
        },
    };
    let mut writer = GoldenTraceWriter::start(&mut buf, &header).expect("write header");
    writer.write_frame(snap.clone()).expect("write frame");
    writer.flush().expect("flush");

    let text = String::from_utf8(buf).expect("valid utf8 jsonl");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2);
    let parsed_header: GoldenTraceHeader = serde_json::from_str(lines[0]).expect("parse header");
    let parsed_frame: GoldenTraceFrame = serde_json::from_str(lines[1]).expect("parse frame");
    assert_eq!(parsed_header, header);
    assert_eq!(parsed_frame.snapshot, snap);
}

#[test]
fn subchar_active_list_handles_cycle_without_infinite_loop() {
    let addrs = phase0_v10_reference_addrs();
    let mut mem = build_populated_mock_memory(&addrs);
    let slot0 = addrs.subchar_pool_base;
    let slot1 = slot0 + SUBCHAR_STRIDE;
    mem.write_u32(addrs.subchar_active_head, slot0);
    mem.write_u32(slot0 + SUBCHAR_OFF_NEXT, slot1);
    mem.write_u32(slot1 + SUBCHAR_OFF_NEXT, slot0);

    let poller = RetailPoller::new(addrs);
    let snap = poller.poll_snapshot(&mem, 0, 0).expect("cycle-safe poll");
    assert_eq!(snap.actors.len(), 2);
}

#[test]
fn polls_effect2_pool_and_subchar_animation_frame() {
    use sh2_retail_bridge::signatures::{
        ANIME_TABLE_OFF_ID, ANIME_TABLE_OFF_START_FRAME, EFFECT2_CLASS_COUNT,
        EFFECT2_GROUP_OFF_INITIALIZED, EFFECT2_INSTANCE_MAX, EFFECT2_INSTANCE_STRIDE,
        EFFECT2_INST_OFF_CLASS_ID, EFFECT2_INST_OFF_HANDLE, EFFECT2_INST_OFF_NEXT,
        EFFECT2_INST_OFF_POS, EFFECT2_INST_OFF_TIMER, SUBCHAR_OFF_ANIM_FRAME_Q12,
        SUBCHAR_OFF_ANIM_KEYFRAME_A, SUBCHAR_OFF_ANIM_TABLE_PTR,
    };

    let addrs = phase0_v10_reference_addrs();
    let mut mem = build_populated_mock_memory(&addrs);

    // SubCharacter base-layer animation (clip 0x0161, start_frame 100, keyframe 112.5)
    let james_va = addrs.subchar_pool_base;
    let anime_entry_va = 0x006C_E8DCu32;
    mem.write_u32(addrs.player_ptr, james_va);
    mem.write_u32(addrs.subchar_active_head, james_va);
    mem.write_u32(james_va + SUBCHAR_OFF_ANIM_FRAME_Q12, (112 << 12) | 0x800);
    mem.write_bytes(
        james_va + SUBCHAR_OFF_ANIM_KEYFRAME_A,
        &112u16.to_le_bytes(),
    );
    mem.write_u32(james_va + SUBCHAR_OFF_ANIM_TABLE_PTR, anime_entry_va);
    mem.write_bytes(
        anime_entry_va + ANIME_TABLE_OFF_ID,
        &0x0161i16.to_le_bytes(),
    );
    mem.write_bytes(
        anime_entry_va + ANIME_TABLE_OFF_START_FRAME,
        &100u16.to_le_bytes(),
    );

    // Effect2 pool: initialized = 1, class 23 (Water_00) has 1 active instance
    mem.write_u32(
        addrs.effect2_object_group_info + EFFECT2_GROUP_OFF_INITIALIZED,
        1,
    );
    mem.insert(
        addrs.effect2_hierarchy_heads,
        vec![0u8; EFFECT2_CLASS_COUNT * 4],
    );
    mem.insert(
        addrs.effect2_instance_table,
        vec![0u8; EFFECT2_INSTANCE_MAX * EFFECT2_INSTANCE_STRIDE as usize],
    );
    let inst_va = addrs.effect2_instance_table + 5 * EFFECT2_INSTANCE_STRIDE;
    mem.write_u32(addrs.effect2_hierarchy_heads + 23 * 4, inst_va);
    mem.write_u32(inst_va + EFFECT2_INST_OFF_CLASS_ID, 23);
    mem.write_u32(inst_va + EFFECT2_INST_OFF_HANDLE, 42);
    mem.write_f32(inst_va + EFFECT2_INST_OFF_POS, 1200.0);
    mem.write_f32(inst_va + EFFECT2_INST_OFF_POS + 4, -500.0);
    mem.write_f32(inst_va + EFFECT2_INST_OFF_POS + 8, 3400.0);
    mem.write_f32(inst_va + EFFECT2_INST_OFF_TIMER, 1.25);
    mem.write_u32(inst_va + EFFECT2_INST_OFF_NEXT, 0);

    let poller = RetailPoller::new(addrs);
    let snap = poller.poll_snapshot(&mem, 1, 16).expect("poll snapshot");
    let player = snap.player.expect("player");
    assert_eq!(player.anim_clip_id, 0x0161);
    assert!((player.anim_frame_abs - 112.5).abs() < 1e-4);
    assert!((player.anim_frame_rel - 12.5).abs() < 1e-4);

    let fx = poller.poll_effect2(&mem).expect("poll effect2");
    assert_eq!(fx.len(), 1);
    assert_eq!(fx[0].class_id, 23);
    assert_eq!(fx[0].class_name, "Water_00");
    assert_eq!(fx[0].handle, 42);
    assert_eq!(fx[0].pos_mm, [1200.0, -500.0, 3400.0]);
    assert!((fx[0].timer_s - 1.25).abs() < 1e-6);
}

fn build_populated_mock_memory(addrs: &ResolvedAddresses) -> MockMemory {
    let mut mem = MockMemory::default();
    mem.insert(
        addrs.subchar_pool_base,
        vec![0u8; SUBCHAR_POOL_SLOTS * SUBCHAR_STRIDE as usize],
    );
    mem.insert(
        addrs.se_3d_channel_data,
        vec![0u8; SE_3D_SLOTS * SE_3D_STRIDE as usize],
    );
    mem.insert(
        addrs.se_2d_manage_data,
        vec![0u8; SE_2D_SLOTS * SE_2D_STRIDE as usize],
    );
    mem.insert(addrs.camera_eye_xyz, vec![0u8; 0x60]);

    mem.write_bytes(addrs.stage_id, &[3]);
    mem.write_u32(addrs.room_id, 0x1A);
    mem.write_bytes(addrs.event_index, &[3]);
    mem.write_bytes(addrs.chapter_id, &[1]);
    mem.write_u32(addrs.transition_state, 0);
    mem.write_bytes(addrs.action_difficulty, &[1]);
    mem.write_bytes(addrs.riddle_difficulty, &[1]);
    mem.write_u32(addrs.cutscene_id, 0);
    mem.write_f32(addrs.cutscene_pos, 0.0);
    mem.write_f32(addrs.cutscene_timer, 0.0);
    mem.write_bytes(addrs.flashlight_switch, &[1]);
    mem.write_bytes(addrs.inventory_status, &[0]);
    mem.write_bytes(addrs.player_is_dying, &[0]);
    mem.insert(addrs.player_analog_x.wrapping_sub(0x0C), vec![0u8; 0x20]);
    mem.write_bytes(addrs.player_analog_x, &[128]);
    mem.write_u32(addrs.bgm_current_id, 0);
    mem.write_u32(addrs.player_ptr, 0);
    mem.write_u32(addrs.subchar_active_head, 0);
    mem.write_u32(addrs.se_3d_channel_number, 0);

    mem.write_f32(addrs.camera_eye_xyz, 100.0);
    mem.write_f32(addrs.camera_eye_xyz + 4, -1500.0);
    mem.write_f32(addrs.camera_eye_xyz + 8, 2500.0);
    mem.write_f32(addrs.camera_target_xyz, 0.0);
    mem.write_f32(addrs.camera_target_xyz + 4, -1200.0);
    mem.write_f32(addrs.camera_target_xyz + 8, 4000.0);
    mem.write_f32(addrs.camera_angles_xy, -0.1);
    mem.write_f32(addrs.camera_angles_xy + 4, 0.25);
    mem.write_f32(addrs.camera_fov, 43.0);

    mem.write_f32(addrs.fog_near, 800.0);
    mem.write_f32(addrs.fog_far, 18000.0);
    mem.write_u32(addrs.new_env_fog_rgb, 0x0080_8080);
    mem.write_u32(addrs.original_env_fog_rgb, 0x0078_7878);
    mem.write_f32(addrs.fog_speed, 1.0);
    mem
}

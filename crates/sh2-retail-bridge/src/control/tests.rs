//! Unit tests for localhost TCP [`ControlServer`] / [`try_send_control_request`].

use std::net::SocketAddr;
use std::rc::Rc;
use std::time::Duration;

use crate::poller::RetailPoller;
use crate::process::{MemoryReader, MemoryWriter, MockMemory};
use crate::signatures::{GameVersion, ResolvedAddresses};
use crate::{BridgeError, Result};

use super::{
    execute_request, try_send_control_request, ControlRequest, ControlResponse, ControlServer,
};

fn test_addrs() -> ResolvedAddresses {
    ResolvedAddresses {
        version: GameVersion::V10,
        binary_md5: String::new(),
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
fn tcp_control_roundtrip_enforces_arm_write_and_executes_warp() {
    let server = ControlServer::bind(SocketAddr::from(([127, 0, 0, 1], 0))).expect("bind");
    let addr = server.local_addr();

    let handle = std::thread::spawn(move || {
        let r1 = try_send_control_request(
            addr,
            &ControlRequest::Flashlight {
                on: true,
                arm_write: false,
            },
        )
        .expect("send disarmed")
        .expect("connected");
        let r2 = try_send_control_request(
            addr,
            &ControlRequest::Warp {
                target_stage_id: Some(5),
                pos_mm: [100.0, 0.0, -250.0],
                yaw_rad: 1.5,
                in_place: false,
                arm_write: true,
                force: false,
            },
        )
        .expect("send armed warp")
        .expect("connected");
        (r1, r2)
    });

    let addrs = test_addrs();
    let mem_init = MockMemory::default();
    mem_init.write_bytes_interior(addrs.stage_id, &[1]);
    mem_init.write_bytes_interior(addrs.event_index, &4u32.to_le_bytes());
    let mem = Rc::new(mem_init);
    let mut writer = TestSharedWriter {
        mem: Rc::clone(&mem),
        armed: false,
    };
    let poller = RetailPoller::new(addrs.clone());

    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while !handle.is_finished() && std::time::Instant::now() < deadline {
        server.poll_once(&poller, mem.as_ref(), &mut writer, |w, armed| {
            w.armed = armed;
        });
        std::thread::sleep(Duration::from_millis(5));
    }

    let (r1, r2) = handle.join().expect("client thread");
    assert!(matches!(r1, ControlResponse::Err { ref error } if error.contains("disarmed")));
    assert!(matches!(r2, ControlResponse::Ok { ref message } if message.contains("stage=5")));
    assert_eq!(mem.read_u8(addrs.stage_id).unwrap(), 5);
    assert_eq!(mem.read_u32(addrs.stage_load_substep).unwrap(), 0);
    assert_eq!(mem.read_u32(addrs.event_index).unwrap(), 1);
    assert!(!writer.armed, "server must restore disarmed state");
}

struct TestSharedWriter {
    mem: Rc<MockMemory>,
    armed: bool,
}

impl MemoryWriter for TestSharedWriter {
    fn is_armed(&self) -> bool {
        self.armed
    }

    fn write_bytes(&self, va: u32, bytes: &[u8]) -> Result<()> {
        if !self.armed {
            return Err(BridgeError::WriteModeDisarmed);
        }
        self.mem.write_bytes_interior(va, bytes);
        Ok(())
    }
}

fn make_warp_fixture(
    stage_id: u8,
    event_index: u32,
) -> (RetailPoller, Rc<MockMemory>, TestSharedWriter) {
    let addrs = test_addrs();
    let mem_init = MockMemory::default();
    mem_init.write_bytes_interior(addrs.stage_id, &[stage_id]);
    mem_init.write_bytes_interior(addrs.event_index, &event_index.to_le_bytes());
    let mem = Rc::new(mem_init);
    let writer = TestSharedWriter {
        mem: Rc::clone(&mem),
        armed: false,
    };
    (RetailPoller::new(addrs), mem, writer)
}

#[test]
fn warp_refuses_mid_fmv_0x0e_and_0x0f_without_force() {
    for ev in [0x0eu32, 0x0f] {
        for in_place in [false, true] {
            let (poller, mem, mut writer) = make_warp_fixture(1, ev);
            let resp = execute_request(
                ControlRequest::Warp {
                    target_stage_id: Some(5),
                    pos_mm: [100.0, 0.0, -250.0],
                    yaw_rad: 1.5,
                    in_place,
                    arm_write: true,
                    force: false,
                },
                &poller,
                mem.as_ref(),
                &mut writer,
                &mut |w, armed| w.armed = armed,
            );
            assert!(
                matches!(resp, ControlResponse::Err { ref error } if error.contains("FMV") && error.contains("--force")),
                "expected FMV refusal for ev={ev:#x} in_place={in_place}, got {resp:?}"
            );
            assert_eq!(mem.read_u8(poller.addrs().stage_id).unwrap(), 1);
            assert_eq!(mem.read_u32(poller.addrs().event_index).unwrap(), ev);
            assert!(mem.read_u32(poller.addrs().stage_load_substep).is_err());
            assert!(mem.read_u32(poller.addrs().warp_spawn_pos).is_err());
            assert!(!writer.armed, "must restore writer.armed to false on error");
        }
    }
}

#[test]
fn warp_allows_mid_fmv_when_force_is_true() {
    let (poller, mem, mut writer) = make_warp_fixture(1, 0x0f);
    let resp = execute_request(
        ControlRequest::Warp {
            target_stage_id: Some(5),
            pos_mm: [100.0, 0.0, -250.0],
            yaw_rad: 1.5,
            in_place: false,
            arm_write: true,
            force: true,
        },
        &poller,
        mem.as_ref(),
        &mut writer,
        &mut |w, armed| w.armed = armed,
    );
    assert!(matches!(resp, ControlResponse::Ok { ref message } if message.contains("stage=5")));
    assert_eq!(mem.read_u8(poller.addrs().stage_id).unwrap(), 5);
    assert_eq!(mem.read_u32(poller.addrs().event_index).unwrap(), 1);
    assert!(!writer.armed, "must restore writer.armed to false");
}

#[test]
fn warp_succeeds_during_gameplay_event_0x04() {
    let (poller, mem, mut writer) = make_warp_fixture(1, 0x04);
    let resp = execute_request(
        ControlRequest::Warp {
            target_stage_id: Some(3),
            pos_mm: [50.0, -10.0, 20.0],
            yaw_rad: 0.75,
            in_place: false,
            arm_write: true,
            force: false,
        },
        &poller,
        mem.as_ref(),
        &mut writer,
        &mut |w, armed| w.armed = armed,
    );
    assert!(matches!(resp, ControlResponse::Ok { ref message } if message.contains("stage=3")));
    assert_eq!(mem.read_u8(poller.addrs().stage_id).unwrap(), 3);
    assert_eq!(mem.read_u32(poller.addrs().event_index).unwrap(), 1);
    assert!(!writer.armed, "must restore writer.armed to false");
}

#[test]
fn warp_request_json_defaults_force_to_false() {
    let raw = r#"{"op":"warp","target_stage_id":5,"pos_mm":[0.0,0.0,0.0],"yaw_rad":0.0,"in_place":false,"arm_write":true}"#;
    let parsed: ControlRequest = serde_json::from_str(raw).expect("deserialize legacy warp JSON");
    assert_eq!(
        parsed,
        ControlRequest::Warp {
            target_stage_id: Some(5),
            pos_mm: [0.0, 0.0, 0.0],
            yaw_rad: 0.0,
            in_place: false,
            arm_write: true,
            force: false,
        }
    );
}

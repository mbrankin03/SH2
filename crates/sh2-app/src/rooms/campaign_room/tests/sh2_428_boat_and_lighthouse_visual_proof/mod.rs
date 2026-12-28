//! Layer 3 retail-asset integration & Layer 4 offscreen visual proof for `SH2-428`:
//! Toluca Lake (`cd01`, Stage 38) & `boat1` (`DramaDemo #76`, Notes 20–24).

mod helpers;
mod render_proof;

use std::path::Path;

use glam::Vec3;
use sh2_assets::formats::anm::parse_anm;
use sh2_assets::formats::demo::parse_demo_dds;
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::formats::TextureLoader;
use sh2_core::boat::{RowboatController, RowboatInput};
use sh2_core::campaign::{
    apply_post_cutscene_handoff, CampaignBoatTracker, BOAT_MDL_REL_PATH, FLAG_LAKE_BOARDED_BOAT,
    LAKE_BOAT_ROW_START_POS_MM, LAKE_BOAT_ROW_START_YAW_RAD, STAGE_LAKE_ID,
};
use sh2_core::cutscene::{find_drama_demo_by_no, DramaDemoPlayer};
use sh2_core::effects::{LIGHTHOUSE_BEACON_TEXTURE_FALLBACK_PATH, LIGHTHOUSE_BEACON_TEXTURE_PATH};
use sh2_core::event_camera::{EventCameraSystem, PostSequenceRestorePolicy};
use sh2_core::scenario::ScenarioKind;
use sh2_core::SimulationCore;

#[test]
fn sh2_428_boat_anm_byte_offset_retail_assets() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let root = &resolver.game_root;
    let boat1_dds_path = root.join("data/demo/boat1/boat1.dds");
    if !Path::new(&boat1_dds_path).exists() {
        return;
    }

    let boat_mdl = parse_mdl(&std::fs::read(root.join(BOAT_MDL_REL_PATH)).unwrap()).unwrap();
    let jms_mdl =
        parse_mdl(&std::fs::read(root.join("data/chr/jms/hhh_jms.mdl")).unwrap()).unwrap();

    // `boat1` (`DramaDemo #76`): `boat_pos` uses byte offset `0x819c` (`33,180`).
    let info1 = *find_drama_demo_by_no(76).expect("boat1 catalog entry");
    let script1 = parse_demo_dds(&std::fs::read(&boat1_dds_path).unwrap()).unwrap();
    let p1 = DramaDemoPlayer::new(info1, script1, false);
    let boat1_actor = p1
        .actors
        .iter()
        .find(|a| a.actor_name.eq_ignore_ascii_case("boat_pos"))
        .unwrap();
    assert_eq!(boat1_actor.anm_byte_offset, 0x819c);

    let b1_bytes = std::fs::read(root.join(&boat1_actor.anm_path)).unwrap();
    let b1_anm = parse_anm(
        &b1_bytes[boat1_actor.anm_byte_offset..],
        boat_mdl.bone_count,
        &boat_mdl.parents,
    )
    .unwrap();
    let j1_anm = parse_anm(
        &std::fs::read(root.join("data/demo/boat1/hhh_jms.anm")).unwrap(),
        jms_mdl.bone_count,
        &jms_mdl.parents,
    )
    .unwrap();
    assert_eq!(
        b1_anm.frames.len(),
        2_974,
        "boat1 (1078) + boat2 (1896) = 2974 frames"
    );
    assert_eq!(b1_anm.frames.len(), j1_anm.frames.len());

    // `boat2` (`77`) and `fukatsu_d` must stay at byte offset `0`.
    let info2 = *find_drama_demo_by_no(77).expect("boat2 catalog entry");
    let script2 = parse_demo_dds(&std::fs::read(root.join(info2.dds_path)).unwrap()).unwrap();
    let p2 = DramaDemoPlayer::new(info2, script2, false);
    let boat2_actor = p2
        .actors
        .iter()
        .find(|a| a.actor_name.eq_ignore_ascii_case("boat_pos"))
        .unwrap();
    assert_eq!(boat2_actor.anm_byte_offset, 0);
    let b2_anm = parse_anm(
        &std::fs::read(root.join(&boat2_actor.anm_path)).unwrap(),
        boat_mdl.bone_count,
        &boat_mdl.parents,
    )
    .unwrap();
    assert_eq!(b2_anm.frames.len(), 1_896);

    let fukatsu_bytes = std::fs::read(root.join("data/demo/fukatsu_d/boat.anm")).unwrap();
    assert_eq!(&fukatsu_bytes[0..4], &[0xaa, 0xaa, 0x0a, 0x00]);

    // `flear.tbn2` (`sh2pc.exe` `0x006bc0e8[0x16] = 4319`) decodes cleanly to `512×512`.
    let tex_loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    let flare = tex_loader
        .load_texture_for_quality(LIGHTHOUSE_BEACON_TEXTURE_PATH, false, false)
        .or_else(|_| {
            tex_loader.load_texture_for_quality(
                LIGHTHOUSE_BEACON_TEXTURE_FALLBACK_PATH,
                false,
                false,
            )
        })
        .expect("decode flear.tbn2");
    assert_eq!((flare.width, flare.height), (512, 512));
}

#[test]
fn sh2_428_boat_camera_unfreeze_and_on_boat_tracking() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    if !resolver.data_dir.join("bg/cd/cd01.cam").exists() {
        return;
    }

    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = STAGE_LAKE_ID;
    sim.scenario.current_room = "cd01".to_string();
    sim.scenario.flags.set(FLAG_LAKE_BOARDED_BOAT, true);
    sim.camera.load_room_cam("cd01", false);
    assert!(CampaignBoatTracker::is_rowing_active(
        STAGE_LAKE_ID,
        &sim.scenario.flags
    ));

    let start_pos = Vec3::from_array(LAKE_BOAT_ROW_START_POS_MM);
    sim.rowboat = RowboatController::new(start_pos, LAKE_BOAT_ROW_START_YAW_RAD);
    let mut ev_cam = EventCameraSystem::new();
    apply_post_cutscene_handoff(
        &mut sim,
        &mut ev_cam,
        Some(LAKE_BOAT_ROW_START_POS_MM),
        Some(LAKE_BOAT_ROW_START_YAW_RAD),
        PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
    );
    assert!(
        sim.camera.on_boat,
        "post-boat1 handoff must assert camera.on_boat = true"
    );

    let mut row_in = RowboatInput {
        left_trigger: 1.0,
        right_trigger: 1.0,
        enable_analog_trigger_rowing: true,
        full_power_mode: true,
        current_boat_anim_id: 0x20,
        ..Default::default()
    };
    for _ in 0..360 {
        row_in.current_boat_anim_id = sim.rowboat.oar_anim_frame.floor() as i16;
        let out = sim
            .rowboat
            .tick_full(&row_in, Some(&mut sim.scenario.playing_info), true);
        sim.tick_boat_camera_and_clock(out.james_sync.position, out.james_sync.yaw);
    }

    let moved_xz = Vec3::new(
        sim.rowboat.position.x - start_pos.x,
        0.0,
        sim.rowboat.position.z - start_pos.z,
    )
    .length();
    let cam_dist = (sim.camera.curr_snapshot.eye - sim.scenario.player_position).length();
    assert_eq!(sim.tick_counter, 360);
    assert!(
        moved_xz > 500.0,
        "expected boat XZ travel > 500mm, got {moved_xz}"
    );
    assert!(
        cam_dist < 6_500.0,
        "camera must track rowing boat within fog/clip range, got dist={cam_dist} (eye={:?}, plr={:?})",
        sim.camera.curr_snapshot.eye,
        sim.scenario.player_position
    );
}

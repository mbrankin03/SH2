//! Unit and retail `.cld` / `.mdl` integration tests for `modern_camera` (`SH2-93`).

use glam::Vec3;
use sh2_assets::formats::cld::{parse_cld, CldFile, WallSegment};
use sh2_assets::formats::demo::parse_demo_dds;
use sh2_assets::formats::mdls::parse_mdl;

use super::*;
use crate::camera::CameraSnapshot;
use crate::collision::CollisionWorld;
use crate::cutaway::{CutawayOverlayEngine, OverlayKind};
use crate::cutscene::{find_drama_demo_by_id, DramaDemoPlayer};
use crate::events::EventFlags;
use crate::scenario::PlayableCharacter;
use crate::timing::TimingConstants;

fn default_tick_input(pos: Vec3, yaw: f32) -> ModernCameraTickInput {
    ModernCameraTickInput {
        character: PlayableCharacter::James,
        player_pos: pos,
        player_yaw: yaw,
        linear_speed: 0.0,
        right_stick_x: 0.0,
        right_stick_y: 0.0,
        extra_yaw_delta_rad: 0.0,
        extra_pitch_delta_rad: 0.0,
        sensitivity: 1.0,
        ready_weapon: false,
        quick_turn_pressed: false,
        shoulder_swap_pressed: false,
        in_bug_room: false,
    }
}

fn retail_root() -> &'static str {
    "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"
}

#[test]
fn test_r3_mode_cycling_presets_and_smooth_crossfade() {
    let mut rig = ModernCameraRig::new();
    let rail = CameraSnapshot::default();
    let pos = Vec3::ZERO;
    let collision = CollisionWorld::create_synthetic_room(8000.0, 8000.0, 2000.0, 0.0, 0.0);
    let timing = TimingConstants::default();

    assert_eq!(rig.active_mode, GameplayCameraMode::ClassicPs2Rail);

    // 1. Default AllThree cycle: ClassicPs2Rail -> OverTheShoulder -> FirstPerson -> ClassicPs2Rail
    assert_eq!(
        rig.cycle_mode_r3(&rail, PlayableCharacter::James, pos, 0.0),
        GameplayCameraMode::OverTheShoulder
    );
    assert!(matches!(
        rig.transition,
        ModeTransitionState::Crossfading { .. }
    ));

    let inp = default_tick_input(pos, 0.0);
    let f_mid = rig.tick(&inp, &rail, &collision, &timing);
    assert!(f_mid.snapshot.eye.distance(rail.eye) > 1.0);
    for _ in 0..20 {
        rig.tick(&inp, &rail, &collision, &timing);
    }
    assert_eq!(rig.transition, ModeTransitionState::Settled);

    assert_eq!(
        rig.cycle_mode_r3(&rail, PlayableCharacter::James, pos, 0.0),
        GameplayCameraMode::FirstPerson
    );
    assert_eq!(
        rig.cycle_mode_r3(&rail, PlayableCharacter::James, pos, 0.0),
        GameplayCameraMode::ClassicPs2Rail
    );

    // 2. ClassicAndOts subset skips FirstPerson
    rig.cycle_preset = CameraCyclePreset::ClassicAndOts;
    assert_eq!(
        rig.cycle_mode_r3(&rail, PlayableCharacter::James, pos, 0.0),
        GameplayCameraMode::OverTheShoulder
    );
    assert_eq!(
        rig.cycle_mode_r3(&rail, PlayableCharacter::James, pos, 0.0),
        GameplayCameraMode::ClassicPs2Rail
    );
}

#[test]
fn test_ots_orbit_shoulder_swap_weapon_aim_and_flashlight_convergence() {
    let mut rig = ModernCameraRig::new();
    let rail = CameraSnapshot::default();
    let mut room = CldFile::create_synthetic_room(6000.0, 6000.0, 1800.0, 0.0, 0.0);
    // North target wall at Z = +1500 facing player at origin facing +Z (yaw = 0)
    room.walls.push(WallSegment::new(
        [-2000.0, 1500.0],
        [2000.0, 1500.0],
        -1800.0,
        100.0,
        1,
        0,
    ));
    let collision = CollisionWorld::from_cld(&room);
    let timing = TimingConstants::default();

    rig.active_mode = GameplayCameraMode::OverTheShoulder;
    rig.reset_to_player(PlayableCharacter::James, Vec3::ZERO, 0.0, &rail);

    // Default `ReticleMode::Off` (`SH2-236`) keeps reticle hidden even while aiming
    assert_eq!(rig.ots.reticle_mode, ReticleMode::Off);
    rig.ots.reticle_mode = ReticleMode::AimOnly;

    let mut inp = default_tick_input(Vec3::ZERO, 0.0);
    let base = rig.tick(&inp, &rail, &collision, &timing);
    // Right shoulder at yaw = 0 places camera at +X > 0 and behind player (Z < 0)
    assert!(base.snapshot.eye.x > 80.0);
    assert!(base.snapshot.eye.z < -400.0);
    assert_eq!(base.reticle, OtsReticleState::Hidden);

    // Toggle to Left Shoulder via L3 and hold Ready Weapon + pitch/yaw mouse/gyro input
    inp.shoulder_swap_pressed = true;
    inp.ready_weapon = true;
    inp.extra_yaw_delta_rad = 0.12;
    inp.extra_pitch_delta_rad = -0.08;
    rig.tick(&inp, &rail, &collision, &timing);
    inp.shoulder_swap_pressed = false;
    inp.extra_yaw_delta_rad = 0.0;
    inp.extra_pitch_delta_rad = 0.0;

    let mut aimed = base;
    for _ in 0..25 {
        aimed = rig.tick(&inp, &rail, &collision, &timing);
    }
    assert_eq!(rig.ots.shoulder_side, OtsShoulderSide::Left);
    assert!(
        aimed.snapshot.eye.x < -50.0,
        "Left shoulder shifts eye to -X"
    );
    assert!(
        aimed.snapshot.fov_y < base.snapshot.fov_y,
        "Aiming narrows FOV"
    );
    assert!(matches!(aimed.reticle, OtsReticleState::SubtleDot { .. }));
    // Ranged aim ray follows the OTS pitched/yawed look direction (+X > 0, -Y < 0), while the
    // chest-pocket flashlight stays anchored to James's body facing (`player_yaw == 0` -> +Z, `SH2-359`).
    assert!(aimed.aim_dir.x > 0.05);
    assert!(aimed.aim_dir.y < -0.02);
    assert!((aimed.flashlight_dir - Vec3::Z).length() < 1e-4);
}

#[test]
fn test_spring_arm_against_retail_woodside_and_brookhaven_cld_corridors() {
    let root = retail_root();
    let ap06_path = format!("{root}/data/bg/ap/ap06.cld");
    if !std::path::Path::new(&ap06_path).exists() {
        return;
    }

    // 1. Retail Woodside Apartments 2F Corridor (`ap06.cld`) & Lobby (`ap01.cld`)
    let ap06 = parse_cld(&std::fs::read(&ap06_path).expect("read ap06.cld")).expect("parse ap06");
    let col_ap06 = CollisionWorld::from_cld(&ap06);
    assert!(!col_ap06.walls.is_empty());

    // Pick an actual corridor wall from `ap06.cld` and place James 220 units (~44 cm) inside it,
    // backing the 640-unit OTS boom directly toward the wall plane!
    let wall = col_ap06
        .walls
        .iter()
        .find(|w| w.group == 1 && w.y_top <= -1200.0 && w.y_bottom >= -50.0)
        .expect("ap06 corridor wall");
    let mid_x = 0.5 * (wall.start[0] + wall.end[0]);
    let mid_z = 0.5 * (wall.start[1] + wall.end[1]);
    let dx = wall.end[0] - wall.start[0];
    let dz = wall.end[1] - wall.start[1];
    let len = (dx * dx + dz * dz).sqrt().max(1.0);
    let nx = -dz / len;
    let nz = dx / len;
    // Place James 220 units along +normal from the wall midpoint, facing +normal so boom (-forward) shoots straight through the wall!
    let james_pos = Vec3::new(mid_x + nx * 220.0, -10.0, mid_z + nz * 220.0);
    let facing_yaw = nx.atan2(nz);

    let mut ots = OtsCameraRig::default();
    ots.reset_to_player(james_pos, facing_yaw);
    let cfg = SpringArmConfig::default();
    let (snap, _, _, _) = ots.tick(&default_tick_input(james_pos, facing_yaw), &col_ap06, &cfg);
    assert!(
        ots.spring_arm.last_hit_fraction < 0.5,
        "ap06 corridor wall must occlude 640-unit OTS boom (got {})",
        ots.spring_arm.last_hit_fraction
    );
    assert!(
        ots.spring_arm.current_distance < 220.0,
        "Spring arm must pull in inside ap06 corridor wall without clipping outside"
    );
    assert!(snap.eye.is_finite());

    // 2. Retail `ap01.cld` (ceiling at Y = -1200.0) & Brookhaven `hp05.cld` (ceiling at Y = -1450.0):
    // Looking sharply downward (pitch > 0 -> boom swings upward toward -Y ceiling) must clamp below ceiling!
    for (rel_cld, expected_ceiling_y) in [
        ("data/bg/ap/ap01.cld", -1200.0_f32),
        ("data/bg/hp/hp05.cld", -1450.0_f32),
    ] {
        let bytes = std::fs::read(format!("{root}/{rel_cld}")).expect("read retail cld");
        let cld = parse_cld(&bytes).expect("parse retail cld");
        let col = CollisionWorld::from_cld(&cld);
        let tri = &col.floors[0];
        let cx = (tri.v[0][0] + tri.v[1][0] + tri.v[2][0]) / 3.0;
        let cy = (tri.v[0][1] + tri.v[1][1] + tri.v[2][1]) / 3.0;
        let cz = (tri.v[0][2] + tri.v[1][2] + tri.v[2][2]) / 3.0;

        let mut rig_ceil = OtsCameraRig::default();
        rig_ceil.config.hip_boom_distance = 1100.0;
        rig_ceil.reset_to_player(Vec3::new(cx, cy, cz), 0.0);
        rig_ceil.orbit_pitch = 1.00; // Looking steep down -> boom points steep up (-Y) into ceiling
        let floor_pos = Vec3::new(cx, cy, cz);
        let (csnap, _, _, _) = rig_ceil.tick(&default_tick_input(floor_pos, 0.0), &col, &cfg);
        assert!(
            csnap.eye.y >= expected_ceiling_y + cfg.ceiling_standoff_units - 1.0,
            "{rel_cld}: eye.y ({}) must not clip above ceiling ({expected_ceiling_y})",
            csnap.eye.y
        );
    }
}

#[test]
fn test_first_person_retail_head_bone_anchoring_visibility_and_sway() {
    let root = retail_root();
    let jms_path = format!("{root}/data/chr/jms/hll_jms.mdl");
    if std::path::Path::new(&jms_path).exists() {
        for (rel, ch, expected_y) in [
            (
                "data/chr/jms/hll_jms.mdl",
                PlayableCharacter::James,
                -844.6_f32,
            ),
            (
                "data/chr/jms/hhh_jms.mdl",
                PlayableCharacter::James,
                -844.6_f32,
            ),
            (
                "data/chr/mar/lll_mar.mdl",
                PlayableCharacter::Maria,
                -825.6_f32,
            ),
            (
                "data/chr/mar/hhh_mar.mdl",
                PlayableCharacter::Maria,
                -825.6_f32,
            ),
        ] {
            let mdl = parse_mdl(&std::fs::read(format!("{root}/{rel}")).expect("read mdl"))
                .expect("parse mdl");
            let spec = CharacterHeadRigSpec::for_character(ch);
            let eye = spec.resolve_world_eye_anchor(
                Vec3::new(100.0, 0.0, 200.0),
                0.0,
                Some(&mdl.initial_matrices),
            );
            assert!(
                (eye.y - expected_y).abs() < 2.0,
                "{rel}: expected head-rig eye Y ~ {expected_y}, got {}",
                eye.y
            );
        }
    }

    let mut rig = ModernCameraRig::new();
    let rail = CameraSnapshot::default();
    let collision = CollisionWorld::create_synthetic_room(4000.0, 4000.0, 1600.0, 0.0, 0.0);
    let timing = TimingConstants::default();

    rig.active_mode = GameplayCameraMode::FirstPerson;
    rig.first_person.config.fov_y_degrees = 85.0;
    rig.reset_to_player(PlayableCharacter::James, Vec3::ZERO, 0.0, &rail);

    let mut inp = default_tick_input(Vec3::ZERO, 0.0);
    inp.linear_speed = 1200.0;
    inp.extra_pitch_delta_rad = -5.0; // Extreme upward flick -> must clamp to min_pitch_radians
    let f1 = rig.tick(&inp, &rail, &collision, &timing);
    assert_eq!(f1.player_visibility, PlayerMeshVisibility::HideHeadOnly);
    assert!((f1.near_clip - FIRST_PERSON_NEAR_CLIP_UNITS).abs() < 1e-4);
    assert!((f1.snapshot.fov_y - 85.0_f32.to_radians()).abs() < 1e-4);
    assert!((rig.first_person.look_pitch - rig.first_person.config.min_pitch_radians).abs() < 1e-4);

    // Disable head-bob -> bob_phase decays and sway offset is zero
    rig.first_person.head_bob_mode = HeadBobMode::Disabled;
    inp.extra_pitch_delta_rad = 0.0;
    let f2 = rig.tick(&inp, &rail, &collision, &timing);
    assert!((f2.aim_dir - f2.flashlight_dir).length() < 1e-5);

    // Animated crouched external_model_head (> 250 units below upright bind pose) must keep HideHeadOnly
    rig.first_person.external_model_head = Some(Vec3::new(0.0, -505.0, -10.0));
    for _ in 0..20 {
        rig.tick(&inp, &rail, &collision, &timing);
    }
    let crouched = rig.tick(&inp, &rail, &collision, &timing);
    assert_eq!(
        crouched.player_visibility,
        PlayerMeshVisibility::HideHeadOnly,
        "Animated/crouched head bone pose must never pop FullBody head geometry inside FPS camera"
    );

    // Gradual 180-degree quick-turn steps at QUICK_TURN_SPEED_RAD_PER_SEC (~0.0916 rad/tick), never snapping in 1 tick
    rig.first_person.look_yaw = 0.0;
    inp.quick_turn_pressed = true;
    rig.tick(&inp, &rail, &collision, &timing);
    inp.quick_turn_pressed = false;
    assert!(
        rig.first_person.look_yaw.abs() > 0.05 && rig.first_person.look_yaw.abs() < 0.20,
        "Quick-turn tick 1 must step smoothly (~0.0916 rad), got {}",
        rig.first_person.look_yaw
    );
    for _ in 0..40 {
        rig.tick(&inp, &rail, &collision, &timing);
    }
    assert!((rig.first_person.look_yaw.abs() - std::f32::consts::PI).abs() < 1e-3);
}

#[test]
fn test_cutscene_and_cutaway_handoffs_preserve_and_restore_modern_mode() {
    let mut rig = ModernCameraRig::new();
    let rail = CameraSnapshot::default();
    let collision = CollisionWorld::create_synthetic_room(6000.0, 6000.0, 2000.0, 0.0, 0.0);
    let timing = TimingConstants::default();

    rig.active_mode = GameplayCameraMode::FirstPerson;
    rig.reset_to_player(PlayableCharacter::James, Vec3::ZERO, 0.0, &rail);
    let inp = default_tick_input(Vec3::ZERO, 0.0);
    let fps_frame = rig.tick(&inp, &rail, &collision, &timing);
    assert_eq!(
        fps_frame.player_visibility,
        PlayerMeshVisibility::HideHeadOnly
    );

    // 1. 2D Puzzle Cutaway (`apt_clock_open`) locks camera & suppresses R3, then blends out cleanly
    let mut cutaway = CutawayOverlayEngine::new();
    let flags = EventFlags::default();
    cutaway.set_picture(Some("apt_clock_open"), &flags);
    assert_eq!(cutaway.kind(), OverlayKind::ClockOpen);
    rig.sync_cutaway(&cutaway);
    assert_eq!(
        rig.cycle_mode_r3(&rail, PlayableCharacter::James, Vec3::ZERO, 0.0),
        GameplayCameraMode::FirstPerson,
        "R3 must not swap modes while in a 2D puzzle cutaway"
    );
    cutaway.set_picture(None, &flags);
    rig.sync_cutaway(&cutaway);
    assert!(matches!(
        rig.handoff,
        ExternalCameraHandoff::BlendingOutOfExternal { .. }
    ));
    for _ in 0..25 {
        rig.tick(&inp, &rail, &collision, &timing);
    }
    assert!(matches!(rig.handoff, ExternalCameraHandoff::GameplayActive));

    // 2. Retail `.dds` Cutscene (`tenbou.dds` SH2-63) forces FullBody during cutscene, then restores FirstPerson!
    let tenbou_path = format!("{}/data/demo/tenbou/tenbou.dds", retail_root());
    if std::path::Path::new(&tenbou_path).exists() {
        let info = find_drama_demo_by_id("tenbou").expect("tenbou info");
        let dds = parse_demo_dds(&std::fs::read(&tenbou_path).expect("read tenbou")).expect("dds");
        let mut player = DramaDemoPlayer::new(*info, dds, false);
        player.camera.is_hard_cut = false;
        rig.sync_cutscene(Some(&player));
        assert!(matches!(
            rig.handoff,
            ExternalCameraHandoff::BlendingIntoCutscene { .. }
        ));
        let cs_frame = rig.tick(&inp, &rail, &collision, &timing);
        assert_eq!(
            cs_frame.player_visibility,
            PlayerMeshVisibility::FullBody,
            "James's head/body must be restored to FullBody during real-time .dds cutscenes"
        );

        player.skip();
        rig.sync_cutscene(Some(&player));
        assert!(matches!(
            rig.handoff,
            ExternalCameraHandoff::BlendingOutOfExternal { .. }
        ));
        for _ in 0..25 {
            rig.tick(&inp, &rail, &collision, &timing);
        }
        let restored = rig.tick(&inp, &rail, &collision, &timing);
        assert_eq!(restored.active_mode, GameplayCameraMode::FirstPerson);
        assert_eq!(
            restored.player_visibility,
            PlayerMeshVisibility::HideHeadOnly
        );
    }
}

#[test]
fn test_sh2_212_scripted_event_camera_overrides_all_modes_and_restores_cleanly() {
    use crate::scenario::ScenarioKind;
    use crate::simulation::SimulationCore;

    let scripted_shot = CameraSnapshot {
        eye: Vec3::from_array(crate::events::STG5_BLOOD_TRAIL_CAM_EYE),
        target: Vec3::from_array(crate::events::STG5_BLOOD_TRAIL_CAM_WATCH),
        up: Vec3::new(0.0, -1.0, 0.0),
        fov_y: 45.0_f32.to_radians(),
    };

    for mode in [
        GameplayCameraMode::ClassicPs2Rail,
        GameplayCameraMode::OverTheShoulder,
        GameplayCameraMode::FirstPerson,
    ] {
        let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
        sim.snap_player_transform(Vec3::new(3788.4, 0.0, -39_740.4), 1.25);
        sim.modern_camera.active_mode = mode;
        sim.reset_cameras_to_player(Vec3::new(3788.4, 0.0, -39_740.4), 1.25);

        // Activate scripted event camera (`vcSetEventCamParamRefView` `0x0019db10` / `0x0051d280`).
        sim.sync_scripted_event_camera(Some((scripted_shot, true)), false);

        // All three modes must immediately yield to the exact scripted shot with FullBody and
        // standard PS2 near-clip (never FPS `8.0` or `HideHeadOnly`), even with 0 sim ticks.
        let snap = sim.active_camera_snapshot(0.5);
        assert!(
            (snap.eye - scripted_shot.eye).length() < 1e-3,
            "{mode:?}: expected scripted eye {:?}, got {:?}",
            scripted_shot.eye,
            snap.eye
        );
        assert!(
            (snap.target - scripted_shot.target).length() < 1e-3,
            "{mode:?}: expected scripted target {:?}, got {:?}",
            scripted_shot.target,
            snap.target
        );
        assert_eq!(sim.player_mesh_visibility(), PlayerMeshVisibility::FullBody);
        assert!((sim.active_near_clip(1.0) - STANDARD_NEAR_CLIP_UNITS).abs() < 1e-4);

        // `R3` camera cycling and mouse look must be suppressed while locked.
        sim.input.press_camera_mode_cycle();
        sim.accumulate_mouse_motion_dots(400.0, -200.0);
        sim.scenario.player_yaw = -std::f32::consts::FRAC_PI_2;
        sim.tick();
        assert_eq!(sim.active_camera_mode(), mode);
        assert!(
            (sim.scenario.player_yaw - (-std::f32::consts::FRAC_PI_2)).abs() < 1e-4,
            "{mode:?}: modern camera must not overwrite scripted player_yaw while locked"
        );
        assert!(
            (sim.active_camera_eye(1.0) - scripted_shot.eye).length() < 1e-3,
            "{mode:?}: scripted camera must remain locked across ticks"
        );

        // Release scripted camera at a new post-cutscene pose (`vcReturnPreAutoCamWork(1)`).
        let post_pos = Vec3::new(2125.0, 0.0, -37_000.0);
        sim.snap_player_transform(post_pos, 0.0);
        sim.sync_scripted_event_camera(None, true);
        assert_eq!(sim.active_camera_mode(), mode);
        assert!(matches!(
            sim.modern_camera.handoff,
            ExternalCameraHandoff::GameplayActive
        ));
        match mode {
            GameplayCameraMode::FirstPerson => {
                assert!(sim.modern_camera.first_person.look_yaw.abs() < 1e-4);
                assert_eq!(
                    sim.player_mesh_visibility(),
                    PlayerMeshVisibility::HideHeadOnly
                );
                assert!((sim.active_near_clip(1.0) - FIRST_PERSON_NEAR_CLIP_UNITS).abs() < 1e-4);
            }
            GameplayCameraMode::OverTheShoulder => {
                assert!(sim.modern_camera.ots.orbit_yaw.abs() < 1e-4);
                assert_eq!(sim.player_mesh_visibility(), PlayerMeshVisibility::FullBody);
            }
            GameplayCameraMode::ClassicPs2Rail => {
                assert_eq!(sim.player_mesh_visibility(), PlayerMeshVisibility::FullBody);
            }
        }
    }
}

#[test]
fn sh2_223_fps_constrain_eye_enforces_standoff_when_wall_lies_just_past_desired_eye() {
    use sh2_assets::formats::cld::{CldFile, WallSegment};

    // Place a vertical fence wall at `z = 100.0`, player at `z = 38.0`, and `desired_eye` at
    // `z = 90.0` (only 10 units short of the fence — `sweep_ray_against_cld` from 38 -> 90 misses
    // the wall at 100, yet `first_person_eye_standoff_units = 32.0` must still push the eye back
    // to `z <= 68.0` so the 8-unit FPS near-clip frustum never slices through the fence).
    let cld = CldFile {
        walls: vec![WallSegment {
            start: [-500.0, 100.0],
            end: [500.0, 100.0],
            y_top: -2000.0,
            y_bottom: 0.0,
            group: 1,
            material: 0,
        }],
        ..CldFile::default()
    };
    let collision = CollisionWorld::from_cld(&cld);
    let cfg = SpringArmConfig::default();

    let player_pos = Vec3::new(0.0, 0.0, 38.0);
    let desired_eye = Vec3::new(0.0, -840.0, 90.0);
    let constrained = constrain_eye_in_room(player_pos, desired_eye, &collision, &cfg);

    let dist_to_wall = 100.0 - constrained.z;
    assert!(
        dist_to_wall >= cfg.first_person_eye_standoff_units - 1e-3,
        "FPS eye must maintain >= {} units standoff from wall just past desired_eye (got {dist_to_wall:.2})",
        cfg.first_person_eye_standoff_units
    );
}

#[test]
fn sh2_223_fps_constrain_eye_resolves_90_degree_corner_standoff() {
    use sh2_assets::formats::cld::{CldFile, WallSegment};

    // Two perpendicular walls meeting at `(100.0, 100.0)`: player at `(40.0, 40.0)`,
    // `desired_eye` at `(90.0, -840.0, 90.0)` (10 units short of BOTH walls).
    let cld = CldFile {
        walls: vec![
            WallSegment {
                start: [-500.0, 100.0],
                end: [100.0, 100.0],
                y_top: -2000.0,
                y_bottom: 0.0,
                group: 1,
                material: 0,
            },
            WallSegment {
                start: [100.0, -500.0],
                end: [100.0, 100.0],
                y_top: -2000.0,
                y_bottom: 0.0,
                group: 1,
                material: 0,
            },
        ],
        ..CldFile::default()
    };
    let collision = CollisionWorld::from_cld(&cld);
    let cfg = SpringArmConfig::default();

    let constrained = constrain_eye_in_room(
        Vec3::new(40.0, 0.0, 40.0),
        Vec3::new(90.0, -840.0, 90.0),
        &collision,
        &cfg,
    );
    let dist_x = 100.0 - constrained.x;
    let dist_z = 100.0 - constrained.z;
    assert!(
        dist_x >= cfg.first_person_eye_standoff_units - 1e-3
            && dist_z >= cfg.first_person_eye_standoff_units - 1e-3,
        "FPS eye in 90-deg corner must maintain >= {} standoff from both walls (dx={dist_x:.2}, dz={dist_z:.2})",
        cfg.first_person_eye_standoff_units
    );
}

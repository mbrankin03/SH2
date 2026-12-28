//! `SH2-434` Toluca Lake James-to-oar 1:1 PS2/PC hand alignment & 150-frame stroke parity tests.
//!
//! Ground truth:
//! - `SLUS_202.28` `boat_anim` (`0x0039a610`): `[1]` `0..=149`, `[2]` `150..=299`, `[3]` `300..=449`, `[4]` `450..=473`.
//! - `sh2pc.exe` `0x00665f30` `"data/chr/jms/jms_stg_lake.anm"` & stage anim table `0x008cc708..0x008cc738`:
//!   `0x4e21` `1024..=1043` (20 base frames), `0x4e24` `1044..=1193` (rel `20..=169`),
//!   `0x4e25` `1194..=1343` (rel `170..=319`), `0x4e26` `1344..=1493` (rel `320..=469`).
//! - `SLUS_202.28` `BoatPlayerCheckControl` (`0x0026be30`) + `BoatPlayerCheckAnime` (`0x0010ec40`).

use std::fs;
use std::path::PathBuf;

use glam::Vec3;
use sh2_assets::formats::anm::{compute_bind_locals, evaluate_pose, parse_anm};
use sh2_assets::parse_mdl;
use sh2_core::boat::{BoatRowMode, RowboatController, RowboatInput, BOAT_OAR_STROKE_FRAME_COUNT};
use sh2_core::campaign::{
    boat_anim_frame_range, james_boat_anim_frame_range, resolve_james_boat_hand_poses,
    sample_clip_loop_frames, BOAT_ANM_REL_PATH, BOAT_MDL_REL_PATH, JAMES_BOAT_ANM_REL_PATH,
    JAMES_BOAT_LEFT_HAND_POSE, JAMES_BOAT_RIGHT_HAND_POSE,
};

fn retail_root() -> Option<PathBuf> {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    if resolver.data_dir.join("chr/boat/boat.mdl").exists() {
        Some(resolver.data_dir.parent().unwrap().to_path_buf())
    } else {
        None
    }
}

fn dist3(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

#[test]
fn sh2_434_full_150_frame_stroke_advances_through_recovery_and_wraps_cleanly() {
    for enable_ee in [false, true] {
        let mut boat = RowboatController::new(Vec3::ZERO, 0.0);
        let input = RowboatInput {
            left_trigger: 1.0,
            right_trigger: 1.0,
            enable_analog_trigger_rowing: true,
            full_power_mode: true,
            current_boat_anim_id: 0x20,
            ..Default::default()
        };
        let mut saw_recovery = false;
        let mut wrapped = false;
        let mut prev = 0.0f32;
        for _ in 0..400 {
            boat.tick_full(&input, None, enable_ee);
            assert!(
                boat.oar_anim_frame >= 0.0 && boat.oar_anim_frame < BOAT_OAR_STROKE_FRAME_COUNT,
                "oar_anim_frame={} must stay in [0, 150)",
                boat.oar_anim_frame
            );
            if boat.oar_anim_frame > 100.0 {
                saw_recovery = true;
            }
            if prev > 140.0 && boat.oar_anim_frame < 10.0 {
                wrapped = true;
            }
            prev = boat.oar_anim_frame;
        }
        assert!(
            saw_recovery,
            "enable_ee={enable_ee}: stroke must reach recovery phase (> 100.0), not truncate at 76.0"
        );
        assert!(
            wrapped,
            "enable_ee={enable_ee}: stroke must wrap smoothly at 150.0 back to 0.0"
        );
    }

    // Sub-frame interpolation across both forward (149.5 -> 0.5) and reverse (0.5 -> 149.5) wraps
    let mut boat = RowboatController::new(Vec3::ZERO, 0.0);
    boat.prev_oar_anim_frame = 149.5;
    boat.oar_anim_frame = 0.5;
    let (_, _, mid_fwd) = boat.interpolated_pose(0.5);
    assert!(
        mid_fwd < 0.05 || mid_fwd > 149.95,
        "forward wrap midpoint should be ~0.0, got {mid_fwd}"
    );

    boat.prev_oar_anim_frame = 0.5;
    boat.oar_anim_frame = 149.5;
    let (_, _, mid_rev) = boat.interpolated_pose(0.5);
    assert!(
        mid_rev < 0.05 || mid_rev > 149.95,
        "reverse wrap midpoint should be ~0.0, got {mid_rev}"
    );
}

#[test]
fn sh2_434_clip_loop_sampler_never_bleeds_across_adjacent_clips() {
    for mode in [BoatRowMode::Both, BoatRowMode::Right, BoatRowMode::Left] {
        let (bs, be) = boat_anim_frame_range(Some(mode));
        assert_eq!(
            sample_clip_loop_frames(bs, be, 149.75, 474),
            (be as usize, bs as usize, 0.75)
        );

        let (js, je) = james_boat_anim_frame_range(mode);
        assert_eq!(
            sample_clip_loop_frames(js, je, 149.75, 470),
            (je as usize, js as usize, 0.75)
        );
    }
    let (ps, pe) = boat_anim_frame_range(None);
    assert_eq!(
        sample_clip_loop_frames(ps, pe, 23.25, 474),
        (473, 450, 0.25)
    );

    // `PlayerCheckModelParts` (`SLUS_202.28` `0x001098d0` / `sh2pc.exe` `FUN_0052fa50`):
    // rowing forces right=5, left=0x10 oar-grip fists; non-rowing preserves weapon/empty poses.
    assert_eq!(
        resolve_james_boat_hand_poses(true, 3, 14),
        (JAMES_BOAT_RIGHT_HAND_POSE, JAMES_BOAT_LEFT_HAND_POSE)
    );
    assert_eq!(resolve_james_boat_hand_poses(true, 8, 17), (5, 0x10));
    assert_eq!(resolve_james_boat_hand_poses(false, 8, 17), (8, 17));
}

#[test]
fn sh2_434_retail_james_hands_locked_to_oar_handles_across_all_450_rowing_frames() {
    let Some(root) = retail_root() else {
        return;
    };

    let boat_mdl = parse_mdl(&fs::read(root.join(BOAT_MDL_REL_PATH)).unwrap()).unwrap();
    let boat_anm = parse_anm(
        &fs::read(root.join(BOAT_ANM_REL_PATH)).unwrap(),
        boat_mdl.bone_count,
        &boat_mdl.parents,
    )
    .unwrap();
    let boat_bind = compute_bind_locals(&boat_mdl.parents, &boat_mdl.initial_matrices);

    // Stage 38 live gameplay uses 41-bone `lll_jms.mdl` (`CharaDataLoadStage` `0x00235fe0`,
    // `Event/chara_data_load.c:203-210`), matching `jms_stg_lake.anm`'s 41-bone skeleton and
    // carrying the `pose_index = 5` / `0x10` oar-grip fist submeshes.
    let jms_mdl = parse_mdl(&fs::read(root.join("data/chr/jms/lll_jms.mdl")).unwrap()).unwrap();
    assert_eq!(jms_mdl.bone_count, 41);
    let jms_bind = compute_bind_locals(&jms_mdl.parents, &jms_mdl.initial_matrices);
    let jms_lake_anm = parse_anm(
        &fs::read(root.join(JAMES_BOAT_ANM_REL_PATH)).unwrap(),
        jms_mdl.bone_count,
        &jms_mdl.parents,
    )
    .unwrap();

    assert_eq!(boat_anm.frames.len(), 474);
    assert_eq!(jms_lake_anm.frames.len(), 470);

    // Identify exact left/right hand bone indices on 41-bone `lll_jms.mdl` at catch `f = 0` (`lake[20]`).
    let bp0 = evaluate_pose(&boat_mdl.parents, &boat_bind, &boat_anm.frames[0]);
    let b1_0 = [bp0[1][0][3], bp0[1][1][3], bp0[1][2][3]];
    let b2_0 = [bp0[2][0][3], bp0[2][1][3], bp0[2][2][3]];
    let jp0 = evaluate_pose(&jms_mdl.parents, &jms_bind, &jms_lake_anm.frames[20]);
    let (left_hand_bone, dl0) = jp0
        .iter()
        .enumerate()
        .map(|(i, m)| (i, dist3([m[0][3], m[1][3], m[2][3]], b1_0)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    let (right_hand_bone, dr0) = jp0
        .iter()
        .enumerate()
        .map(|(i, m)| (i, dist3([m[0][3], m[1][3], m[2][3]], b2_0)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    eprintln!(
        "lll_jms.mdl (41 bones): closest hand bones to b1/b2 at catch f=0: L=bone {left_hand_bone} ({dl0:.1} mm), R=bone {right_hand_bone} ({dr0:.1} mm)"
    );

    for mode in [BoatRowMode::Both, BoatRowMode::Right, BoatRowMode::Left] {
        let (b_start, b_end) = boat_anim_frame_range(Some(mode));
        let (j_start, j_end) = james_boat_anim_frame_range(mode);
        assert_eq!(b_end - b_start, 149);
        assert_eq!(j_end - j_start, 149);

        let mut max_dl = 0.0f32;
        let mut max_dr = 0.0f32;
        for off in 0..150usize {
            let bp = evaluate_pose(
                &boat_mdl.parents,
                &boat_bind,
                &boat_anm.frames[b_start as usize + off],
            );
            let b_left = [bp[1][0][3], bp[1][1][3], bp[1][2][3]];
            let b_right = [bp[2][0][3], bp[2][1][3], bp[2][2][3]];

            let jp = evaluate_pose(
                &jms_mdl.parents,
                &jms_bind,
                &jms_lake_anm.frames[j_start as usize + off],
            );
            let j_left = [
                jp[left_hand_bone][0][3],
                jp[left_hand_bone][1][3],
                jp[left_hand_bone][2][3],
            ];
            let j_right = [
                jp[right_hand_bone][0][3],
                jp[right_hand_bone][1][3],
                jp[right_hand_bone][2][3],
            ];

            max_dl = max_dl.max(dist3(j_left, b_left));
            max_dr = max_dr.max(dist3(j_right, b_right));
        }

        // On 41-bone `lll_jms.mdl`, bones 35 & 40 are the left/right wrist joints (~46.5 mm from
        // palm grip center on the oar handle; articulated fingers live in the `pose_index = 5`/`0x10`
        // fist submeshes rather than separate finger bones). Verify lock within 52 mm (< 6 mm drift
        // from the 46.5 mm wrist-to-handle radius across all 150 frames, vs 369.5 mm on `jms_boat.anm`).
        assert_eq!(left_hand_bone, 35);
        assert_eq!(right_hand_bone, 40);
        assert!(
            max_dl < 52.0 && max_dr < 52.0,
            "Mode {mode:?}: James wrists must stay locked to oar handles (< 52 mm), got L={max_dl:.1} mm, R={max_dr:.1} mm"
        );
    }
}

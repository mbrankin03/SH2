//! Camera-vs-player tick-order parity tests reproducing `retail_trace.jsonl` `#6602`–`#6618`
//! (`SH2-491`).
//!
//! Ground truth:
//! - `SLUS_202.28` `draw_main` (`0x0019feb0`, `sh2gfw_drawloop_main.c:164-170`) calls
//!   `sh2gfw_test_shcamera_main` (`0x00174290`) -> `vcMoveAndSetCamera` (`0x0019df50`) ->
//!   `vcPreSetCharaDataForCamera` (`0x0026f780`) BEFORE `Draw_Character_And_Shadow` (`0x001a0500`)
//!   -> `sh2gfw_Exec_AnimeAndCollision` (`0x0012e760`) -> `shCharacterExecFunctionAll` (`0x0011ea50`)
//!   -> `PlayerFunction` (`0x0010ede0`).
//! - Retail `sh2pc.exe` `FUN_00476b40` (`0x00476b40`, `sh2pc_00470000.c:5268-5277`) calls
//!   `FUN_0047cba0` (`0x0047cba0`) -> `FUN_005193a0` (`0x005193a0`) -> `FUN_00521d10` (`0x00521d10`)
//!   -> `FUN_0051fa10` (`0x0051fa10`) -> `FUN_0051c100` (`0x0051c100`) BEFORE `FUN_0050b590`
//!   (`0x0050b590`, `sh2pc_00500000.c:7383-7392`) -> `FUN_00538c40` (`0x00538c40`).

use std::time::Duration;

use sh2_core::clock::EngineClock;

use super::{
    run_headless_trace_diff, sample_header, sample_snapshot, strict_vanilla_parity_config,
    GoldenTraceFile, MirroredInput, TraceDiffTolerances,
};

struct RetailTraceRow {
    frame_idx: u64,
    elapsed_ms: u64,
    dpad_up: bool,
    run_held: bool,
    pos_mm: [f32; 3],
    eye_x_mm: f32,
}

const fn row(
    frame_idx: u64,
    elapsed_ms: u64,
    dpad_up: bool,
    run_held: bool,
    pos_mm: [f32; 3],
    eye_x_mm: f32,
) -> RetailTraceRow {
    RetailTraceRow {
        frame_idx,
        elapsed_ms,
        dpad_up,
        run_held,
        pos_mm,
        eye_x_mm,
    }
}

/// Exact live retail `sh2pc.exe` `ob01` snapshots from `traces/retail_trace.jsonl` `#6601..#6618`.
const OB01_RETAIL_6601_6618: &[RetailTraceRow] = &[
    row(
        6601,
        317277,
        false,
        false,
        [19349.363, -69.84096, -564.9636],
        19399.375,
    ),
    row(
        6602,
        317302,
        true,
        false,
        [19345.992, -69.841064, -569.1137],
        19399.375,
    ),
    row(
        6603,
        317327,
        true,
        false,
        [19338.592, -69.84137, -578.2224],
        19398.617,
    ),
    row(
        6604,
        317352,
        true,
        false,
        [19334.562, -69.84154, -583.18097],
        19397.865,
    ),
    row(
        6605,
        317377,
        true,
        false,
        [19325.848, -69.84187, -593.9066],
        19395.625,
    ),
    row(
        6606,
        317402,
        true,
        false,
        [19321.162, -69.8421, -599.67365],
        19394.143,
    ),
    row(
        6607,
        317427,
        true,
        false,
        [19311.135, -69.84248, -612.0162],
        19390.457,
    ),
    row(
        6608,
        317452,
        true,
        false,
        [19305.793, -69.8427, -618.5917],
        19388.258,
    ),
    row(
        6609,
        317477,
        true,
        false,
        [19294.451, -69.843124, -632.55115],
        19383.152,
    ),
    row(
        6610,
        317502,
        true,
        true,
        [19281.05, -69.84364, -649.0438],
        19380.25,
    ),
    row(
        6611,
        317527,
        true,
        true,
        [19253.463, -69.8448, -682.99927],
        19372.123,
    ),
    row(
        6612,
        317552,
        true,
        true,
        [19239.275, -69.84538, -700.4621],
        19366.973,
    ),
    row(
        6613,
        317577,
        true,
        true,
        [19210.111, -69.84654, -736.35785],
        19354.67,
    ),
    row(
        6614,
        317602,
        true,
        true,
        [19195.135, -69.84715, -754.79083],
        19347.578,
    ),
    row(
        6615,
        317627,
        true,
        true,
        [19164.395, -69.84839, -792.6269],
        19331.645,
    ),
    row(
        6616,
        317652,
        true,
        true,
        [19148.63, -69.849, -812.03],
        19322.852,
    ),
    row(
        6617,
        317677,
        true,
        true,
        [19116.314, -69.85034, -851.8064],
        19303.715,
    ),
    row(
        6618,
        317702,
        true,
        true,
        [19099.762, -69.85095, -872.1797],
        19293.41,
    ),
];

#[test]
fn engine_clock_25ms_polling_alternates_1_and_2_ticks_matching_retail_6602_6612() {
    let mut clock = EngineClock::new(60);
    // Starting from `4 ms` residual accumulator (matches `f=6601` after `f=6573..6601` trace dt).
    clock.advance(Duration::from_millis(4));
    let mut counts = Vec::new();
    for _ in 0..12 {
        clock.advance(Duration::from_millis(25));
        let mut ticks = 0u32;
        while clock.step() {
            ticks += 1;
        }
        counts.push(ticks);
    }
    assert_eq!(counts, vec![1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2]);
}

#[test]
fn ob01_trace_6601_to_6618_matches_retail_camera_and_player_without_1frame_lag() {
    if !sh2_assets::AssetPathResolver::resolve()
        .data_dir
        .join("bg/ob/ob01.cam")
        .exists()
    {
        return;
    }

    let yaw = -2.459_293_4_f32;
    let mut frames = Vec::with_capacity(OB01_RETAIL_6601_6618.len() + 1);
    // Prepend one idle frame 21ms earlier so `f=6601` leaves `acc ~= 4.33 ms`,
    // matching `f=6602` = 1 tick, `f=6603` = 2 ticks, `f=6610` = 1 tick, `f=6611` = 2 ticks.
    let mut pre = sample_snapshot(6600, [19349.363, -69.84096, -564.9636], yaw);
    pre.elapsed_ms = 317_256;
    pre.stage_id = 3;
    pre.room_id = 2;
    pre.event_index = 4;
    pre.camera.eye_mm = [19399.375, -4570.0, -16552.0];
    pre.camera.target_mm = [19399.375, -4236.4624, -14580.008];
    pre.camera.fov = 1205.0;
    frames.push(pre);

    for r in OB01_RETAIL_6601_6618 {
        let mut s = sample_snapshot(r.frame_idx, r.pos_mm, yaw);
        s.elapsed_ms = r.elapsed_ms;
        s.stage_id = 3;
        s.room_id = 2;
        s.event_index = 4;
        s.camera.eye_mm = [r.eye_x_mm, -4570.0, -16552.0];
        s.camera.target_mm = [r.eye_x_mm, -4236.4624, -14580.008];
        s.camera.fov = 1205.0;
        s.input = Some(MirroredInput {
            dpad_up: r.dpad_up,
            run_held: r.run_held,
            ..MirroredInput::default()
        });
        frames.push(s);
    }

    let trace = GoldenTraceFile {
        header: sample_header(false),
        frames,
    };
    let mut tol = TraceDiffTolerances::simulation_core_headless();
    tol.check_room_id = false;
    let report = run_headless_trace_diff(
        &trace,
        "ob01_6601_6618_tick_order",
        &strict_vanilla_parity_config(),
        &tol,
    )
    .expect("ob01 replay must succeed");

    assert!(
        report.passed,
        "expected zero divergences across #6601..#6618, got {:?}",
        report.first_divergence
    );
    assert!(
        report.max_cam_eye_err_mm < 0.25,
        "expected sub-millimeter camera parity across #6601..#6618, got {:.4} mm",
        report.max_cam_eye_err_mm
    );
    assert!(
        report.max_pos_err_mm < 0.25,
        "expected sub-millimeter position parity across #6601..#6618, got {:.4} mm",
        report.max_pos_err_mm
    );
}

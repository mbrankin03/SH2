//! `SH2-413` regression & raw `sh2pc.exe` binary parity tests for ALL 66 dynamic wall tables
//! (204 quads), slanted 3D quads, interactive `wall_id`, and `ap88` / `rr87` pushback containment.

use glam::Vec3;

use crate::collision::{CollisionConfig, CollisionWorld};
use crate::events::horror_triggers::CollisionWallCommand;
use crate::events::EventFlags;

use super::{apply_collision_wall_commands, apply_stage_dynamic_collision};

fn parse_pe_va_to_off(data: &[u8], va: u32) -> usize {
    let pe_off = u32::from_le_bytes(data[0x3c..0x40].try_into().unwrap()) as usize;
    let num_sec = u16::from_le_bytes(data[pe_off + 6..pe_off + 8].try_into().unwrap()) as usize;
    let opt_sz = u16::from_le_bytes(data[pe_off + 20..pe_off + 22].try_into().unwrap()) as usize;
    let image_base =
        u32::from_le_bytes(data[pe_off + 24 + 28..pe_off + 24 + 32].try_into().unwrap());
    let sec_off = pe_off + 24 + opt_sz;
    for i in 0..num_sec {
        let s = &data[sec_off + i * 40..sec_off + (i + 1) * 40];
        let vaddr = u32::from_le_bytes(s[12..16].try_into().unwrap());
        let rsize = u32::from_le_bytes(s[16..20].try_into().unwrap());
        let rptr = u32::from_le_bytes(s[20..24].try_into().unwrap());
        let s_va = image_base + vaddr;
        if va >= s_va && va < s_va + rsize {
            return rptr as usize + (va - s_va) as usize;
        }
    }
    panic!("VA {va:#x} not found in PE sections");
}

fn read_pc_plane(data: &[u8], va: u32) -> ([[f32; 4]; 4], u32, u16) {
    let off = parse_pe_va_to_off(data, va);
    let wall_id = u16::from_le_bytes(data[off + 2..off + 4].try_into().unwrap());
    let mat = u32::from_le_bytes(data[off + 8..off + 12].try_into().unwrap());
    let mut p = [[0.0_f32; 4]; 4];
    for (j, vert) in p.iter_mut().enumerate() {
        for (k, comp) in vert.iter_mut().enumerate() {
            let b = off + 16 + j * 16 + k * 4;
            *comp = f32::from_le_bytes(data[b..b + 4].try_into().unwrap());
        }
    }
    (p, mat, wall_id)
}

fn assert_slice_matches_pc(pc: &[u8], label: &str, va: u32, actual: &[super::Ps2WallQuad]) {
    for (i, &(p, mat, wall_id)) in actual.iter().enumerate() {
        let (ep, emat, ewid) = read_pc_plane(pc, va + (i as u32) * 80);
        assert_eq!(mat, emat, "{label}[{i}] material mismatch at {va:#x}");
        assert_eq!(wall_id, ewid, "{label}[{i}] wall_id mismatch at {va:#x}");
        for j in 0..4 {
            for k in 0..4 {
                assert_eq!(
                    p[j][k].to_bits(),
                    ep[j][k].to_bits(),
                    "{label}[{i}].p[{j}][{k}] mismatch at {va:#x}: got {}, expected {}",
                    p[j][k],
                    ep[j][k]
                );
            }
        }
    }
}

#[test]
fn test_sh2_413_all_66_tables_204_quads_match_raw_sh2pc_bytes() {
    let exe_path = sh2_assets::AssetPathResolver::resolve()
        .game_root
        .join("sh2pc.exe");
    if !exe_path.exists() {
        eprintln!("Skipping raw sh2pc.exe dynamic wall check (retail binary absent)");
        return;
    }
    let pc = std::fs::read(&exe_path).expect("read sh2pc.exe");

    let mut total_tables = 0usize;
    let mut total_quads = 0usize;
    let mut check = |label: &str, va: u32, slice: &[super::Ps2WallQuad]| {
        assert_slice_matches_pc(&pc, label, va, slice);
        total_tables += 1;
        total_quads += slice.len();
    };

    // 9 tables from `tables_cmd.rs`
    use super::tables_cmd::*;
    check("W_PRISON_N_PS45", 0x008d32b8, W_PRISON_N_PS45);
    check("W_PRISON_BF_PS57", 0x008d1b28, W_PRISON_BF_PS57);
    check("W_APART_E2F_AP42_ON", 0x008e23b8, W_APART_E2F_AP42_ON);
    check("W_APART_E2F_AP42_OFF_A", 0x008e2598, W_APART_E2F_AP42_OFF_A);
    check("W_APART_E2F_AP42_OFF_B", 0x008e2728, W_APART_E2F_AP42_OFF_B);
    check("W_APART_E2F_AP52_ON", 0x008e2098, W_APART_E2F_AP52_ON);
    check("W_APART_E2F_AP52_OFF", 0x008e2228, W_APART_E2F_AP52_OFF);
    check("W_APART_E1F_1E", 0x008e36d0, W_APART_E1F_1E);
    check("W_APART_STAIR_WATER", 0x008df078, W_APART_STAIR_WATER);

    // Verify all 57 outdoor/indoor tables directly via generated world emissions
    use super::indoor::{tables_act1::*, tables_act2::*};
    use super::outdoor::{tables_east::*, tables_west_bfw::*};

    check("W_STG4_A", 0x008e7168, W_STG4_A);
    check("W_STG4_B", 0x008e7258, W_STG4_B);
    check("W_STG5_14_14", 0x008e50e8, W_STG5_14_14);
    check("W_STG5_14_15", 0x008e4dc8, W_STG5_14_15);
    check("W_STG5_14_16", 0x008e4aa8, W_STG5_14_16);
    check("W_STG5_14_17", 0x008e4968, W_STG5_14_17);
    check("W_STG5_15_15", 0x008e4738, W_STG5_15_15);
    check("W_STG5_15_16", 0x008e44b8, W_STG5_15_16);
    check("W_STG5_17_14", 0x008e55e8, W_STG5_17_14);
    check("W_STG5_17_17_ON", 0x008e5188, W_STG5_17_17_ON);
    check("W_STG5_17_17_OFF", 0x008e52c8, W_STG5_17_17_OFF);
    check("W_STG14_14_18", 0x008dbad8, W_STG14_14_18);
    check("W_STG14_15_14_A", 0x008dbc68, W_STG14_15_14_A);
    check("W_STG14_15_14_B", 0x008dbe98, W_STG14_15_14_B);
    check("W_STG14_15_15_A", 0x008dc118, W_STG14_15_15_A);
    check("W_STG14_15_15_B", 0x008dc2f8, W_STG14_15_15_B);
    check("W_STG14_15_15_C", 0x008dc488, W_STG14_15_15_C);
    check("W_STG14_16_14_A", 0x008dc078, W_STG14_16_14_A);
    check("W_STG14_16_14_B", 0x008dbfd8, W_STG14_16_14_B);
    check("W_STG14_16_15_A", 0x008dc6b8, W_STG14_16_15_A);
    check("W_STG14_16_15_B", 0x008dc7a8, W_STG14_16_15_B);
    check("W_STG14_16_15_C", 0x008dc5c8, W_STG14_16_15_C);
    check("W_STG54_15_18_A", 0x008c4db0, W_STG54_15_18_A);
    check("W_STG54_15_18_B", 0x008c4ea0, W_STG54_15_18_B);
    check("W_STG54_16_18_A", 0x008c4c70, W_STG54_16_18_A);
    check("W_STG54_16_18_B", 0x008c4d10, W_STG54_16_18_B);
    check("W_STG21_2B_ON", 0x008d78f0, W_STG21_2B_ON);
    check("W_STG21_2B_OFF", 0x008d7760, W_STG21_2B_OFF);
    check("W_STG26_59_ON", 0x008d5260, W_STG26_59_ON);
    check("W_STG26_59_OFF", 0x008d5120, W_STG26_59_OFF);
    check("W_STG30_62_ON", 0x008d3cf8, W_STG30_62_ON);
    check("W_STG30_62_OFF", 0x008d3c08, W_STG30_62_OFF);
    check("W_STG30_64_ON", 0x008d3b68, W_STG30_64_ON);
    check("W_STG34_84", 0x008d1118, W_STG34_84);
    check("W_STG34_78", 0x008d0c68, W_STG34_78);
    check("W_STG34_87_A", 0x008d0d58, W_STG34_87_A);
    check("W_STG34_87_B", 0x008d0df8, W_STG34_87_B);
    check("W_STG35_8A_OFF_A", 0x008cfd10, W_STG35_8A_OFF_A);
    check("W_STG35_8A_OFF_B", 0x008cfe50, W_STG35_8A_OFF_B);
    check("W_STG35_8A_ON", 0x008cfef0, W_STG35_8A_ON);
    check("W_STG36_8B_346", 0x008cde20, W_STG36_8B_346);
    check("W_STG36_8B_347", 0x008cdfb0, W_STG36_8B_347);
    check("W_STG36_8B_348", 0x008ce140, W_STG36_8B_348);
    check("W_STG36_8B_343", 0x008ce2d0, W_STG36_8B_343);
    check("W_STG36_8B_344", 0x008ce460, W_STG36_8B_344);
    check("W_STG36_8B_345", 0x008ce5f0, W_STG36_8B_345);
    check("W_STG36_8B_346_347", 0x008ce910, W_STG36_8B_346_347);
    check("W_STG36_8B_347_348", 0x008cec30, W_STG36_8B_347_348);
    check("W_STG36_8B_343_344", 0x008ceaa0, W_STG36_8B_343_344);
    check("W_STG36_8B_344_345", 0x008ce780, W_STG36_8B_344_345);
    check("W_STG36_86", 0x008cdd80, W_STG36_86);
    check("W_STG36_85", 0x008cedc0, W_STG36_85);
    check("W_STG42_A3", 0x008c9060, W_STG42_A3);
    check("W_STG43_B8", 0x008c8ad0, W_STG43_B8);
    check("W_END_F507", 0x007b1130, W_END_F507);
    check("W_END_F503", 0x007b0d70, W_END_F503);
    check("W_END_F504", 0x007b1090, W_END_F504);

    assert_eq!(total_tables, 66);
    assert_eq!(total_quads, 204);
}

#[test]
fn test_sh2_413_ap88_and_rr87_pushback_containment_and_slanted_wall_id() {
    let cfg = CollisionConfig::default();

    // 1. `ap88` (`ApartStairWaterWall` `0x008df078`): normal points `-X`, blocking James on
    //    the upper landing (`X < 99850`) from descending down the stairs toward `+X`.
    let mut ap88_world = CollisionWorld::new();
    apply_collision_wall_commands(
        &[CollisionWallCommand::ApartStairWaterWall],
        &mut ap88_world,
    );
    let eq_ap = ap88_world.dynamic_walls[0].plane.plane_equation();
    assert!(eq_ap[0] < 0.0, "ap88 normal must point -X, got {eq_ap:?}");
    let mut ap_pos = Vec3::new(99_750.0, -1_400.0, -99_000.0);
    let pushed = ap88_world.resolve_wall_pushback(&mut ap_pos, &cfg);
    assert!(pushed, "ap88 barrier must push James back on the landing");
    assert!(
        ap_pos.x < 99_750.0,
        "ap88 must push toward -X, got {ap_pos:?}"
    );

    // 2. `rr87` (`W_STG42_A3` `0x008c9060`): normal points `+Z`, blocking James from walking
    //    toward `-Z` past `Z = 20116`.
    let mut rr87_world = CollisionWorld::new();
    let flags = EventFlags::new();
    apply_stage_dynamic_collision(42, 0xa3, [16_300.0, 20_300.0], &flags, &mut rr87_world);
    let eq_rr = rr87_world.dynamic_walls[0].plane.plane_equation();
    assert!(eq_rr[2] > 0.0, "rr87 normal must point +Z, got {eq_rr:?}");
    let mut rr_pos = Vec3::new(16_300.0, 0.0, 20_200.0);
    let rr_pushed = rr87_world.resolve_wall_pushback(&mut rr_pos, &cfg);
    assert!(
        rr_pushed,
        "rr87 grating shutter must push James back toward +Z"
    );
    assert!(
        rr_pos.z > 20_200.0,
        "rr87 must push toward +Z, got {rr_pos:?}"
    );

    // 3. Stage 21 `W_STG21_2B_OFF[1]` preserves 3D slant (`ny != 0` and `nz != 0`).
    let mut stg21_world = CollisionWorld::new();
    apply_stage_dynamic_collision(21, 0x2b, [0.0, 0.0], &flags, &mut stg21_world);
    let slant = stg21_world.dynamic_walls[1].plane.plane_equation();
    let slen = (slant[0] * slant[0] + slant[1] * slant[1] + slant[2] * slant[2]).sqrt();
    assert!(
        (slant[1] / slen - 0.659).abs() < 0.01 && (slant[2] / slen - (-0.753)).abs() < 0.01,
        "W_STG21_2B_OFF[1] slanted normal mismatch: {:?}",
        [slant[0] / slen, slant[1] / slen, slant[2] / slen]
    );

    // 4. Stage 30 `W_STG30_62_OFF[0..1]` preserves interactive `wall_id == 1`.
    let mut stg30_world = CollisionWorld::new();
    apply_stage_dynamic_collision(30, 0x62, [0.0, 0.0], &flags, &mut stg30_world);
    assert_eq!(stg30_world.dynamic_walls[0].plane.wall_id, 1);
    assert_eq!(stg30_world.dynamic_walls[1].plane.wall_id, 1);
}

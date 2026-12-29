//! 1:1 PS2/PC transform & `chara_kind` `Ry(π)` dispatch helpers for campaign `Model_List`
//! props (`SLUS_202.28` `Chacter/m3_sc.c`, `item_screen_obj.c`; `sh2pc.exe` `FUN_005380a0`,
//! `FUN_00554ac0`, `FUN_00554a60`, `SH2-221`).

/// Returns `true` iff `chara_kind` routes through `shCharacterWorldScreenObjectSetNew`
/// (`SLUS_202.28` `0x00103450` / `sh2pc.exe` `FUN_00554ac0` `0x00554ac0`), which invokes
/// `getRmat` (`0x00103350` / `FUN_00554a60` `0x00554a60`) to bake model-local `Ry(π)` into
/// every bone (`0x03xx`, `0x05xx`, `0x07xx`, and `0x04xx` except `{0x0421, 0x0443, 0x0444, 0x0460}`).
///
/// Matches `SLUS_202.28` `shCharacterSetHandler` (`0x0011dca0`, `Chacter/m3_sc.c:813-834`)
/// and `sh2pc.exe` `FUN_005380a0` (`0x005380a0`, `sh2pc_00530000.c:4187-4216`):
/// - `0x0421` (`b_nik.mdl`) -> `ObjectNIKFunction` (`0x00221c50` / `FUN_005556a0`)
/// - `0x0443` / `0x0444` / `0x0460` -> `RObjectFunction` (`0x001042f0` / `FUN_0053be40`)
/// - `0x06xx` -> `ItemScreenItemFunction` (`0x00102fd0` / `FUN_00554bd0`)
#[must_use]
pub const fn prop_uses_world_screen_ry_pi(chara_kind: u16) -> bool {
    match chara_kind >> 8 {
        3 | 5 | 7 => true,
        4 => !matches!(chara_kind, 0x0421 | 0x0443 | 0x0444 | 0x0460),
        _ => false,
    }
}

/// Returns the exact uniform scale factor applied by `WorldScreenItemFunction`
/// (`sh2pc.exe` `0x00554bf0..0x00554ca9`, jump table `0x00555124`, index table `0x00555140`,
/// base `0x0706`, count `0x46` -> `0x0706..=0x074b`), passed into
/// `shCharacterWorldScreenObjectSetNew` (`0x00554ac0`) -> `shCharacterStayObjectScaleSet`
/// (`0x00538e70` -> `0x00550840` -> `0x0054fb40`, which scales the upper 3x3 basis unscaled
/// translation column).
///
/// Prototype-vs-retail drift:
/// - `SLPM_123.45` (`0x00103d20`, E3 2001 trial) scaled `0x0700`/`0x0701`/`0x0703` by `2.0`.
/// - `SLUS_202.28` (`0x001030c0`, Jul 13 2001 prototype) listed 15 entries (dropped
///   `0x0700`/`0x0701`/`0x0703`, kept `0x072f`/`0x0735`/`0x073e` at `1.5`, omitted
///   `0x0712`/`0x0714`/`0x0717`/`0x0728`/`0x074b`).
/// - Retail PC `sh2pc.exe` (`0x00554bf0`) defines all 20 non-unit entries below.
#[must_use]
pub const fn world_screen_item_scale(chara_kind: u16) -> f32 {
    match chara_kind {
        // Case 0: `0x40000000` (`2.0`)
        0x0706 | 0x0707 | 0x0709 | 0x070a | 0x0728 | 0x073f | 0x074b => 2.0,
        // Case 1: `0x3fa66666` (`1.3`)
        0x0712 | 0x0717 => f32::from_bits(0x3fa6_6666),
        // Case 2: `0x3fc00000` (`1.5`)
        0x0714 | 0x071c | 0x072c | 0x0730 | 0x0732 | 0x0736 | 0x073d | 0x0747 => 1.5,
        // Case 3: `0x40100000` (`2.25`)
        0x072f => 2.25,
        // Case 4: `0x40200000` (`2.5`)
        0x0735 => 2.5,
        // Case 5: `0x40400000` (`3.0`)
        0x073e => 3.0,
        // Case 6 / out-of-range: `0x3f800000` (`1.0`)
        _ => 1.0,
    }
}

/// Optional SH2:EE/world-fix absolute target vertical position (`-model_bind_max_y`, PS2 Y-down)
/// for the 5 retail Labyrinth `Item_List` pickups authored with `pos_y == 0` (`sh2pc.exe`
/// `0x008d0bf8` `STAGE_LABYRINTH_W_ITEMS[0..=3]` and `0x008cdd50` Labyrinth North `0x0323`).
///
/// Callers must assign the returned coordinate directly (`position_mm[1] = target_y`), **not**
/// add it as a `+=` delta.
///
/// Strictly returns `None` when `enable_sh2ee_world_fixes == false` (preserving 1:1 Vanilla PS2
/// `pos_y` untouched) or when `pos_y_mm` is not raw-zero (`0.0` or `char_to_float2([0, 0])` =
/// `f32::from_bits(0x3800_0000)` = `2^-15 mm` = `3.0517578e-5 mm`).
///
/// Verified bind-space `max_y` values from retail `data/chr/item/x_*.mdl` (`initial_matrix * v`):
/// - `(34, 0x0463, 0x0703)` `x_handbul.mdl`: `max_y = +10.625 mm` (`0x412a0000`) -> `Some(-10.625)`
/// - `(34, 0x0465, 0x0723)` `x_riflebul.mdl`: `max_y = +7.3125 mm` (`0x40ea0000`) -> `Some(-7.3125)`
/// - `(34, 0x0467, 0x0724)` `x_shotbul.mdl`: `max_y = +8.0 mm` (`0x41000000`) -> `Some(-8.0)`
/// - `(34, 0x0469, 0x0701)` `x_firstaid.mdl`: `max_y = +17.375 mm` (`0x418b0000`) -> `Some(-17.375)`
/// - `(36, 0x0323, 0x0701)` `x_firstaid.mdl`: `max_y = +17.375 mm` (`0x418b0000`) -> `Some(-17.375)`
#[must_use]
pub const fn sh2ee_floor_clip_pickup_target_y_mm(
    stage_id: u16,
    flag_id: u16,
    chr_id: u16,
    pos_y_mm: f32,
    enable_sh2ee_world_fixes: bool,
) -> Option<f32> {
    let is_zero_pos_y = pos_y_mm == 0.0 || pos_y_mm.to_bits() == 0x3800_0000;
    if !enable_sh2ee_world_fixes || !is_zero_pos_y {
        return None;
    }
    match (stage_id, flag_id, chr_id) {
        (34, 0x0463, 0x0703) => Some(-f32::from_bits(0x412a_0000)),
        (34, 0x0465, 0x0723) => Some(-f32::from_bits(0x40ea_0000)),
        (34, 0x0467, 0x0724) => Some(-f32::from_bits(0x4100_0000)),
        (34, 0x0469, 0x0701) | (36, 0x0323, 0x0701) => Some(-f32::from_bits(0x418b_0000)),
        _ => None,
    }
}

/// Builds the row-major 4x4 world matrix `T(pos) * Rx(rx) * Ry(ry) * Rz(rz) [* Ry(π)] * S(scale)`
/// for campaign `Model_List` props and `Item_List` pickups, gating `Ry(π)` via
/// [`prop_uses_world_screen_ry_pi`] and applying the 20-entry `WorldScreenItemFunction` uniform
/// scale via [`world_screen_item_scale`] (always on for 1:1 Vanilla parity).
///
/// Coordinates are in PS2 world millimetres and Euler angles in radians (`glam::EulerRot::XYZ`).
///
/// Matches PS2 `SLUS_202.28` `Chacter/m3_sc.c:813-834` (`shCharacterSetHandler` `0x0011dca0`) &
/// `sh2pc.exe` `FUN_005380a0` (`0x005380a0`), which route `0x03xx`/`0x05xx` (`StayObjectFunction`
/// `0x00102eb0`), `0x07xx` (`WorldScreenItemFunction` `0x001030c0` / `0x00554bf0`), and `0x04xx`
/// excluding `{0x0421, 0x0443, 0x0444, 0x0460}` (`ObjectFunction` `0x00103f50`) through
/// `shCharacterWorldScreenObjectSetNew` (`0x00103450` / `sh2pc.exe` `FUN_00554ac0` `0x00554ac0`),
/// invoking `getRmat` (`0x00103350` / `FUN_00554a60` `0x00554a60`, loading `[0.0, 3.1415927
/// (0x40490fdb), 0.0]` from `0x002a7b50..0x002a7b58`) to bake `Ry(π)` into every bone before
/// world `T(pos) * R(rot)` (`SCSetRot` `0x0011d400` + `UpdateMatrix` `0x0011d200` / `sh2pc.exe`
/// `FUN_00537a10` `0x00537a10` + `FUN_005374e0` `0x005374e0`) and uniform 3x3 scaling
/// (`shCharacterStayObjectScaleSet` `0x00538e70` -> `0x00550840` -> `0x0054fb40`). Excluded kinds
/// (`0x0421` `ObjectNIKFunction` `0x00221c50`, `0x0443`/`0x0444`/`0x0460` `RObjectFunction`
/// `0x001042f0`, `0x06xx` `ItemScreenItemFunction` `0x00102fd0`) receive `T(pos) * R(rot)`
/// without `Ry(π)`.
#[must_use]
pub fn build_prop_world_matrix(kind: u16, pos_mm: [f32; 3], rot_rad: [f32; 3]) -> [[f32; 4]; 4] {
    let mut rot = glam::Mat4::from_euler(glam::EulerRot::XYZ, rot_rad[0], rot_rad[1], rot_rad[2]);
    if prop_uses_world_screen_ry_pi(kind) {
        rot *= glam::Mat4::from_rotation_y(std::f32::consts::PI);
    }
    let scale = world_screen_item_scale(kind);
    let m = glam::Mat4::from_translation(glam::Vec3::from_array(pos_mm))
        * rot
        * glam::Mat4::from_scale(glam::Vec3::splat(scale));
    let c = m.to_cols_array_2d();
    // Convert column-major `glam::Mat4` to row-major `[[f32; 4]; 4]` expected by `GpuSkeletalMesh`.
    [
        [c[0][0], c[1][0], c[2][0], c[3][0]],
        [c[0][1], c[1][1], c[2][1], c[3][1]],
        [c[0][2], c[1][2], c[2][2], c[3][2]],
        [c[0][3], c[1][3], c[2][3], c[3][3]],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn transform_point(m: &[[f32; 4]; 4], p: [f32; 3]) -> glam::Vec3 {
        glam::Vec3::new(
            m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2] + m[0][3],
            m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2] + m[1][3],
            m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2] + m[2][3],
        )
    }

    #[test]
    fn prop_uses_world_screen_ry_pi_matches_sh_character_set_handler_exclusions() {
        // Categories routed through shCharacterWorldScreenObjectSetNew (0x00103450 / FUN_00554ac0).
        for included in [
            0x0300, 0x030e, 0x0405, 0x0431, 0x0525, 0x055d, 0x0722, 0x0746,
        ] {
            assert!(
                prop_uses_world_screen_ry_pi(included),
                "kind {included:#06x} should apply Ry(PI)"
            );
        }

        // Explicitly excluded kinds/categories in m3_sc.c:813-834 & FUN_005380a0.
        for excluded in [
            0x0421, 0x0443, 0x0444, 0x0460, 0x0600, 0x0605, 0x0100, 0x0200, 0x0802,
        ] {
            assert!(
                !prop_uses_world_screen_ry_pi(excluded),
                "kind {excluded:#06x} must NOT apply Ry(PI)"
            );
        }
    }

    #[test]
    fn build_prop_world_matrix_identity_rot_bakes_model_local_ry_pi() {
        // Matches cb54 tunnel corpse (0x0525 b_dha.mdl) with zero ModelListEntry::rot.
        let pos = [47_681.957, 0.0, 50_945.906];
        let m = build_prop_world_matrix(0x0525, pos, [0.0, 0.0, 0.0]);

        let origin = transform_point(&m, [0.0, 0.0, 0.0]);
        assert!((origin - glam::Vec3::from_array(pos)).length() < 1e-3);

        // Model-local +Z -> world -Z, +X -> world -X, +Y -> world +Y.
        let plus_z = transform_point(&m, [0.0, 0.0, 100.0]) - origin;
        assert!((plus_z - glam::Vec3::new(0.0, 0.0, -100.0)).length() < 1e-4);

        let plus_x = transform_point(&m, [100.0, 0.0, 0.0]) - origin;
        assert!((plus_x - glam::Vec3::new(-100.0, 0.0, 0.0)).length() < 1e-4);

        let plus_y = transform_point(&m, [0.0, 100.0, 0.0]) - origin;
        assert!((plus_y - glam::Vec3::new(0.0, 100.0, 0.0)).length() < 1e-4);
    }

    #[test]
    fn build_prop_world_matrix_applies_ry_pi_in_model_local_space_before_world_rot() {
        let pos = [-34_398.34, -0.068_545, 38_713.68];
        let rot_rad = [0.35, -0.7, 0.25];
        let m = build_prop_world_matrix(0x030e, pos, rot_rad);

        let r_world =
            glam::Mat4::from_euler(glam::EulerRot::XYZ, rot_rad[0], rot_rad[1], rot_rad[2]);
        let r_pi = glam::Mat4::from_rotation_y(std::f32::consts::PI);
        let expected = glam::Mat4::from_translation(glam::Vec3::from_array(pos)) * r_world * r_pi;
        let wrong_order =
            glam::Mat4::from_translation(glam::Vec3::from_array(pos)) * r_pi * r_world;

        for v in [
            glam::Vec3::new(100.0, 0.0, 0.0),
            glam::Vec3::new(0.0, 100.0, 0.0),
            glam::Vec3::new(0.0, 0.0, 100.0),
            glam::Vec3::new(12.0, -45.0, 80.0),
        ] {
            let actual_pt = transform_point(&m, v.to_array());
            let expected_pt = expected.transform_point3(v);
            assert!(
                (actual_pt - expected_pt).length() < 1e-3,
                "Expected T(pos)*R(rot)*Ry(PI)*{v:?} = {expected_pt:?}, got {actual_pt:?}"
            );
        }

        // Verify right-multiplication vs left-multiplication is distinct under non-zero X/Z Euler angles.
        let probe = glam::Vec3::new(100.0, 100.0, 100.0);
        assert!(
            (expected.transform_point3(probe) - wrong_order.transform_point3(probe)).length() > 1.0
        );
    }

    #[test]
    fn world_screen_item_scale_matches_all_20_retail_sh2pc_entries() {
        let expected: [(u16, f32); 20] = [
            (0x0706, 2.0),
            (0x0707, 2.0),
            (0x0709, 2.0),
            (0x070a, 2.0),
            (0x0712, f32::from_bits(0x3fa6_6666)),
            (0x0714, 1.5),
            (0x0717, f32::from_bits(0x3fa6_6666)),
            (0x071c, 1.5),
            (0x0728, 2.0),
            (0x072c, 1.5),
            (0x072f, 2.25),
            (0x0730, 1.5),
            (0x0732, 1.5),
            (0x0735, 2.5),
            (0x0736, 1.5),
            (0x073d, 1.5),
            (0x073e, 3.0),
            (0x073f, 2.0),
            (0x0747, 1.5),
            (0x074b, 2.0),
        ];
        for (chr_id, scale) in expected {
            assert_eq!(
                world_screen_item_scale(chr_id).to_bits(),
                scale.to_bits(),
                "chr_id {chr_id:#06x} scale mismatch"
            );
            let m = build_prop_world_matrix(chr_id, [10.0, 20.0, 30.0], [0.0, 0.0, 0.0]);
            let origin = transform_point(&m, [0.0, 0.0, 0.0]);
            let plus_x = transform_point(&m, [1.0, 0.0, 0.0]) - origin;
            assert!((plus_x.length() - scale).abs() < 1e-5);
        }
        // Exhaustively verify every other u16 in `0x0700..=0x0750` (and outside) returns 1.0.
        for chr_id in 0x0700u16..=0x0750u16 {
            if !expected.iter().any(|&(id, _)| id == chr_id) {
                assert_eq!(
                    world_screen_item_scale(chr_id),
                    1.0,
                    "unlisted chr_id {chr_id:#06x} must return 1.0"
                );
            }
        }
        assert_eq!(world_screen_item_scale(0x0525), 1.0);
        assert_eq!(world_screen_item_scale(0x0000), 1.0);
    }

    #[test]
    fn sh2ee_floor_clip_pickup_target_y_respects_vanilla_gate_and_all_five_pickups() {
        let cases = [
            (34, 0x0463, 0x0703, -10.625_f32),
            (34, 0x0465, 0x0723, -7.3125_f32),
            (34, 0x0467, 0x0724, -8.0_f32),
            (34, 0x0469, 0x0701, -17.375_f32),
            (36, 0x0323, 0x0701, -17.375_f32),
        ];
        for (stage_id, flag_id, chr_id, target_y) in cases {
            assert_eq!(
                sh2ee_floor_clip_pickup_target_y_mm(stage_id, flag_id, chr_id, 0.0, false),
                None
            );
            assert_eq!(
                sh2ee_floor_clip_pickup_target_y_mm(stage_id, flag_id, chr_id, 0.0, true),
                Some(target_y)
            );
            assert_eq!(
                sh2ee_floor_clip_pickup_target_y_mm(
                    stage_id,
                    flag_id,
                    chr_id,
                    f32::from_bits(0x3800_0000),
                    true
                ),
                Some(target_y)
            );
            assert_eq!(
                sh2ee_floor_clip_pickup_target_y_mm(stage_id, flag_id, chr_id, -100.0, true),
                None
            );
        }
        assert_eq!(
            sh2ee_floor_clip_pickup_target_y_mm(34, 0x046b, 0x0724, 0.0, true),
            None
        );
    }

    #[test]
    fn build_prop_world_matrix_omits_ry_pi_for_excluded_handler_kinds() {
        let pos = [100.0, 200.0, 300.0];
        for excluded_kind in [0x0421, 0x0443, 0x0444, 0x0460, 0x0601] {
            let m = build_prop_world_matrix(excluded_kind, pos, [0.0, 0.0, 0.0]);
            let origin = transform_point(&m, [0.0, 0.0, 0.0]);
            let plus_z = transform_point(&m, [0.0, 0.0, 100.0]) - origin;
            assert!(
                (plus_z - glam::Vec3::new(0.0, 0.0, 100.0)).length() < 1e-4,
                "excluded kind {excluded_kind:#06x} must preserve +Z without Ry(PI)"
            );
        }
    }
}

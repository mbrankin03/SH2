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

/// Builds the row-major 4x4 world matrix `T(pos) * Rx(rx) * Ry(ry) * Rz(rz) [* Ry(π)]` for
/// campaign `Model_List` props, gating `Ry(π)` via [`prop_uses_world_screen_ry_pi`].
///
/// Coordinates are in PS2 world millimetres and Euler angles in radians (`glam::EulerRot::XYZ`).
///
/// Matches PS2 `SLUS_202.28` `Chacter/m3_sc.c:813-834` (`shCharacterSetHandler` `0x0011dca0`) &
/// `sh2pc.exe` `FUN_005380a0` (`0x005380a0`), which route `0x03xx`/`0x05xx` (`StayObjectFunction`
/// `0x00102eb0`), `0x07xx` (`WorldScreenItemFunction` `0x001030c0`), and `0x04xx` excluding
/// `{0x0421, 0x0443, 0x0444, 0x0460}` (`ObjectFunction` `0x00103f50`) through
/// `shCharacterWorldScreenObjectSetNew` (`0x00103450` / `sh2pc.exe` `FUN_00554ac0` `0x00554ac0`),
/// invoking `getRmat` (`0x00103350` / `FUN_00554a60` `0x00554a60`, loading `[0.0, 3.1415927
/// (0x40490fdb), 0.0]` from `0x002a7b50..0x002a7b58`) to bake `Ry(π)` into every bone before
/// world `T(pos) * R(rot)` (`SCSetRot` `0x0011d400` + `UpdateMatrix` `0x0011d200` / `sh2pc.exe`
/// `FUN_00537a10` `0x00537a10` + `FUN_005374e0` `0x005374e0`). Excluded kinds (`0x0421`
/// `ObjectNIKFunction` `0x00221c50`, `0x0443`/`0x0444`/`0x0460` `RObjectFunction` `0x001042f0`,
/// `0x06xx` `ItemScreenItemFunction` `0x00102fd0`) receive `T(pos) * R(rot)` without `Ry(π)`.
#[must_use]
pub fn build_prop_world_matrix(kind: u16, pos_mm: [f32; 3], rot_rad: [f32; 3]) -> [[f32; 4]; 4] {
    let mut rot = glam::Mat4::from_euler(glam::EulerRot::XYZ, rot_rad[0], rot_rad[1], rot_rad[2]);
    if prop_uses_world_screen_ry_pi(kind) {
        rot *= glam::Mat4::from_rotation_y(std::f32::consts::PI);
    }
    let m = glam::Mat4::from_translation(glam::Vec3::from_array(pos_mm)) * rot;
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

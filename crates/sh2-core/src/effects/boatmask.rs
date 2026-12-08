//! Toluca Lake Rowboat Interior Water Occlusion Mask (`Effect2/hh_class_boatmask.c`, `SH2-283`).
//!
//! Ported 1:1 from `SLUS_202.28`:
//! - `Object_Initialize` (`0x002981b0`)
//! - `Object_Draw` (`0x002981c0`)
//! - `HH_Class_Prefix_Boat_Mask` (`0x002987b0`)
//! - `HH_Class_Suffix_Boat_Mask` (`0x00298890`)
//! - `HH_Class_Boat_Mask` (`0x00298910`)
//! - Static data tables at `0x0037d940..0x0037da1f`:
//!   - `_square_00_vertex` (`0x0037d940`, 64 bytes = 4×`vec4` in boat parts-matrix local mm)
//!   - `_square_stq` (`0x0037d980`, 64 bytes = 4×`vec4` UV coordinates into `boatmask.tbn2`)
//!   - `@461` (`0x0037d9c0`, RGBA `[128.0, 128.0, 128.0, 255.0]`)
//!   - `div_i$462` (`0x0037d9d0`, `u32 = 4`)
//!   - `div_j$463` (`0x0037d9d8`, `u32 = 8`)
//!
//! Renders an alpha-masked depth occlusion plane aligned to `shCharacterGetPartsMatrixForShadow(0x10b)`
//! (`Chacter/m3_sc.c` `0x0011f7c0`) so the Toluca Lake water surface (`HH_Class_Water_00`) does not
//! clip through the interior of James's rowboat hull.

use glam::Mat4;

/// Effect2 texture index `0x14` (`_TextureInfomeation_Table[0x14]` at `SLUS_202.28` `0x003716a0`,
/// `data_pic_effect_boatmask_tbn2`) bound by `HH_Class_Prefix_Boat_Mask` (`0x002987b0`).
pub const BOATMASK_TEXTURE_ID: u32 = 0x14;

/// Retail relative texture path for `boatmask.tbn2` (`_TextureInfomeation_Table[0x14]`).
pub const BOATMASK_TEXTURE_PATH: &str = "pic/effect/boatmask.tbn2";

/// Fallback retail texture path in `sh2pc.exe` (`0x0069320c`).
pub const BOATMASK_TEXTURE_FALLBACK_PATH: &str = "etc/effect/boatmask.tbn2";

/// Sub-character ID `0x010b` queried via `shCharacterGetSubCharacter(0x10b, -1)` and
/// `shCharacterGetPartsMatrixForShadow(..., 0x10b)` in `Object_Draw` (`0x002981c0`).
pub const BOATMASK_SUBCHAR_ID: u16 = 0x010b;

/// Lateral subdivision count `div_i$462` (`SLUS_202.28` `0x0037d9d0`).
pub const BOATMASK_DIV_I: usize = 4;

/// Longitudinal subdivision count `div_j$463` (`SLUS_202.28` `0x0037d9d8`).
pub const BOATMASK_DIV_J: usize = 8;

/// Exact `_square_00_vertex` (`SLUS_202.28` `0x0037d940..0x0037d97f`) in boat bone-0 local mm.
///
/// Row 1 (`0x0037d950`: `[245.0, -392.0, 1990.0, 1.0]`) is the base corner added via
/// `sceVu0AddVector(..., 0x37d950)` in `Object_Draw` (`0x002981c0`).
pub const BOATMASK_SQUARE_VERTEX: [[f32; 4]; 4] = [
    [275.0, -392.0, -2005.0, 1.0],
    [245.0, -392.0, 1990.0, 1.0],
    [275.0, 392.0, -2005.0, 1.0],
    [245.0, 392.0, 1990.0, 1.0],
];

/// Exact `_square_stq` (`SLUS_202.28` `0x0037d980..0x0037d9bf`) UV window into `boatmask.tbn2`.
pub const BOATMASK_SQUARE_STQ: [[f32; 4]; 4] = [
    [0.4, 1.0, 1.0, 0.0],
    [0.4, 0.0, 1.0, 0.0],
    [0.6, 1.0, 1.0, 0.0],
    [0.6, 0.0, 1.0, 0.0],
];

/// Vertex RGBA (`@461` at `SLUS_202.28` `0x0037d9c0`): neutral PS2 GS modulate `128`, alpha `255`.
pub const BOATMASK_RGBA: [f32; 4] = [128.0, 128.0, 128.0, 255.0];

/// PS2 GS `ALPHA_1` register (`0x42`) written in `HH_Class_Prefix_Boat_Mask` (`0x002987b0`).
pub const BOATMASK_GS_ALPHA_1: u64 = 0x80_0000_0048;

/// PS2 GS `TEST_1` register (`0x47`) written in `HH_Class_Prefix_Boat_Mask` (`0x002987b0`):
/// `ZTE = 1`, `ZTST = ALWAYS` (`0x30002`).
pub const BOATMASK_GS_TEST_1_PREFIX: u64 = 0x0003_0002;

/// PS2 GS `TEST_1` register (`0x47`) restored in `HH_Class_Suffix_Boat_Mask` (`0x00298890`):
/// `ZTE = 1`, `ZTST = GEQUAL` (`0x50002`).
pub const BOATMASK_GS_TEST_1_SUFFIX: u64 = 0x0005_0002;

/// Single vertex of the subdivided `4×8` boatmask grid in boat parts-matrix local space (mm).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoatMaskVertex {
    /// Local position `(x, y, z)` in PS2 mm relative to `shCharacterGetPartsMatrixForShadow(0x10b)`.
    pub position: [f32; 3],
    /// Texture coordinates `(u, v)` into `boatmask.tbn2`.
    pub uv: [f32; 2],
}

/// Builds the subdivided `BOATMASK_DIV_I × BOATMASK_DIV_J` (`4×8`, 45 vertices, 64 triangles = 192
/// indices) mesh spanning `_square_00_vertex` (`0x0037d940`) and `_square_stq` (`0x0037d980`)
/// (`Effect2/hh_class_boatmask.c` `Object_Draw` `0x002981c0`).
///
/// The grid bilinearly interpolates between the stern/bow (`j = 0..=8`: `z = 1990.0 -> -2005.0`,
/// `x = 245.0 -> 275.0`, `v = 0.0 -> 1.0`) and port/starboard (`i = 0..=4`: `y = -392.0 -> 392.0`,
/// `u = 0.4 -> 0.6`).
#[must_use]
pub fn build_boatmask_grid_mesh() -> (Vec<BoatMaskVertex>, Vec<u16>) {
    let cols = BOATMASK_DIV_I + 1;
    let rows = BOATMASK_DIV_J + 1;
    let mut vertices = Vec::with_capacity(cols * rows);

    let v_base = BOATMASK_SQUARE_VERTEX[1]; // (245, -392, 1990) at 0x0037d950
    let x_span = BOATMASK_SQUARE_VERTEX[0][0] - v_base[0]; // 275 - 245 = 30
    let y_span = BOATMASK_SQUARE_VERTEX[3][1] - BOATMASK_SQUARE_VERTEX[0][1]; // 392 - (-392) = 784
    let z_span = BOATMASK_SQUARE_VERTEX[0][2] - BOATMASK_SQUARE_VERTEX[3][2]; // -2005 - 1990 = -3995

    let u_base = BOATMASK_SQUARE_STQ[1][0]; // 0.4
    let u_span = BOATMASK_SQUARE_STQ[2][0] - u_base; // 0.6 - 0.4 = 0.2
    let v_uv_base = BOATMASK_SQUARE_STQ[1][1]; // 0.0
    let v_uv_span = BOATMASK_SQUARE_STQ[2][1] - v_uv_base; // 1.0 - 0.0 = 1.0

    for j in 0..rows {
        let tj = (j as f32) / (BOATMASK_DIV_J as f32);
        let x = v_base[0] + x_span * tj;
        let z = v_base[2] + z_span * tj;
        let v_uv = v_uv_base + v_uv_span * tj;
        for i in 0..cols {
            let ti = (i as f32) / (BOATMASK_DIV_I as f32);
            let y = v_base[1] + y_span * ti;
            let u_uv = u_base + u_span * ti;
            vertices.push(BoatMaskVertex {
                position: [x, y, z],
                uv: [u_uv, v_uv],
            });
        }
    }

    let mut indices = Vec::with_capacity(BOATMASK_DIV_I * BOATMASK_DIV_J * 6);
    for j in 0..BOATMASK_DIV_J {
        for i in 0..BOATMASK_DIV_I {
            let i00 = (j * cols + i) as u16;
            let i10 = (j * cols + i + 1) as u16;
            let i01 = ((j + 1) * cols + i) as u16;
            let i11 = ((j + 1) * cols + i + 1) as u16;
            indices.extend_from_slice(&[i00, i01, i10, i10, i01, i11]);
        }
    }

    (vertices, indices)
}

/// Computes the world-space model matrix for `hh_class_boatmask.c` (`Object_Draw` `0x002981c0`),
/// matching `shCharacterGetPartsMatrixForShadow(out, 0x10b)` (`Chacter/m3_sc.c` `0x0011f7c0`:
/// `sceVu0MulMatrix(out, chara_world_mat, bone_0_pose_mat)`).
///
/// Both `boat_world_row_major` and `bone0_pose_row_major` are row-major 4×4 matrices (matching
/// `sh2-assets::anm` and `sh2-app/src/rooms/campaign_room/boat.rs`). Returns a column-major
/// `glam::Mat4` ready for GPU upload.
#[must_use]
pub fn boatmask_world_matrix_from_row_major(
    boat_world_row_major: &[[f32; 4]; 4],
    bone0_pose_row_major: &[[f32; 4]; 4],
) -> Mat4 {
    let world = Mat4::from_cols_array_2d(boat_world_row_major).transpose();
    let bone0 = Mat4::from_cols_array_2d(bone0_pose_row_major).transpose();
    world * bone0
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn boatmask_grid_matches_slus_0037d940_extents_and_uvs() {
        let (verts, indices) = build_boatmask_grid_mesh();
        assert_eq!(verts.len(), (BOATMASK_DIV_I + 1) * (BOATMASK_DIV_J + 1));
        assert_eq!(verts.len(), 45);
        assert_eq!(indices.len(), BOATMASK_DIV_I * BOATMASK_DIV_J * 6);
        assert_eq!(indices.len(), 192);

        // Corner (i=0, j=0) matches `_square_00_vertex[1]` (`0x0037d950`) & `_square_stq[1]` (`0x0037d990`)
        let v00 = verts[0];
        assert_eq!(v00.position, [245.0, -392.0, 1990.0]);
        assert!((v00.uv[0] - 0.4).abs() < 1e-6);
        assert!((v00.uv[1] - 0.0).abs() < 1e-6);

        // Corner (i=4, j=0) matches `_square_00_vertex[3]` (`0x0037d970`) & `_square_stq[3]` (`0x0037d9b0`)
        let v40 = verts[BOATMASK_DIV_I];
        assert_eq!(v40.position, [245.0, 392.0, 1990.0]);
        assert!((v40.uv[0] - 0.6).abs() < 1e-6);
        assert!((v40.uv[1] - 0.0).abs() < 1e-6);

        // Corner (i=0, j=8) matches `_square_00_vertex[0]` (`0x0037d940`) & `_square_stq[0]` (`0x0037d980`)
        let v08 = verts[BOATMASK_DIV_J * (BOATMASK_DIV_I + 1)];
        assert_eq!(v08.position, [275.0, -392.0, -2005.0]);
        assert!((v08.uv[0] - 0.4).abs() < 1e-6);
        assert!((v08.uv[1] - 1.0).abs() < 1e-6);

        // Corner (i=4, j=8) matches `_square_00_vertex[2]` (`0x0037d960`) & `_square_stq[2]` (`0x0037d9a0`)
        let v48 = *verts.last().unwrap();
        assert_eq!(v48.position, [275.0, 392.0, -2005.0]);
        assert!((v48.uv[0] - 0.6).abs() < 1e-6);
        assert!((v48.uv[1] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn boatmask_world_matrix_composes_world_and_bone0_row_major() {
        let world = [
            [1.0, 0.0, 0.0, -8915.9],
            [0.0, 1.0, 0.0, 3499.1],
            [0.0, 0.0, 1.0, -19412.7],
            [0.0, 0.0, 0.0, 1.0],
        ];
        // 90 deg rotation around Z maps bone local +X (245 mm) to -Y (above water in PS2 Y-down)
        let bone0 = [
            [0.0, 1.0, 0.0, 0.0],
            [-1.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let m = boatmask_world_matrix_from_row_major(&world, &bone0);
        let p = m.transform_point3(Vec3::new(245.0, 0.0, 0.0));
        assert!((p.x - (-8915.9)).abs() < 1e-3);
        assert!((p.y - (3499.1 - 245.0)).abs() < 1e-3);
        assert!((p.z - (-19412.7)).abs() < 1e-3);
    }
}

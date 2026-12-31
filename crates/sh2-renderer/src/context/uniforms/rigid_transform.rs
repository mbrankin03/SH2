//! Generalized rigid `Mat4` (Y-yaw rotation + translation) transform for companion and portal
//! rooms (`sh2pc.exe` `FUN_0047d260` `0x0047d260`, `SH2-515`).
//!
//! Coordinate & yaw convention (`SLUS_202.28` `EventResultMovePosition` `0x001a9730`,
//! `sh2pc.exe` `0x0048b780`):
//! - Right-handed world space with `+Y` pointing **down**.
//! - `forward(yaw) = [sin(yaw), 0.0, cos(yaw)]` (`0 = +Z`, `+PI/2 = +X`, `PI = -Z`, `-PI/2 = -X`).
//! - `glam::Mat4::from_rotation_y(delta)` maps `[sin(a), 0, cos(a)]` exactly to
//!   `[sin(a + delta), 0, cos(a + delta)]`.

use glam::{Mat4, Vec3};

use crate::light::SpotlightUniforms;
use crate::pipeline::CameraUniforms;
use crate::shadow::PcssShadowUniforms;

/// Rigid world-space transform (`det = +1`: yaw rotation around Y + translation) mapping a
/// room's local `.map` vertices into the active camera's world space.
///
/// Pure translations created via [`Self::from_translation`] preserve bit-for-bit parity with the
/// legacy `FUN_0047d260` (`ps67..=ps69`) offset path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RigidRoomTransform {
    /// Forward model matrix mapping room-local points into camera world space.
    pub matrix: Mat4,
    /// Closed-form inverse mapping camera/light positions and directions into room-local space.
    pub inv_matrix: Mat4,
    /// Yaw rotation delta in radians around the Y axis (`0.0` for pure translations).
    pub yaw_delta_rad: f32,
    /// Translation vector in PS2 mm (exact `offset_mm` for pure translations; `matrix.w_axis.xyz()`
    /// for general rigid transforms).
    pub offset_mm: [f32; 3],
}

impl Default for RigidRoomTransform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl RigidRoomTransform {
    /// Identity transform (no rotation, zero translation).
    pub const IDENTITY: Self = Self {
        matrix: Mat4::IDENTITY,
        inv_matrix: Mat4::IDENTITY,
        yaw_delta_rad: 0.0,
        offset_mm: [0.0, 0.0, 0.0],
    };

    /// Creates a pure translation override matching legacy `FUN_0047d260` (`ps67..=ps69` elevator
    /// shaft scroll in `sh2pc.exe` `0x0058341e..0x0058344a`).
    #[inline]
    #[must_use]
    pub fn from_translation(offset_mm: [f32; 3]) -> Self {
        let offset = Vec3::from_array(offset_mm);
        Self {
            matrix: Mat4::from_translation(offset),
            inv_matrix: Mat4::from_translation(-offset),
            yaw_delta_rad: 0.0,
            offset_mm,
        }
    }

    /// Creates a rigid Y-yaw + translation matrix mapping `source_anchor_mm` exactly onto
    /// `target_anchor_mm` and rotating `source` forward vectors by `yaw_delta_rad`:
    /// `M = T(target_anchor_mm) * R_y(yaw_delta_rad) * T(-source_anchor_mm)`.
    ///
    /// When `yaw_delta_rad == 0.0`, reduces cleanly to [`Self::from_translation`].
    #[must_use]
    pub fn align_portal_anchors(
        source_anchor_mm: [f32; 3],
        target_anchor_mm: [f32; 3],
        yaw_delta_rad: f32,
    ) -> Self {
        let src = Vec3::from_array(source_anchor_mm);
        let dst = Vec3::from_array(target_anchor_mm);
        if yaw_delta_rad == 0.0 {
            return Self::from_translation((dst - src).to_array());
        }
        let rot = Mat4::from_rotation_y(yaw_delta_rad);
        let inv_rot = Mat4::from_rotation_y(-yaw_delta_rad);
        let matrix = Mat4::from_translation(dst) * rot * Mat4::from_translation(-src);
        let inv_matrix = Mat4::from_translation(src) * inv_rot * Mat4::from_translation(-dst);
        let t = matrix.w_axis;
        Self {
            matrix,
            inv_matrix,
            yaw_delta_rad,
            offset_mm: [t.x, t.y, t.z],
        }
    }

    /// Returns `true` when this transform has zero translation and zero yaw rotation.
    #[inline]
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.yaw_delta_rad == 0.0 && self.offset_mm == [0.0, 0.0, 0.0]
    }

    /// Returns `true` when this transform is a pure translation (zero yaw rotation).
    #[inline]
    #[must_use]
    pub fn is_pure_translation(&self) -> bool {
        self.yaw_delta_rad == 0.0
    }

    /// Transforms a world-space point into the shifted room's space (`M * p`).
    #[inline]
    #[must_use]
    pub fn transform_point(&self, point: [f32; 3]) -> [f32; 3] {
        self.matrix
            .transform_point3(Vec3::from_array(point))
            .to_array()
    }

    /// Transforms a direction vector by the rigid rotation (`R_y(yaw_delta_rad) * dir`).
    #[inline]
    #[must_use]
    pub fn transform_vector(&self, dir: [f32; 3]) -> [f32; 3] {
        self.matrix
            .transform_vector3(Vec3::from_array(dir))
            .to_array()
    }

    /// Applies this rigid transform to [`CameraUniforms`], preserving bit-for-bit parity with the
    /// legacy subtraction path when `self.is_pure_translation()` is `true`.
    #[must_use]
    pub fn apply_to_camera(&self, cam: &CameraUniforms) -> CameraUniforms {
        let vp = Mat4::from_cols_array_2d(&cam.view_proj);
        let shifted_vp = vp * self.matrix;
        let cam_pos = if self.is_pure_translation() {
            [
                cam.cam_pos[0] - self.offset_mm[0],
                cam.cam_pos[1] - self.offset_mm[1],
                cam.cam_pos[2] - self.offset_mm[2],
                cam.cam_pos[3],
            ]
        } else {
            let local = self.inv_matrix.transform_point3(Vec3::new(
                cam.cam_pos[0],
                cam.cam_pos[1],
                cam.cam_pos[2],
            ));
            [local.x, local.y, local.z, cam.cam_pos[3]]
        };
        let inv_view_proj = if shifted_vp.determinant().abs() > 1e-12 {
            shifted_vp.inverse().to_cols_array_2d()
        } else {
            cam.inv_view_proj
        };
        CameraUniforms {
            view_proj: shifted_vp.to_cols_array_2d(),
            inv_proj: cam.inv_proj,
            cam_pos,
            inv_view_proj,
            clip_plane: cam.clip_plane,
        }
    }

    /// Applies this rigid transform to [`SpotlightUniforms`] so flashlight attenuation, beam cone
    /// direction, parallel lights, point light origins, and reflection directions track
    /// translated/rotated companion or portal rooms accurately.
    #[must_use]
    pub fn apply_to_spotlight(&self, spot: &SpotlightUniforms) -> SpotlightUniforms {
        let mut out = *spot;
        if self.is_pure_translation() {
            out.position[0] -= self.offset_mm[0];
            out.position[1] -= self.offset_mm[1];
            out.position[2] -= self.offset_mm[2];
        } else {
            let local_pos = self.inv_matrix.transform_point3(Vec3::new(
                spot.position[0],
                spot.position[1],
                spot.position[2],
            ));
            let local_dir = self
                .inv_matrix
                .transform_vector3(Vec3::new(
                    spot.direction_inner[0],
                    spot.direction_inner[1],
                    spot.direction_inner[2],
                ))
                .normalize_or_zero();
            out.position[0] = local_pos.x;
            out.position[1] = local_pos.y;
            out.position[2] = local_pos.z;
            out.direction_inner[0] = local_dir.x;
            out.direction_inner[1] = local_dir.y;
            out.direction_inner[2] = local_dir.z;

            for i in 0..3 {
                if out.parallel_dirs[i][3] > 0.5 {
                    let d = self
                        .inv_matrix
                        .transform_vector3(Vec3::new(
                            spot.parallel_dirs[i][0],
                            spot.parallel_dirs[i][1],
                            spot.parallel_dirs[i][2],
                        ))
                        .normalize_or_zero();
                    out.parallel_dirs[i][0] = d.x;
                    out.parallel_dirs[i][1] = d.y;
                    out.parallel_dirs[i][2] = d.z;
                }
                if out.point_colors[i][3] > 0.0 {
                    let p = self.inv_matrix.transform_point3(Vec3::new(
                        spot.point_positions[i][0],
                        spot.point_positions[i][1],
                        spot.point_positions[i][2],
                    ));
                    out.point_positions[i][0] = p.x;
                    out.point_positions[i][1] = p.y;
                    out.point_positions[i][2] = p.z;
                }
            }
            let refl = self
                .inv_matrix
                .transform_vector3(Vec3::new(
                    spot.reflection_dir[0],
                    spot.reflection_dir[1],
                    spot.reflection_dir[2],
                ))
                .normalize_or_zero();
            out.reflection_dir[0] = refl.x;
            out.reflection_dir[1] = refl.y;
            out.reflection_dir[2] = refl.z;
        }
        out
    }

    /// Applies this rigid transform to PCSS shadow uniforms (`pcss_vp * M`).
    #[must_use]
    pub fn apply_to_pcss(&self, pcss_vp: Mat4, params: [f32; 4]) -> PcssShadowUniforms {
        PcssShadowUniforms {
            light_view_proj: (pcss_vp * self.matrix).to_cols_array_2d(),
            params,
        }
    }
}

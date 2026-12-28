//! Per-room world-space translation overrides for static `.map` geometry (`sh2pc.exe`
//! `FUN_0047d260`, e.g. `ps67..=ps69` Labyrinth elevator shaft scroll in `0x0058341e..0x0058344a`).

use super::super::RenderContext;

impl RenderContext {
    /// Installs or clears per-room world-space translation overrides (`FUN_0047d260`, e.g.
    /// `ps67..=ps69` Labyrinth elevator shaft scroll in `sh2pc.exe` `0x0058341e..0x0058344a`).
    pub fn set_room_translations(
        &self,
        translations: &[sh2_core::events::stagemdl::RoomTranslationOverride],
    ) {
        if let Ok(mut guard) = self.room_translations.lock() {
            guard.clear();
            guard.extend_from_slice(translations);
        }
    }

    /// Returns the active world-space translation override for `room_id`, if any.
    #[must_use]
    pub fn room_translation_for(&self, room_id: u16) -> Option<[f32; 3]> {
        let guard = self.room_translations.lock().ok()?;
        guard
            .iter()
            .find(|t| t.room_id == room_id && t.offset_mm != [0.0, 0.0, 0.0])
            .map(|t| t.offset_mm)
    }

    /// Uploads a shifted [`crate::pipeline::CameraUniforms`] into [`Self::shifted_map_camera_buffer`]
    /// when any item in `maps` matches an active [`Self::set_room_translations`] entry.
    /// Returns `true` when at least one map item uses the shifted bind group.
    pub(crate) fn prepare_shifted_map_camera(&self, maps: &[crate::MapDrawItem<'_>]) -> bool {
        let matched = {
            let Ok(guard) = self.room_translations.lock() else {
                return false;
            };
            if guard.is_empty() {
                return false;
            }
            maps.iter().find_map(|item| {
                guard
                    .iter()
                    .find(|t| {
                        t.room_id == item.gpu_map.base_room_id && t.offset_mm != [0.0, 0.0, 0.0]
                    })
                    .map(|t| t.offset_mm)
            })
        };
        let Some(offset_arr) = matched else {
            return false;
        };
        let offset = glam::Vec3::from_array(offset_arr);
        if let Ok(cam) = self.last_camera_uniforms.lock() {
            let vp = glam::Mat4::from_cols_array_2d(&cam.view_proj);
            let shifted_vp = vp * glam::Mat4::from_translation(offset);
            let shifted_uniforms = crate::pipeline::CameraUniforms {
                view_proj: shifted_vp.to_cols_array_2d(),
                inv_proj: cam.inv_proj,
                cam_pos: [
                    cam.cam_pos[0] - offset.x,
                    cam.cam_pos[1] - offset.y,
                    cam.cam_pos[2] - offset.z,
                    cam.cam_pos[3],
                ],
                inv_view_proj: shifted_vp.inverse().to_cols_array_2d(),
                clip_plane: cam.clip_plane,
            };
            self.queue.write_buffer(
                &self.shifted_map_camera_buffer,
                0,
                bytemuck::bytes_of(&shifted_uniforms),
            );
            return true;
        }
        false
    }
}

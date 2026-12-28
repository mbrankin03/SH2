//! Per-room world-space translation overrides for static `.map` geometry (`sh2pc.exe`
//! `FUN_0047d260`, e.g. `ps67..=ps69` Labyrinth elevator shaft scroll in `0x0058341e..0x0058344a`).

use std::sync::Arc;

use wgpu::util::DeviceExt;

use super::super::RenderContext;
use crate::frustum::Frustum;
use crate::{pipeline, shadow};

/// Extra GPU uniform/bind-group slot allocated lazily when more than one distinct non-zero room
/// translation offset is active in the same frame.
pub(crate) struct ShiftedMapSlot {
    pub(crate) camera_buffer: wgpu::Buffer,
    pub(crate) spotlight_buffer: wgpu::Buffer,
    pub(crate) pcss_shadow_buffer: wgpu::Buffer,
    pub(crate) bind_group: Arc<wgpu::BindGroup>,
}

/// Resolves `(bind_group, frustum)` for a static `.map` draw item, swapping in its pre-shifted
/// bind group (with `frustum = None`) when `room_id` matches an active translation override.
#[inline]
pub(crate) fn select_map_bind_group_and_frustum<'a>(
    room_id: u16,
    shifted_bgs: &'a [(u16, Arc<wgpu::BindGroup>)],
    default_bg: &'a wgpu::BindGroup,
    main_frustum: Option<&'a Frustum>,
) -> (&'a wgpu::BindGroup, Option<&'a Frustum>) {
    if let Some((_, bg)) = shifted_bgs.iter().find(|(id, _)| *id == room_id) {
        (bg, None)
    } else {
        (default_bg, main_frustum)
    }
}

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
        if translations.is_empty() {
            if let Ok(mut active) = self.active_shifted_map_bgs.write() {
                active.clear();
            }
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

    /// Returns a cloned snapshot of `(base_room_id, shifted_bind_group)` entries prepared by
    /// [`Self::prepare_shifted_map_camera`] for the current frame.
    #[must_use]
    pub(crate) fn active_shifted_map_bgs(&self) -> Vec<(u16, Arc<wgpu::BindGroup>)> {
        self.active_shifted_map_bgs
            .read()
            .ok()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    /// Uploads shifted [`pipeline::CameraUniforms`], [`crate::light::SpotlightUniforms`], and
    /// [`shadow::PcssShadowUniforms`] for every distinct non-zero room translation offset in
    /// `maps` so translated companion rooms (`ps67..=ps69`) stay lit identically to unshifted
    /// rooms regardless of scroll distance.
    pub(crate) fn prepare_shifted_map_camera(&self, maps: &[crate::MapDrawItem<'_>]) -> bool {
        let matched_rooms: Vec<(u16, [f32; 3])> = {
            let Ok(guard) = self.room_translations.lock() else {
                return false;
            };
            if guard.is_empty() {
                if let Ok(mut active) = self.active_shifted_map_bgs.write() {
                    active.clear();
                }
                return false;
            }
            maps.iter()
                .filter_map(|item| {
                    guard
                        .iter()
                        .find(|t| {
                            t.room_id == item.gpu_map.base_room_id && t.offset_mm != [0.0, 0.0, 0.0]
                        })
                        .map(|t| (item.gpu_map.base_room_id, t.offset_mm))
                })
                .collect()
        };
        if matched_rooms.is_empty() {
            if let Ok(mut active) = self.active_shifted_map_bgs.write() {
                active.clear();
            }
            return false;
        }

        let (Ok(cam), Ok(spot), Ok(pcss_vp_arr), Ok(pcss_params)) = (
            self.last_camera_uniforms.lock(),
            self.last_spotlight_uniforms.lock(),
            self.last_pcss_view_proj.lock(),
            self.last_pcss_params.lock(),
        ) else {
            return false;
        };
        let cam = *cam;
        let spot = *spot;
        let pcss_vp = glam::Mat4::from_cols_array_2d(&pcss_vp_arr);
        let pcss_params = *pcss_params;
        let vp = glam::Mat4::from_cols_array_2d(&cam.view_proj);

        let mut unique_offsets: Vec<[f32; 3]> = Vec::new();
        for &(_, off) in &matched_rooms {
            if !unique_offsets.contains(&off) {
                unique_offsets.push(off);
            }
        }

        // Ensure extra slots exist if more than one distinct offset is active simultaneously.
        if unique_offsets.len() > 1 {
            let need_extra = unique_offsets.len() - 1;
            if let Ok(mut extra) = self.shifted_map_extra_slots.write() {
                let shadow_guard = self.shadow_atlas_target.read().ok();
                let atlas_view = shadow_guard
                    .as_deref()
                    .and_then(|g| g.as_ref())
                    .map_or(&self.dummy_depth_view, |t| &t.view);
                while extra.len() < need_extra {
                    let camera_buffer =
                        self.device
                            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                                label: Some("Shifted Map Extra Camera Buffer"),
                                contents: bytemuck::bytes_of(&cam),
                                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                            });
                    let spotlight_buffer =
                        self.device
                            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                                label: Some("Shifted Map Extra Spotlight Buffer"),
                                contents: bytemuck::bytes_of(&spot),
                                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                            });
                    let init_pcss = shadow::PcssShadowUniforms {
                        light_view_proj: *pcss_vp_arr,
                        params: pcss_params,
                    };
                    let pcss_shadow_buffer =
                        self.device
                            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                                label: Some("Shifted Map Extra PCSS Shadow Buffer"),
                                contents: bytemuck::bytes_of(&init_pcss),
                                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                            });
                    let bind_group = Arc::new(Self::create_geometry_bind_group_with_views(
                        &self.device,
                        &self.geometry_pipeline,
                        "Shifted Companion Map Extra Geometry Bind Group",
                        &camera_buffer,
                        &spotlight_buffer,
                        &pcss_shadow_buffer,
                        &self.shadow_depth_view,
                        &self.specular_sphere_view,
                        &self.specular_sphere_sampler,
                        &self.fog_buffer,
                        &self.cluster_uniform_buffer,
                        &self.cluster_lights_buffer,
                        &self.cluster_grid_buffer,
                        &self.shadow_atlas_uniform_buffer,
                        atlas_view,
                        &self.cluster_light_indices_buffer,
                        &self.screen_shadow_view,
                    ));
                    extra.push(ShiftedMapSlot {
                        camera_buffer,
                        spotlight_buffer,
                        pcss_shadow_buffer,
                        bind_group,
                    });
                }
            }
        }

        let slot0_bg = self.shifted_map_geometry_bind_group();
        let extra_guard = self.shifted_map_extra_slots.read().ok();
        let mut slot_bgs: Vec<Arc<wgpu::BindGroup>> = Vec::with_capacity(unique_offsets.len());

        for (slot_idx, &offset_arr) in unique_offsets.iter().enumerate() {
            let offset = glam::Vec3::from_array(offset_arr);
            let shifted_vp = vp * glam::Mat4::from_translation(offset);
            let shifted_cam = pipeline::CameraUniforms {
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
            let mut shifted_spot = spot;
            shifted_spot.position[0] -= offset.x;
            shifted_spot.position[1] -= offset.y;
            shifted_spot.position[2] -= offset.z;
            let shifted_pcss = shadow::PcssShadowUniforms {
                light_view_proj: (pcss_vp * glam::Mat4::from_translation(offset))
                    .to_cols_array_2d(),
                params: pcss_params,
            };

            if slot_idx == 0 {
                self.queue.write_buffer(
                    &self.shifted_map_camera_buffer,
                    0,
                    bytemuck::bytes_of(&shifted_cam),
                );
                self.queue.write_buffer(
                    &self.shifted_map_spotlight_buffer,
                    0,
                    bytemuck::bytes_of(&shifted_spot),
                );
                self.queue.write_buffer(
                    &self.shifted_map_pcss_shadow_buffer,
                    0,
                    bytemuck::bytes_of(&shifted_pcss),
                );
                slot_bgs.push(Arc::clone(&slot0_bg));
            } else if let Some(slot) = extra_guard.as_ref().and_then(|v| v.get(slot_idx - 1)) {
                self.queue
                    .write_buffer(&slot.camera_buffer, 0, bytemuck::bytes_of(&shifted_cam));
                self.queue.write_buffer(
                    &slot.spotlight_buffer,
                    0,
                    bytemuck::bytes_of(&shifted_spot),
                );
                self.queue.write_buffer(
                    &slot.pcss_shadow_buffer,
                    0,
                    bytemuck::bytes_of(&shifted_pcss),
                );
                slot_bgs.push(Arc::clone(&slot.bind_group));
            }
        }

        if let Ok(mut active) = self.active_shifted_map_bgs.write() {
            active.clear();
            for (room_id, off) in matched_rooms {
                if let Some(pos) = unique_offsets.iter().position(|o| *o == off) {
                    if let Some(bg) = slot_bgs.get(pos) {
                        active.push((room_id, Arc::clone(bg)));
                    }
                }
            }
        }
        true
    }
}

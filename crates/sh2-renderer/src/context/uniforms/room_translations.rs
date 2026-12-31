//! Per-room world-space rigid `Mat4` (Y-yaw + translation) overrides for static `.map` geometry
//! (`sh2pc.exe` `FUN_0047d260` `0x0047d260`, e.g. `ps67..=ps69` Labyrinth elevator shaft scroll in
//! `0x0058341e..0x0058344a`, and `SH2-515` doorway portal alignment).

use std::sync::Arc;

use wgpu::util::DeviceExt;

use super::super::RenderContext;
use super::rigid_transform::RigidRoomTransform;
use crate::frustum::Frustum;
use crate::shadow;

/// Extra GPU uniform/bind-group slot allocated lazily when more than one distinct non-identity
/// rigid room transform is active in the same frame.
pub(crate) struct ShiftedMapSlot {
    pub(crate) camera_buffer: wgpu::Buffer,
    pub(crate) spotlight_buffer: wgpu::Buffer,
    pub(crate) pcss_shadow_buffer: wgpu::Buffer,
    pub(crate) bind_group: Arc<wgpu::BindGroup>,
}

/// Resolves `(bind_group, frustum)` for a static `.map` draw item, swapping in its pre-transformed
/// bind group (with `frustum = None`) when `room_id` matches an active override.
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
    /// Installs or clears per-room pure translation overrides (`FUN_0047d260`, e.g. `ps67..=ps69`
    /// Labyrinth elevator shaft scroll in `sh2pc.exe` `0x0058341e..0x0058344a`).
    ///
    /// Backwards-compatible wrapper over [`Self::set_room_rigid_transforms`].
    pub fn set_room_translations(
        &self,
        translations: &[sh2_core::events::stagemdl::RoomTranslationOverride],
    ) {
        if let Ok(mut guard) = self.room_translations.lock() {
            guard.clear();
            guard.extend(
                translations
                    .iter()
                    .map(|t| (t.room_id, RigidRoomTransform::from_translation(t.offset_mm))),
            );
        }
        if translations.is_empty() {
            if let Ok(mut active) = self.active_shifted_map_bgs.write() {
                active.clear();
            }
        }
    }

    /// Installs or clears per-room generalized rigid `Mat4` (Y-yaw rotation + translation)
    /// overrides (`SH2-515`).
    pub fn set_room_rigid_transforms(&self, transforms: &[(u16, RigidRoomTransform)]) {
        if let Ok(mut guard) = self.room_translations.lock() {
            guard.clear();
            guard.extend_from_slice(transforms);
        }
        if transforms.is_empty() {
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
            .find(|(id, t)| *id == room_id && !t.is_identity())
            .map(|(_, t)| t.offset_mm)
    }

    /// Returns the active rigid `Mat4` override for `room_id`, if any.
    #[must_use]
    pub fn room_rigid_transform_for(&self, room_id: u16) -> Option<RigidRoomTransform> {
        let guard = self.room_translations.lock().ok()?;
        guard
            .iter()
            .find(|(id, t)| *id == room_id && !t.is_identity())
            .map(|(_, t)| *t)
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

    /// Uploads rigidly transformed `CameraUniforms`, `SpotlightUniforms`, and `PcssShadowUniforms`
    /// for every distinct non-identity room transform override in `maps`.
    pub(crate) fn prepare_shifted_map_camera(&self, maps: &[crate::MapDrawItem<'_>]) -> bool {
        let matched_rooms: Vec<(u16, RigidRoomTransform)> = {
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
                        .find(|(id, t)| *id == item.gpu_map.base_room_id && !t.is_identity())
                        .map(|(_, t)| (item.gpu_map.base_room_id, *t))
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

        let mut unique_transforms: Vec<RigidRoomTransform> = Vec::new();
        for &(_, tf) in &matched_rooms {
            if !unique_transforms.contains(&tf) {
                unique_transforms.push(tf);
            }
        }

        if unique_transforms.len() > 1 {
            let need_extra = unique_transforms.len() - 1;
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
        let mut slot_bgs: Vec<Arc<wgpu::BindGroup>> = Vec::with_capacity(unique_transforms.len());

        for (slot_idx, tf) in unique_transforms.iter().enumerate() {
            let shifted_cam = tf.apply_to_camera(&cam);
            let shifted_spot = tf.apply_to_spotlight(&spot);
            let shifted_pcss = tf.apply_to_pcss(pcss_vp, pcss_params);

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
            for (room_id, tf) in matched_rooms {
                if let Some(pos) = unique_transforms.iter().position(|t| *t == tf) {
                    if let Some(bg) = slot_bgs.get(pos) {
                        active.push((room_id, Arc::clone(bg)));
                    }
                }
            }
        }
        true
    }
}

//! Toluca Lake planar water reflection pass (`SH2-80`, unified single-encoder pass `SH2-182`).

use sh2_assets::formats::map::BatchGroup;
use sh2_core::events::stageparts::MapPartVisibilityFilter;

use crate::frustum::Frustum;
use crate::{MapDrawItem, RenderContext, SkeletalDrawItem};

/// Pre-uploaded camera state for Pass 0c (Exterior Planar Water Reflection Pass, `SH2-330`).
pub(super) struct PreparedWaterReflection {
    refl_frustum: Option<Frustum>,
}

impl RenderContext {
    /// Pre-pass upload helper for Pass 0c (`SH2-330`): computes mirrored water-reflection camera
    /// uniforms, uploads [`Self::water_camera_buffer`] ahead of Pass 0a, and sorts transparent
    /// skeletal reflection runs before any render pass begins.
    pub(super) fn prepare_water_reflection_pass(
        &self,
        skeletal_meshes: &[SkeletalDrawItem],
    ) -> Option<PreparedWaterReflection> {
        let draw_lake = self
            .lake_water_enabled
            .load(std::sync::atomic::Ordering::Relaxed);
        let draw_forest = self
            .forest_water_enabled
            .load(std::sync::atomic::Ordering::Relaxed);
        let draw_toluca = self
            .toluca_water_enabled
            .load(std::sync::atomic::Ordering::Relaxed);
        if (!draw_lake && !draw_forest && !draw_toluca)
            || !self
                .water_reflection_pass_enabled
                .load(std::sync::atomic::Ordering::Relaxed)
        {
            return None;
        }
        let main_cam = self.last_camera_uniforms.lock().map(|g| *g).ok()?;
        // Read `water_pipeline.plane_height_mm()` when only the 48×48 lake pipeline is active so
        // direct `ctx.water_pipeline.update(...)` calls cannot desync reflection `plane_y`.
        // Note: all exterior water passes share a single 512×512 reflection target; when multiple
        // exterior water flags are enabled simultaneously, `plane_y` falls back to
        // `self.water_plane_height_mm` (last updated by `update_{lake,forest,toluca}_water`).
        let plane_y = if draw_lake && !draw_forest && !draw_toluca {
            self.water_pipeline.plane_height_mm()
        } else {
            f32::from_bits(
                self.water_plane_height_mm
                    .load(std::sync::atomic::Ordering::Relaxed),
            )
        };
        let main_vp = glam::Mat4::from_cols_array_2d(&main_cam.view_proj);
        let refl_vp = crate::water::mirrored_reflection_view_proj(main_vp, plane_y);
        let refl_frustum = Frustum::from_view_proj(refl_vp);
        let refl_cam_pos = crate::water::LakeWaterPipeline::mirrored_camera_pos(
            glam::Vec3::new(
                main_cam.cam_pos[0],
                main_cam.cam_pos[1],
                main_cam.cam_pos[2],
            ),
            plane_y,
        );
        let refl_uniforms = crate::pipeline::CameraUniforms {
            view_proj: refl_vp.to_cols_array_2d(),
            inv_proj: main_cam.inv_proj,
            cam_pos: [
                refl_cam_pos.x,
                refl_cam_pos.y,
                refl_cam_pos.z,
                main_cam.cam_pos[3],
            ],
            inv_view_proj: if refl_vp.determinant().abs() > 1e-12 {
                refl_vp.inverse().to_cols_array_2d()
            } else {
                main_cam.inv_view_proj
            },
            // Discard submerged geometry below the water plane in PS2 Y-down (`y <= plane_y`
            // => `-y + plane_y >= 0`) with `0.0 mm` bias (`SH2-483`): unlike wall-mirror decals
            // (`mirror_pass.rs:42` `+0.5 mm`), empirically verified `0.5/2.0/5.0 mm` biases leak
            // submerged beds immediately under `plane_y` while `0.0 mm` shows zero seam gaps on
            // retail `cd01.map` pier/pilings (max 0-3/255 delta in NativeEnhanced).
            clip_plane: [0.0, -1.0, 0.0, plane_y],
        };
        self.queue.write_buffer(
            &self.water_camera_buffer,
            0,
            bytemuck::bytes_of(&refl_uniforms),
        );
        if !skeletal_meshes.is_empty() {
            self.prepare_skeletal_reflection_transparent_sort(skeletal_meshes, &refl_vp);
        }
        Some(PreparedWaterReflection { refl_frustum })
    }

    /// Encodes Pass 0c (Exterior Planar Water Reflection Pass) into `encoder` using the camera
    /// uniforms pre-uploaded by [`Self::prepare_water_reflection_pass`] (`SH2-182`, `SH2-330`).
    pub(super) fn encode_water_reflection_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        prepared: Option<&PreparedWaterReflection>,
        maps: &[MapDrawItem<'_>],
        skeletal_meshes: &[SkeletalDrawItem],
        vis_filter: Option<&MapPartVisibilityFilter>,
    ) {
        let Some(prepared) = prepared else {
            return;
        };

        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Water Planar Reflection Pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.water_pipeline.reflection_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(self.room_clear_color()),
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.water_pipeline.reflection_depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0),
                    store: wgpu::StoreOp::Discard,
                }),
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        // Negative-determinant `mirrored_reflection_view_proj` flips CCW triangles to CW,
        // requiring CW front-face (`water_reflected_pipeline`) and inverted skeletal culling
        // (matching `mirror_pass.rs`).
        let water_geo_bg = self.water_geometry_bind_group();
        for item in maps {
            self.draw_map_batches_for_group_with_camera(
                &mut rpass,
                item.gpu_map,
                item.texture_bind_groups,
                BatchGroup::Opaque,
                &self.geometry_pipeline.water_reflected_pipeline,
                &water_geo_bg,
                vis_filter,
                prepared.refl_frustum.as_ref(),
            );
        }
        if !skeletal_meshes.is_empty() {
            self.draw_skeletal_meshes_with_camera(
                &mut rpass,
                skeletal_meshes,
                &water_geo_bg,
                true,
                false,
            );
        }
    }

    /// Returns `true` when any Toluca Lake, Forest Pond, or indoor water surface pass is active.
    #[inline]
    pub(super) fn is_water_surface_active(&self) -> bool {
        self.lake_water_enabled
            .load(std::sync::atomic::Ordering::Relaxed)
            || self
                .forest_water_enabled
                .load(std::sync::atomic::Ordering::Relaxed)
            || self
                .toluca_water_enabled
                .load(std::sync::atomic::Ordering::Relaxed)
            || self
                .indoor_water_enabled
                .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Encodes the unified Water Surface Pass (`SH2-80`, `SH2-104`, `SH2-199`):
    /// 1. Copies the pre-water scene color (`target_texture`) into [`Self::water_refraction_target`]
    ///    via `copy_texture_to_texture` (`WaterEnhancement.cpp` `WaterEnhancedGrabScreen`).
    /// 2. Opens a read-only-depth render pass (`depth_ops: None`) so water shaders can sample
    ///    `depth_view` via `texture_depth_2d` for native shoreline blending without a read/write hazard.
    /// 3. Draws active Toluca Lake, Stage 4 Forest Pond, and Flooded Hotel Basement / indoor water.
    pub(super) fn encode_water_surface_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target_texture: &wgpu::Texture,
        target_view: &wgpu::TextureView,
    ) {
        let draw_lake = self
            .lake_water_enabled
            .load(std::sync::atomic::Ordering::Relaxed);
        let draw_forest = self
            .forest_water_enabled
            .load(std::sync::atomic::Ordering::Relaxed);
        let draw_toluca = self
            .toluca_water_enabled
            .load(std::sync::atomic::Ordering::Relaxed);
        let draw_indoor = self
            .indoor_water_enabled
            .load(std::sync::atomic::Ordering::Relaxed);
        if !draw_lake && !draw_forest && !draw_toluca && !draw_indoor {
            return;
        }

        let needs_refraction = (draw_lake && self.water_pipeline.needs_refraction())
            || (draw_forest && self.forest_water_pipeline.needs_refraction())
            || (draw_toluca && self.toluca_water_pipeline.needs_refraction())
            || (draw_indoor && self.indoor_water_pipeline.needs_refraction());
        if needs_refraction {
            self.ensure_water_refraction_allocated();
            if let Ok(refract_guard) = self.water_refraction_target.read() {
                if let Some(ref refract) = *refract_guard {
                    encoder.copy_texture_to_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: target_texture,
                            mip_level: 0,
                            origin: wgpu::Origin3d::ZERO,
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::TexelCopyTextureInfo {
                            texture: &refract.texture,
                            mip_level: 0,
                            origin: wgpu::Origin3d::ZERO,
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::Extent3d {
                            width: self.config.width.max(1),
                            height: self.config.height.max(1),
                            depth_or_array_layers: 1,
                        },
                    );
                }
            }
        }

        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Water Surface Pass (DuDv Refraction & Read-Only Depth Shoreline)"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth_view,
                depth_ops: None,
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        if draw_lake {
            self.water_pipeline.draw(&mut rpass);
        }
        if draw_forest {
            self.forest_water_pipeline.draw(&mut rpass);
        }
        if draw_toluca {
            self.toluca_water_pipeline.draw(&mut rpass);
        }
        if draw_indoor {
            self.indoor_water_pipeline.draw(&mut rpass);
        }
    }
}

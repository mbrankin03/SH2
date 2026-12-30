//! Skeletal `.mdl` compilation helpers on [`RenderContext`].

use sh2_assets::formats::mdls::ModelFile;

use crate::GpuSkeletalMesh;

use super::super::RenderContext;

impl RenderContext {
    /// Compiles a [`ModelFile`] into a [`GpuSkeletalMesh`].
    pub fn compile_skeletal_mesh(&self, model: &ModelFile) -> GpuSkeletalMesh {
        GpuSkeletalMesh::from_model(
            &self.device,
            &self.skeletal_pipeline.bone_bind_group_layout,
            &self.skeletal_pipeline.material_bind_group_layout,
            model,
        )
    }

    /// Compiles a [`ModelFile`] into a [`GpuSkeletalMesh`] tagged with its `.mdl` asset name so
    /// per-model/per-material SH2:EE `SpecularFix` (`Patches/Specular.cpp`) and James-only
    /// `sh2gfw_Get_JmsGunLight` (`0x0028e240`) apply accurately.
    pub fn compile_skeletal_mesh_named(
        &self,
        model: &ModelFile,
        model_name: &str,
    ) -> GpuSkeletalMesh {
        GpuSkeletalMesh::from_model_named(
            &self.device,
            &self.skeletal_pipeline.bone_bind_group_layout,
            &self.skeletal_pipeline.material_bind_group_layout,
            model,
            model_name,
        )
    }
}

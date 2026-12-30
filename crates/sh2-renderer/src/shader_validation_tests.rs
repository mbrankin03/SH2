//! Headless WGSL shader parse and validation tests using `naga`.
//!
//! Ensures every standalone `.wgsl` file and inline WGSL shader constant in
//! `sh2-renderer` parses and passes `naga` semantic validation without
//! requiring a GPU adapter (catching syntax, binding, and type errors on
//! headless CI runners).

use std::path::{Path, PathBuf};

use naga::front::wgsl;
use naga::valid::{Capabilities, ValidationFlags, Validator};

fn validate_wgsl(name: &str, source: &str) {
    let module = wgsl::parse_str(source).unwrap_or_else(|err| {
        panic!(
            "WGSL parse failed for `{name}`:\n{}",
            err.emit_to_string(source)
        )
    });

    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::all());
    if let Err(err) = validator.validate(&module) {
        panic!("WGSL validation failed for `{name}`:\n{err:?}");
    }
}

fn collect_wgsl_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(dir)
        .unwrap_or_else(|err| panic!("failed to read shader directory {}: {err}", dir.display()));
    for entry in entries {
        let entry = entry.expect("failed to read dir entry");
        let path = entry.path();
        if path.is_dir() {
            collect_wgsl_files(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("wgsl") {
            out.push(path);
        }
    }
}

#[test]
fn validate_all_wgsl_files_on_disk() {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut wgsl_files = Vec::new();
    collect_wgsl_files(&src_dir, &mut wgsl_files);
    wgsl_files.sort();

    assert!(
        !wgsl_files.is_empty(),
        "expected at least one .wgsl file under {}",
        src_dir.display()
    );

    for path in wgsl_files {
        let rel = path
            .strip_prefix(&src_dir)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let raw = std::fs::read_to_string(&path)
            .unwrap_or_else(|err| panic!("failed to read {}: {err}", path.display()));

        // `skeletal/skinning_helpers.wgsl` is concatenated after `skeletal/skinning.wgsl` inside
        // `WGSL_SKINNING_SHADER` and references bindings (`fog`, `spotlight`, `material`,
        // `pcss_u`, `cluster_u`, `specular_sphere_tex`, `specular_sphere_sampler`) declared in
        // `skeletal/skinning.wgsl`, so validate them together below.
        if rel == "skeletal/skinning_helpers.wgsl" {
            continue;
        }
        // `pipeline/geometry.wgsl` and `skeletal/skinning.wgsl` are concatenated with PCSS, Shadow Atlas, and Clustered Forward+ helpers.
        let source = if rel == "pipeline/geometry.wgsl" {
            format!(
                "{}\n{}\n{}\n{}\n{}",
                crate::shadow::WGSL_PCSS_FUNCTIONS,
                crate::shadow::WGSL_SHADOW_ATLAS_FUNCTIONS,
                crate::light::WGSL_CLUSTERED_LIGHT_FUNCTIONS,
                crate::pipeline::GeometryPipeline::WGSL_PBR_WORLD_FUNCTIONS,
                raw
            )
        } else if rel == "skeletal/skinning.wgsl" {
            format!(
                "{}\n{}\n{}\n{}",
                crate::shadow::WGSL_PCSS_FUNCTIONS,
                crate::shadow::WGSL_SHADOW_ATLAS_FUNCTIONS,
                crate::light::WGSL_CLUSTERED_LIGHT_FUNCTIONS,
                crate::skeletal::SkeletalPipeline::WGSL_SKINNING_SHADER
            )
        } else {
            raw
        };

        validate_wgsl(&rel, &source);
    }
}

#[test]
fn validate_all_inline_wgsl_shaders() {
    let skeletal_combined = format!(
        "{}\n{}\n{}\n{}",
        crate::shadow::WGSL_PCSS_FUNCTIONS,
        crate::shadow::WGSL_SHADOW_ATLAS_FUNCTIONS,
        crate::light::WGSL_CLUSTERED_LIGHT_FUNCTIONS,
        crate::skeletal::SkeletalPipeline::WGSL_SKINNING_SHADER
    );

    let inline_shaders: [(&str, &str); 20] = [
        ("skeletal/shader.rs (with PCSS)", &skeletal_combined),
        (
            "fog/particles.rs",
            crate::fog::particles::FogParticlePipeline::WGSL_PARTICLE_SHADER,
        ),
        (
            "fog/shadow.rs",
            crate::fog::shadow::SpotlightShadowPipeline::WGSL_SHADOW_SHADER,
        ),
        (
            "fog/screen_fog.rs",
            crate::fog::screen_fog::ScreenFogPipeline::WGSL_SHADER,
        ),
        (
            "effects/lens_flare.rs",
            crate::effects::lens_flare::LensFlarePipeline::WGSL_SHADER,
        ),
        (
            "effects/dust.rs",
            crate::effects::dust::DustParticlePipeline::WGSL_SHADER,
        ),
        (
            "effects/spray_mist.rs",
            crate::effects::spray_mist::SprayMistPipeline::WGSL_SHADER,
        ),
        (
            "effects/billboard_fx.rs",
            crate::effects::billboard_fx::BillboardFxPipeline::WGSL_SHADER,
        ),
        (
            "post/gtao.wgsl",
            crate::post::gtao::ContactGtaoPipeline::WGSL_SHADER,
        ),
        (
            "post/smaa/edge.wgsl",
            crate::post::smaa::SmaaPipeline::EDGE_WGSL,
        ),
        (
            "post/smaa/weights.wgsl",
            crate::post::smaa::SmaaPipeline::WEIGHTS_WGSL,
        ),
        (
            "post/smaa/blend.wgsl",
            crate::post::smaa::SmaaPipeline::BLEND_WGSL,
        ),
        (
            "post/hdr_output.wgsl",
            crate::post::hdr::HdrOutputPipeline::WGSL_SHADER,
        ),
        (
            "effects/blood.rs",
            crate::effects::blood::BloodEffectPipeline::WGSL_SHADER,
        ),
        ("fmv.rs", crate::fmv::FmvVideoPipeline::WGSL_SHADER),
        (
            "shadow/pcss.rs (static)",
            crate::shadow::pcss::PcssShadowPipeline::WGSL_STATIC_SHADOW_SHADER,
        ),
        (
            "shadow/pcss.rs (skeletal)",
            crate::shadow::pcss::PcssShadowPipeline::WGSL_SKELETAL_SHADOW_SHADER,
        ),
        (
            "shadow/stencil.rs",
            crate::shadow::stencil::StencilShadowPipeline::WGSL_VOLUME_SHADER,
        ),
        ("mirror/glass.rs", crate::mirror::glass::MIRROR_WGSL_SHADER),
        (
            "pipeline/debug_line.rs",
            crate::pipeline::DebugLinePipeline::WGSL_LINE_SHADER,
        ),
    ];

    for (name, source) in inline_shaders {
        validate_wgsl(name, source);
    }
}

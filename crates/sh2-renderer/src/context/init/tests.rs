use super::*;
use std::sync::atomic::Ordering;

#[test]
fn headless_render_context_defaults_to_strict_vanilla_ps2() {
    let Some(ctx) = RenderContext::new_headless(RendererConfig::default()) else {
        return;
    };
    assert!(
        !ctx.pcss_enabled.load(Ordering::Relaxed),
        "pcss_enabled must default to false for strict Vanilla PS2 parity"
    );
    assert!(
        !ctx.clustered_lighting_enabled.load(Ordering::Relaxed),
        "clustered_lighting_enabled must default to false for strict Vanilla PS2 parity"
    );
    assert!(
        !ctx.volumetric_god_rays_enabled.load(Ordering::Relaxed),
        "volumetric_god_rays_enabled must default to false for strict Vanilla PS2 parity"
    );
    assert!(
        !ctx.contact_gtao_enabled.load(Ordering::Relaxed),
        "contact_gtao_enabled must default to false for strict Vanilla PS2 parity"
    );
    assert_eq!(
        ctx.smaa_quality(),
        crate::post::SmaaQuality::Off,
        "smaa_quality must default to Off for strict Vanilla PS2 parity"
    );
    assert_eq!(
        ctx.msaa_sample_count(),
        1,
        "msaa_sample_count must default to 1 for strict Vanilla PS2 parity"
    );
    assert!(
        !ctx.is_msaa_allocated(),
        "MSAA targets must remain unallocated (0 VRAM) when sample_count == 1"
    );
    assert!(
        !ctx.is_hdr_output_enabled(),
        "hdr_output_enabled must default to false for strict Vanilla PS2 parity"
    );
    assert!(!ctx.lake_water_enabled.load(Ordering::Relaxed));
    assert!(!ctx.water_reflection_pass_enabled.load(Ordering::Relaxed));
}

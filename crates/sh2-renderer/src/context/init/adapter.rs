//! Headless `wgpu` adapter selection and memory-hint helpers (`SH2-293`, `SH2-298`).

/// Parses `SH2_FORCE_SOFTWARE_ADAPTER` values (`"1"`, `"true"`, `"yes"`, case-insensitive) to
/// decide whether headless initialization should pin the software/fallback adapter (e.g. Mesa
/// Lavapipe) for deterministic golden-image regression testing (`SH2-293`).
#[must_use]
pub fn should_force_software_adapter(raw: Option<&str>) -> bool {
    raw.is_some_and(|v| {
        let trimmed = v.trim();
        trimmed == "1"
            || trimmed.eq_ignore_ascii_case("true")
            || trimmed.eq_ignore_ascii_case("yes")
    })
}

/// Selects `wgpu::MemoryHints` for logical GPU device creation (`SH2-298`).
///
/// Uses [`wgpu::MemoryHints::MemoryUsage`] on Android (`is_android == true`) or whenever the
/// Handheld / Low-RAM profile (`low_ram_profile == true`) is active to keep VRAM and allocator
/// block pools lean on unified-memory / mobile GPUs. Desktop defaults to
/// [`wgpu::MemoryHints::Performance`].
#[must_use]
pub fn select_memory_hints(is_android: bool, low_ram_profile: bool) -> wgpu::MemoryHints {
    if is_android || low_ram_profile {
        wgpu::MemoryHints::MemoryUsage
    } else {
        wgpu::MemoryHints::Performance
    }
}

/// Selects the optional logical-device [`wgpu::Features`] supported by the active adapter:
/// BC/ASTC block-compressed texture uploads, [`wgpu::Features::DEPTH_CLIP_CONTROL`] so Z-fail
/// stencil shadow volumes can clamp beyond-far back caps without clipping (`SH2-420`), and
/// [`wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES`] for opt-in 8x MSAA (`SH2-433`).
#[must_use]
pub fn select_required_device_features(adapter_features: wgpu::Features) -> wgpu::Features {
    let mut required = wgpu::Features::empty();
    for feature in [
        wgpu::Features::TEXTURE_COMPRESSION_BC,
        wgpu::Features::TEXTURE_COMPRESSION_ASTC,
        wgpu::Features::DEPTH_CLIP_CONTROL,
        wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES,
    ] {
        if adapter_features.contains(feature) {
            required |= feature;
        }
    }
    required
}

/// Selects the unified scene depth-stencil format for Pass 1 geometry and Pass 1.5/1.5b shadows
/// (`SH2-444`): uses portable `Depth24PlusStencil8` (universally supported across Linux, Windows,
/// macOS, and Android with zero optional features, 32 bpp bandwidth, `TextureAspect::DepthOnly`
/// sampling for Reverse-Z fog/GTAO/water/MSAA, and consistent hardware UNORM clamping under
/// `DEPTH_CLIP_CONTROL` for beyond-far Z-fail shadow volume caps).
#[must_use]
pub fn select_scene_depth_stencil_format(_device: &wgpu::Device) -> wgpu::TextureFormat {
    wgpu::TextureFormat::Depth24PlusStencil8
}

/// Requests a headless `wgpu::Adapter`, honoring `SH2_FORCE_SOFTWARE_ADAPTER=1` when set and
/// otherwise preferring a high-performance hardware adapter with software fallback (`SH2-293`).
pub(super) fn request_headless_adapter(instance: &wgpu::Instance) -> Option<wgpu::Adapter> {
    let force_software =
        should_force_software_adapter(std::env::var("SH2_FORCE_SOFTWARE_ADAPTER").ok().as_deref());
    if force_software {
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: true,
        }))
    } else {
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .or_else(|| {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: true,
            }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_memory_hints_prefers_memory_usage_on_android_or_low_ram() {
        assert!(matches!(
            select_memory_hints(false, false),
            wgpu::MemoryHints::Performance
        ));
        assert!(matches!(
            select_memory_hints(true, false),
            wgpu::MemoryHints::MemoryUsage
        ));
        assert!(matches!(
            select_memory_hints(false, true),
            wgpu::MemoryHints::MemoryUsage
        ));
        assert!(matches!(
            select_memory_hints(true, true),
            wgpu::MemoryHints::MemoryUsage
        ));
    }

    #[test]
    fn should_force_software_adapter_parses_env_values() {
        assert!(should_force_software_adapter(Some("1")));
        assert!(should_force_software_adapter(Some("true")));
        assert!(should_force_software_adapter(Some("YES")));
        assert!(should_force_software_adapter(Some(" 1 ")));
        assert!(!should_force_software_adapter(None));
        assert!(!should_force_software_adapter(Some("0")));
        assert!(!should_force_software_adapter(Some("false")));
        assert!(!should_force_software_adapter(Some("")));
    }

    #[test]
    fn select_required_device_features_enables_supported_compression_and_depth_clip_control() {
        assert_eq!(
            select_required_device_features(wgpu::Features::empty()),
            wgpu::Features::empty()
        );
        let available = wgpu::Features::TEXTURE_COMPRESSION_BC
            | wgpu::Features::DEPTH_CLIP_CONTROL
            | wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES
            | wgpu::Features::MULTI_DRAW_INDIRECT;
        let selected = select_required_device_features(available);
        assert!(selected.contains(wgpu::Features::TEXTURE_COMPRESSION_BC));
        assert!(selected.contains(wgpu::Features::DEPTH_CLIP_CONTROL));
        assert!(selected.contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES));
        assert!(!selected.contains(wgpu::Features::TEXTURE_COMPRESSION_ASTC));
        assert!(!selected.contains(wgpu::Features::MULTI_DRAW_INDIRECT));
    }
}

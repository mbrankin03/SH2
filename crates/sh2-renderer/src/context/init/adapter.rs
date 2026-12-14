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
}

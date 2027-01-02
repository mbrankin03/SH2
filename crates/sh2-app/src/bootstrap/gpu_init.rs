//! Window creation, Vulkan `wgpu` surface/device setup, and `RenderContext` bootstrap.

use std::sync::Arc;
use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

use sh2_renderer::{RenderContext, RendererConfig, SurfaceBlitter, Ui2dRenderer};

pub(super) struct GpuSurfaceBundle {
    pub(super) window: Arc<Window>,
    pub(super) surface: wgpu::Surface<'static>,
    pub(super) surface_config: wgpu::SurfaceConfiguration,
    pub(super) device: Arc<wgpu::Device>,
    pub(super) queue: Arc<wgpu::Queue>,
    pub(super) render_ctx: RenderContext,
    pub(super) blitter: SurfaceBlitter,
    pub(super) ui_2d: Ui2dRenderer,
    pub(super) blit_bind_group: wgpu::BindGroup,
}

/// Queries the active display monitor's refresh rate in millihertz (e.g. `240_000` for `240 Hz`),
/// falling back to the primary or first enumerated monitor when `current_monitor()` has not yet
/// been populated (e.g. before initial `wl_surface.enter` on Wayland) (`SH2-410`).
#[must_use]
pub(crate) fn detect_window_refresh_millihertz(window: &Window) -> Option<u32> {
    window
        .current_monitor()
        .and_then(|m| m.refresh_rate_millihertz())
        .or_else(|| {
            window
                .primary_monitor()
                .and_then(|m| m.refresh_rate_millihertz())
        })
        .or_else(|| {
            window
                .available_monitors()
                .find_map(|m| m.refresh_rate_millihertz())
        })
}

/// Enumerates connected display monitor names for the `SH2-370` `[Display / Monitor]` selector,
/// always placing `"Auto (Primary)"` first and deduplicating identical OS names.
pub(crate) fn enumerate_display_monitors_from_iter(
    monitors: impl Iterator<Item = winit::monitor::MonitorHandle>,
) -> Vec<String> {
    let mut names = vec!["Auto (Primary)".to_string()];
    for mon in monitors {
        if let Some(name) = mon.name() {
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

/// Resolves a configured [`sh2_core::config::VideoOptions::display_monitor`] name to a live
/// `winit` [`winit::monitor::MonitorHandle`] (`SH2-370`, `SH2-385`).
///
/// When `selected` is `None` or `"Auto (Primary)"`, returns `primary_monitor`, falling back to
/// the first enumerated monitor on Wayland where `window.primary_monitor()` is `None` so
/// switching back to `"Auto (Primary)"` still targets a concrete `wl_output`.
pub(crate) fn resolve_target_monitor(
    monitors: impl Iterator<Item = winit::monitor::MonitorHandle>,
    primary_monitor: Option<winit::monitor::MonitorHandle>,
    selected: Option<&str>,
) -> Option<winit::monitor::MonitorHandle> {
    let all: Vec<winit::monitor::MonitorHandle> = monitors.into_iter().collect();
    let fallback = primary_monitor.or_else(|| all.first().cloned());
    let Some(target) = selected.filter(|s| !s.is_empty() && *s != "Auto (Primary)") else {
        return fallback;
    };
    all.into_iter()
        .find(|m| m.name().as_deref() == Some(target))
        .or(fallback)
}

/// Applies [`sh2_core::config::WindowDisplayMode`], target resolution, and
/// [`sh2_core::config::VideoOptions::display_monitor`] to `window`, returning the refreshed
/// list of connected monitor names (`SH2-219`, `SH2-370`).
///
/// Note on Wayland: `winit` ignores `Fullscreen::Exclusive` and `set_outer_position` on
/// `xdg-shell`, so Exclusive Fullscreen falls back to `Fullscreen::Borderless(target_monitor)`
/// on Wayland (moving the fullscreen window onto the chosen monitor), while Windowed monitor
/// repositioning applies on X11 and Windows.
pub(crate) fn apply_display_mode_and_monitor(
    window: &Window,
    video: &sh2_core::config::VideoOptions,
    target_w: u32,
    target_h: u32,
) -> Vec<String> {
    let monitors = enumerate_display_monitors_from_iter(window.available_monitors());
    let target_monitor = resolve_target_monitor(
        window.available_monitors(),
        window.primary_monitor(),
        video.display_monitor.as_deref(),
    );
    let cur_monitor_name = window.current_monitor().and_then(|m| m.name());
    let target_monitor_name = target_monitor.as_ref().and_then(|m| m.name());
    let monitor_changed = target_monitor_name.is_some() && cur_monitor_name != target_monitor_name;

    let cur_fullscreen = window.fullscreen();
    let cur_size = window.inner_size();
    let is_wayland = cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some();
    tracing::info!(
        "[Display] Applying mode={:?}, monitor={:?} -> target={:?} (current={:?}, changed={}, wayland={}, detected={:?})",
        video.display_mode,
        video.display_monitor,
        target_monitor_name,
        cur_monitor_name,
        monitor_changed,
        is_wayland,
        monitors
    );
    match video.display_mode {
        sh2_core::config::WindowDisplayMode::BorderlessFullscreen => {
            if monitor_changed
                || !matches!(
                    cur_fullscreen,
                    Some(winit::window::Fullscreen::Borderless(_))
                )
            {
                // On Wayland (KWin / Mutter), changing the target `wl_output` while already
                // fullscreen requires clearing fullscreen first so the compositor re-binds the
                // surface to the new output (`SH2-385`).
                if monitor_changed && cur_fullscreen.is_some() {
                    window.set_fullscreen(None);
                }
                window.set_fullscreen(Some(winit::window::Fullscreen::Borderless(target_monitor)));
            }
        }
        sh2_core::config::WindowDisplayMode::ExclusiveFullscreen => {
            let already_matching = !monitor_changed
                && matches!(
                    cur_fullscreen,
                    Some(winit::window::Fullscreen::Exclusive(ref vm))
                        if vm.size().width == target_w && vm.size().height == target_h
                );
            if !already_matching {
                let monitor = target_monitor.clone().or_else(|| window.current_monitor());
                let video_mode = if is_wayland {
                    None
                } else {
                    monitor.and_then(|m| {
                        m.video_modes()
                            .find(|vm| vm.size().width == target_w && vm.size().height == target_h)
                    })
                };
                if let Some(vm) = video_mode {
                    if monitor_changed && cur_fullscreen.is_some() {
                        window.set_fullscreen(None);
                    }
                    window.set_fullscreen(Some(winit::window::Fullscreen::Exclusive(vm)));
                } else if monitor_changed
                    || !matches!(
                        cur_fullscreen,
                        Some(winit::window::Fullscreen::Borderless(_))
                    )
                {
                    if monitor_changed && cur_fullscreen.is_some() {
                        window.set_fullscreen(None);
                    }
                    window.set_fullscreen(Some(winit::window::Fullscreen::Borderless(
                        target_monitor,
                    )));
                }
            }
        }
        sh2_core::config::WindowDisplayMode::Windowed => {
            if cur_fullscreen.is_some() {
                window.set_fullscreen(None);
            }
            if monitor_changed {
                if is_wayland {
                    tracing::info!(
                        "[Display] Wayland xdg-shell ignores client window repositioning in Windowed mode; switch Display Mode to Borderless or Fullscreen to move onto {:?}",
                        target_monitor_name
                    );
                } else if let Some(mon) = target_monitor {
                    window.set_outer_position(mon.position());
                }
            }
            if cur_size.width != target_w || cur_size.height != target_h {
                let _ =
                    window.request_inner_size(winit::dpi::PhysicalSize::new(target_w, target_h));
            }
        }
    }
    monitors
}

pub(super) fn init_window_and_gpu(
    event_loop: &ActiveEventLoop,
    startup_config: &sh2_core::config::AppConfig,
) -> GpuSurfaceBundle {
    let target_monitor = resolve_target_monitor(
        event_loop.available_monitors(),
        event_loop.primary_monitor(),
        startup_config.video.display_monitor.as_deref(),
    );
    let mut window_attributes = Window::default_attributes()
        .with_title("Silent Hill 2 Open Port - Interactive Character & Skeletal Animation")
        .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 720.0))
        .with_visible(true);
    if matches!(
        startup_config.video.display_mode,
        sh2_core::config::WindowDisplayMode::BorderlessFullscreen
            | sh2_core::config::WindowDisplayMode::ExclusiveFullscreen
    ) {
        window_attributes = window_attributes
            .with_fullscreen(Some(winit::window::Fullscreen::Borderless(target_monitor)));
    } else if let Some(mon) = target_monitor {
        window_attributes = window_attributes.with_position(mon.position());
    }

    let window = Arc::new(event_loop.create_window(window_attributes).unwrap());
    let size = window.inner_size();

    // Create Vulkan instance via custom Adreno driver loader & boot-loop guard (SH2-299),
    // falling back cleanly to stock system Vulkan on desktop or when stock/fallback is active.
    let app_data_dir = super::vulkan_driver::resolve_app_data_dir();
    let mut vulkan_init = super::vulkan_driver::create_vulkan_instance(
        &app_data_dir,
        startup_config.video.custom_vulkan_driver_path.as_deref(),
    );

    // Create surface safely bound to the window
    let surface = vulkan_init
        .instance
        .create_surface(Arc::clone(&window))
        .expect("Failed to create window surface");

    let adapter = pollster::block_on(vulkan_init.instance.request_adapter(
        &wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        },
    ))
    .expect("Failed to find suitable Vulkan GPU adapter compatible with window surface");

    let adapter_info = adapter.get_info();
    let memory_hints = sh2_renderer::select_memory_hints(
        cfg!(target_os = "android"),
        startup_config.video.handheld_low_ram_mode,
    );
    tracing::info!(
        "[GPU] Adapter: {} ({:?}, {:?}) | Driver: {} ({}) | MemoryHints: {:?}",
        adapter_info.name,
        adapter_info.device_type,
        adapter_info.backend,
        adapter_info.driver,
        adapter_info.driver_info,
        memory_hints,
    );

    let required_features = sh2_renderer::select_required_device_features(adapter.features());

    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("SH2 Render Device"),
        required_features,
        required_limits: wgpu::Limits::default(),
        experimental_features: wgpu::ExperimentalFeatures::disabled(),
        memory_hints,
        trace: wgpu::Trace::Off,
        default_queue: wgpu::QueueDescriptor::default(),
    }))
    .expect("Failed to acquire Vulkan logical device");

    let device = Arc::new(device);
    let queue = Arc::new(queue);

    let surface_caps = surface.get_capabilities(&adapter);
    let (surface_format, hdr_active) =
        select_surface_format(&surface_caps.formats, startup_config.video.hdr_output);
    if startup_config.video.hdr_output && !hdr_active {
        tracing::warn!(
            "[HDR] Requested Rgba16Float scRGB HDR swapchain, but surface only supports {:?}; falling back to SDR {:?}",
            surface_caps.formats,
            surface_format
        );
    } else if hdr_active {
        tracing::info!(
            "[HDR] Negotiated native Rgba16Float scRGB linear HDR swapchain (Peak {} nits, UI Paper-White {} nits).",
            startup_config.video.hdr_peak_nits,
            startup_config.video.hdr_paper_white_nits
        );
    }

    let surface_usage = if surface_caps.usages.contains(wgpu::TextureUsages::COPY_SRC) {
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC
    } else {
        wgpu::TextureUsages::RENDER_ATTACHMENT
    };
    let surface_config = wgpu::SurfaceConfiguration {
        usage: surface_usage,
        format: surface_format,
        width: size.width.max(1),
        height: size.height.max(1),
        present_mode: crate::menu_events::select_present_mode(
            startup_config.video.vsync,
            startup_config.video.low_latency_mode,
            &surface_caps.present_modes,
        ),
        alpha_mode: surface_caps.alpha_modes[0],
        view_formats: vec![],
        desired_maximum_frame_latency: crate::menu_events::desired_frame_latency(
            startup_config.video.low_latency_mode,
        ),
        color_space: wgpu::SurfaceColorSpace::Auto,
    };
    surface.configure(&device, &surface_config);

    // Logical device AND swapchain (`vkCreateSwapchainKHR`) succeeded: clear
    // `vulkan_driver_pending.flag` if armed on this boot (SH2-299).
    vulkan_init.mark_device_ready();
    let instance = vulkan_init.instance;

    let render_config = RendererConfig {
        width: size.width.max(1),
        height: size.height.max(1),
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    };

    let pipeline_cache_path = sh2_renderer::default_pipeline_cache_path(&app_data_dir);
    let cold_shader_prewarm = required_features.contains(wgpu::Features::PIPELINE_CACHE)
        && !sh2_renderer::has_valid_pipeline_cache_on_disk(&pipeline_cache_path, &adapter_info);
    if cold_shader_prewarm {
        window.set_title("Silent Hill 2 Open Port - Preparing shaders...");
        tracing::info!(
            "[GPU] Preparing shaders... (cold pipeline cache build -> {})",
            pipeline_cache_path.display()
        );
    }

    let render_ctx = RenderContext::from_device_with_pipeline_cache(
        instance,
        adapter,
        Arc::clone(&device),
        Arc::clone(&queue),
        render_config,
        Some(pipeline_cache_path),
    );
    if cold_shader_prewarm {
        window.set_title("Silent Hill 2 Open Port - Interactive Character & Skeletal Animation");
    }
    render_ctx.set_hdr_output_enabled(hdr_active);
    render_ctx.update_hdr_output(&sh2_renderer::post::HdrOutputUniforms::new(
        startup_config.video.hdr_peak_nits as f32,
        startup_config.video.hdr_paper_white_nits as f32,
    ));
    let blitter =
        SurfaceBlitter::new_with_cache(&device, surface_format, render_ctx.pipeline_cache());
    let ui_2d = Ui2dRenderer::new(&device, &queue, surface_format, render_ctx.pipeline_cache());
    let blit_bind_group = render_ctx.create_present_blit_bind_group(&blitter);

    GpuSurfaceBundle {
        window,
        surface,
        surface_config,
        device,
        queue,
        render_ctx,
        blitter,
        ui_2d,
        blit_bind_group,
    }
}

/// Recreates a `winit` [`Window`] and Vulkan [`wgpu::Surface`] after an Android `Suspended` ->
/// `Resumed` transition while reusing the existing [`wgpu::Instance`], [`wgpu::Adapter`], and
/// [`wgpu::Device`] (`SH2-7`).
pub(crate) fn recreate_window_and_surface(
    event_loop: &ActiveEventLoop,
    instance: &wgpu::Instance,
    adapter: &wgpu::Adapter,
    device: &wgpu::Device,
    surface_config: &mut wgpu::SurfaceConfiguration,
    startup_config: &sh2_core::config::AppConfig,
) -> (Arc<Window>, wgpu::Surface<'static>, bool) {
    let target_monitor = resolve_target_monitor(
        event_loop.available_monitors(),
        event_loop.primary_monitor(),
        startup_config.video.display_monitor.as_deref(),
    );
    let mut window_attributes = Window::default_attributes()
        .with_title("Silent Hill 2 Open Port - Interactive Character & Skeletal Animation")
        .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 720.0))
        .with_visible(true);
    if matches!(
        startup_config.video.display_mode,
        sh2_core::config::WindowDisplayMode::BorderlessFullscreen
            | sh2_core::config::WindowDisplayMode::ExclusiveFullscreen
    ) {
        window_attributes = window_attributes
            .with_fullscreen(Some(winit::window::Fullscreen::Borderless(target_monitor)));
    } else if let Some(mon) = target_monitor {
        window_attributes = window_attributes.with_position(mon.position());
    }

    let window = Arc::new(
        event_loop
            .create_window(window_attributes)
            .expect("Failed to recreate window on resume"),
    );
    let size = window.inner_size();
    let surface = instance
        .create_surface(Arc::clone(&window))
        .expect("Failed to recreate window surface on resume");

    let surface_caps = surface.get_capabilities(adapter);
    let (surface_format, hdr_active) =
        select_surface_format(&surface_caps.formats, startup_config.video.hdr_output);
    let surface_usage = if surface_caps.usages.contains(wgpu::TextureUsages::COPY_SRC) {
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC
    } else {
        wgpu::TextureUsages::RENDER_ATTACHMENT
    };
    surface_config.usage = surface_usage;
    surface_config.format = surface_format;
    surface_config.width = size.width.max(1);
    surface_config.height = size.height.max(1);
    surface_config.present_mode = crate::menu_events::select_present_mode(
        startup_config.video.vsync,
        startup_config.video.low_latency_mode,
        &surface_caps.present_modes,
    );
    surface_config.alpha_mode = surface_caps.alpha_modes[0];
    surface_config.desired_maximum_frame_latency =
        crate::menu_events::desired_frame_latency(startup_config.video.low_latency_mode);
    surface.configure(device, surface_config);

    (window, surface, hdr_active)
}

/// Selects the optimal swapchain [`wgpu::TextureFormat`] (`SH2-97`).
///
/// When `request_hdr` is `true` and the surface advertises [`wgpu::TextureFormat::Rgba16Float`],
/// returns `(Rgba16Float, true)` (which negotiates `VK_COLOR_SPACE_EXTENDED_SRGB_LINEAR_EXT` on
/// Vulkan/Wayland/Android and scRGB linear on DXGI in `wgpu 23.0`). Otherwise selects the first
/// sRGB surface format (or `formats[0]`) and returns `false`.
pub(crate) fn select_surface_format(
    formats: &[wgpu::TextureFormat],
    request_hdr: bool,
) -> (wgpu::TextureFormat, bool) {
    if request_hdr && formats.contains(&wgpu::TextureFormat::Rgba16Float) {
        return (wgpu::TextureFormat::Rgba16Float, true);
    }
    let sdr = formats
        .iter()
        .copied()
        .find(|f| f.has_srgb_suffix())
        .unwrap_or(formats[0]);
    (sdr, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_surface_format_negotiates_rgba16float_when_requested_and_supported() {
        let caps = [
            wgpu::TextureFormat::Bgra8UnormSrgb,
            wgpu::TextureFormat::Rgba16Float,
        ];
        assert_eq!(
            select_surface_format(&caps, true),
            (wgpu::TextureFormat::Rgba16Float, true)
        );
        assert_eq!(
            select_surface_format(&caps, false),
            (wgpu::TextureFormat::Bgra8UnormSrgb, false)
        );

        let sdr_only = [
            wgpu::TextureFormat::Bgra8Unorm,
            wgpu::TextureFormat::Bgra8UnormSrgb,
        ];
        assert_eq!(
            select_surface_format(&sdr_only, true),
            (wgpu::TextureFormat::Bgra8UnormSrgb, false)
        );
    }
}

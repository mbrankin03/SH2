//! Window creation, Vulkan `wgpu` surface/device setup, and `RenderContext` bootstrap.

use std::sync::Arc;
use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

use sh2_renderer::{RenderContext, RendererConfig, SurfaceBlitter};

pub(super) struct GpuSurfaceBundle {
    pub(super) window: Arc<Window>,
    pub(super) surface: wgpu::Surface<'static>,
    pub(super) surface_config: wgpu::SurfaceConfiguration,
    pub(super) device: Arc<wgpu::Device>,
    pub(super) queue: Arc<wgpu::Queue>,
    pub(super) render_ctx: RenderContext,
    pub(super) blitter: SurfaceBlitter,
    pub(super) blit_bind_group: wgpu::BindGroup,
}

pub(super) fn init_window_and_gpu(
    event_loop: &ActiveEventLoop,
    startup_config: &sh2_core::config::AppConfig,
) -> GpuSurfaceBundle {
    let mut window_attributes = Window::default_attributes()
        .with_title("Silent Hill 2 Open Port - Interactive Character & Skeletal Animation")
        .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 720.0))
        .with_visible(true);
    if matches!(
        startup_config.video.display_mode,
        sh2_core::config::WindowDisplayMode::BorderlessFullscreen
            | sh2_core::config::WindowDisplayMode::ExclusiveFullscreen
    ) {
        window_attributes =
            window_attributes.with_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
    }

    let window = Arc::new(event_loop.create_window(window_attributes).unwrap());
    let size = window.inner_size();

    // Use Vulkan instance explicitly for desktop Linux Wayland
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..Default::default()
    });

    // Create surface safely bound to the window
    let surface = instance
        .create_surface(Arc::clone(&window))
        .expect("Failed to create window surface");

    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: Some(&surface),
        force_fallback_adapter: false,
    }))
    .expect("Failed to find suitable Vulkan GPU adapter compatible with window surface");

    let adapter_features = adapter.features();
    let mut required_features = wgpu::Features::empty();
    if adapter_features.contains(wgpu::Features::TEXTURE_COMPRESSION_BC) {
        required_features |= wgpu::Features::TEXTURE_COMPRESSION_BC;
    }
    if adapter_features.contains(wgpu::Features::TEXTURE_COMPRESSION_ASTC) {
        required_features |= wgpu::Features::TEXTURE_COMPRESSION_ASTC;
    }

    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("SH2 Render Device"),
            required_features,
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to acquire Vulkan logical device");

    let device = Arc::new(device);
    let queue = Arc::new(queue);

    let surface_caps = surface.get_capabilities(&adapter);
    let surface_format = surface_caps
        .formats
        .iter()
        .copied()
        .find(|f| f.is_srgb())
        .unwrap_or(surface_caps.formats[0]);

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
        present_mode: crate::menu_events::present_mode_for_vsync(startup_config.video.vsync),
        alpha_mode: surface_caps.alpha_modes[0],
        view_formats: vec![],
        desired_maximum_frame_latency: 2,
    };
    surface.configure(&device, &surface_config);

    let render_config = RendererConfig {
        width: size.width.max(1),
        height: size.height.max(1),
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    };

    let render_ctx = RenderContext::from_device(
        instance,
        adapter,
        Arc::clone(&device),
        Arc::clone(&queue),
        render_config,
    );
    let blitter = SurfaceBlitter::new(&device, surface_format);
    let blit_bind_group = blitter.create_bind_group(&device, &render_ctx.ldr_output_view);

    GpuSurfaceBundle {
        window,
        surface,
        surface_config,
        device,
        queue,
        render_ctx,
        blitter,
        blit_bind_group,
    }
}

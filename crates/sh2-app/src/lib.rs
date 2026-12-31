//! `sh2-app`: Cross-platform runtime shell for Desktop and Android NativeActivity (`SH2-7`).

pub mod android_jni;
pub mod app;
pub mod cli;
pub mod gamepad;
pub mod lifecycle;
pub mod menu_controller;
pub mod runner;
pub mod save_paths;
#[cfg(feature = "dev-tools")]
pub mod synthetic_geometry;

mod assets;
mod async_loader;
mod audio_dispatch;
mod bootstrap;
#[cfg(feature = "dev-tools")]
mod bug_reporter_hud;
#[cfg(feature = "dev-tools")]
mod dev_console_hud;
mod ending_tracker_hud;
mod frame;
mod gamepad_routing;
mod ingame_menus;
mod keep_awake;
mod lifecycle_surface;
mod menu_events;
#[cfg(feature = "dev-tools")]
mod photo_mode_hud;
#[cfg(feature = "dev-tools")]
mod playtest_hud;
#[cfg(feature = "dev-tools")]
mod qa_tour_hud;
#[cfg(feature = "dev-tools")]
mod repro_hud;
#[cfg(feature = "dev-tools")]
mod retail_mirror_hud;
mod rooms;
mod seamless_door;
#[cfg(feature = "dev-tools")]
pub mod stage_sweep;
mod startup;
mod state;
mod window_input;

pub use app::SilentHill2App;
pub use cli::CliArgs;
pub use menu_controller::AppMenuController;
#[doc(hidden)]
pub use rooms::campaign_room::stage_models::compose_stage_model_bone_override;
pub use runner::{run_desktop, SilentHillApp};

#[cfg(target_os = "android")]
use android_activity::AndroidApp;

/// Android NativeActivity entry point invoked by the OS (`SH2-7`).
///
/// Symbol is exported as `android_main` for `android-activity` / `winit` runtime integration.
#[cfg(target_os = "android")]
#[no_mangle]
pub fn android_main(app: AndroidApp) {
    use winit::event_loop::{ControlFlow, EventLoop};
    use winit::platform::android::EventLoopBuilderExtAndroid;

    startup::init_tracing_and_panic_hook();
    startup::configure_android_storage_paths(app.internal_data_path(), app.external_data_path());

    tracing::info!("Starting Silent Hill 2 Open Port on Android (Single-Screen NDK Runtime)...");
    let event_loop = EventLoop::builder()
        .with_android_app(app)
        .build()
        .expect("Failed to create Android winit event loop");
    event_loop.set_control_flow(ControlFlow::Poll);

    let mut handler = SilentHillApp::new(CliArgs::default());
    event_loop
        .run_app(&mut handler)
        .expect("Android event loop error");
}

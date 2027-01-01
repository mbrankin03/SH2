//! Android `libadrenotools` FFI & `ash` / `wgpu-hal` custom Vulkan driver injection (`SH2-299`).
//!
//! # Vendored C++ Hook Architecture (Android NDK)
//!
//! On Android devices with Qualcomm Adreno GPUs (e.g., AYN Thor / Snapdragon 8 Gen 2+), loading a
//! user-supplied Mesa Turnip or Qualcomm Apex Vulkan ICD (`.so`) requires redirecting Android's
//! linker namespace hooks so the system `libvulkan.so` loads the custom ICD instead of
//! `/vendor/lib64/hw/vulkan.adreno.so`.
//!
//! This module binds ByLaws' `libadrenotools` (`adrenotools_open_libvulkan`) behind the optional
//! `android-adrenotools` Cargo feature so desktop and non-NDK Android `cargo check` builds compile
//! cleanly without requiring the C++ static library:
//!
//! 1. Build `libadrenotools` + `libhook_impl` + `libmain_hook` with the Android NDK CMake toolchain
//!    and link them via `cargo:rustc-link-lib=static=adrenotools` in an Android NDK build script.
//! 2. Enable `--features android-adrenotools` when targeting `aarch64-linux-android`.
//! 3. At runtime, [`load_custom_vulkan_instance`] invokes `adrenotools_open_libvulkan`, resolves
//!    `vkGetInstanceProcAddr` via `dlsym`, constructs `ash::Entry::from_static_fn`, creates the
//!    `ash::Instance` with `wgpu_hal::vulkan::Instance::desired_extensions`, and wraps it into
//!    `wgpu::Instance::from_hal::<wgpu_hal::api::Vulkan>` while keeping the `dlopen` handle alive
//!    in `wgpu_hal::DropCallback` until the `VkInstance` is destroyed.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static ANDROID_NATIVE_LIB_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Registers the Android APK's `nativeLibraryDir` (where `libhook_impl.so` / `libmain_hook.so`
/// live) so `adrenotools_open_libvulkan` receives a valid `hook_lib_dir` (`SH2-299`).
pub fn set_android_native_lib_dir(path: PathBuf) {
    let _ = ANDROID_NATIVE_LIB_DIR.set(path);
}

/// Returns the registered Android APK `nativeLibraryDir`, if set (`SH2-299`).
#[must_use]
pub fn android_native_lib_dir() -> Option<&'static Path> {
    ANDROID_NATIVE_LIB_DIR.get().map(PathBuf::as_path)
}

/// Ensures a directory path ends with `/` as required by `libadrenotools` (`tmp_lib_dir`,
/// `hook_lib_dir`, `custom_driver_dir`).
pub(crate) fn ensure_trailing_slash(path: &Path) -> Result<String, AdrenoToolsError> {
    let mut s = path
        .to_str()
        .ok_or_else(|| {
            AdrenoToolsError::InvalidPath("directory path is not valid UTF-8".to_string())
        })?
        .to_string();
    if !s.ends_with('/') {
        s.push('/');
    }
    Ok(s)
}

/// `libadrenotools` feature flag (`adrenotools/driver.h`: `ADRENOTOOLS_DRIVER_CUSTOM = 1 << 0`).
pub const ADRENOTOOLS_DRIVER_CUSTOM: u32 = 1 << 0;

/// Typed error returned when loading a custom Adreno Vulkan ICD via `libadrenotools` (`SH2-299`).
#[derive(Debug, thiserror::Error)]
pub enum AdrenoToolsError {
    /// Custom Adreno Vulkan driver injection is only supported on Android targets.
    #[error("libadrenotools custom Vulkan driver loading is only supported on Android")]
    UnsupportedPlatform,
    /// Built for Android without the `android-adrenotools` C++ FFI feature enabled.
    #[error("binary was compiled without the `android-adrenotools` feature")]
    NotCompiledIn,
    /// Driver path or directory could not be converted to a NUL-terminated C string.
    #[error("invalid custom driver path for FFI: {0}")]
    InvalidPath(String),
    /// `adrenotools_open_libvulkan` returned a null handle.
    #[error("adrenotools_open_libvulkan failed to load `{0}`")]
    OpenLibraryFailed(String),
    /// `dlsym` failed to resolve `vkGetInstanceProcAddr` from the loaded library handle.
    #[error("failed to resolve `vkGetInstanceProcAddr` via dlsym")]
    MissingProcAddr,
    /// `ash` failed to enumerate extensions or create the `VkInstance`.
    #[error("Vulkan instance creation failed: {0}")]
    VulkanInstanceCreation(String),
    /// `wgpu_hal::vulkan::Instance::from_raw` rejected the custom `ash::Instance`.
    #[error("wgpu-hal failed to wrap custom Vulkan instance: {0}")]
    HalWrapFailed(String),
}

/// Attempts to load a custom Adreno Vulkan ICD at `driver_path` and wrap it into a
/// [`wgpu::Instance`] (`SH2-299`).
///
/// On non-Android platforms this always returns [`AdrenoToolsError::UnsupportedPlatform`].
#[cfg(not(target_os = "android"))]
pub fn load_custom_vulkan_instance(
    _driver_path: &Path,
    _app_data_dir: &Path,
    _instance_flags: wgpu::InstanceFlags,
) -> Result<wgpu::Instance, AdrenoToolsError> {
    Err(AdrenoToolsError::UnsupportedPlatform)
}

/// Attempts to load a custom Adreno Vulkan ICD at `driver_path` via `libadrenotools` and wrap it
/// into a [`wgpu::Instance`] (`SH2-299`).
///
/// When compiled without `--features android-adrenotools`, returns
/// [`AdrenoToolsError::NotCompiledIn`] so callers fall back cleanly to stock Vulkan.
#[cfg(all(target_os = "android", not(feature = "android-adrenotools")))]
pub fn load_custom_vulkan_instance(
    _driver_path: &Path,
    _app_data_dir: &Path,
    _instance_flags: wgpu::InstanceFlags,
) -> Result<wgpu::Instance, AdrenoToolsError> {
    Err(AdrenoToolsError::NotCompiledIn)
}

/// Attempts to load a custom Adreno Vulkan ICD at `driver_path` via `libadrenotools` (`SH2-299`).
#[cfg(all(target_os = "android", feature = "android-adrenotools"))]
pub fn load_custom_vulkan_instance(
    driver_path: &Path,
    app_data_dir: &Path,
    instance_flags: wgpu::InstanceFlags,
) -> Result<wgpu::Instance, AdrenoToolsError> {
    use std::ffi::{c_char, c_int, c_void, CString};
    use std::fs;
    use std::ptr;

    use ash::vk;

    extern "C" {
        fn android_get_device_api_level() -> c_int;
        fn adrenotools_open_libvulkan(
            dlopen_flags: c_int,
            feature_flags: c_int,
            tmp_lib_dir: *const c_char,
            hook_lib_dir: *const c_char,
            custom_driver_dir: *const c_char,
            custom_driver_name: *const c_char,
            file_redirect_dir: *const c_char,
            user_mapping_handle: *mut c_void,
        ) -> *mut c_void;
    }

    struct DlHandleGuard(*mut c_void);
    // SAFETY: `dlopen` handles are process-global opaque pointers closed once in `DropCallback`
    // after `vkDestroyInstance` completes.
    unsafe impl Send for DlHandleGuard {}
    unsafe impl Sync for DlHandleGuard {}

    let driver_dir = driver_path.parent().ok_or_else(|| {
        AdrenoToolsError::InvalidPath("driver path has no parent dir".to_string())
    })?;
    let driver_name = driver_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| {
            AdrenoToolsError::InvalidPath("driver filename is not valid UTF-8".to_string())
        })?;

    // `libadrenotools` requires a trailing slash on `custom_driver_dir`, `tmp_lib_dir`, and `hook_lib_dir`.
    let driver_dir_str = ensure_trailing_slash(driver_dir)?;

    let tmp_dir = app_data_dir.join("vulkan_drivers").join("tmp");
    let _ = fs::create_dir_all(&tmp_dir);
    let tmp_dir_str = ensure_trailing_slash(&tmp_dir)?;

    let c_hook_dir = match android_native_lib_dir() {
        Some(dir) => Some(
            CString::new(ensure_trailing_slash(dir)?)
                .map_err(|e| AdrenoToolsError::InvalidPath(e.to_string()))?,
        ),
        None => None,
    };
    let hook_dir_ptr = c_hook_dir.as_ref().map_or(ptr::null(), |c| c.as_ptr());

    let c_tmp_dir =
        CString::new(tmp_dir_str).map_err(|e| AdrenoToolsError::InvalidPath(e.to_string()))?;
    let c_driver_dir =
        CString::new(driver_dir_str).map_err(|e| AdrenoToolsError::InvalidPath(e.to_string()))?;
    let c_driver_name =
        CString::new(driver_name).map_err(|e| AdrenoToolsError::InvalidPath(e.to_string()))?;

    // SAFETY: All C strings are valid NUL-terminated UTF-8 paths; optional pointers are NULL.
    let dl_handle = unsafe {
        adrenotools_open_libvulkan(
            libc::RTLD_NOW,
            ADRENOTOOLS_DRIVER_CUSTOM as c_int,
            c_tmp_dir.as_ptr(),
            hook_dir_ptr,
            c_driver_dir.as_ptr(),
            c_driver_name.as_ptr(),
            ptr::null(),
            ptr::null_mut(),
        )
    };
    if dl_handle.is_null() {
        return Err(AdrenoToolsError::OpenLibraryFailed(
            driver_path.display().to_string(),
        ));
    }

    // SAFETY: `dl_handle` is a non-null handle returned by `adrenotools_open_libvulkan`.
    let proc_addr_ptr = unsafe { libc::dlsym(dl_handle, c"vkGetInstanceProcAddr".as_ptr()) };
    if proc_addr_ptr.is_null() {
        unsafe { libc::dlclose(dl_handle) };
        return Err(AdrenoToolsError::MissingProcAddr);
    }

    // SAFETY: `vkGetInstanceProcAddr` matches `ash::vk::PFN_vkGetInstanceProcAddr` ABI.
    let get_instance_proc_addr: vk::PFN_vkGetInstanceProcAddr =
        unsafe { std::mem::transmute(proc_addr_ptr) };
    let entry = unsafe {
        ash::Entry::from_static_fn(ash::StaticFn {
            get_instance_proc_addr,
        })
    };

    let instance_api_version = match unsafe { entry.try_enumerate_instance_version() } {
        Ok(Some(version)) => version,
        Ok(None) => vk::API_VERSION_1_0,
        Err(err) => {
            unsafe { libc::dlclose(dl_handle) };
            return Err(AdrenoToolsError::VulkanInstanceCreation(err.to_string()));
        }
    };

    let extensions = match wgpu_hal::vulkan::Instance::desired_extensions(
        &entry,
        instance_api_version,
        instance_flags,
    ) {
        Ok(exts) => exts,
        Err(err) => {
            unsafe { libc::dlclose(dl_handle) };
            return Err(AdrenoToolsError::VulkanInstanceCreation(err.to_string()));
        }
    };
    let extension_ptrs: Vec<*const c_char> = extensions.iter().map(|e| e.as_ptr()).collect();

    let app_name = c"Silent Hill 2 Open Port";
    let engine_name = c"sh2-renderer";
    let app_info = vk::ApplicationInfo::default()
        .application_name(app_name)
        .engine_name(engine_name)
        .api_version(instance_api_version);
    let create_info = vk::InstanceCreateInfo::default()
        .application_info(&app_info)
        .enabled_extension_names(&extension_ptrs);

    let raw_instance = match unsafe { entry.create_instance(&create_info, None) } {
        Ok(inst) => inst,
        Err(err) => {
            unsafe { libc::dlclose(dl_handle) };
            return Err(AdrenoToolsError::VulkanInstanceCreation(err.to_string()));
        }
    };

    // Clone the `ash::Instance` handle so `DropCallback` destroys the VkInstance BEFORE `dlclose`
    // (wgpu-hal skips `destroy_instance` whenever a custom `DropCallback` is supplied).
    let instance_for_drop = raw_instance.clone();
    let dl_guard = DlHandleGuard(dl_handle);
    let drop_callback: wgpu_hal::DropCallback = Box::new(move || {
        let dl_guard = dl_guard;
        // SAFETY: Called once when the last `wgpu_hal::vulkan::InstanceShared` drops.
        unsafe {
            instance_for_drop.destroy_instance(None);
            libc::dlclose(dl_guard.0);
        }
    });

    // Query runtime Android API level so `wgpu-hal` applies Android SDK-version workarounds accurately.
    let android_sdk_version = u32::try_from(unsafe { android_get_device_api_level() }).unwrap_or(0);

    // SAFETY: `raw_instance` was created from `entry` using `desired_extensions` and
    // `instance_api_version`, and `drop_callback` owns `VkInstance` + `dl_handle` cleanup.
    let hal_instance = unsafe {
        wgpu_hal::vulkan::Instance::from_raw(
            entry,
            raw_instance,
            instance_api_version,
            android_sdk_version,
            None,
            extensions,
            instance_flags,
            wgpu::MemoryBudgetThresholds::default(),
            false,
            wgpu::VulkanSwapchainKind::default(),
            None,
            Some(drop_callback),
        )
    }
    .map_err(|err| AdrenoToolsError::HalWrapFailed(err.to_string()))?;

    // SAFETY: `hal_instance` is a valid freshly constructed `wgpu_hal::vulkan::Instance`.
    Ok(unsafe { wgpu::Instance::from_hal::<wgpu_hal::api::Vulkan>(hal_instance) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ensure_trailing_slash_normalizes_directories() {
        assert_eq!(
            ensure_trailing_slash(Path::new("/data/app/lib/arm64")).unwrap(),
            "/data/app/lib/arm64/"
        );
        assert_eq!(
            ensure_trailing_slash(Path::new("/data/app/lib/arm64/")).unwrap(),
            "/data/app/lib/arm64/"
        );
    }
}

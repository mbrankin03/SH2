//! Static RGBA8 scene and backdrop caches for the 3-column HDR Calibration Wizard (`SH2-97`,
//! `SH2-508`).
//!
//! Separated from rendering logic so all three global caches (`WIZARD_SCENES`,
//! `CUSTOM_WIZARD_SCENES`, and `CACHED_WIZARD_BG`) can be reclaimed cleanly via
//! [`clear_hdr_wizard_caches`] when the wizard or Options menu closes, freeing ~35–130 MiB of
//! 4K RGBA8 buffers.

use std::sync::{Mutex, RwLock};

use sh2_assets::formats::texture::TextureLoader;
use sh2_assets::AssetPathResolver;

/// Decoded RGBA8 reference scene for one column of the HDR calibration triptych.
#[derive(Clone)]
pub struct WizardSceneImage {
    /// Image width in pixels.
    pub width: usize,
    /// Image height in pixels.
    pub height: usize,
    /// Packed RGBA8 pixels (`width * height * 4` bytes).
    pub rgba: Vec<u8>,
    /// True for square PS2 `.tex` stills with 13% baked top/bottom letterbox bars; false for 3D renders.
    pub has_baked_letterbox: bool,
}

/// Cached 3-scene calibration triptych (3D in-engine renders or fallback `.tex` stills).
#[derive(Clone, Default)]
pub struct WizardSceneTriptych {
    /// Left 1/3: Silent Hill Town East daytime fog street.
    pub outdoor_fog: Option<WizardSceneImage>,
    /// Center 1/3: Wood Side Apartments entrance facing the front door.
    pub dim_indoor: Option<WizardSceneImage>,
    /// Right 1/3: Toluca Prison darkness and specular highlights.
    pub dark_night: Option<WizardSceneImage>,
}

/// Cache key for [`CACHED_WIZARD_BG`]: `(width, height, brightness_level, peak_nits, contrast_x100, hdr_output, custom_loaded)`.
pub(super) type WizardBgKey = (usize, usize, u8, u32, u16, bool, bool);

struct CachedWizardBg {
    key: WizardBgKey,
    pixels: Vec<u8>,
}

static WIZARD_SCENES: RwLock<Option<WizardSceneTriptych>> = RwLock::new(None);
static CUSTOM_WIZARD_SCENES: RwLock<Option<WizardSceneTriptych>> = RwLock::new(None);
static CACHED_WIZARD_BG: Mutex<Option<CachedWizardBg>> = Mutex::new(None);

/// Registers real 3D in-engine rendered Silent Hill 2 scenes for the HDR calibration wizard.
pub fn set_custom_wizard_scenes(scenes: WizardSceneTriptych) {
    if let Ok(mut guard) = CUSTOM_WIZARD_SCENES.write() {
        *guard = Some(scenes);
    }
    if let Ok(mut bg) = CACHED_WIZARD_BG.lock() {
        *bg = None;
    }
}

/// Returns `true` if real 3D rendered scenes have already been registered.
#[must_use]
pub fn has_custom_wizard_scenes() -> bool {
    CUSTOM_WIZARD_SCENES
        .read()
        .map(|g| g.is_some())
        .unwrap_or(false)
}

/// Reclaims all cached HDR Calibration Wizard image buffers (`WIZARD_SCENES`,
/// `CUSTOM_WIZARD_SCENES`, and `CACHED_WIZARD_BG`), freeing ~35–130 MiB of RGBA8 pixel data at
/// 4K when the wizard or Options menu closes (`SH2-508`).
///
/// Subsequent wizard renders lazily reload fallback `.tex` stills or re-render 3D scenes on demand.
pub fn clear_hdr_wizard_caches() {
    if let Ok(mut guard) = WIZARD_SCENES.write() {
        *guard = None;
    }
    if let Ok(mut guard) = CUSTOM_WIZARD_SCENES.write() {
        *guard = None;
    }
    if let Ok(mut guard) = CACHED_WIZARD_BG.lock() {
        *guard = None;
    }
}

/// Copies the cached composited backdrop into `dst_pixels` when `key` and buffer length match.
pub(super) fn try_copy_cached_bg(key: WizardBgKey, dst_pixels: &mut [u8]) -> bool {
    if let Ok(guard) = CACHED_WIZARD_BG.lock() {
        if let Some(ref bg) = *guard {
            if bg.key == key && bg.pixels.len() == dst_pixels.len() {
                dst_pixels.copy_from_slice(&bg.pixels);
                return true;
            }
        }
    }
    false
}

/// Stores a newly composited wizard backdrop in [`CACHED_WIZARD_BG`].
pub(super) fn store_cached_bg(key: WizardBgKey, pixels: Vec<u8>) {
    if let Ok(mut guard) = CACHED_WIZARD_BG.lock() {
        *guard = Some(CachedWizardBg { key, pixels });
    }
}

fn load_retail_scene(loader: &TextureLoader, candidates: &[&str]) -> Option<WizardSceneImage> {
    for rel in candidates {
        if let Ok(tex) = loader.load_texture(rel) {
            if tex.width > 0 && tex.height > 0 && tex.rgba.len() == tex.width * tex.height * 4 {
                return Some(WizardSceneImage {
                    width: tex.width,
                    height: tex.height,
                    rgba: tex.rgba,
                    has_baked_letterbox: true,
                });
            }
        }
    }
    None
}

fn load_fallback_wizard_scenes() -> WizardSceneTriptych {
    let resolver = AssetPathResolver::resolve();
    let loader = TextureLoader::new(&resolver.data_dir, resolver.sh2e_dir.as_deref());
    WizardSceneTriptych {
        outdoor_fog: load_retail_scene(
            &loader,
            &[
                "pic/out/p_swamp.tex",
                "pic/out/p_incar.tex",
                "pic/out/p_statue_box.tex",
            ],
        ),
        dim_indoor: load_retail_scene(
            &loader,
            &[
                "pic/apt/clock_close.tex",
                "pic/etc/savebg1.tex",
                "pic/htl/p_video.tex",
            ],
        ),
        dark_night: load_retail_scene(
            &loader,
            &[
                "pic/dls/p_sankaku.tex",
                "pic/apt/p_safe_close.tex",
                "pic/etc/savebg1.tex",
            ],
        ),
    }
}

fn ensure_fallback_wizard_scenes() {
    let already_loaded = WIZARD_SCENES.read().map(|g| g.is_some()).unwrap_or(false);
    if already_loaded {
        return;
    }
    let loaded = load_fallback_wizard_scenes();
    if let Ok(mut guard) = WIZARD_SCENES.write() {
        if guard.is_none() {
            *guard = Some(loaded);
        }
    }
}

/// Runs `f` with the active [`WizardSceneTriptych`], preferring [`CUSTOM_WIZARD_SCENES`] and
/// lazily populating [`WIZARD_SCENES`] from retail `.tex` stills otherwise.
pub(super) fn with_active_wizard_scenes<R>(f: impl FnOnce(&WizardSceneTriptych) -> R) -> R {
    if let Ok(custom_guard) = CUSTOM_WIZARD_SCENES.read() {
        if let Some(ref scenes) = *custom_guard {
            return f(scenes);
        }
    }
    ensure_fallback_wizard_scenes();
    if let Ok(fallback_guard) = WIZARD_SCENES.read() {
        if let Some(ref scenes) = *fallback_guard {
            return f(scenes);
        }
    }
    let empty = WizardSceneTriptych::default();
    f(&empty)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Serializes unit tests that mutate process-global HDR wizard static caches.
    static TEST_SERIALIZE: Mutex<()> = Mutex::new(());

    fn sample_scene(fill: u8) -> WizardSceneImage {
        WizardSceneImage {
            width: 2,
            height: 2,
            rgba: vec![fill; 16],
            has_baked_letterbox: false,
        }
    }

    #[test]
    fn clear_hdr_wizard_caches_empties_all_static_caches_and_allows_repopulation() {
        let _serial = TEST_SERIALIZE.lock().unwrap();
        // Populate all three static caches.
        if let Ok(mut guard) = WIZARD_SCENES.write() {
            *guard = Some(WizardSceneTriptych {
                outdoor_fog: Some(sample_scene(0x11)),
                dim_indoor: None,
                dark_night: None,
            });
        }
        set_custom_wizard_scenes(WizardSceneTriptych {
            outdoor_fog: Some(sample_scene(0x22)),
            dim_indoor: Some(sample_scene(0x33)),
            dark_night: Some(sample_scene(0x44)),
        });
        let bg_key: WizardBgKey = (4, 4, 3, 1000, 100, true, true);
        store_cached_bg(bg_key, vec![0x55; 64]);

        assert!(WIZARD_SCENES.read().unwrap().is_some());
        assert!(has_custom_wizard_scenes());
        assert!(CACHED_WIZARD_BG.lock().unwrap().is_some());

        // Clear and verify every static cache is empty.
        clear_hdr_wizard_caches();
        assert!(WIZARD_SCENES.read().unwrap().is_none());
        assert!(!has_custom_wizard_scenes());
        assert!(CUSTOM_WIZARD_SCENES.read().unwrap().is_none());
        assert!(CACHED_WIZARD_BG.lock().unwrap().is_none());

        // Verify repopulation works cleanly afterward (custom scenes + cached bg + fallback).
        set_custom_wizard_scenes(WizardSceneTriptych {
            outdoor_fog: Some(sample_scene(0x77)),
            dim_indoor: None,
            dark_night: None,
        });
        assert!(has_custom_wizard_scenes());
        store_cached_bg(bg_key, vec![0x88; 64]);
        let mut dst = vec![0u8; 64];
        assert!(try_copy_cached_bg(bg_key, &mut dst));
        assert_eq!(dst, vec![0x88; 64]);

        // Clearing again and calling `with_active_wizard_scenes` lazily repopulates `WIZARD_SCENES`.
        clear_hdr_wizard_caches();
        assert!(WIZARD_SCENES.read().unwrap().is_none());
        with_active_wizard_scenes(|_scenes| {});
        assert!(WIZARD_SCENES.read().unwrap().is_some());

        // Leave static caches clean after test.
        clear_hdr_wizard_caches();
    }

    #[test]
    fn closing_hdr_wizard_subscreen_reclaims_static_caches() {
        let _serial = TEST_SERIALIZE.lock().unwrap();
        use crate::options::{OptionsMenu, OptionsSubScreen};
        use sh2_core::config::AppConfig;

        let mut menu = OptionsMenu::new(AppConfig::default());
        menu.sub_screen = OptionsSubScreen::HdrCalibrationWizard;
        set_custom_wizard_scenes(WizardSceneTriptych {
            outdoor_fog: Some(sample_scene(0xaa)),
            dim_indoor: None,
            dark_night: None,
        });
        assert!(has_custom_wizard_scenes());

        // Cancel / close_sub_screen() reclaims caches.
        assert!(menu.close_sub_screen());
        assert_eq!(menu.sub_screen, OptionsSubScreen::None);
        assert!(!has_custom_wizard_scenes());

        // Confirm on a non-reset row also closes the wizard and reclaims caches.
        menu.sub_screen = OptionsSubScreen::HdrCalibrationWizard;
        menu.hdr_wizard_row = 0;
        set_custom_wizard_scenes(WizardSceneTriptych {
            outdoor_fog: Some(sample_scene(0xbb)),
            dim_indoor: None,
            dark_night: None,
        });
        assert!(has_custom_wizard_scenes());
        assert!(menu.handle_subscreen_confirm().is_some());
        assert_eq!(menu.sub_screen, OptionsSubScreen::None);
        assert!(!has_custom_wizard_scenes());
    }
}

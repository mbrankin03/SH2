//! Unit tests for `AppState` helpers (`SH2-236`, `SH2-311`).

use super::hud_and_cursor::should_evaluate_hdr_swapchain;
use super::AppState;

#[test]
fn test_sh2_236_should_show_os_cursor_only_for_dev_overlays() {
    assert!(!AppState::should_show_os_cursor(true, false, false));
    assert!(AppState::should_show_os_cursor(false, false, false));
    assert!(AppState::should_show_os_cursor(true, true, false));
    assert!(AppState::should_show_os_cursor(true, false, true));
    assert!(AppState::should_show_os_cursor(true, true, true));
}

#[test]
fn test_sh2_311_hdr_swapchain_cache_evaluates_once_and_resets_on_toggle_or_recreate() {
    let mut cache: Option<bool> = None;

    assert!(should_evaluate_hdr_swapchain(&mut cache, true, false, true));
    assert_eq!(cache, Some(true));

    assert!(!should_evaluate_hdr_swapchain(
        &mut cache, true, false, true
    ));
    assert!(!should_evaluate_hdr_swapchain(
        &mut cache, true, false, true
    ));

    assert!(!should_evaluate_hdr_swapchain(
        &mut cache, false, false, true
    ));
    assert_eq!(cache, Some(false));

    assert!(should_evaluate_hdr_swapchain(&mut cache, true, false, true));
    assert_eq!(cache, Some(true));
    assert!(!should_evaluate_hdr_swapchain(
        &mut cache, true, false, true
    ));

    cache = None;
    assert!(should_evaluate_hdr_swapchain(&mut cache, true, false, true));
    assert_eq!(cache, Some(true));
}

#[test]
fn test_sh2_311_hdr_swapchain_cache_skips_when_surface_missing() {
    let mut cache: Option<bool> = None;

    assert!(!should_evaluate_hdr_swapchain(
        &mut cache, true, false, false
    ));
    assert_eq!(cache, None);

    assert!(should_evaluate_hdr_swapchain(&mut cache, true, false, true));
    assert_eq!(cache, Some(true));
}

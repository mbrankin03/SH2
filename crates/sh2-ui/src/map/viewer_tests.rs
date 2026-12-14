use super::*;

#[test]
fn test_paper_map_zoom_pan_and_transcription_timing() {
    let mut flags = EventFlags::new();
    flags.set(24, true);
    let mut viewer = PaperMapViewer::new();
    viewer.open(1, false);
    assert_eq!(viewer.zoom_step, MapZoomStep::FullSheet);
    assert!((viewer.zoom_factor() - 1.0).abs() < 1e-6);
    assert!((viewer.marker_scale() - 0.5).abs() < 1e-6);

    // Zoom in at exact 1.0 / s: 30 frames = 0.5 s -> disp_rate = 0.5, zoom = 2/(2-0.5) = 4/3
    viewer.handle_nav(MenuNavAction::Confirm, &flags);
    assert_eq!(viewer.zoom_step, MapZoomStep::ZoomingIn);
    for _ in 0..30 {
        viewer.tick(1.0 / 60.0);
    }
    assert!((viewer.zoom_t - 0.5).abs() < 1e-4);
    assert!((viewer.zoom_factor() - (4.0 / 3.0)).abs() < 1e-4);
    assert!((viewer.marker_scale() - (2.0 / 3.0)).abs() < 1e-4);

    // Another 30 frames -> disp_rate = 1.0, ZoomedPan, zoom = 2.0, marker_scale = 1.0
    for _ in 0..30 {
        viewer.tick(1.0 / 60.0);
    }
    assert_eq!(viewer.zoom_step, MapZoomStep::ZoomedPan);
    assert!((viewer.zoom_factor() - 2.0).abs() < 1e-6);
    assert!((viewer.marker_scale() - 1.0).abs() < 1e-6);

    // Continuous pan at 307.2 / 384.0 px/s (5 steps of 0.1 s = 0.5 s)
    for _ in 0..5 {
        viewer.pan_continuous(1.0, -1.0, 0.1);
    }
    assert!((viewer.center_x - 153.6).abs() < 1e-3);
    assert!((viewer.center_y - (-192.0)).abs() < 1e-3);

    // Zoom out preserves (center_x, center_y)
    viewer.handle_nav(MenuNavAction::Confirm, &flags);
    assert_eq!(viewer.zoom_step, MapZoomStep::ZoomingOut);
    for _ in 0..60 {
        viewer.tick(1.0 / 60.0);
    }
    assert_eq!(viewer.zoom_step, MapZoomStep::FullSheet);
    assert!((viewer.center_x - 153.6).abs() < 1e-3);
    assert!((viewer.center_y - (-192.0)).abs() < 1e-3);

    // Transcription timing (60 Hz ticks + 1.0/s zoom)
    viewer.start_transcription(0x05ce);
    assert_eq!(viewer.transcription_phase, MapTranscriptionPhase::WaitInit);
    for _ in 0..220 {
        viewer.tick(1.0 / 60.0);
    }
    assert_eq!(viewer.transcription_phase, MapTranscriptionPhase::Idle);
    assert_eq!(viewer.transcription_alpha, TRANSCRIBE_FADE_TARGET_ALPHA);
}

#[test]
fn test_handle_nav_recenters_when_returning_to_selected_map_id() {
    let mut flags = EventFlags::new();
    // Own Wood Side Apartments map (flag 25): 4 (1F) <-> 5 (2F) via Up/Down
    flags.set(25, true);
    let mut viewer = PaperMapViewer::new();
    viewer.open_at_player(4, 4, Some((42.5, -31.25)), false, false);
    assert!((viewer.center_x - 85.0).abs() < 1e-5);
    assert!((viewer.center_y - (-62.5)).abs() < 1e-5);

    // Switch away to 2F (map 5): center resets to (0.0, 0.0)
    let (_, action) = viewer.handle_nav(MenuNavAction::Up, &flags);
    assert_eq!(action, PaperMapAction::MapSheetChanged(5));
    assert_eq!(viewer.current_map_id, 5);
    assert_eq!((viewer.center_x, viewer.center_y), (0.0, 0.0));

    // Switch back onto selected_map_id (map 4): re-centers on (px * 2.0, py * 2.0)
    let (_, action) = viewer.handle_nav(MenuNavAction::Down, &flags);
    assert_eq!(action, PaperMapAction::MapSheetChanged(4));
    assert_eq!(viewer.current_map_id, 4);
    assert!((viewer.center_x - 85.0).abs() < 1e-5);
    assert!((viewer.center_y - (-62.5)).abs() < 1e-5);
}

use super::*;

#[test]
fn test_move_near_matches_slus_001d34e0() {
    // Increasing: cur=0, tgt=1000, div=2.0, speed=0.2, dt=1/30 -> 0 + 500 + 0.2 = 500.2
    let v = move_near(2.0, 0.2, 0.0, 1000.0, 1.0 / 30.0);
    assert!((v - 500.2).abs() < 1e-3, "got {v}");
    // Decreasing: cur=1000, tgt=0 -> 1000 - 500 - 0.2 = 499.8
    let v2 = move_near(2.0, 0.2, 1000.0, 0.0, 1.0 / 30.0);
    assert!((v2 - 499.8).abs() < 1e-3, "got {v2}");
    // Clamp on overshoot
    assert_eq!(move_near(2.0, 0.2, 999.9, 1000.0, 1.0 / 30.0), 1000.0);
}

#[test]
fn test_sprite_and_look_command_color_vectors() {
    // `sprite` (`0x001d8890`, `scolor = 60` @ `0x003400d0`):
    // Inactive layer 0: R=0, G=60, B=180; layer 5: R=0, G=10, B=30
    assert_eq!(sprite_layer_rgb(0, false, 0.5), [0, 60, 180]);
    assert_eq!(sprite_layer_rgb(5, false, 0.5), [0, 10, 30]);
    // Active layer 0 at peak (tab_pulse = 1.0): R=240, G=240, B=240
    assert_eq!(sprite_layer_rgb(0, true, 1.0), [240, 240, 240]);
    // Active layer 0 at trough (tab_pulse = 0.0 or 2.0): matches inactive [0, 60, 180]
    assert_eq!(sprite_layer_rgb(0, true, 0.0), [0, 60, 180]);
    assert_eq!(sprite_layer_rgb(0, true, 2.0), [0, 60, 180]);

    // `look_command` (`0x001d8f50`, max glow = 40):
    // Layer 0: R=0, G=(40/2)*6 = 120, B=(40/4)*6 = 60
    assert_eq!(look_command_layer_rgb(0, 40.0), [0, 120, 60]);
    // Layer 5: R=0, G=20, B=10
    assert_eq!(look_command_layer_rgb(5, 40.0), [0, 20, 10]);
    // Glow 0 -> [0, 0, 0]
    assert_eq!(look_command_layer_rgb(0, 0.0), [0, 0, 0]);
}

#[test]
fn test_item_allay_brightness_triangle_wave() {
    assert_eq!(item_allay_brightness(50.0), 50);
    assert_eq!(item_allay_brightness(199.0), 199);
    assert_eq!(item_allay_brightness(200.0), 200);
    assert_eq!(item_allay_brightness(250.0), 150);
    assert_eq!(item_allay_brightness(350.0), 50);
}

#[test]
fn test_stock_line_widths() {
    assert_eq!(stock_line_width_for_count(0), 31.0);
    assert_eq!(stock_line_width_for_count(9), 31.0);
    assert_eq!(stock_line_width_for_count(10), 45.0);
    assert_eq!(stock_line_width_for_count(99), 45.0);
    assert_eq!(stock_line_width_for_count(100), 59.0);
}

#[test]
fn test_widget_pixel_outputs() {
    let mut rast = TextRasterizer::new(512, 448);
    let c = Ps2Canvas::from_viewport(512, 448);

    // `look_volume` with level 7 -> bar 0 active (0,176,0), bar 15 inactive (0,48,0)
    draw_look_volume(&mut rast, c, 7);
    let px_active = &rast.pixels[(114 * 512 + 362) * 4..][..4];
    let px_inactive = &rast.pixels[(114 * 512 + (361 + 15 * 7 + 1)) * 4..][..4];
    assert_eq!(px_active, &[0, 0xb0, 0, 255]);
    assert_eq!(px_inactive, &[0, 0x30, 0, 255]);

    // `look_combine` slot 0 at (356..396, 269..319) with fade = 1.0 (`alpha = 160` blended over transparent)
    rast.clear();
    draw_look_combine(&mut rast, c, [Some(1), None, None], 1.0, None);
    let px_fill = &rast.pixels[(290 * 512 + 370) * 4..][..4];
    assert_eq!(px_fill[3], 160);
    assert!(px_fill[1] > px_fill[0] && px_fill[1] > px_fill[2]); // Green-dominant `0x103010`
}

use super::*;

#[test]
fn test_health_ecg_status_bands_and_pulse() {
    assert_eq!(HealthStatus::from_hp(100.0, 100.0), HealthStatus::Fine);
    assert_eq!(HealthStatus::from_hp(80.0, 100.0), HealthStatus::Fine);
    assert_eq!(HealthStatus::from_hp(60.0, 100.0), HealthStatus::Caution);
    assert_eq!(HealthStatus::from_hp(25.0, 100.0), HealthStatus::Caution);
    assert_eq!(HealthStatus::from_hp(20.0, 100.0), HealthStatus::Danger);

    let mut ecg = HealthEcgState::new();
    ecg.tick(0.05, 100.0, 100.0);
    assert!((ecg.pulse_brightness - 1.0).abs() < 1e-5);
    assert!(ecg.sweep_x > ECG_SWEEP_START_X);

    ecg.pulse_timer = 0.0;
    ecg.tick(0.1, 20.0, 100.0);
    assert!((ecg.pulse_brightness - 0.7).abs() < 1e-4);

    let c = ecg.status_color_rgba(15.0, 100.0);
    assert!(c[0] > c[1]);
    assert!(c[3] < 200); // Translucent so live 3D game snapshot shows through

    // `look_hp` (`0x001d9afc`): neutral R==G==B above 50% HP
    let neutral = ecg.status_color_rgba(75.0, 100.0);
    assert_eq!(neutral[0], neutral[1]);
    assert_eq!(neutral[1], neutral[2]);
    assert_eq!(neutral[3], ECG_GS_ALPHA);

    // `look_hp` (`0x001d9c10`): `10 - 10*(hp/max)` glitch scanline iterations
    assert_eq!(HealthEcgState::glitch_scanline_iterations(100.0, 100.0), 0);
    assert_eq!(HealthEcgState::glitch_scanline_iterations(90.0, 100.0), 1);
    assert_eq!(HealthEcgState::glitch_scanline_iterations(50.0, 100.0), 5);
    assert_eq!(HealthEcgState::glitch_scanline_iterations(0.0, 100.0), 10);

    // At 100% HP, retail `sh2pc.exe` (`0x1680FF80`) draws the subtle green fine-health tint inside
    // the `140x105` Status snapshot rect (`x=26..166, y=49..154`) and leaves everything outside transparent.
    let mut rast = TextRasterizer::new(512, 448);
    ecg.pulse_brightness = 1.0;
    ecg.draw_snapshot_tint(100.0, 100.0, &mut rast);
    let inside = &rast.pixels[(100 * 512 + 80) * 4..][..4];
    assert!(inside[3] > 0 && inside[3] < 255);
    assert!(inside[1] > inside[0] && inside[0] == inside[2]);
    let outside = &rast.pixels[(10 * 512 + 10) * 4..][..4];
    assert_eq!(outside, &[0, 0, 0, 0]);

    // At 79% HP (`0.7 <= ratio < 1.0`), retail `sh2pc.exe` (`0x0046f191`: `0x00FF0000`, A=0)
    // draws ONLY the neutral base dim (`R=G=B=0, A=95`), with zero solid grey glitch bars.
    rast.clear();
    ecg.draw_snapshot_tint(79.0, 100.0, &mut rast);
    let px_79 = &rast.pixels[(100 * 512 + 80) * 4..][..4];
    assert_eq!(px_79, &[0, 0, 0, 95]);

    // At 60% HP (`ratio < 0.7`), retail `sh2pc.exe` (`0x0046f150`) blends `0x00B00000` crimson
    // and `glitch_strips` emits textured 2px strip coordinates within `[0..140) x [0..105)`.
    let mut drew_glitch = false;
    for frame in 0..32u32 {
        ecg.static_frame = frame;
        if !ecg.glitch_strips(60.0, 100.0).is_empty() {
            drew_glitch = true;
            break;
        }
    }
    assert!(drew_glitch, "expected 2px glitch strips at 60% HP");
}

#[test]
fn test_sh2_166_look_hp_glitch_scanlines_respect_16px_overscan_offset() {
    // Retail PC `sh2pc.exe` `look_hp` (`sh2pc_00460000.c:7524-7810`, `7693-7740`):
    // on a `512x480` canvas, Status snapshot occupies `x in [26..166)` and
    // `y in [49 + 16 .. 49 + 16 + 105) = [65..170)`, and 2px glitch strips have
    // `x_off + width <= 140` and `y_off in [0..105)`.
    let mut ecg = HealthEcgState::new();
    ecg.pulse_brightness = 1.0;
    let mut rast = TextRasterizer::new(512, 480);
    let mut saw_crimson = false;
    let mut saw_strip = false;
    for frame in 0..64u32 {
        rast.clear();
        ecg.static_frame = frame;
        ecg.draw_snapshot_tint(60.0, 100.0, &mut rast);
        for y in 0..480usize {
            for x in 0..512usize {
                let px = &rast.pixels[(y * 512 + x) * 4..][..4];
                if px[3] > 0 {
                    assert!(
                        (26..166).contains(&x) && (65..170).contains(&y),
                        "pixel ({x}, {y}) leaked outside Status snapshot rect [26..166) x [65..170)"
                    );
                    if px[0] > 0 {
                        saw_crimson = true;
                    }
                }
            }
        }
        for s in ecg.glitch_strips(60.0, 100.0) {
            saw_strip = true;
            assert!(s.x_off_512 >= 0.0 && s.x_off_512 + s.width_512 <= STATUS_SNAPSHOT_W_512);
            assert!(s.y_off_448 >= 0.0 && s.y_off_448 < STATUS_SNAPSHOT_H_448);
            assert_eq!(s.height_448, 2.0);
        }
    }
    assert!(
        saw_crimson,
        "expected crimson 0x00B00000 overlay tint at 60% HP"
    );
    assert!(saw_strip, "expected textured glitch strips at 60% HP");
}

#[test]
fn test_sh2_236_look_hp_97_hp_untinted_and_100_hp_green_wash_parity() {
    // Retail `sh2pc.exe` `look_hp` (`0x0046f0e0`, `sh2pc_00460000.c:7595-7598`):
    // only exact `100%` (`hp == max_hp`) applies `0x1680FF80` green wash; `70% <= hp < 100%`
    // (e.g. `97/100` HP) uses `0x00FF0000` (`A = 0`, untinted).
    let mut ecg = HealthEcgState::new();
    ecg.pulse_brightness = 1.0;

    let mut rast_97 = TextRasterizer::new(512, 480);
    ecg.draw_snapshot_tint(97.0, 100.0, &mut rast_97);
    let px_97 = &rast_97.pixels[(100 * 512 + 80) * 4..][..4];
    assert_eq!(px_97[0], 0, "97/100 HP must have no R tint");
    assert_eq!(px_97[1], 0, "97/100 HP must have no G tint");
    assert_eq!(px_97[2], 0, "97/100 HP must have no B tint");

    let mut rast_100 = TextRasterizer::new(512, 480);
    ecg.draw_snapshot_tint(100.0, 100.0, &mut rast_100);
    let px_100 = &rast_100.pixels[(100 * 512 + 80) * 4..][..4];
    assert!(
        px_100[1] > px_100[0] && px_100[1] > px_100[2],
        "100/100 HP must apply green wash 0x1680FF80, got {:?}",
        px_100
    );
}

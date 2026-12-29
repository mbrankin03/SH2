//! Deterministic unit tests for [`SpatialDryWetCore`] dry/wet parity and zero-DSP occlusion bypass (`SH2-477`).

use super::*;
use crate::hrtf::angles_from_azimuth_elevation;
use crate::occlusion::{evaluate_occlusion_dsp, OcclusionDspParams};
use std::sync::atomic::AtomicBool;

fn center_pan_gains() -> (f32, f32) {
    let pan_angle = 0.5 * std::f32::consts::FRAC_PI_2;
    pan_angle.sin_cos()
}

fn high_freq_sine_frames(sample_rate: u32, len: usize) -> Arc<[Frame]> {
    // Clamp below Nyquist at 32 kHz (`13.76 kHz`) while testing 18 kHz at 44.1 / 48 / 96 kHz.
    let freq = 18_000.0_f32.min(0.43 * sample_rate as f32);
    Arc::from(
        (0..len)
            .map(|i| {
                // Non-zero initial phase avoids `-0.0` sign-bit normalization in `SampleStreamReader`.
                let s = (2.0 * std::f32::consts::PI * freq * (i as f32) / (sample_rate as f32)
                    + 0.3)
                    .sin()
                    * 0.8;
                Frame::new(s, -s * 0.75)
            })
            .collect::<Vec<_>>(),
    )
}

fn broadband_noise_frames(len: usize) -> Arc<[Frame]> {
    let mut state: u32 = 0x6D2B_79F5;
    let mut next_sample = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        ((state as f32) / (u32::MAX as f32) * 2.0 - 1.0) * 0.75
    };
    Arc::from(
        (0..len)
            .map(|_| Frame::new(next_sample(), next_sample()))
            .collect::<Vec<_>>(),
    )
}

fn max_frame_step(a: Frame, b: Frame) -> f32 {
    (a.left - b.left).abs().max((a.right - b.right).abs())
}

fn step_voice(
    core: &mut SpatialDryWetCore,
    dt: f64,
    control: &SpatialVoiceControl,
    use_pair: bool,
) -> Frame {
    if use_pair {
        core.process_pair(dt, control).0
    } else {
        core.process_dry_only(dt, control)
    }
}

#[test]
fn process_dry_only_matches_process_pair_dry_channel_exactly() {
    let frames: Arc<[Frame]> = Arc::from(
        (0..256)
            .map(|i| {
                let s = ((i as f32) * 0.17).sin() * 0.6;
                Frame::new(s, s * 0.8)
            })
            .collect::<Vec<_>>(),
    );
    let init = SpatialVoiceInitParams {
        base_distance_gain: 0.75,
        stereo_pan: 0.4,
        angles: angles_from_azimuth_elevation(0.6, 0.1),
        occlusion: OcclusionDspParams::unoccluded(),
    };

    for hrtf_enabled in [false, true] {
        let hrtf_flag = Arc::new(AtomicBool::new(hrtf_enabled));
        let control = SpatialVoiceControl::new(&init, hrtf_flag);
        let mut dry_only = SpatialDryWetCore::new(Arc::clone(&frames), 48_000, None, &init);
        let mut dry_wet = SpatialDryWetCore::new(Arc::clone(&frames), 48_000, None, &init);

        let dt = 1.0 / 48_000.0;
        for _ in 0..256 {
            let d_fast = dry_only.process_dry_only(dt, &control);
            let (d_pair, _wet) = dry_wet.process_pair(dt, &control);
            assert_eq!(d_fast.left.to_bits(), d_pair.left.to_bits());
            assert_eq!(d_fast.right.to_bits(), d_pair.right.to_bits());
        }
    }
}

#[test]
fn occlusion_disabled_is_bit_exact_zero_dsp_bypass() {
    let init = SpatialVoiceInitParams {
        base_distance_gain: 1.0,
        stereo_pan: 0.0,
        angles: angles_from_azimuth_elevation(0.0, 0.0),
        occlusion: OcclusionDspParams::unoccluded(),
    };
    let (sin_p, cos_p) = center_pan_gains();

    for sample_rate in [32_000u32, 44_100, 48_000, 96_000] {
        let frames = high_freq_sine_frames(sample_rate, 256);
        let control = SpatialVoiceControl::new_with_flags(
            &init,
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
            false,
        );
        let mut dry_only = SpatialDryWetCore::new_with_occlusion_enabled(
            Arc::clone(&frames),
            sample_rate,
            None,
            &init,
            false,
        );
        let mut dry_wet = SpatialDryWetCore::new_with_occlusion_enabled(
            Arc::clone(&frames),
            sample_rate,
            None,
            &init,
            false,
        );

        assert!(dry_only.occlusion_filter.is_at_unity_bypass());
        assert!(dry_wet.occlusion_filter.is_at_unity_bypass());

        let dt = 1.0 / (sample_rate as f64);
        for raw in frames.iter() {
            let expected = Frame::new(raw.left * cos_p, raw.right * sin_p);
            let d_fast = dry_only.process_dry_only(dt, &control);
            let (d_pair, _wet) = dry_wet.process_pair(dt, &control);
            assert_eq!(d_fast.left.to_bits(), expected.left.to_bits());
            assert_eq!(d_fast.right.to_bits(), expected.right.to_bits());
            assert_eq!(d_pair.left.to_bits(), expected.left.to_bits());
            assert_eq!(d_pair.right.to_bits(), expected.right.to_bits());
        }
    }
}

fn verify_toggle_roundtrip(
    sample_rate: u32,
    frames: Arc<[Frame]>,
    label: &str,
    use_pair: bool,
    sync_on_toggle: bool,
) {
    let dt = 1.0 / (sample_rate as f64);
    let (sin_p, cos_p) = center_pan_gains();
    let occ_wall = evaluate_occlusion_dsp(&sh2_core::AcousticOcclusionHit {
        wall_hit_count: 1,
        slab_hit_count: 0,
        closest_t: 0.5,
        primary_material: 0,
        barrier_density: 1.0,
    });
    let init = SpatialVoiceInitParams {
        base_distance_gain: 1.0,
        stereo_pan: 0.0,
        angles: angles_from_azimuth_elevation(0.0, 0.0),
        occlusion: occ_wall,
    };
    let occ_flag = Arc::new(AtomicBool::new(true));
    let control = SpatialVoiceControl::new_with_flags(
        &init,
        Arc::new(AtomicBool::new(false)),
        Arc::clone(&occ_flag),
        false,
    );
    let shadow_ctrl = SpatialVoiceControl::new_with_flags(
        &init,
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(true)),
        false,
    );
    let mut core = SpatialDryWetCore::new_with_occlusion_enabled(
        Arc::clone(&frames),
        sample_rate,
        None,
        &init,
        true,
    );
    let mut shadow = SpatialDryWetCore::new_with_occlusion_enabled(
        Arc::clone(&frames),
        sample_rate,
        None,
        &init,
        true,
    );
    let panned = |f: Frame| Frame::new(f.left * cos_p, f.right * sin_p);
    let ramp_samples = (0.12 * sample_rate as f32) as usize;
    let warmup = 512usize;

    let mut prev = step_voice(&mut core, dt, &control, use_pair);
    let mut shadow_prev = step_voice(&mut shadow, dt, &shadow_ctrl, use_pair);
    for _ in 1..warmup {
        prev = step_voice(&mut core, dt, &control, use_pair);
        shadow_prev = step_voice(&mut shadow, dt, &shadow_ctrl, use_pair);
    }
    assert!(!core.occlusion_filter.is_at_unity_bypass());

    // 1. `ON -> OFF`: crossfade must reach unity bypass with negligible excess step over
    //    `max(nat_step, sweeping_svf_step)` (convexity bounds the raised-cosine blend term to `< 0.002`).
    occ_flag.store(false, Ordering::Relaxed);
    if sync_on_toggle {
        core.sync_from_control(&control, sample_rate as f32);
    }
    // Sweep `shadow`'s cutoff to unity with `bypass_wet == 1.0` so it bounds the SVF branch directly.
    shadow_ctrl.update_spatial_and_occlusion(&SpatialVoiceInitParams {
        occlusion: OcclusionDspParams::unoccluded(),
        ..init
    });
    let mut max_off_excess = 0.0_f32;
    let mut handoff_excess = None;
    let mut bypassed_at = None;
    for i in warmup..(warmup + ramp_samples) {
        let was_bypass = core.occlusion_filter.is_at_unity_bypass();
        let cur = step_voice(&mut core, dt, &control, use_pair);
        let shadow_cur = step_voice(&mut shadow, dt, &shadow_ctrl, use_pair);
        let nat_step = max_frame_step(panned(frames[i]), panned(frames[i - 1]));
        let ref_step = nat_step.max(max_frame_step(shadow_cur, shadow_prev));
        let excess = max_frame_step(cur, prev) - ref_step;
        if !was_bypass && core.occlusion_filter.is_at_unity_bypass() {
            handoff_excess = Some((max_frame_step(cur, prev) - nat_step).abs());
            bypassed_at = Some(i);
            break;
        }
        max_off_excess = max_off_excess.max(excess);
        prev = cur;
        shadow_prev = shadow_cur;
    }
    let bypassed_idx =
        bypassed_at.unwrap_or_else(|| panic!("{label} @{sample_rate}Hz did not reach bypass"));
    assert!(
        handoff_excess.unwrap_or(f32::INFINITY) < 0.005,
        "{label} @{sample_rate}Hz ON->OFF handoff click (excess={handoff_excess:?})"
    );
    assert!(
        max_off_excess < 0.005,
        "{label} @{sample_rate}Hz ON->OFF excess step too large ({max_off_excess:.5})"
    );

    // 2. Verify 64 consecutive samples of bit-exact zero-DSP bypass and zeroed integrators on the same voice.
    let bypass_end = bypassed_idx + 1 + 64;
    let mut prev_off = Frame::ZERO;
    for &raw in &frames[(bypassed_idx + 1)..bypass_end] {
        let out = step_voice(&mut core, dt, &control, use_pair);
        let exp = panned(raw);
        assert_eq!(out.left.to_bits(), exp.left.to_bits());
        assert_eq!(out.right.to_bits(), exp.right.to_bits());
        prev_off = out;
    }
    let ring = core
        .occlusion_filter
        .process_frame(Frame::ZERO, sample_rate as f32);
    assert_eq!(ring.left, 0.0);
    assert_eq!(ring.right, 0.0);

    // 3. `OFF -> ON`: exit zero-DSP bypass with zero cold-start jump on the first active sample.
    occ_flag.store(true, Ordering::Relaxed);
    if sync_on_toggle {
        core.sync_from_control(&control, sample_rate as f32);
    }
    let first_on = step_voice(&mut core, dt, &control, use_pair);
    let first_nat_step = max_frame_step(panned(frames[bypass_end]), panned(frames[bypass_end - 1]));
    let exit_excess = (max_frame_step(first_on, prev_off) - first_nat_step).abs();
    assert!(
        exit_excess < 0.005,
        "{label} @{sample_rate}Hz OFF->ON cold-start click (excess={exit_excess:.5})"
    );
    assert!(!core.occlusion_filter.is_at_unity_bypass());

    let mut prev_on = first_on;
    let mut max_on_excess = 0.0_f32;
    let on_init = SpatialVoiceInitParams {
        occlusion: OcclusionDspParams::unoccluded(),
        ..init
    };
    let mut on_shadow = SpatialDryWetCore::new_with_occlusion_enabled(
        Arc::clone(&frames),
        sample_rate,
        None,
        &on_init,
        true,
    );
    // Drive `on_shadow` from zeroed integrators and unoccluded cutoff down the exact same sweep
    // (with `bypass_wet == 1.0`) starting at `bypass_end` so it bounds the SVF branch sample-by-sample.
    let on_shadow_ctrl = SpatialVoiceControl::new_with_flags(
        &on_init,
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(true)),
        false,
    );
    let mut on_shadow_prev = Frame::ZERO;
    for i in 0..=bypass_end {
        if i == bypass_end {
            on_shadow.occlusion_filter.reset_integrators();
            on_shadow_ctrl.update_spatial_and_occlusion(&init);
        }
        on_shadow_prev = step_voice(&mut on_shadow, dt, &on_shadow_ctrl, use_pair);
    }
    for i in (bypass_end + 1)..(bypass_end + 1 + ramp_samples) {
        let cur = step_voice(&mut core, dt, &control, use_pair);
        let on_shadow_cur = step_voice(&mut on_shadow, dt, &on_shadow_ctrl, use_pair);
        let nat_step = max_frame_step(panned(frames[i]), panned(frames[i - 1]));
        let ref_step = nat_step.max(max_frame_step(on_shadow_cur, on_shadow_prev));
        max_on_excess = max_on_excess.max(max_frame_step(cur, prev_on) - ref_step);
        prev_on = cur;
        on_shadow_prev = on_shadow_cur;
    }
    assert!(
        max_on_excess < 0.005,
        "{label} @{sample_rate}Hz OFF->ON excess step too large ({max_on_excess:.5})"
    );
}

#[test]
fn occlusion_toggle_roundtrip_is_click_free_across_rates_and_signals() {
    for sample_rate in [32_000u32, 44_100, 48_000, 96_000] {
        let len = (0.35 * sample_rate as f32) as usize;
        let sine = high_freq_sine_frames(sample_rate, len);
        let noise = broadband_noise_frames(len);

        // Cover `process_dry_only` (synced), `process_pair` (synced), and mid-block unsynced flips.
        verify_toggle_roundtrip(sample_rate, Arc::clone(&sine), "sine", false, true);
        verify_toggle_roundtrip(sample_rate, Arc::clone(&noise), "noise", true, true);
        verify_toggle_roundtrip(sample_rate, sine, "sine-unsynced", true, false);
        verify_toggle_roundtrip(sample_rate, noise, "noise-unsynced", false, false);
    }
}

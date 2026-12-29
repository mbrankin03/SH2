//! Deterministic unit tests for [`SpatialDryWetCore`] dry/wet parity and zero-DSP occlusion bypass (`SH2-477`).

use super::*;
use crate::hrtf::angles_from_azimuth_elevation;
use crate::occlusion::OcclusionDspParams;
use std::sync::atomic::AtomicBool;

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
    let pan_angle = 0.5 * std::f32::consts::FRAC_PI_2;
    let (sin_p, cos_p) = pan_angle.sin_cos();

    for sample_rate in [32_000u32, 44_100, 48_000] {
        let frames: Arc<[Frame]> = Arc::from(
            (0..256)
                .map(|i| {
                    // Use a non-zero initial phase so `i == 0` is non-zero (avoids `-0.0` sign bit
                    // normalization in `SampleStreamReader`'s linear interpolation formula).
                    let s = (2.0 * std::f32::consts::PI * 18_000.0 * (i as f32)
                        / (sample_rate as f32)
                        + 0.3)
                        .sin()
                        * 0.8;
                    Frame::new(s, -s * 0.75)
                })
                .collect::<Vec<_>>(),
        );
        let hrtf_flag = Arc::new(AtomicBool::new(false));
        let occ_flag = Arc::new(AtomicBool::new(false));
        let control = SpatialVoiceControl::new_with_flags(&init, hrtf_flag, occ_flag, false);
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

#[test]
fn occlusion_toggle_off_ramps_click_free_then_bypasses() {
    let sample_rate = 48_000u32;
    let dt = 1.0 / (sample_rate as f64);
    let frames: Arc<[Frame]> = Arc::from(
        (0..6_400)
            .map(|i| {
                let s = (2.0 * std::f32::consts::PI * 1_000.0 * (i as f32) / (sample_rate as f32))
                    .sin()
                    * 0.7;
                Frame::new(s, s * 0.9)
            })
            .collect::<Vec<_>>(),
    );
    let occ_wall = crate::occlusion::evaluate_occlusion_dsp(&sh2_core::AcousticOcclusionHit {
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
    let hrtf_flag = Arc::new(AtomicBool::new(false));
    let occ_flag = Arc::new(AtomicBool::new(true));
    let control =
        SpatialVoiceControl::new_with_flags(&init, hrtf_flag, Arc::clone(&occ_flag), false);
    let mut core = SpatialDryWetCore::new_with_occlusion_enabled(
        Arc::clone(&frames),
        sample_rate,
        None,
        &init,
        true,
    );

    let mut prev = core.process_dry_only(dt, &control);
    for _ in 1..512 {
        prev = core.process_dry_only(dt, &control);
    }
    assert!(!core.occlusion_filter.is_at_unity_bypass());

    // Toggle occlusion off and verify the 100 ms ramp + bypass handoff stay click-free.
    occ_flag.store(false, Ordering::Relaxed);
    core.sync_from_control(&control, sample_rate as f32);
    let mut max_step = 0.0_f32;
    let mut bypass_at = None;
    for i in 512..5_600 {
        let cur = core.process_dry_only(dt, &control);
        max_step = max_step
            .max((cur.left - prev.left).abs())
            .max((cur.right - prev.right).abs());
        prev = cur;
        if bypass_at.is_none() && core.occlusion_filter.is_at_unity_bypass() {
            bypass_at = Some(i);
        }
    }
    assert!(
        max_step < 0.15,
        "toggle-off ramp and bypass handoff must be click-free (max_step={max_step:.5})"
    );
    assert!(
        bypass_at.is_some(),
        "filter must settle at unity bypass after 100 ms ramp"
    );
    assert!(core.occlusion_filter.is_at_unity_bypass());

    // Confirm next frame is bit-exact bypassed and integrators were zeroed.
    let pan_angle = 0.5 * std::f32::consts::FRAC_PI_2;
    let (sin_p, cos_p) = pan_angle.sin_cos();
    for &raw in &frames[5_600..5_664] {
        let expected = Frame::new(raw.left * cos_p, raw.right * sin_p);
        let out = core.process_dry_only(dt, &control);
        assert_eq!(out.left.to_bits(), expected.left.to_bits());
        assert_eq!(out.right.to_bits(), expected.right.to_bits());
    }
    let ring = core
        .occlusion_filter
        .process_frame(Frame::ZERO, sample_rate as f32);
    assert_eq!(ring.left, 0.0);
    assert_eq!(ring.right, 0.0);
}

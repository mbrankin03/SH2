//! Offline `sddata.bin` SFX decoding, wall occlusion filter, binaural HRTF, spatial attenuation,
//! and radio static modulation checks.

use glam::{Mat4, Vec3};
use sh2_assets::formats::sound::{index_sddata_file, read_sddata_entry_from_path};
use sh2_assets::AssetPathResolver;
use sh2_audio::{
    compute_se_call_pos_spatial, prepare_wav_entry_48k, radio_driver_to_volume_pan, AudioFrame,
    BinauralHrtfProcessor, OcclusionFilterState, OCCLUDED_MIN_CUTOFF_HZ,
    RADIO_STATIC_SDDATA_INDICES, UNOCCLUDED_CUTOFF_HZ,
};

use super::report::AudioAuditEntry;

const SAMPLE_RATE: f32 = 48_000.0;

/// Audits real `sddata.bin` entries, offline occlusion filtering, 360° HRTF rendering, and spatial math.
pub fn audit_sfx_and_dsp_pipelines(resolver: &AssetPathResolver) -> Vec<AudioAuditEntry> {
    vec![
        audit_sddata_radio_and_sfx(resolver),
        audit_occlusion_filter_offline(),
        audit_binaural_hrtf_360_sweep(),
        audit_spatial_and_radio_math(),
    ]
}

fn audit_sddata_radio_and_sfx(resolver: &AssetPathResolver) -> AudioAuditEntry {
    let mut notes = Vec::new();
    let sddata_path = resolver.data_dir.join("sound/sddata.bin");
    let entries = match index_sddata_file(&sddata_path) {
        Ok(e) => e,
        Err(err) => {
            notes.push(format!("index_sddata_file failed: {err}"));
            return AudioAuditEntry::new(
                "sfx_sddata_decode",
                "sddata.bin Radio Static & Core SFX Decode",
                0,
                0.0,
                0.0,
                false,
                false,
                notes,
            );
        }
    };

    // Test all radio static entries plus representative footsteps/weapon indices
    let mut sample_indices: Vec<usize> = RADIO_STATIC_SDDATA_INDICES.to_vec();
    sample_indices.extend([0, 1, 2, 10, 20, 50]);

    let mut total_frames = 0usize;
    let mut peak = 0.0f32;
    let mut sum_sq = 0.0f64;
    let mut finite_ok = true;
    let mut decoded_ok_count = 0usize;

    for idx in sample_indices {
        let Some(meta) = entries.get(idx) else {
            continue;
        };
        match read_sddata_entry_from_path(&sddata_path, meta) {
            Ok(wav) => {
                let prep = prepare_wav_entry_48k(&wav);
                total_frames += prep.frames.len();
                for f in prep.frames.iter() {
                    if !f.left.is_finite() || !f.right.is_finite() {
                        finite_ok = false;
                        continue;
                    }
                    peak = peak.max(f.left.abs()).max(f.right.abs());
                    sum_sq += (f.left as f64).powi(2) + (f.right as f64).powi(2);
                }
                decoded_ok_count += 1;
            }
            Err(err) => notes.push(format!("sddata[{idx}] decode failed: {err}")),
        }
    }

    let rms = if total_frames > 0 {
        (sum_sq / (total_frames as f64 * 2.0)).sqrt() as f32
    } else {
        0.0
    };
    let non_silent = decoded_ok_count > 0 && peak > 1e-4;
    if !non_silent {
        notes.push("no non-silent sddata entries decoded".to_string());
    }

    AudioAuditEntry::new(
        "sfx_sddata_decode",
        "sddata.bin Radio Static & Core SFX Decode",
        total_frames,
        peak,
        rms,
        finite_ok && peak <= 1.05,
        non_silent,
        notes,
    )
}

fn audit_occlusion_filter_offline() -> AudioAuditEntry {
    let mut notes = Vec::new();
    let mut filter = OcclusionFilterState::new(UNOCCLUDED_CUTOFF_HZ, 1.0);
    let mut peak = 0.0f32;
    let mut finite_ok = true;

    // Generate 0.25s of 4 kHz tone unoccluded, then 0.25s occluded behind a thick wall.
    let mut unoccluded_sq = 0.0f64;
    let mut occluded_sq = 0.0f64;
    let half_n = 12_000usize;

    for i in 0..half_n {
        let s = (2.0 * std::f32::consts::PI * 4000.0 * (i as f32) / SAMPLE_RATE).sin() * 0.5;
        let out = filter.process_frame(AudioFrame::new(s, s), SAMPLE_RATE);
        if !out.left.is_finite() || !out.right.is_finite() {
            finite_ok = false;
        }
        peak = peak.max(out.left.abs()).max(out.right.abs());
        unoccluded_sq += (out.left as f64).powi(2);
    }

    filter.set_target(OCCLUDED_MIN_CUTOFF_HZ, 0.25);
    for i in 0..half_n {
        let s =
            (2.0 * std::f32::consts::PI * 4000.0 * ((half_n + i) as f32) / SAMPLE_RATE).sin() * 0.5;
        let out = filter.process_frame(AudioFrame::new(s, s), SAMPLE_RATE);
        if !out.left.is_finite() || !out.right.is_finite() {
            finite_ok = false;
        }
        peak = peak.max(out.left.abs()).max(out.right.abs());
        if i > half_n / 2 {
            occluded_sq += (out.left as f64).powi(2);
        }
    }

    let rms_open = (unoccluded_sq / half_n as f64).sqrt() as f32;
    let rms_occ = (occluded_sq / (half_n / 2) as f64).sqrt() as f32;
    if !rms_occ.is_finite() || !rms_open.is_finite() || rms_occ >= rms_open * 0.5 {
        notes.push(format!(
            "wall occlusion did not attenuate 4 kHz signal (open={rms_open:.4}, occ={rms_occ:.4})"
        ));
    }

    AudioAuditEntry::new(
        "dsp_wall_occlusion",
        "Offline .cld Wall Occlusion Low-Pass Filter",
        half_n * 2,
        peak,
        rms_open,
        finite_ok && peak <= 1.05,
        rms_open > 0.05 && rms_occ < rms_open * 0.5,
        notes,
    )
}

fn audit_binaural_hrtf_360_sweep() -> AudioAuditEntry {
    let mut notes = Vec::new();
    let mut hrtf = BinauralHrtfProcessor::new();
    let mut total_frames = 0usize;
    let mut peak = 0.0f32;
    let mut sum_sq = 0.0f64;
    let mut finite_ok = true;

    for deg in (0..360).step_by(30) {
        let az = (deg as f32).to_radians();
        hrtf.update_angles(az, 0.0, SAMPLE_RATE, false);
        for i in 0..1024 {
            let s = (2.0 * std::f32::consts::PI * 880.0 * (i as f32) / SAMPLE_RATE).sin() * 0.4;
            let out = hrtf.process_frame(AudioFrame::new(s, s));
            if !out.left.is_finite() || !out.right.is_finite() {
                finite_ok = false;
            }
            peak = peak.max(out.left.abs()).max(out.right.abs());
            sum_sq += (out.left as f64).powi(2) + (out.right as f64).powi(2);
            total_frames += 1;
        }
    }

    let rms = (sum_sq / (total_frames as f64 * 2.0)).sqrt() as f32;
    if !finite_ok || peak > 1.25 {
        notes.push(format!(
            "HRTF 360° sweep unstable (finite={finite_ok}, peak={peak:.3})"
        ));
    }

    AudioAuditEntry::new(
        "dsp_binaural_hrtf_360",
        "Binaural HRTF 360° Azimuth Offline Render",
        total_frames,
        peak,
        rms,
        finite_ok && peak <= 1.25,
        rms > 0.02,
        notes,
    )
}

fn audit_spatial_and_radio_math() -> AudioAuditEntry {
    let mut notes = Vec::new();
    let near = compute_se_call_pos_spatial(
        Vec3::ZERO,
        Vec3::ZERO,
        Mat4::IDENTITY,
        Vec3::new(0.0, 0.0, 1000.0),
        1.0,
    );
    let far = compute_se_call_pos_spatial(
        Vec3::ZERO,
        Vec3::ZERO,
        Mat4::IDENTITY,
        Vec3::new(0.0, 0.0, 12000.0),
        1.0,
    );
    if !(near.effective_gain.is_finite()
        && far.effective_gain.is_finite()
        && near.effective_gain >= far.effective_gain)
    {
        notes.push(format!(
            "spatial attenuation non-monotonic (near={}, far={})",
            near.effective_gain, far.effective_gain
        ));
    }

    let (r_vol, r_pan) = radio_driver_to_volume_pan(100, 64);
    if !(r_vol.is_finite() && r_pan.is_finite() && r_vol > 0.0) {
        notes.push(format!(
            "radio_driver_to_volume_pan invalid: ({r_vol}, {r_pan})"
        ));
    }

    AudioAuditEntry::new(
        "dsp_spatial_and_radio",
        "3D SE Spatial Attenuation & Radio Static Modulation",
        4,
        near.effective_gain.max(r_vol),
        r_vol,
        notes.is_empty(),
        near.effective_gain > 0.0 && r_vol > 0.0,
        notes,
    )
}

//! Unit tests for ringbuffer-backed [`StreamingFmvSoundData`] audio clock tracking (`SH2-475`).

use super::*;
use kira::manager::backend::mock::{MockBackend, MockBackendSettings};
use kira::manager::{AudioManager, AudioManagerSettings};
use kira::track::TrackBuilder;
use std::sync::atomic::AtomicUsize;
use std::time::Instant;

/// Drives `backend.process()` until `handle.elapsed_secs()` advances by `target_source_frames`
/// without relying on fixed post-read sleeps that can flake under scheduler preemption.
fn process_until_source_frames(
    backend: &mut MockBackend,
    handle: &StreamingFmvHandle,
    source_rate: u32,
    target_source_frames: u64,
) {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let _ = backend.process();
        let Some(secs) = handle.elapsed_secs() else {
            panic!("stream finished prematurely before reaching {target_source_frames} frames");
        };
        let consumed = (secs * source_rate as f64).round() as u64;
        if consumed >= target_source_frames {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {target_source_frames} source frames (at {consumed})"
        );
        // Yield briefly only when awaiting the background reader thread (no busy-spin waste).
        if consumed == 0 {
            thread::yield_now();
        }
    }
}

#[test]
fn elapsed_secs_tracks_48k_pause_mute_zero_rate_and_eof() {
    assert_eq!(StreamingFmvControl::new(0, 1.0).elapsed_secs(), None);

    let mut manager = AudioManager::<MockBackend>::new(AudioManagerSettings {
        backend_settings: MockBackendSettings {
            sample_rate: 48_000,
        },
        ..Default::default()
    })
    .expect("mock AudioManager");
    let track = manager.add_sub_track(TrackBuilder::default()).unwrap();

    let remaining = Arc::new(AtomicUsize::new(60_000));
    let rem_clone = Arc::clone(&remaining);

    let data = StreamingFmvSoundData::from_custom_producer(48_000, 1.0, track.id(), move |out| {
        let left = rem_clone.load(Ordering::Acquire);
        if left == 0 {
            return 0;
        }
        let n = left.min(out.len());
        out[..n].fill((0.25, -0.25));
        rem_clone.fetch_sub(n, Ordering::Release);
        n
    });
    let handle = manager.play(data).expect("play fmv");
    let backend = manager.backend_mut();
    backend.on_start_processing();

    // Advance exactly 48,000 source frames (1.0 s; +1 startup priming frame is ~0.02 ms).
    process_until_source_frames(backend, &handle, 48_000, 48_000);
    let at_1s = handle.elapsed_secs().expect("active elapsed");
    assert!((at_1s - 1.0).abs() < 1e-4, "expected ~1.0s, got {at_1s}");

    // Pause freezes elapsed_secs even across 4,800 audio callbacks.
    handle.set_paused(true);
    for _ in 0..4_800 {
        let _ = backend.process();
    }
    assert_eq!(handle.elapsed_secs(), Some(at_1s));

    // Resume while muted (volume == 0.0) continues advancing by another 0.1 s (4,800 frames).
    handle.set_volume(0.0);
    handle.set_paused(false);
    process_until_source_frames(backend, &handle, 48_000, 52_800);
    let after_mute = handle.elapsed_secs().expect("active muted elapsed");
    assert!(
        (after_mute - (at_1s + 0.1)).abs() < 1e-4,
        "expected ~{:.4}s, got {after_mute}",
        at_1s + 0.1
    );

    // Drain remaining frames through EOF -> elapsed_secs becomes None.
    let deadline = Instant::now() + Duration::from_secs(3);
    while !handle.is_finished() {
        let _ = backend.process();
        assert!(
            Instant::now() < deadline,
            "timed out draining FMV stream through EOF"
        );
    }
    assert_eq!(handle.elapsed_secs(), None);
}

#[test]
fn elapsed_secs_tracks_44100_source_resampled_to_48000_output() {
    let mut manager = AudioManager::<MockBackend>::new(AudioManagerSettings {
        backend_settings: MockBackendSettings {
            sample_rate: 48_000,
        },
        ..Default::default()
    })
    .expect("mock AudioManager");
    let track = manager.add_sub_track(TrackBuilder::default()).unwrap();

    let remaining = Arc::new(AtomicUsize::new(50_000));
    let rem_clone = Arc::clone(&remaining);
    let data = StreamingFmvSoundData::from_custom_producer(44_100, 1.0, track.id(), move |out| {
        let left = rem_clone.load(Ordering::Acquire);
        if left == 0 {
            return 0;
        }
        let n = left.min(out.len());
        out[..n].fill((0.1, -0.1));
        rem_clone.fetch_sub(n, Ordering::Release);
        n
    });
    let handle = manager.play(data).expect("play 44.1k fmv");
    let backend = manager.backend_mut();
    backend.on_start_processing();

    // Wait for first frame so startup pre-roll does not count toward the 48,000 output callbacks.
    process_until_source_frames(backend, &handle, 44_100, 1);
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut output_samples = 0usize;
    while output_samples < 48_000 {
        let f = backend.process();
        // Producer emits constant `(0.1, -0.1)`; zero output indicates a ringbuffer refill stall.
        if f.left != 0.0 || f.right != 0.0 {
            output_samples += 1;
        } else {
            thread::yield_now();
        }
        assert!(Instant::now() < deadline, "timed out at {output_samples}");
    }
    let elapsed = handle.elapsed_secs().expect("active 44.1k elapsed");
    assert!(
        (elapsed - 1.0).abs() < 2e-3,
        "44.1 kHz stream after 48,000 @ 48 kHz callbacks should be ~1.0s, got {elapsed}"
    );
}

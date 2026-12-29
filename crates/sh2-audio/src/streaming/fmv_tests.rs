//! Unit tests for ringbuffer-backed [`StreamingFmvSoundData`] audio clock tracking (`SH2-475`).

use super::*;
use kira::manager::backend::mock::{MockBackend, MockBackendSettings};
use kira::manager::{AudioManager, AudioManagerSettings};
use kira::track::TrackBuilder;
use std::sync::atomic::AtomicUsize;
use std::time::Instant;

fn wait_until_produced(produced: &AtomicUsize, eof_emitted: &AtomicBool, needed: usize) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while produced.load(Ordering::Acquire) < needed && !eof_emitted.load(Ordering::Acquire) {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for streaming FMV reader thread (produced={}, needed={needed})",
            produced.load(Ordering::Acquire)
        );
        thread::sleep(Duration::from_millis(1));
    }
    // Let the reader thread finish pushing the batch it just read into the ringbuffer.
    thread::sleep(Duration::from_millis(2));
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

    let total_frames = 60_000usize;
    let remaining = Arc::new(AtomicUsize::new(total_frames));
    let produced = Arc::new(AtomicUsize::new(0));
    let eof_emitted = Arc::new(AtomicBool::new(false));
    let rem_clone = Arc::clone(&remaining);
    let prod_clone = Arc::clone(&produced);
    let eof_clone = Arc::clone(&eof_emitted);

    let data = StreamingFmvSoundData::from_custom_producer(48_000, 1.0, track.id(), move |out| {
        let left = rem_clone.load(Ordering::Acquire);
        if left == 0 {
            eof_clone.store(true, Ordering::Release);
            return 0;
        }
        let n = left.min(out.len());
        out[..n].fill((0.25, -0.25));
        rem_clone.fetch_sub(n, Ordering::Release);
        prod_clone.fetch_add(n, Ordering::Release);
        n
    });
    let handle = manager.play(data).expect("play fmv");
    let backend = manager.backend_mut();
    backend.on_start_processing();

    // Process exactly 48,000 samples (1.0 s) in chunks well below the 32,768-frame ringbuffer.
    let mut processed = 0usize;
    while processed < 48_000 {
        let chunk = (48_000 - processed).min(8_192);
        wait_until_produced(&produced, &eof_emitted, processed + chunk + 2_048);
        for _ in 0..chunk {
            let _ = backend.process();
        }
        processed += chunk;
    }

    let at_1s = handle.elapsed_secs().expect("active elapsed");
    assert!((at_1s - 1.0).abs() < 1e-4, "expected ~1.0s, got {at_1s}");

    // Pause freezes elapsed_secs.
    handle.set_paused(true);
    for _ in 0..4_800 {
        let _ = backend.process();
    }
    assert_eq!(handle.elapsed_secs(), Some(at_1s));

    // Resume while muted (volume == 0.0) continues advancing.
    handle.set_volume(0.0);
    handle.set_paused(false);
    wait_until_produced(&produced, &eof_emitted, processed + 4_800 + 1_024);
    for _ in 0..4_800 {
        let _ = backend.process();
    }
    let after_mute = handle.elapsed_secs().expect("active muted elapsed");
    assert!(
        (after_mute - (at_1s + 0.1)).abs() < 1e-4,
        "expected ~{:.4}s, got {after_mute}",
        at_1s + 0.1
    );

    // Drain remaining samples through EOF -> elapsed_secs becomes None.
    wait_until_produced(&produced, &eof_emitted, total_frames);
    let eof_deadline = Instant::now() + Duration::from_secs(2);
    while !eof_emitted.load(Ordering::Acquire) {
        assert!(Instant::now() < eof_deadline, "timed out waiting for EOF");
        thread::sleep(Duration::from_millis(1));
    }
    thread::sleep(Duration::from_millis(2));
    for _ in 0..10_000 {
        let _ = backend.process();
        if handle.is_finished() {
            break;
        }
    }
    assert!(handle.is_finished());
    assert_eq!(handle.elapsed_secs(), None);
}

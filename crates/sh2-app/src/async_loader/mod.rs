//! Non-blocking background asset preparation coordinator for `sh2-app` (`SH2-219`).
//!
//! Offloads heavy disk I/O, 4K texture decoding, CPU mipmap/BC encoding, and `ffprobe`/`ffmpeg`
//! cold-start off the `winit` main thread so `RedrawRequested` keeps pumping events without
//! triggering OS "App Not Responding" prompts on:
//! - FMV startup and chained `post_demo` preloading (Bug #2),
//! - Campaign stage/room transitions (Bug #10),
//! - In-engine `.dds` drama cutscenes (Bugs #13, #14), and
//! - In-game texture pack switching (Bug #24).

pub(crate) mod cutscene;
pub(crate) mod fmv;
pub(crate) mod preload;
pub(crate) mod room;
pub(crate) mod texture_reload;
pub(crate) mod warm_cache;

pub(crate) use cutscene::{
    finalize_drama_demo, find_resident_cutscene_stage_map, spawn_drama_demo_load,
    PendingDramaDemoLoad,
};
pub(crate) use fmv::{finalize_fmv_open, spawn_fmv_open, PendingFmvOpen};
pub(crate) use preload::{
    dispatch_campaign_room_load, update_adjacent_room_preload, AdjacentRoomPreloader,
};
pub(crate) use room::{apply_prepared_room_load, spawn_room_load, PendingRoomLoad};
pub(crate) use texture_reload::{
    spawn_texture_reload, step_prepared_texture_reload_upload, PendingTextureReload,
    PreparedTextureReload,
};

/// Pre-warmed starting room load kicked off during the 2.0s `titleFadeOutNewGame` fade (`SH2-219`).
pub(crate) struct PrewarmRoom {
    pub stage_id: u16,
    pub room_id: String,
    pub quality: sh2_core::config::WorldTextureQuality,
    pub enable_sh2ee_world_fixes: bool,
    pub pending: PendingRoomLoad,
}

/// Pre-warmed opening FMV open kicked off during the 2.0s `titleFadeOutNewGame` fade (`SH2-219`).
pub(crate) struct PrewarmFmv {
    pub movie_id: &'static str,
    pub audio_track: Option<usize>,
    pub pending: PendingFmvOpen,
}

/// Coordinates all in-flight background asset preparation jobs owned by [`crate::state::AppState`].
#[derive(Default)]
pub(crate) struct AsyncLoadCoordinator {
    next_gen: u64,
    /// In-flight campaign room/stage transition load (`Bug #10`).
    pub pending_room: Option<PendingRoomLoad>,
    /// In-flight drama cutscene load or FMV `post_demo` background preload (`Bugs #2, #13, #14`).
    pub pending_cutscene: Option<PendingDramaDemoLoad>,
    /// In-flight FMV `ffprobe`/`ffmpeg` cold-start & frame-0 decode (`Bug #2`).
    pub pending_fmv: Option<PendingFmvOpen>,
    /// In-flight Options texture-quality CPU reload (`Bug #24`).
    pub pending_texture_reload: Option<PendingTextureReload>,
    /// Completed CPU-prepared texture reload awaiting frame-budgeted incremental GPU upload (`SH2-219`).
    pub pending_texture_upload: Option<PreparedTextureReload>,
    /// Background-prewarmed starting room during New Game's 2.0s fade-out (`SH2-219`).
    pub prewarm_room: Option<PrewarmRoom>,
    /// Background-prewarmed opening FMV (`toilet.bik`) during New Game's 2.0s fade-out (`SH2-219`).
    pub prewarm_fmv: Option<PrewarmFmv>,
    /// Single low-priority background adjacent indoor room preloader (`SH2-456`).
    pub room_preloader: AdjacentRoomPreloader,
    /// Byte-budgeted GPU texture deduplication cache for connected indoor `.map` rooms (`SH2-456`).
    pub indoor_tex_cache: sh2_renderer::IndoorMapTextureCache,
}

impl AsyncLoadCoordinator {
    /// Allocates a fresh monotonic job generation ID so stale completions from superseded
    /// transitions or rapid option toggles are discarded cleanly.
    pub fn next_generation(&mut self) -> u64 {
        self.next_gen = self.next_gen.wrapping_add(1).max(1);
        self.next_gen
    }

    /// Returns `true` when an active blocking transition (room load, FMV open, or foreground
    /// cutscene load) is waiting for background CPU prep to finish.
    ///
    /// Background `post_demo` preloads during FMV playback and Options texture pack reloads do
    /// **not** block gameplay or FMV playback.
    #[must_use]
    pub fn is_blocking_gameplay(&self) -> bool {
        self.pending_room.is_some()
            || self.pending_fmv.is_some()
            || self
                .pending_cutscene
                .as_ref()
                .is_some_and(|p| !p.is_background_preload)
    }

    /// Cancels all active jobs while preserving any New Game 2.0s fade pre-warm jobs (`SH2-219`).
    pub fn cancel_active_preserving_prewarm(&mut self) {
        self.pending_room = None;
        self.pending_cutscene = None;
        self.pending_fmv = None;
        self.pending_texture_reload = None;
        self.pending_texture_upload = None;
        self.room_preloader.cancel_and_clear();
        self.indoor_tex_cache.clear();
    }

    /// Cancels all in-flight and pre-warmed jobs (e.g. when returning to the Title Screen).
    pub fn cancel_all(&mut self) {
        self.cancel_active_preserving_prewarm();
        self.prewarm_room = None;
        self.prewarm_fmv = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coordinator_generation_is_strictly_increasing_and_cancel_clears_blocking() {
        let mut coord = AsyncLoadCoordinator::default();
        assert!(!coord.is_blocking_gameplay());
        let g1 = coord.next_generation();
        let g2 = coord.next_generation();
        assert!(g2 > g1);

        let (_tx, rx) = std::sync::mpsc::channel();
        coord.pending_cutscene = Some(PendingDramaDemoLoad {
            generation: g1,
            catalog_index: 0,
            is_background_preload: true,
            rx,
        });
        assert!(
            !coord.is_blocking_gameplay(),
            "Background FMV post_demo preload must not block FMV playback"
        );

        let (_tx2, rx2) = std::sync::mpsc::channel();
        coord.pending_cutscene = Some(PendingDramaDemoLoad {
            generation: g2,
            catalog_index: 0,
            is_background_preload: false,
            rx: rx2,
        });
        assert!(
            coord.is_blocking_gameplay(),
            "Foreground cutscene load must pause gameplay simulation until ready"
        );

        coord.cancel_all();
        assert!(!coord.is_blocking_gameplay());
    }
}

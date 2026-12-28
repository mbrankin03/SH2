//! Real-time `.dds` Cutscene Director Inspector & multi-aspect safe-frame frustum guides (`SH2-89`, `SH2-77`).
//!
//! Ground-truth references:
//! - `SLUS_202.28` `DramaDemoMain` (`0x001b0f00`, `Event/demoview.c`) / `DdsPlay` (`0x001b1980`) /
//!   `DdsPlayCamera` (`0x001b2760`) / `sh2pc.exe` `0x004a2110` (`30 Hz` `.dds` timeline).
//! - Aspect ratio constants from `sh2_assets::formats::demo::widescreen`:
//!   `4:3` (`4.0/3.0`), `16:9` (`16.0/9.0`), `21:9` (`64.0/27.0`), `32:9` (`32.0/9.0`).

use glam::Vec3;
use sh2_assets::formats::demo::{
    AUTHORED_4X3_ASPECT, STANDARD_16X9_ASPECT, SUPER_ULTRAWIDE_32X9_ASPECT, ULTRAWIDE_21X9_ASPECT,
};
use sh2_core::cutscene::DramaDemoPlayer;

use super::camera::focal_mm_from_fov_y;

/// Selectable safe-frame frustum guide overlay preset (`SH2-89`, `SH2-77`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SafeFrameGuide {
    /// No safe-frame overlay.
    #[default]
    Off,
    /// Original PS2/PC `4:3` authored cutscene frame (`4.0 / 3.0`).
    Aspect4x3,
    /// Standard `16:9` widescreen frame (`16.0 / 9.0`).
    Aspect16x9,
    /// Ultrawide `21:9` frame (`64.0 / 27.0`).
    Aspect21x9,
    /// Super-ultrawide `32:9` frame (`32.0 / 9.0`).
    Aspect32x9,
    /// Shows all aspect guides that fit inside the current viewport simultaneously.
    All,
}

impl SafeFrameGuide {
    /// Cycles forward or backward through guide presets.
    #[must_use]
    pub const fn cycle(self, forward: bool) -> Self {
        match (self, forward) {
            (Self::Off, true) => Self::Aspect4x3,
            (Self::Aspect4x3, true) => Self::Aspect16x9,
            (Self::Aspect16x9, true) => Self::Aspect21x9,
            (Self::Aspect21x9, true) => Self::Aspect32x9,
            (Self::Aspect32x9, true) => Self::All,
            (Self::All, true) => Self::Off,
            (Self::Off, false) => Self::All,
            (Self::All, false) => Self::Aspect32x9,
            (Self::Aspect32x9, false) => Self::Aspect21x9,
            (Self::Aspect21x9, false) => Self::Aspect16x9,
            (Self::Aspect16x9, false) => Self::Aspect4x3,
            (Self::Aspect4x3, false) => Self::Off,
        }
    }

    /// Short HUD label.
    #[inline]
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "OFF",
            Self::Aspect4x3 => "4:3 PS2",
            Self::Aspect16x9 => "16:9 WIDE",
            Self::Aspect21x9 => "21:9 ULTRA",
            Self::Aspect32x9 => "32:9 SUPER",
            Self::All => "ALL GUIDES",
        }
    }
}

/// Normalized `[0.0..=1.0]` screen-space rectangle for a safe-frame aspect guide.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SafeFrameRect {
    /// Short aspect label (e.g. `"4:3"`, `"16:9"`, `"21:9"`, `"32:9"`).
    pub label: &'static str,
    /// Target aspect ratio (`width / height`).
    pub aspect: f32,
    /// Normalized left edge (`0.0..=1.0`).
    pub x0: f32,
    /// Normalized top edge (`0.0..=1.0`).
    pub y0: f32,
    /// Normalized right edge (`0.0..=1.0`).
    pub x1: f32,
    /// Normalized bottom edge (`0.0..=1.0`).
    pub y1: f32,
    /// `true` for the original PS2 `4:3` authored cutscene safe zone.
    pub is_authored_4x3: bool,
}

/// Computes the centered normalized safe-frame rectangle for `target_aspect` inside `viewport_aspect`.
///
/// - When `target_aspect < viewport_aspect`: pillarboxed horizontally (full height `0.0..1.0`).
/// - When `target_aspect > viewport_aspect`: letterboxed vertically (full width `0.0..1.0`).
/// - When equal: full viewport `0.0..1.0` × `0.0..1.0`.
#[must_use]
pub fn compute_aspect_rect(
    viewport_aspect: f32,
    target_aspect: f32,
    label: &'static str,
    is_authored_4x3: bool,
) -> SafeFrameRect {
    let vp = viewport_aspect.max(0.1);
    let tgt = target_aspect.max(0.1);
    if tgt < vp {
        let w = (tgt / vp).clamp(0.0, 1.0);
        let margin = (1.0 - w) * 0.5;
        SafeFrameRect {
            label,
            aspect: tgt,
            x0: margin,
            y0: 0.0,
            x1: 1.0 - margin,
            y1: 1.0,
            is_authored_4x3,
        }
    } else {
        let h = (vp / tgt).clamp(0.0, 1.0);
        let margin = (1.0 - h) * 0.5;
        SafeFrameRect {
            label,
            aspect: tgt,
            x0: 0.0,
            y0: margin,
            x1: 1.0,
            y1: 1.0 - margin,
            is_authored_4x3,
        }
    }
}

/// Computes all active safe-frame guide rectangles for `viewport_aspect` and `guide`.
#[must_use]
pub fn compute_safe_frame_rects(viewport_aspect: f32, guide: SafeFrameGuide) -> Vec<SafeFrameRect> {
    match guide {
        SafeFrameGuide::Off => Vec::new(),
        SafeFrameGuide::Aspect4x3 => vec![compute_aspect_rect(
            viewport_aspect,
            AUTHORED_4X3_ASPECT,
            "4:3 PS2",
            true,
        )],
        SafeFrameGuide::Aspect16x9 => vec![compute_aspect_rect(
            viewport_aspect,
            STANDARD_16X9_ASPECT,
            "16:9",
            false,
        )],
        SafeFrameGuide::Aspect21x9 => vec![compute_aspect_rect(
            viewport_aspect,
            ULTRAWIDE_21X9_ASPECT,
            "21:9",
            false,
        )],
        SafeFrameGuide::Aspect32x9 => vec![compute_aspect_rect(
            viewport_aspect,
            SUPER_ULTRAWIDE_32X9_ASPECT,
            "32:9",
            false,
        )],
        SafeFrameGuide::All => vec![
            compute_aspect_rect(viewport_aspect, AUTHORED_4X3_ASPECT, "4:3 PS2", true),
            compute_aspect_rect(viewport_aspect, STANDARD_16X9_ASPECT, "16:9", false),
            compute_aspect_rect(viewport_aspect, ULTRAWIDE_21X9_ASPECT, "21:9", false),
            compute_aspect_rect(viewport_aspect, SUPER_ULTRAWIDE_32X9_ASPECT, "32:9", false),
        ],
    }
}

/// Live readout of the `.dds` cutscene's authored camera (`DdsPlayCamera` `0x001b2760`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DirectorCameraReadout {
    /// Authored camera eye position in PS2 world mm.
    pub eye: Vec3,
    /// Authored camera interest point in PS2 world mm.
    pub interest: Vec3,
    /// Authored camera roll in degrees.
    pub roll_deg: f32,
    /// Raw `.dds` projection plane distance (`plane`, default `448.0` in PS2 `vcSetProjectionValue`).
    pub plane: f32,
    /// Evaluated vertical FOV in degrees.
    pub fov_y_deg: f32,
    /// Equivalent 35mm full-frame focal length in millimeters.
    pub focal_mm: f32,
    /// Whether this frame is a hard camera cut (`Key 0x10` in `DdsPlayKey` `0x001b2680`).
    pub is_hard_cut: bool,
}

/// Per-actor bone/cluster runtime summary mirrored from [`sh2_core::cutscene::CutsceneActorRuntime`].
#[derive(Debug, Clone, PartialEq)]
pub struct DirectorActorSummary {
    /// Actor slot index (`0..n_chars`).
    pub slot_index: usize,
    /// Clean actor name from `.dds` header (e.g. `"hhh_jms_pos"`).
    pub actor_name: String,
    /// Effective visibility (`script_visible && !culled_offscreen_4x3`).
    pub visible: bool,
    /// Whether culled as parked outside the authored `4:3` frustum (`SH2-77`).
    pub culled_offscreen_4x3: bool,
    /// Current animation ID (`aid`).
    pub current_aid: u16,
    /// Active sub-clip index (`Key 0x11` count).
    pub subclip_index: usize,
    /// Local 30 Hz animation frame within current sub-clip.
    pub local_anm_frame: f32,
    /// Global 30 Hz `.anm` bone frame (`base + anm_frame_offset`).
    pub global_anm_frame: f32,
    /// Global 30 Hz `.cls` facial morph cluster frame (`base + cls_frame_offset`).
    pub global_cls_frame: f32,
    /// Whether this actor has an associated `.cls` facial morph cluster track.
    pub has_cls: bool,
    /// World-space actor position in PS2 mm.
    pub position: Vec3,
}

/// Queued timeline command emitted by the Director Inspector to `sh2-app`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DirectorAction {
    /// Step `.dds` playback by `delta_frames` 30 Hz ticks (e.g. `-1`, `+1`, `-10`, `+10`).
    StepFrame(i32),
    /// Scrub directly to an exact 30 Hz `scene_frame`.
    SeekFrame(f32),
}

/// Resynchronization action required on the cutscene `voice.afs` track when playback resumes
/// after a Director Inspector timeline step or scrub (`SH2-89`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DirectorVoiceSync {
    /// Cutscene has no `voice.afs` stream (`stream_no <= 0`); nothing to sync.
    NoVoiceStream,
    /// Scrubbed `scene_frame` is before `stream_start`; stop any active voice and allow
    /// `DramaDemoPlayer` to trigger `voice.afs` when `scene_frame >= stream_start`.
    StopBeforeStreamStart,
    /// Scrubbed `scene_frame` is at or past `stream_start`; seek (or start) `voice.afs` at `offset_secs`.
    SeekToSeconds(f64),
}

/// Computes the `voice.afs` resynchronization action for a scrubbed `.dds` cutscene frame.
///
/// Ground truth: `DramaDemoMain` (`SLUS_202.28` `0x001b0f00` / `sh2pc.exe` `0x004a2110`) starts
/// `voice.afs` at `scene_frame >= stream_start` and advances at `CUTSCENE_NATIVE_FPS` (`30.0` Hz).
#[must_use]
pub fn compute_director_voice_sync(
    stream_no: i32,
    stream_start: i16,
    scene_frame: f32,
) -> DirectorVoiceSync {
    compute_director_voice_sync_with_seek(stream_no, stream_start, 0, scene_frame)
}

/// Variant of [`compute_director_voice_sync`] accounting for `stream_seek_frames` pre-roll
/// (e.g., `piano_lau_b` `212` frames into `voice.afs[105]`, `sh2pc.exe` Stage 40 `0x0057bd25..0x0057bd87`
/// / `0x00715d00`).
#[must_use]
pub fn compute_director_voice_sync_with_seek(
    stream_no: i32,
    stream_start: i16,
    stream_seek_frames: u16,
    scene_frame: f32,
) -> DirectorVoiceSync {
    if stream_no <= 0 {
        return DirectorVoiceSync::NoVoiceStream;
    }
    let start_f = stream_start.max(0) as f32;
    if scene_frame < start_f {
        DirectorVoiceSync::StopBeforeStreamStart
    } else {
        let offset_secs = f64::from(scene_frame - start_f + f32::from(stream_seek_frames))
            / f64::from(sh2_core::cutscene::CUTSCENE_NATIVE_FPS);
        DirectorVoiceSync::SeekToSeconds(offset_secs.max(0.0))
    }
}

/// Stateful `.dds` Cutscene Director Inspector (`SH2-89`, companion to `SH2-77`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DirectorInspectorState {
    /// Whether the Director Inspector overlay panel is visible during `.dds` cutscenes.
    pub show_overlay: bool,
    /// Whether `.dds` playback (and cutscene voice audio) is currently paused.
    pub cutscene_paused: bool,
    /// Active multi-aspect safe-frame guide overlay.
    pub safe_frame_guide: SafeFrameGuide,
    /// Queued timeline step or scrub action to be applied to `DramaDemoPlayer`.
    pub pending_action: Option<DirectorAction>,
    /// Set when the timeline was stepped or scrubbed while paused; consumed on resume to resync `voice.afs`.
    pub voice_resync_pending: bool,
    /// Active cutscene `demo_no`.
    pub demo_no: u16,
    /// Active `.dds` path / name.
    pub dds_path: String,
    /// Active stage code (e.g. `"er01"`).
    pub stage_name: String,
    /// Active 30 Hz `scene_frame`.
    pub scene_frame: f32,
    /// Maximum 0-based `scene_frame` (`total_frames - 1`).
    pub max_scene_frame: f32,
    /// Total 30 Hz frames in the `.dds` script.
    pub total_frames: u16,
    /// Active widescreen framing mode label.
    pub widescreen_mode_label: String,
    /// Live authored `.dds` camera readout.
    pub authored_camera: Option<DirectorCameraReadout>,
    /// Per-actor bone/cluster telemetry.
    pub actors: Vec<DirectorActorSummary>,
}

impl DirectorInspectorState {
    /// Snapshots live timeline, authored camera, and actor bone/cluster telemetry from [`DramaDemoPlayer`].
    pub fn sync_from_player(&mut self, player: &DramaDemoPlayer) {
        self.demo_no = player.info.demo_no;
        self.dds_path = player.info.dds_path.to_string();
        self.stage_name = player.info.stage_name.to_string();
        self.scene_frame = player.scene_frame;
        self.max_scene_frame = player.max_scene_frame();
        self.total_frames = player.total_frames();
        self.widescreen_mode_label = player.widescreen_mode.label().to_string();
        self.authored_camera = Some(DirectorCameraReadout {
            eye: player.camera.eye,
            interest: player.camera.interest,
            roll_deg: player.camera.roll_radians.to_degrees(),
            plane: player.camera.plane,
            fov_y_deg: player.camera.fov_y_radians.to_degrees(),
            focal_mm: focal_mm_from_fov_y(player.camera.fov_y_radians),
            is_hard_cut: player.camera.is_hard_cut,
        });
        self.actors.clear();
        for actor in &player.actors {
            self.actors.push(DirectorActorSummary {
                slot_index: actor.slot_index,
                actor_name: actor.actor_name.trim_matches('\0').trim().to_string(),
                visible: actor.visible,
                culled_offscreen_4x3: actor.culled_offscreen_4x3,
                current_aid: actor.current_aid,
                subclip_index: actor.subclip_index,
                local_anm_frame: actor.local_anm_frame,
                global_anm_frame: actor.global_anm_frame(player.scene_frame),
                global_cls_frame: actor.global_cls_frame(player.scene_frame),
                has_cls: actor.cls_path.is_some(),
                position: actor.position,
            });
        }
    }

    /// Queues a `-1` / `+1` (or multi-frame) 30 Hz step and ensures playback is paused.
    pub fn request_step(&mut self, delta_frames: i32) {
        self.cutscene_paused = true;
        self.pending_action = Some(DirectorAction::StepFrame(delta_frames));
    }

    /// Queues a timeline scrub to a normalized fraction `[0.0, 1.0]` of `max_scene_frame`.
    pub fn request_scrub_fraction(&mut self, fraction: f32) {
        self.cutscene_paused = true;
        let target = (fraction.clamp(0.0, 1.0) * self.max_scene_frame).round();
        self.pending_action = Some(DirectorAction::SeekFrame(target));
    }

    /// Consumes any queued [`DirectorAction`] and applies it directly to `player`, refreshing telemetry.
    pub fn apply_pending_to_player(
        &mut self,
        player: &mut DramaDemoPlayer,
        subtitles_enabled: bool,
    ) -> bool {
        let Some(action) = self.pending_action.take() else {
            return false;
        };
        let target_frame = match action {
            DirectorAction::StepFrame(delta) => {
                (player.scene_frame.round() + delta as f32).clamp(0.0, player.max_scene_frame())
            }
            DirectorAction::SeekFrame(frame) => frame.clamp(0.0, player.max_scene_frame()),
        };
        player.seek_to_frame(target_frame, subtitles_enabled);
        self.voice_resync_pending = true;
        self.sync_from_player(player);
        true
    }

    /// Consumes `voice_resync_pending` (if set by a prior timeline step or scrub) and returns
    /// the [`DirectorVoiceSync`] action required before resuming `voice.afs` playback.
    pub fn take_pending_voice_sync(
        &mut self,
        player: &DramaDemoPlayer,
    ) -> Option<DirectorVoiceSync> {
        if !self.voice_resync_pending {
            return None;
        }
        self.voice_resync_pending = false;
        Some(compute_director_voice_sync_with_seek(
            player.info.stream_no,
            player.info.stream_start,
            player.info.stream_seek_frames,
            player.scene_frame,
        ))
    }
}

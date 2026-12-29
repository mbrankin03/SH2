//! `DramaDemoPlayer` initialization, playback ticking, voice sync, seeking, skipping, and queries.

use glam::Vec3;
use sh2_assets::formats::demo::{
    DemoDdsEvaluator, DemoDdsFile, DemoLightKind, DemoLightState, DEMO_MAX_LIGHTS,
};

use super::super::atmosphere::AtmosphereGradingEvaluation;
use super::super::catalog::DramaDemoPlayInfo;
use super::super::culling::ShotActorVisibility;
use super::super::piston_kinematics::{ClosetDoorReplacementState, PistonArrayRuntime};
use super::super::special_fx::{SpecialFxEvaluation, SPECIAL_FX_REFERENCE_HEIGHT};
use super::super::stage_fixes::{
    evaluate_eddie_laura_cutscene, ClosetCutsceneFixState, EddieLauraCutsceneState,
    PistonRoomFixState, EDDIE_LAURA_CUTSCENE_FADE_START_FRAME,
};
use super::super::widescreen::{
    compute_widescreen_vertical_fov_radians, CutsceneBorderMode, CutsceneWidescreenMode,
    AUTHORED_4X3_ASPECT, STANDARD_16X9_ASPECT,
};
use super::super::CUTSCENE_NATIVE_FPS;
use super::actor::build_cutscene_actors;
use super::{
    snap_demo_frame_boundary, CutsceneCameraSnapshot, DemoDeltaFrameHook, DemoVoiceBufferState,
    DramaDemoLetterboxRects, DramaDemoPlayer, DramaDemoStep,
};

impl DramaDemoPlayer {
    /// Initializes a new real-time 3D cutscene session at Frame 0 (`DramaDemoInit` at `0x1b2080`).
    ///
    /// When `reduce_widescreen_fov` is `false` (Vanilla PS2 default), defaults strictly to
    /// authentic 4:3 framing (`AUTHORED_4X3_ASPECT`, [`CutsceneWidescreenMode::Pillarbox4x3`],
    /// and [`CutsceneBorderMode::Enabled`]) (`SH2-286`). When `true`, enables SH2:EE 16:9 zoom
    /// (`STANDARD_16X9_ASPECT`, [`CutsceneWidescreenMode::Sh2eeZoom16x9`], [`CutsceneBorderMode::Auto`]).
    pub fn new(info: DramaDemoPlayInfo, script: DemoDdsFile, reduce_widescreen_fov: bool) -> Self {
        if reduce_widescreen_fov {
            Self::new_with_framing(
                info,
                script,
                STANDARD_16X9_ASPECT,
                CutsceneWidescreenMode::Sh2eeZoom16x9,
                CutsceneBorderMode::Auto,
            )
        } else {
            Self::new_with_framing(
                info,
                script,
                AUTHORED_4X3_ASPECT,
                CutsceneWidescreenMode::Pillarbox4x3,
                CutsceneBorderMode::Enabled,
            )
        }
    }

    /// Initializes a new real-time 3D cutscene session with explicit `viewport_aspect` and [`CutsceneWidescreenMode`] (`SH2-77`).
    ///
    /// Uses [`CutsceneBorderMode::Enabled`] for [`CutsceneWidescreenMode::Pillarbox4x3`] and
    /// [`CutsceneBorderMode::Auto`] for widescreen modes.
    pub fn new_with_widescreen(
        info: DramaDemoPlayInfo,
        script: DemoDdsFile,
        viewport_aspect: f32,
        widescreen_mode: CutsceneWidescreenMode,
    ) -> Self {
        let border_mode = if widescreen_mode == CutsceneWidescreenMode::Pillarbox4x3 {
            CutsceneBorderMode::Enabled
        } else {
            CutsceneBorderMode::Auto
        };
        Self::new_with_framing(info, script, viewport_aspect, widescreen_mode, border_mode)
    }

    /// Initializes a new real-time 3D cutscene session with explicit `viewport_aspect`,
    /// [`CutsceneWidescreenMode`], and [`CutsceneBorderMode`] (`SH2-77`, `SH2-286`).
    pub fn new_with_framing(
        info: DramaDemoPlayInfo,
        script: DemoDdsFile,
        viewport_aspect: f32,
        widescreen_mode: CutsceneWidescreenMode,
        border_mode: CutsceneBorderMode,
    ) -> Self {
        let reduce_widescreen_fov = widescreen_mode == CutsceneWidescreenMode::Sh2eeZoom16x9;
        let actors = build_cutscene_actors(&info, &script.header.character_names);
        let shot_visibility = ShotActorVisibility::compute(&script, &info, &actors);

        let mut evaluator = DemoDdsEvaluator::new(script);
        let (init_state, _) = evaluator.sample_at(0.0, info.offset_x, info.offset_z);
        let fov_y = compute_widescreen_vertical_fov_radians(
            init_state.camera_plane,
            info.fov_scale(),
            viewport_aspect,
            widescreen_mode,
        );
        let camera = CutsceneCameraSnapshot {
            eye: Vec3::from_array(init_state.camera_pos),
            interest: Vec3::from_array(init_state.camera_interest),
            roll_radians: init_state.camera_roll,
            plane: init_state.camera_plane,
            fov_y_radians: fov_y,
            is_hard_cut: true,
        };

        let mut player = Self {
            info,
            evaluator,
            step: DramaDemoStep::Playing,
            scene_frame: 0.0,
            msg_frame: 0.0,
            voice_preload_requested: false,
            voice_started: false,
            pending_voice_trigger: false,
            pending_voice_stop: false,
            voice_stall_secs: 0.0,
            last_df_hook: DemoDeltaFrameHook::Normal,
            active_subtitle_msg_id: None,
            fade_alpha: 0.0,
            reduce_widescreen_fov,
            viewport_aspect,
            viewport_height: SPECIAL_FX_REFERENCE_HEIGHT,
            widescreen_mode,
            border_mode,
            enable_sh2ee_world_fixes: false,
            eddie_laura_fix: EddieLauraCutsceneState {
                active: false,
                fade_out_active: false,
                effective_max_frame: 0.0,
                second_half_anim_frame_count: None,
                second_half_anim_end_frame: None,
            },
            closet_fix: ClosetCutsceneFixState::default(),
            piston_fix: PistonRoomFixState::default(),
            maria_fog_counters: (false, false),
            atmosphere: AtmosphereGradingEvaluation::default(),
            special_fx: SpecialFxEvaluation::default(),
            piston_array: PistonArrayRuntime::new(),
            closet_door: ClosetDoorReplacementState::default(),
            camera,
            current_state: init_state,
            shot_visibility,
            actors,
        };
        player.sync_camera_and_actors();
        player
    }

    /// Updates whether SH2:EE cutscene continuity fixes (e.g. `EddieLauraCutscene.cpp`) are active.
    pub fn set_sh2ee_world_fixes(&mut self, enabled: bool) {
        self.enable_sh2ee_world_fixes = enabled;
        self.eddie_laura_fix = evaluate_eddie_laura_cutscene(
            self.info.demo_no,
            self.scene_frame,
            self.total_frames() as f32,
            enabled,
        );
    }

    /// Updates the active viewport aspect ratio (`width / height`) and widescreen mode,
    /// re-evaluating camera FOV, scene fixes, and off-screen 4:3 actor culling immediately.
    pub fn set_widescreen_config(
        &mut self,
        viewport_aspect: f32,
        widescreen_mode: CutsceneWidescreenMode,
    ) {
        self.viewport_aspect = viewport_aspect.max(0.5);
        self.widescreen_mode = widescreen_mode;
        self.reduce_widescreen_fov = widescreen_mode == CutsceneWidescreenMode::Sh2eeZoom16x9;
        self.sync_camera_and_actors();
    }

    /// Updates the active viewport dimensions `(width, height)` and widescreen mode, re-evaluating
    /// resolution-scaled PS2 DoF offsets (`display_ratio = height / 1080.0`) and camera framing (`SH2-105`).
    pub fn set_viewport_dimensions(
        &mut self,
        viewport_width: f32,
        viewport_height: f32,
        widescreen_mode: CutsceneWidescreenMode,
    ) {
        let safe_h = viewport_height.max(1.0);
        self.viewport_height = safe_h;
        self.viewport_aspect = (viewport_width / safe_h).max(0.5);
        self.widescreen_mode = widescreen_mode;
        self.reduce_widescreen_fov = widescreen_mode == CutsceneWidescreenMode::Sh2eeZoom16x9;
        self.sync_camera_and_actors();
    }

    /// Returns `true` if top/bottom `4:3` cutscene letterbox bars are suppressed on the current viewport
    /// (`DisableCutsceneBorders = Auto` in `SH2-77`).
    #[inline]
    pub fn letterbox_bars_hidden(&self) -> bool {
        self.border_mode
            .should_hide_letterbox_bars(self.viewport_aspect, self.widescreen_mode)
    }

    /// Returns the authentic PS2 `DramaDemoFade` (`SLUS_202.28` `0x001b3390`) Q12 letterbox bar
    /// geometry when `Check_Filter_Soft() == 0` (`!filter_soft_active`) and letterbox bars are not
    /// hidden by the active widescreen border mode.
    #[inline]
    pub fn ps2_letterbox_geometry(
        &self,
        filter_soft_active: bool,
    ) -> Option<DramaDemoLetterboxRects> {
        if filter_soft_active || self.letterbox_bars_hidden() {
            None
        } else {
            Some(DramaDemoLetterboxRects::ps2_authentic())
        }
    }

    /// Returns `true` if gameplay input and the pause menu should be locked while this cutscene is active.
    #[inline]
    pub fn locks_gameplay_input(&self) -> bool {
        self.step != DramaDemoStep::Finished
    }

    /// Total duration of the `.dds` cutscene in 30 FPS frames.
    #[inline]
    pub fn total_frames(&self) -> u16 {
        self.evaluator.script.header.total_frames.max(1) as u16
    }

    /// Maximum valid 0-based `.dds`/`.anm`/`.cls` frame index (`total_frames - 1`).
    ///
    /// In `SLUS_202.28` `DdsPlay` (`0x001b1980`, `Event/demoview.c:573-582`), playback renders
    /// frames `0 .. total_demo_frame - 1` and exits as soon as `_demo_frame >= _total_demo_frame`.
    /// Clamping end-of-track holds and skips to `total_frames - 1` prevents concatenated `.anm`
    /// files (e.g. `haka_agl/agl.anm`, where `3284 + 156 = 3440` is frame 0 of `haka_agl_h`,
    /// `sh2pc.exe` `dangela_anime_adr_list[14]` `0x0dba`) from snapping into the next cutscene's
    /// starting pose (`SH2-223`).
    #[inline]
    pub fn max_scene_frame(&self) -> f32 {
        self.total_frames().saturating_sub(1) as f32
    }

    /// Triggers an immediate cutscene skip (`Start` / `Esc` button), matching `DramaDemoSkipLast`
    /// (`0x1b1be0` PS2 / `0x4a09f0` PC): fast-forwards all `.dds` records to `0xFFFF`, stops voice
    /// streaming (`SeCall(0x3F4)`), clears subtitles, and positions actors at their final coordinates (`CharaSetPos`).
    pub fn skip(&mut self) {
        if self.step == DramaDemoStep::Finished {
            return;
        }
        self.evaluator.skip_to_last();
        let total_f = self.total_frames() as f32;
        self.scene_frame = self.max_scene_frame();
        self.msg_frame = total_f;
        self.active_subtitle_msg_id = None;
        if self.voice_started {
            self.pending_voice_stop = true;
        }
        self.pending_voice_trigger = false;

        let mut final_state = self.evaluator.next.clone();
        final_state.camera_pos[0] += self.info.offset_x;
        final_state.camera_pos[2] += self.info.offset_z;
        final_state.camera_interest[0] += self.info.offset_x;
        final_state.camera_interest[2] += self.info.offset_z;
        for pos in &mut final_state.char_positions {
            pos[0] += self.info.offset_x;
            pos[2] += self.info.offset_z;
        }
        self.current_state = final_state;
        self.sync_camera_and_actors();
        // Match `sh2pc.exe` `0x005a200e -> FUN_00478260`: clear cutscene DoF/motion-blur filter
        // state immediately when the cutscene finishes or is skipped into gameplay.
        self.special_fx = super::super::special_fx::SpecialFxEvaluation::default();
        self.fade_alpha = 1.0;
        self.step = DramaDemoStep::Finished;
    }

    /// Advances the cutscene by `dt_sec` seconds, evaluating `.dds` keyframes, `Key 0x11` animation
    /// triggers, voice stream pre-roll (`stream_start`), and `adr_msg_time` subtitle windows.
    pub fn tick(&mut self, dt_sec: f32, subtitles_enabled: bool) {
        self.tick_with_voice_sync(dt_sec, subtitles_enabled, None);
    }

    /// Advances the cutscene by `dt_sec` seconds while locking `scene_frame` and `msg_frame` to the
    /// hardware audio clock `voice_pos_secs` (`DramaDemoMain` in `Event/demoview.c`, `SH2-63`).
    pub fn tick_with_voice_sync(
        &mut self,
        dt_sec: f32,
        subtitles_enabled: bool,
        voice_pos_secs: Option<f32>,
    ) {
        let _ = self.tick_with_voice_buffer_sync(
            dt_sec,
            subtitles_enabled,
            voice_pos_secs,
            DemoVoiceBufferState::Ready,
        );
    }

    /// Advances the cutscene by `dt_sec` seconds with full `DramaDemoMain` (`0x001b0f00` / `0x004a2110`)
    /// voice-buffer stall (`shSetDFZero` / `shResetDF`) and `DdsPlay` (`0x001b1980`) `0.9999`
    /// frame-boundary snap parity (`SH2-134`).
    pub fn tick_with_voice_buffer_sync(
        &mut self,
        dt_sec: f32,
        subtitles_enabled: bool,
        voice_pos_secs: Option<f32>,
        buffer_state: DemoVoiceBufferState,
    ) -> DemoDeltaFrameHook {
        if self.step == DramaDemoStep::Finished {
            self.last_df_hook = DemoDeltaFrameHook::Normal;
            return self.last_df_hook;
        }

        let safe_dt = dt_sec.max(0.0);
        let mut df_hook = DemoDeltaFrameHook::Normal;
        let mut effective_dt = safe_dt;
        let stream_start_f = self.info.stream_start.max(0) as f32;

        // `DramaDemoMain` (`SLUS_202.28` `0x001b0f00` `Event/demoview.c:93-116`,
        // `sh2pc.exe` `FUN_004a2110` `0x004a2110`): stream preload (`0x80`) and stream-start
        // readiness gate (`0x100`) are mutually exclusive (`if / else if`) per tick.
        if self.info.stream_no > 0 {
            if !self.voice_preload_requested {
                self.voice_preload_requested = true;
                df_hook = DemoDeltaFrameHook::ResetDeltaFrame;
            } else if !self.voice_started && self.scene_frame >= stream_start_f {
                match buffer_state {
                    DemoVoiceBufferState::Ready | DemoVoiceBufferState::Playing => {
                        self.voice_started = true;
                        self.pending_voice_trigger = true;
                        df_hook = DemoDeltaFrameHook::ResetDeltaFrame;
                    }
                    DemoVoiceBufferState::Buffering | DemoVoiceBufferState::Idle => {
                        // Stream buffer not ready: accumulate `_stop_counter_896` and emit `shSetDFZero()`.
                        self.voice_stall_secs += safe_dt;
                        effective_dt = 0.0;
                        df_hook = DemoDeltaFrameHook::FreezeDeltaFrame;
                    }
                }
            }
        }

        let delta_frames = effective_dt * CUTSCENE_NATIVE_FPS;
        let total_f = self.total_frames() as f32;

        // Advance scene_frame and msg_frame, resynchronizing to the active voice stream hardware clock
        // if drift exceeds 2 frames (66 ms), matching `DramaDemoMain`.
        // Skip clock resync while `pending_voice_trigger` is still set so a stale audio handle
        // left over from a previous cutscene/session cannot advance or auto-skip this cutscene
        // before `step_cutscene_player` starts its own `voice.afs` stream (`SH2-426`).
        if self.voice_started && !self.pending_voice_trigger {
            if let Some(pos_sec) = voice_pos_secs {
                let relative_voice_frames = (pos_sec * CUTSCENE_NATIVE_FPS
                    - f32::from(self.info.stream_seek_frames))
                .max(0.0);
                let want = stream_start_f + 1.0 + relative_voice_frames;
                if (self.msg_frame + delta_frames - want).abs() > 2.0 {
                    self.msg_frame = want;
                    self.scene_frame = want.min(total_f);
                } else {
                    self.msg_frame += delta_frames;
                    self.scene_frame = (self.scene_frame + delta_frames).min(total_f);
                }
            } else {
                self.msg_frame += delta_frames;
                self.scene_frame += delta_frames;
            }
        } else {
            self.msg_frame += delta_frames;
            self.scene_frame += delta_frames;
        }

        // `DdsPlay` (`SLUS_202.28` `0x001b1980`, `sh2pc.exe` `0x004a13c0`): snap fractional frames
        // exceeding `0.9999` up to the next integer frame boundary.
        self.scene_frame = snap_demo_frame_boundary(self.scene_frame);
        self.msg_frame = snap_demo_frame_boundary(self.msg_frame);

        // Evaluate active subtitle window (`DramaDemoMessage` at `0x1b1f80`)
        let show_subs = subtitles_enabled || self.info.forces_subtitles();
        if show_subs {
            self.active_subtitle_msg_id = self
                .info
                .subtitle_windows
                .iter()
                .find(|w| w.is_active_at(self.msg_frame))
                .map(|w| self.info.msg_start + w.msg_offset);
        } else {
            self.active_subtitle_msg_id = None;
        }

        let last_subtitle_end = self
            .info
            .subtitle_windows
            .iter()
            .map(|w| w.end_frame as f32)
            .fold(0.0f32, f32::max);

        // Evaluate `EddieLauraCutscene.cpp` (`demo_no == 25` / `0x19`) continuity fix:
        // - Vanilla (`enable_sh2ee_world_fixes == false`): natural end at `min(total_f, 1190.0)`
        //   (`sh2pc.exe` `0x0059179E`).
        // - SH2:EE (`enable_sh2ee_world_fixes == true`): extends through full `total_f` and
        //   smoothly ramps `fade_alpha` over the extended tail (`scene_frame > 1189.0`).
        self.eddie_laura_fix = evaluate_eddie_laura_cutscene(
            self.info.demo_no,
            self.scene_frame,
            total_f,
            self.enable_sh2ee_world_fixes,
        );
        let effective_total_f = if self.eddie_laura_fix.active {
            self.eddie_laura_fix.effective_max_frame
        } else {
            total_f
        };

        if self.scene_frame >= effective_total_f {
            self.scene_frame = (effective_total_f - 1.0)
                .max(0.0)
                .min(self.max_scene_frame());
            // `SLUS_202.28` `DdsPlay` (`0x001b1980`, `Event/demoview.c:580-582`) and retail
            // `sh2pc.exe` `FUN_004a13c0` (`0x004a13c0`, `sh2pc_004a0000.c:1377-1379`) return `1`
            // (finished) immediately once `_demo_frame >= _total_demo_frame`, without holding on
            // trailing audio silence (`SH2-227`).
            //
            // Exception: `demo_no == 2` (`tenbou` Observation Deck), where Mary's letter narration
            // (`voice.afs[118]` and `SUBTITLES_TENBOU` up to frame `3954`) intentionally outlasts
            // `tenbou.dds` (`1927` frames; handled in retail via `SubtitlesManager` `0x001b3500`).
            let hold_for_extended_narration = self.info.demo_no == 2
                && (voice_pos_secs.is_some()
                    || (self.voice_started && self.msg_frame < last_subtitle_end));
            if !hold_for_extended_narration {
                self.skip();
                self.last_df_hook = df_hook;
                return df_hook;
            }
        }

        if self.eddie_laura_fix.active && self.eddie_laura_fix.fade_out_active {
            let fade_start = EDDIE_LAURA_CUTSCENE_FADE_START_FRAME - 1.0;
            let fade_span = (effective_total_f - fade_start).max(1.0);
            self.fade_alpha = ((self.scene_frame - fade_start) / fade_span).clamp(0.0, 1.0);
        }

        let eval_frame = self
            .scene_frame
            .min((effective_total_f - 1.0).max(0.0))
            .min(self.max_scene_frame());
        let (mut sampled, _triggers) =
            self.evaluator
                .sample_at(eval_frame, self.info.offset_x, self.info.offset_z);

        // Apply `demo_no == 6` (`first_battle`) Lying Figure reveal lighting override (`0x4a1670`)
        if self.info.demo_no == 6 && self.scene_frame >= 1599.0 && self.scene_frame < 2365.0 {
            let mut lr = sampled.lights[0];
            lr.visible = true;
            lr.kind = DemoLightKind::Point;
            lr.position = [
                75.28 + self.info.offset_x,
                -882.43,
                39660.15 + self.info.offset_z,
            ];
            lr.color = [1.0, 1.0, 1.0];
            lr.decay = [500.0, 2000.0];
            sampled.lights[0] = lr;
        }

        self.current_state = sampled;
        if PistonArrayRuntime::is_piston_room_active(0, self.info.demo_no) {
            self.piston_array.step(
                effective_dt,
                self.info.demo_no,
                self.current_state.camera_pos[0],
            );
        }
        self.sync_camera_and_actors();
        self.last_df_hook = df_hook;
        df_hook
    }

    /// Scrubs directly to `target_frame` (for interactive inspection in the debug viewer).
    pub fn seek_to_frame(&mut self, target_frame: f32, subtitles_enabled: bool) {
        let clamped = target_frame.clamp(0.0, self.max_scene_frame());
        self.scene_frame = clamped;
        self.msg_frame = clamped;
        self.step = DramaDemoStep::Playing;
        self.fade_alpha = 0.0;

        let show_subs = subtitles_enabled || self.info.forces_subtitles();
        self.active_subtitle_msg_id = if show_subs {
            self.info
                .subtitle_windows
                .iter()
                .find(|w| w.is_active_at(self.msg_frame))
                .map(|w| self.info.msg_start + w.msg_offset)
        } else {
            None
        };

        let (sampled, _) =
            self.evaluator
                .sample_at(self.scene_frame, self.info.offset_x, self.info.offset_z);
        self.current_state = sampled;
        self.piston_fix = PistonRoomFixState::default();
        self.piston_array = PistonArrayRuntime::new();
        self.sync_camera_and_actors();
    }

    /// Returns the raw `.dds` light slice (`0..total_lights().min(DEMO_MAX_LIGHTS)`) in exact
    /// `.dds` slot order (`Point`, then `Spot`, then `Directional`) matching `DramaDemoMain`
    /// (`SLUS_202.28` `Event/demoview.c` `0x001b0f00` lines 444–551).
    pub fn dds_lights(&self) -> &[DemoLightState] {
        let total_lights = self
            .evaluator
            .script
            .header
            .total_lights()
            .min(DEMO_MAX_LIGHTS);
        &self.current_state.lights[..total_lights]
    }

    /// Returns all currently visible dynamic lights from the `.dds` light slots
    /// (`0..total_lights().min(DEMO_MAX_LIGHTS)`), preserving exact `.dds` slot order.
    pub fn active_lights(&self) -> impl Iterator<Item = &DemoLightState> {
        self.dds_lights().iter().filter(|l| l.visible)
    }

    /// Returns the primary active dynamic light from the `.dds` light slots (`0..DEMO_MAX_LIGHTS`),
    /// suitable for driving the stage spotlight / point light shader uniform.
    pub fn primary_active_light(&self) -> Option<&DemoLightState> {
        self.active_lights().next()
    }

    /// Returns the final player (`hhh_jms_pos` / `hhl_jms_pos` / `hll_jms_pos` / `lll_jms_pos` / `hhh_mar_pos` / `lll_mar_pos`)
    /// world position and yaw (`CharaSetPos` hand-off at cutscene completion).
    pub fn player_handoff_transform(&self) -> Option<(Vec3, f32)> {
        self.actors
            .iter()
            .find(|a| {
                a.anim_info
                    .map(|info| matches!(info.kind_id, 0x0100..=0x0103 | 0x0105..=0x0106))
                    .unwrap_or(false)
            })
            .map(|a| (a.position, a.yaw_radians))
    }
}

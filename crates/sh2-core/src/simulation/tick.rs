//! Fixed 60 Hz simulation stepping (`update`, `tick`) and combat collision column updates for
//! [`SimulationCore`].

use std::time::Duration;

use glam::Vec3;

use crate::animation::{AnimationStateKind, LocomotionAnimationSync};
use crate::locomotion::{LocomotionOutput, LocomotionState};

use super::{SimulationCore, JAMES_TIRED_BREATH_TRIGGER_FRAME};

impl SimulationCore {
    /// Advance real delta time and consume all ready 60 Hz simulation ticks.
    ///
    /// Returns the number of fixed ticks processed.
    pub fn update(&mut self, delta_time: Duration) -> u32 {
        self.clock.advance(delta_time);
        let mut ticks_processed = 0;

        while self.clock.step() {
            self.tick();
            ticks_processed += 1;
        }

        ticks_processed
    }

    /// Execute a single fixed 60 Hz simulation tick.
    pub fn tick(&mut self) {
        self.tick_counter += 1;
        self.prev_player_position = self.scenario.player_position;
        self.prev_player_yaw = self.scenario.player_yaw;

        // `SLUS_202.28` `GameMain` (`0x0020a860`, `gamemain.c:40`) calls `shPadSet()` before
        // `PlayableMain()` (`0x0020b3c0`, `gamemain.c:470,478`) -> `EventMain()` (`0x001a7810`)
        // -> `draw_main()` (`0x0019feb0`).
        //
        // Tick order parity (`SH2-491`): both `SLUS_202.28` (`draw_main` `0x0019feb0`,
        // `sh2gfw_drawloop_main.c:164,171`) and retail `sh2pc.exe` (`FUN_00476b40` `0x00476b40`,
        // `sh2pc_00470000.c:5268-5277`) update the PS2 camera FIRST using the start-of-tick
        // player pose (`vcPreSetCharaDataForCamera` `0x0026f780` / `FUN_00521d10` `0x00521d10`),
        // THEN execute `PlayerFunction()` (`0x0010ede0`, `Chacter/m3_play.c:4250`) inside
        // `sh2gfw_Exec_AnimeAndCollision()` (`0x0012e760`) -> `shCharacterExecFunctionAll()`
        // (`0x0011ea50`) / `FUN_0050b590` (`0x0050b590`) -> `FUN_00538c40` (`0x00538c40`).
        let through_door_active_pre_step = self.camera.is_through_door_active();
        if !self.demo_event_active {
            // 1. Poll and update gamepad state (`shPadSet` `0x0020a860`)
            self.input.update();

            // 2. Handle flashlight toggle (`LightSpotOnOffCheck` @ `SLUS_202.28` `0x001aad70`,
            //    `EventMain` `0x001a7810:264-268` / `LightSpotOnOffSet` `0x001aadd0`).
            if self.input.state.light_toggle_pressed
                && self.scenario.has_flashlight()
                && !self.scenario.flags.get(272)
            {
                let is_on = self.scenario.toggle_flashlight();
                self.flashlight_toggled_since_last_poll = Some(is_on);
            }
        }

        // 3. Update authentic PS2 camera with Search View (`L2` + right stick) and stage context
        //    BEFORE `PlayerFunction` mutates `player_position` / `player_yaw` (`sh2gfw_test_shcamera_main`
        //    `0x00174290` / `FUN_0047cba0` `0x0047cba0` -> `FUN_005193a0` `0x005193a0`).
        self.sync_search_view_and_tick_ps2_camera(1.0 / 60.0);

        // `SLUS_202.28` `vcMoveAndSetCamera` (`0x0019df50`) and all `vc*` camera functions make
        // zero `cl*` / `clCheckHitEyes` collision calls — authored `.cam` `lim_rd` rail volumes
        // already guarantee valid camera placement (clamping an authored rail against `.cld`
        // walls yanks alcove/doorway shots like `er01.cam` Record #1 onto James's body). Only
        // apply `.cld` ray clamping to the synthetic fallback chase camera when no `.cam` file
        // is loaded.
        if self.camera.cam_file.is_none() {
            let eye_target = self.scenario.player_position + Vec3::new(0.0, -1200.0, 0.0);
            let filter = crate::collision::RaycastFilter::default();
            self.camera.curr_snapshot.eye =
                self.collision
                    .clamp_camera(eye_target, self.camera.curr_snapshot.eye, &filter);
        }

        // 3b. Handle `R3`/`V` camera mode cycle (`SH2-93`, `SH2-451`) after the PS2 camera selects
        //     this tick's road so soft `.cam` `RoadType::Event`/`Effect` handoffs are synced
        //     before `cycle_mode_r3` evaluates `soft_event_road_index`, while still blocking
        //     cycling if `ThroughDoor` was active at tick entry.
        if !self.demo_event_active
            && !self.hurt_movement_locked
            && self.input.state.camera_mode_cycle_pressed
            && !through_door_active_pre_step
        {
            self.sync_cam_event_road_handoff_for_tick();
            self.modern_camera.cycle_mode_r3(
                &self.camera.curr_snapshot,
                self.scenario.character,
                self.scenario.player_position,
                self.scenario.player_yaw,
            );
        }

        // `SLUS_202.28` `PlayerFunction` (`0x0010ede0`, `Chacter/m3_play.c:4272-4305`):
        // When `sc->flag & 0x2000` (`SCNowDemoEventSwitch` `0x0011e730`) is set during a
        // cutscene/FMV, skip gameplay input, locomotion, animation, and `PlayerCheckSound`
        // (`0x00286000`), and zero fatigue (`_DAT_003c83f0`) + continuous-run timer (`_DAT_003c83d4`).
        let out = if self.demo_event_active {
            self.locomotion.stamina_frames = 0.0;
            self.locomotion.still_duration = 0.0;
            self.locomotion.continuous_run_duration = 0.0;
            self.tired_breath_triggered_since_last_poll = false;
            self.tired_breath_latch = false;
            self.footstep_triggered_since_last_poll = false;
            self.blood_footstep_triggered = false;
            self.last_locomotion
        } else {
            self.step_player_locomotion_and_animation()
        };

        // 4c. Step pocket flashlight sweep at 60 Hz
        self.flashlight_sweep.tick(
            self.scenario.player_position,
            self.scenario.player_yaw,
            false,
            &self.timing,
        );

        // 4d. Step Over-the-Shoulder 3D / First-Person rig, .cld spring-arm, and look-coupled aiming (`SH2-93`)
        //     after `PlayerFunction` so modern cameras track the updated player pose with zero lag.
        self.step_modern_camera_after_ps2_rail(&out);

        // 5. DualSense health heartbeat haptics
        if self.scenario.health <= 25.0 && self.tick_counter.is_multiple_of(40) {
            // Pulsate heartbeat through DualSense voice-coil haptics every 40 ticks (~0.66s)
            self.input.trigger_haptics(crate::input::HapticFeedback {
                heavy_rumble: 0.2,
                light_rumble: 0.0,
                heartbeat_pulse: 1.0,
                duration_ticks: 12,
            });
        }
    }

    fn step_player_locomotion_and_animation(&mut self) -> LocomotionOutput {
        // 4. Update character position and turning via authentic PS2 locomotion controller + SH2-93 camera bridge.
        // During `Hurt`/`Dying`/`Dead` (`lower_st == 0x19`, `m3_play_2d.c:1278,1949`), stick
        // locomotion is locked and motion comes strictly from `lower_damage` / `FUN_005594b0` recoil.
        let dt = 1.0 / 60.0;
        let out = if self.hurt_movement_locked {
            let recoil_delta = if let Some(ref mut recoil) = self.hurt_recoil {
                let d = recoil.step(dt);
                if recoil.is_finished() {
                    self.hurt_recoil = None;
                }
                d
            } else {
                Vec3::ZERO
            };
            let linear_speed = recoil_delta.length() / dt;
            LocomotionOutput {
                delta_position: recoil_delta,
                turn_speed_rad_per_sec: 0.0,
                state: LocomotionState::Stand,
                linear_speed,
                footstep_triggered: false,
                footstep_volume: 0.0,
            }
        } else {
            let (locomotion_in, is_tank) = self.prepare_locomotion_for_camera();
            self.locomotion
                .update(&locomotion_in, &mut self.scenario.player_yaw, dt, is_tank)
        };

        // Apply locomotion delta with collision wall pushback and floor sampling
        let desired_pos = self.scenario.player_position + out.delta_position;
        self.scenario.player_position = self.collision.resolve_character_movement_with_timer(
            self.scenario.player_position,
            desired_pos,
            &self.collision_config,
            &mut self.player_column.post_flag_timer,
        );
        if !self.collision.raw_floors.is_empty() {
            let p = self.scenario.player_position;
            let ray_start = Vec3::new(p.x, p.y - self.collision_config.max_step_up, p.z);
            let ray_end = Vec3::new(
                p.x,
                p.y + crate::collision::PLAYER_HEIGHT_RAY_DOWN_NORMAL,
                p.z,
            );
            if let Some(hit) = self.collision.check_hit_eyes_only_floor(ray_start, ray_end) {
                self.active_floor_material =
                    crate::collision::SurfaceMaterial::from_cld_material(hit.material);
                self.active_floor_cld_material = hit.material;
                self.active_floor_normal = hit.normal;
            } else {
                self.active_floor_normal = Vec3::new(0.0, -1.0, 0.0);
            }
        } else if let Some(sample) = self.collision.sample_floor_surface(
            self.scenario.player_position.x,
            self.scenario.player_position.z,
            self.scenario.player_position.y,
            self.collision_config.max_step_up,
            crate::collision::PLAYER_HEIGHT_RAY_DOWN_NORMAL,
        ) {
            self.active_floor_material = sample.surface;
            self.active_floor_cld_material = sample.raw_material;
            self.active_floor_normal = sample.normal;
        } else {
            self.active_floor_normal = Vec3::new(0.0, -1.0, 0.0);
        }
        if out.footstep_triggered {
            self.footstep_triggered_since_last_poll = true;
            self.blood_footstep_triggered = true;
        }
        let delta_mm = (self.scenario.player_position - self.prev_player_position).length();
        let is_running = matches!(
            out.state,
            LocomotionState::Run1
                | LocomotionState::Run2
                | LocomotionState::Run3
                | LocomotionState::StrafeLeftRun
                | LocomotionState::StrafeRightRun
        );
        self.scenario
            .playing_info
            .record_move_distance(delta_mm, is_running);
        if self.scenario.current_stage == 38 {
            self.scenario.playing_info.boat_clear_time += dt;
        }
        self.last_locomotion = out;

        // 4b. Synchronize character animation playback rate and gait phase with locomotion output (SH2-26 / 0x531a00)
        if !self.animation_locked {
            let cmd = LocomotionAnimationSync::resolve(
                self.animation.state(),
                &out,
                &self.locomotion_clips,
            );
            self.animation.apply_locomotion_command(cmd);
        } else {
            self.animation.set_playback_rate_scale(1.0);
        }

        // Fixed tick dt is 1/60s (approx 16.666 ms)
        self.animation.update(Duration::from_nanos(16_666_667));

        // 4b-ii. James exhausted heavy breathing (`PlayerCheckSoundUpper` `0x00284fd0` /
        // `sh2pc.exe` `FUN_0054a1d0`: SE `0x2B09` at volume `0.3` once per `TIRED_1` loop wrap
        // when relative frame >= `1`).
        if self.animation.state() == AnimationStateKind::Tired {
            let rel_frame = self.animation.relative_frame_offset().floor() as i32;
            if rel_frame < JAMES_TIRED_BREATH_TRIGGER_FRAME {
                self.tired_breath_latch = false;
            } else if !self.tired_breath_latch {
                self.tired_breath_triggered_since_last_poll = true;
                self.tired_breath_latch = true;
            }
        } else {
            self.tired_breath_latch = false;
        }
        out
    }

    /// Steps [`Self::player_column`] using `clPermitColumnExpansion` (`SLUS_202.28` `0x0013a750`
    /// / `sh2pc.exe` `FUN_00525160` `0x00525160`, `sh2pc_00520000.c:2959-2966`) for the current
    /// `RoomNameJms()` room index and syncs [`Self::collision_config`]'s radius to the converged
    /// `move_col.radius`.
    pub fn step_player_column_for_combat(
        &mut self,
        mode: crate::combat::CombatMode,
        weapon: crate::combat::WeaponGrip,
        extra_override_to_base: bool,
    ) {
        self.player_column.is_maria =
            self.scenario.character == crate::scenario::PlayableCharacter::Maria;
        let glb_crd = crate::campaign::room_name::room_id_glb_crd(&self.scenario.current_room)
            .unwrap_or_else(|| {
                crate::campaign::room_name::stage_glb_crd(self.scenario.current_stage)
            });
        let pos = self.scenario.player_position;
        let room_id = crate::campaign::room_name::room_name(pos.x, pos.z, glb_crd) as usize;
        let action = crate::collision::PlayerColumnAction::from_combat_state(mode, weapon);
        self.player_column.step_for_room(
            pos,
            self.scenario.player_yaw,
            action,
            room_id,
            extra_override_to_base,
        );
        if self.player_column.move_col.active {
            self.collision_config.radius = self.player_column.move_col.radius;
        }
    }
}

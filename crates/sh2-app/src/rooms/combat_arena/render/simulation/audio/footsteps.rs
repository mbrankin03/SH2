//! Listener acoustics, flashlight toggle SFX, footsteps, raise-dust / water-splash emission,
//! and James tired-breath SFX dispatch.

use crate::state::AppState;
use sh2_ui::menu::TestRoomKind;

pub(in super::super) fn update_listener_acoustics_and_footsteps(state: &mut AppState) {
    let p_pos = state.sim_core.scenario.player_position;
    let (listener_yaw, _listener_pitch) = state.sim_core.active_listener_yaw_pitch(1.0);
    let fwd = glam::Vec3::new(listener_yaw.sin(), 0.0, listener_yaw.cos());
    let is_interior_map = !matches!(
        state.active_test_room,
        TestRoomKind::ObservationDeck | TestRoomKind::SurfaceSfxTestRoom
    );
    let active_cam_record = state.sim_core.camera.cam_file.as_ref().and_then(|cam| {
        state
            .sim_core
            .camera
            .active_road_index
            .and_then(|idx| cam.records.get(idx))
            .or_else(|| cam.find_active_record([p_pos.x, p_pos.y, p_pos.z], 50.0))
    });
    if let Some(ref mut eng) = state.audio_engine {
        eng.set_listener_transform(p_pos, fwd);
        eng.update_room_acoustics_from_record(active_cam_record, is_interior_map);
    }
    if let Some(is_on) = state.sim_core.flashlight_toggled_since_last_poll.take() {
        if let (Some(eng), Some(bank)) = (state.audio_engine.as_mut(), state.audio_bank.as_ref()) {
            let _ = bank.play_flashlight_toggle(eng, is_on);
        }
    }
    if state.sim_core.footstep_triggered_since_last_poll {
        state.sim_core.footstep_triggered_since_last_poll = false;
        let is_running = state.sim_core.last_locomotion.state.is_running();
        if let (Some(eng), Some(bank)) = (state.audio_engine.as_mut(), state.audio_bank.as_mut()) {
            let _ = bank.play_footstep_for_cld_material(
                eng,
                state.active_maria,
                state.sim_core.active_floor_cld_material,
                is_running,
                state.sim_core.last_locomotion.footstep_volume,
            );
        }
        let room_id = sh2_core::campaign::room_name::room_name_for_stage_pos(
            state.sim_core.scenario.current_stage,
            p_pos.to_array(),
        );
        let room_0xb8_flag = state
            .sim_core
            .scenario
            .has_flag(sh2_core::lighting::RAISE_DUST_ROOM_0XB8_FLAG);
        // Kick up `Effect2/hh_class_raise_dust_phenomenon_00.c` (`0x0025b2e0`) airborne dust motes
        // on running footsteps ONLY in retail-whitelisted rooms (`sh2pc.exe` `FUN_004c7c10`
        // `0x004c7c10` + `HH_Class_Plural_Phenomenon_01` `0x004ebe46..0x004ec0b2`; `SLUS_202.28`
        // `0x0025aa30` + `0x00286ea0`), using exact `y - 50.0` (`0x0025aa30:221`) and
        // `[0.0, -2500.0, 0.0]` (`0x0037b490` / `0x0089e790`).
        if is_running
            && sh2_core::lighting::should_emit_raise_dust(room_id, p_pos.y, room_0xb8_flag)
        {
            let spawn_pos = p_pos
                + glam::Vec3::new(0.0, sh2_core::lighting::GROUND_IMPACT_FOOT_Y_OFFSET_MM, 0.0);
            let impact_vel =
                glam::Vec3::from_array(sh2_core::lighting::PLURAL_PHENOMENON_RAISE_DUST_VEL);
            state
                .dust_system
                .spawn_raise_dust(spawn_pos, impact_vel, p_pos.y);
        }
        // Emit `hh_class_water_pool_00.c` concentric ripples & `hh_class_water_splash_phenomenon_00.c`
        // 6-droplet radial splashes strictly per retail PC `sh2pc.exe` `FUN_004c7c10` (`0x004c7c10`)
        // + `HH_Class_Plural_Phenomenon_01` (`0x004ebc90..0x004ec120`; `SLUS_202.28` `0x00286ea0`).
        let floor_is_water =
            state.sim_core.active_floor_material == sh2_core::SurfaceMaterial::Water;
        // Retail PC `FUN_004c7c10` callers (`sh2pc_00540000.c:5791, 7240`) pass the two skeletal
        // foot-bone world positions (`0x18/0x14`, `0x1d/0x19`); individual L/R foot bone Y heights
        // are not plumbed into this path yet, so both args receive `p_pos.y` (affects room `0xab`'s
        // `<= -10.0 mm` gate only).
        let water_dispatch = sh2_core::effects::water_footstep_dispatch_for_room(
            room_id,
            floor_is_water,
            p_pos.y,
            p_pos.y,
            room_0xb8_flag,
        );
        if water_dispatch.pool_ripple_count > 0 || water_dispatch.emit_splash {
            // `HH_Class_Plural_Phenomenon_01` (`SLUS_202.28` `0x00286ea0:106-116`, `sh2pc.exe`
            // `0x004ebdbd..0x004ebe43`) posts `Water_Pool_00` (`0x29`/`0x2c`) on the floor plane
            // (without `HH_Effect_Object_WaterSplash_Impact_Post`'s `-50.0 mm` vertical splash
            // offset at `0x0025adc0:304`), so ripples lie flush on the puddle instead of floating
            // 54 mm above James's boots (`SH2-432`).
            for _ in 0..water_dispatch.pool_ripple_count {
                state.vfx.water_pools.spawn_ripple(p_pos, &mut state.fx_rng);
            }
            if water_dispatch.emit_splash {
                let splash_pos = p_pos
                    + glam::Vec3::new(
                        0.0,
                        super::super::super::vfx::WATER_SPLASH_IMPACT_Y_OFFSET_MM,
                        0.0,
                    );
                let impact_vel =
                    glam::Vec3::from_array(sh2_core::effects::WATER_FOOTSTEP_SPLASH_VEL_MM_S);
                state.vfx.water_splashes.spawn_footstep_splash(
                    splash_pos,
                    impact_vel,
                    &mut state.fx_rng,
                );
            }
        }
    }
    if state.sim_core.tired_breath_triggered_since_last_poll {
        state.sim_core.tired_breath_triggered_since_last_poll = false;
        if !state.active_maria {
            // Retail `SLUS_202.28` `shJamesSoundOn` (`0x00284380`) & `sh2pc.exe` `FUN_0054a1d0:6658`:
            // `SeCallPos(0x2B09, 0.3, &james.pos, 0)` (camera-distance attenuated & screen-space panned).
            let se_listener = sh2_audio::SeListenerContext {
                camera_pos: state.sim_core.active_camera_eye(1.0),
                player_pos: p_pos,
                wvs_matrix: state.sim_core.active_ps2_wvs_matrix(1.0),
                room_id: state.bgm_manager.room_id as u16,
            };
            let mut pool_actions = Vec::new();
            state.se_pool.call_pos(
                sh2_core::simulation::JAMES_TIRED_BREATH_VOLUME,
                sh2_core::simulation::SE_JAMES_TIRED_BREATH,
                Some(p_pos),
                0,
                &se_listener,
                &mut pool_actions,
            );
            crate::audio_dispatch::dispatch_se_pool_actions(state, &pool_actions);
        }
    }
}

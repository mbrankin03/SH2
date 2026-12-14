//! Continuous looping weapon SFX synchronization (Hyper Spray & Chainsaw, `SH2-282`).

use crate::state::AppState;

/// Per-frame parameters passed to [`step_campaign_chainsaw_sfx`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct CampaignChainsawStepParams {
    pub player_pos_mm: glam::Vec3,
    pub dt_secs: f32,
    pub attack_started_this_frame: bool,
    pub hit_this_frame: bool,
    pub paused: bool,
    pub enable_chainsaw_sound_fix: bool,
}

/// Pure helper that advances [`sh2_audio::ChainsawSoundController`] from live campaign /
/// Combat Arena player state (`ChainsawSoundFix.cpp`, `SH2-282`).
///
/// - When `params.paused` is `true`, resets the controller and emits zero volumes so idle/loop
///   handles stop cleanly.
/// - When the Chainsaw is active (`chainsaw_idle_vol.is_some()`) and the controller is
///   [`sh2_audio::ChainsawIdleState::Inactive`], starts the idle state machine (`0x2B24` ->
///   `0x1642` crossfade when `params.enable_chainsaw_sound_fix` is `true`, or immediate `0x1642`
///   loop in strict Vanilla mode).
pub(crate) fn step_campaign_chainsaw_sfx(
    controller: &mut sh2_audio::ChainsawSoundController,
    player: &sh2_core::combat::CombatController,
    params: CampaignChainsawStepParams,
) -> sh2_audio::ChainsawAudioOutput {
    if params.paused {
        controller.stop();
        return sh2_audio::ChainsawAudioOutput {
            idle_start_volume: 0.0,
            idle_loop_volume: 0.0,
            trigger_attack_sfx_volume: None,
            trigger_hit_sfx_volume: None,
            world_pos_mm: params.player_pos_mm,
        };
    }

    let desired = player.continuous_weapon_sfx();
    let weapon_volume = desired.chainsaw_idle_vol.unwrap_or(0.0);
    if weapon_volume >= sh2_audio::CHAINSAW_MIN_ACTIVE_VOLUME
        && matches!(
            controller.idle_state,
            sh2_audio::ChainsawIdleState::Inactive
        )
    {
        controller.start_idle(params.enable_chainsaw_sound_fix);
    }

    let attack_active = desired.chainsaw_attack_vol.is_some();
    let current_anim_frame = if params.attack_started_this_frame {
        0
    } else {
        player.anim_frame.max(0.0) as u32
    };
    let anim_speed_q11 = if player.mode == sh2_core::combat::CombatMode::Rebound {
        -2048
    } else {
        2048
    };

    controller.tick(sh2_audio::ChainsawTickInput {
        dt_secs: params.dt_secs,
        james_pos_mm: params.player_pos_mm,
        weapon_volume,
        attack_active,
        current_anim_frame,
        anim_speed_q11,
        hit_this_frame: params.hit_this_frame,
        enable_chainsaw_sound_fix: params.enable_chainsaw_sound_fix,
    })
}

/// Starts, volume-modulates, or stops continuous weapon SFX streams:
/// - Hyper Spray (`0x2b27` aerosol hiss, `SLUS_202.28` `Chacter/m3_play_efect.c:997-1007`) on its
///   tracked continuous loop.
/// - Chainsaw (`0x2b24` idle start, `0x1642` sliced idle loop, `0x2b25` attack rev, `0x2b26`
///   enemy hit) routed through [`AppState::chainsaw_sfx`] and
///   [`crate::audio_dispatch::dispatch_chainsaw_audio`] (`SH2-282`).
pub(crate) fn sync_continuous_weapon_sfx(
    state: &mut AppState,
    dt_secs: f32,
    chainsaw_attack_started: bool,
    chainsaw_hit: bool,
    paused: bool,
) {
    let desired = if paused {
        sh2_core::combat::ContinuousWeaponSfxState::default()
    } else {
        state.combat_arena.player.continuous_weapon_sfx()
    };

    let chainsaw_rebounding = state.combat_arena.player.weapon
        == sh2_core::combat::WeaponGrip::Chainsaw
        && state.combat_arena.player.mode == sh2_core::combat::CombatMode::Rebound;

    // 1. Hyper Spray continuous hiss (`0x2b27`).
    if let (Some(eng), Some(bank)) = (state.audio_engine.as_mut(), state.audio_bank.as_mut()) {
        if let Some(vol) = desired.hyper_spray_vol {
            let _ = bank.play_looping_se_id(eng, sh2_core::combat::SE_HYPER_SPRAY_SHOT, vol);
            bank.set_looping_se_volume(eng, sh2_core::combat::SE_HYPER_SPRAY_SHOT, vol);
        } else {
            bank.stop_looping_se_id(sh2_core::combat::SE_HYPER_SPRAY_SHOT);
        }
        if paused {
            bank.stop_spatial_se(sh2_audio::SE_CHAINSAW_ATTACK);
        }
    }

    // 2. Chainsaw spatialized audio (`0x2B24` / `0x1642` / `0x2B25` / `0x2B26`).
    let enable_chainsaw_sound_fix = state
        .menu_ctrl
        .options_menu
        .original_config
        .audio
        .enable_chainsaw_sound_fix;
    let player_pos = state.sim_core.scenario.player_position;
    let out = step_campaign_chainsaw_sfx(
        &mut state.chainsaw_sfx,
        &state.combat_arena.player,
        CampaignChainsawStepParams {
            player_pos_mm: player_pos,
            dt_secs,
            // Suppress attack rev trigger if a multi-tick catch-up frame both started a swing and
            // rebounded in the same render frame (`SLUS_202.28` `m3_play.c:1384`).
            attack_started_this_frame: chainsaw_attack_started && !chainsaw_rebounding,
            hit_this_frame: chainsaw_hit,
            paused,
            enable_chainsaw_sound_fix,
        },
    );
    crate::audio_dispatch::dispatch_chainsaw_audio(state, out, enable_chainsaw_sound_fix);
    if chainsaw_rebounding {
        // `SLUS_202.28` `m3_play.c:1384` & `sh2pc_00530000.c:2514`: `shSdSeStop(0x2b25)` after
        // dispatch so a multi-tick rebound frame never leaves the attack rev playing.
        if let Some(bank) = state.audio_bank.as_mut() {
            bank.stop_spatial_se(sh2_audio::SE_CHAINSAW_ATTACK);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{step_campaign_chainsaw_sfx, CampaignChainsawStepParams};
    use glam::Vec3;
    use sh2_audio::{ChainsawIdleState, ChainsawSoundController};
    use sh2_core::combat::{CombatController, CombatMode, WeaponGrip};

    #[test]
    fn campaign_chainsaw_transitions_idle_crossfade_attack_hit_and_pause() {
        let mut sfx = ChainsawSoundController::new();
        let mut player = CombatController::new(false, false);
        player.weapon = WeaponGrip::Chainsaw;
        player.mode = CombatMode::Ready;
        let base = CampaignChainsawStepParams {
            player_pos_mm: Vec3::new(100.0, 0.0, -250.0),
            dt_secs: 0.5,
            attack_started_this_frame: false,
            hit_this_frame: false,
            paused: false,
            enable_chainsaw_sound_fix: true,
        };

        // 1. Raising/readying Chainsaw starts `0x2B24` idle start at 0.7 volume.
        let out_start = step_campaign_chainsaw_sfx(&mut sfx, &player, base);
        assert!((out_start.idle_start_volume - 0.7).abs() < 1e-5);
        assert_eq!(out_start.idle_loop_volume, 0.0);
        assert!(matches!(
            sfx.idle_state,
            ChainsawIdleState::WaitingForLoopPoint { .. }
        ));

        // 2. After 1.0 s + 0.1 s crossfade, transitions to steady `0x1642` idle loop.
        let _ = step_campaign_chainsaw_sfx(
            &mut sfx,
            &player,
            CampaignChainsawStepParams {
                dt_secs: 0.6,
                ..base
            },
        );
        let out_loop = step_campaign_chainsaw_sfx(
            &mut sfx,
            &player,
            CampaignChainsawStepParams {
                dt_secs: 0.12,
                ..base
            },
        );
        assert_eq!(sfx.idle_state, ChainsawIdleState::Looping);
        assert_eq!(out_loop.idle_start_volume, 0.0);
        assert!((out_loop.idle_loop_volume - 0.7).abs() < 1e-5);

        // 3. Attack swing mutes `0x1642` loop, fires `0x2B25` once, and debounces `0x2B26` hit.
        player.mode = CombatMode::Swing;
        player.anim_frame = 0.5;
        let out_atk1 = step_campaign_chainsaw_sfx(
            &mut sfx,
            &player,
            CampaignChainsawStepParams {
                dt_secs: 1.0 / 60.0,
                attack_started_this_frame: true,
                hit_this_frame: true,
                ..base
            },
        );
        assert_eq!(out_atk1.idle_loop_volume, 0.0);
        assert_eq!(out_atk1.trigger_attack_sfx_volume, Some(0.7));
        assert_eq!(out_atk1.trigger_hit_sfx_volume, Some(1.0));

        player.anim_frame = 1.5;
        let out_atk2 = step_campaign_chainsaw_sfx(
            &mut sfx,
            &player,
            CampaignChainsawStepParams {
                dt_secs: 1.0 / 60.0,
                attack_started_this_frame: false,
                hit_this_frame: true,
                ..base
            },
        );
        assert_eq!(out_atk2.idle_loop_volume, 0.0);
        assert_eq!(out_atk2.trigger_attack_sfx_volume, None);
        assert_eq!(out_atk2.trigger_hit_sfx_volume, None);

        // 4. Pause cleanly stops & resets Chainsaw state machine.
        let out_pause = step_campaign_chainsaw_sfx(
            &mut sfx,
            &player,
            CampaignChainsawStepParams {
                dt_secs: 0.0,
                paused: true,
                ..base
            },
        );
        assert_eq!(sfx.idle_state, ChainsawIdleState::Inactive);
        assert_eq!(out_pause.idle_start_volume, 0.0);
        assert_eq!(out_pause.idle_loop_volume, 0.0);
        assert_eq!(out_pause.trigger_attack_sfx_volume, None);
        assert_eq!(out_pause.trigger_hit_sfx_volume, None);
    }

    #[test]
    fn campaign_chainsaw_vanilla_mode_skips_crossfade_and_keeps_idle_loop() {
        let mut sfx = ChainsawSoundController::new();
        let mut player = CombatController::new(false, false);
        player.weapon = WeaponGrip::Chainsaw;
        player.mode = CombatMode::Ready;

        let out = step_campaign_chainsaw_sfx(
            &mut sfx,
            &player,
            CampaignChainsawStepParams {
                player_pos_mm: Vec3::ZERO,
                dt_secs: 1.0 / 60.0,
                attack_started_this_frame: false,
                hit_this_frame: false,
                paused: false,
                enable_chainsaw_sound_fix: false,
            },
        );
        assert_eq!(sfx.idle_state, ChainsawIdleState::Looping);
        assert_eq!(out.idle_start_volume, 0.0);
        assert!((out.idle_loop_volume - 0.7).abs() < 1e-5);
    }
}

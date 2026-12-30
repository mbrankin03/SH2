//! Spatialized enemy SFX event dispatcher routing [`sh2_core::ai::EnemySfxEvent`] through
//! [`sh2_audio::SePoolManager`] (`enSoundCall` `0x00146cb0` / `enSoundCall3D` `0x00146ce0` /
//! `SeCallPosChange` `0x001926e0` / `enSoundStop` `0x00146d10`).

use super::{dispatch_se_pool_actions, sync_se_pool_3d_bank};
use crate::state::AppState;
use sh2_core::ai::{EnemySfxEvent, EnemySfxKind};

/// Routes a batch of per-tick enemy SFX events through [`AppState::se_pool`] using the active
/// PS2 listener transform (`camera_pos`, `player_pos`, `wvs_matrix`, `room_id`).
pub(crate) fn dispatch_enemy_sfx_events(
    state: &mut AppState,
    events: &[EnemySfxEvent],
    dt_secs: f32,
) {
    if events.is_empty() {
        return;
    }
    sync_se_pool_3d_bank(state);
    let listener = sh2_audio::SeListenerContext {
        camera_pos: state.sim_core.active_camera_eye(1.0),
        player_pos: state.sim_core.scenario.player_position,
        wvs_matrix: state.sim_core.active_ps2_wvs_matrix(1.0),
        room_id: state.bgm_manager.room_id as u16,
    };
    let mut actions = Vec::with_capacity(events.len());
    for ev in events {
        if ev.se_id == 0 {
            continue;
        }
        let pos = glam::Vec3::from_array(ev.pos_mm);
        match ev.kind {
            EnemySfxKind::Call => {
                let flags = u32::from(ev.is_3d);
                state.se_pool.call_pos_with_dt(
                    ev.volume,
                    ev.se_id,
                    Some(pos),
                    flags,
                    &listener,
                    dt_secs,
                    &mut actions,
                );
            }
            EnemySfxKind::PosChange => {
                state.se_pool.call_pos_change(
                    ev.volume,
                    ev.se_id,
                    Some(pos),
                    0,
                    &listener,
                    dt_secs,
                    &mut actions,
                );
            }
            EnemySfxKind::Stop => {
                state.se_pool.stop(ev.se_id, &mut actions);
            }
        }
        tracing::debug!(
            "[Enemy SFX] kind={:?} se_id=0x{:04X} ({}) vol={:.2} is_3d={} pos=[{:.0},{:.0},{:.0}]",
            ev.kind,
            ev.se_id,
            ev.se_id,
            ev.volume,
            ev.is_3d,
            ev.pos_mm[0],
            ev.pos_mm[1],
            ev.pos_mm[2],
        );
    }
    dispatch_se_pool_actions(state, &actions);
}

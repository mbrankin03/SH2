//! Post-tick AI dispatch helpers (tribe communication decay/broadcast, Mary moth swarm
//! spawn/escape/despawn, spray particles, pocket radio, and post-death camera timers).

use super::*;

impl AiSubsystem {
    /// Finalizes a simulation tick after all enemy FSMs have stepped (`enExecTask` `0x001413f0`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn finalize_update_tick(
        &mut self,
        player_pos: Vec3,
        radio_enabled: bool,
        force_moths_escape: bool,
        insects_despawn_all: bool,
        mary_swarm_spawn: Option<(Vec3, f32)>,
        dt: f32,
    ) {
        // Decay existing tribe alert TTLs at the PS2 30 Hz task rate (`enExecTask` `0x001413f0`
        // lines 272–282 / `sh2pc.exe` `FUN_004a8d70` `0x004a8d70` lines 6833–6844), then post
        // newly emitted alerts so same-frame listeners can observe them on the next tick.
        self.tribe_bus.tick_with_dt(dt);
        for &(radius, tribe_id, msg_type, pos, ttl) in &self.scratch_pending_tribe_posts {
            self.tribe_bus.post(radius, tribe_id, msg_type, pos, ttl);
        }

        if force_moths_escape && !insects_despawn_all {
            for e in &mut self.enemies {
                if let ActiveEnemy::RoomInsect(i) = &mut e.controller {
                    if matches!(i.state, InsectState::Approach | InsectState::Attack) {
                        i.state = InsectState::Escape;
                        i.sub_state = 0;
                    }
                }
            }
        }
        if insects_despawn_all {
            let had_insects = self
                .enemies
                .iter()
                .any(|e| matches!(e.controller, ActiveEnemy::RoomInsect(_)));
            self.enemies
                .retain(|e| !matches!(e.controller, ActiveEnemy::RoomInsect(_)));
            if had_insects
                && !self.pending_sfx_events.iter().any(|e| {
                    e.kind == crate::ai::sfx::EnemySfxKind::Stop
                        && e.se_id == crate::ai::sfx::SE_INSECT_BUZZ
                })
            {
                self.pending_sfx_events
                    .push(crate::ai::sfx::EnemySfxEvent::stop(
                        crate::ai::sfx::SE_INSECT_BUZZ,
                    ));
            }
            for e in &mut self.enemies {
                if let ActiveEnemy::MaryBoss(m) = &mut e.controller {
                    m.moth_swarm_active = false;
                }
            }
        } else if let Some((spawn_pos, spawn_yaw)) = mary_swarm_spawn {
            // `enBOSCtrlGenerate` (`0x00140090`): spawn RoomInsect swarm up to the 32-slot cap.
            let available_slots = 32usize.saturating_sub(self.enemies.len());
            for _ in 0..available_slots {
                let id = self.next_dynamic_id;
                self.next_dynamic_id = self.next_dynamic_id.wrapping_add(1);
                self.spawn_enemy(EnemySpecies::RoomInsect, id, spawn_pos, spawn_yaw);
            }
        }

        // Advance active Lying Figure poison-fog & Hyper Spray mist particles (`enEfctMovePoisonFog`
        // `0x0014eb70` / `enEfctMoveSpray` `0x0014fcb0`).
        self.spray_emitter.update(dt);

        // 3. Update Pocket Radio proximity static (`RadioNoise` `0x001ab300` & `enSetRadioVolume` `0x00143890`)
        self.step_radio_only(radio_enabled, player_pos, dt);

        // 4. Advance post-death enemy camera timers (`vcSetAllNpcDeadTimer` `SLUS_202.28` `0x001962a0`)
        self.step_camera_dead_timers(dt);
    }
}

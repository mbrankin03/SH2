//! Boss event consumption and unified transient runtime reset helpers for [`ScenarioState`].

use super::ScenarioState;
use crate::cutaway::CutawayOverlayEngine;
use crate::events::StageProgramRunner;

impl ScenarioState {
    /// Resets all transient per-session runtime state so QA Tour warps, New Game, Load Save,
    /// and Game Over exits never leak stale latches across encounters (`SH2-451`).
    ///
    /// Preserves authoritative `self.flags` AND `self.puzzle_state` (so Load Save snapshots and
    /// Dev Console warps never wipe randomized puzzle state mid-session), while clearing the legacy
    /// `event_flags` mirror, latched `boss_events`, `active_elevator`, `prog_runner`,
    /// `cutaway_overlay`, `event_main_sys_flags`, and restoring `can_quicksave = true`
    /// (`sh2pc.exe` `FUN_00408260` `0x00408315`: `DAT_0079b830 = 1`).
    ///
    /// Callers starting a clean non-save session (QA Tour stop load, `exit_room_to_menu`) reset
    /// `puzzle_state` explicitly, and callers owning `ap88_water_drain` and
    /// `CombatArena::delayed_hit_sfx_queue` / `pending_player_hit_impacts` reset those in lockstep.
    pub fn reset_transient_runtime(&mut self) {
        self.event_flags.clear();
        self.boss_events = crate::ai::AiBossEvents::default();
        self.active_elevator = None;
        self.prog_runner = StageProgramRunner::new();
        self.cutaway_overlay = CutawayOverlayEngine::new();
        self.event_main_sys_flags = 0;
        self.can_quicksave = true;
    }

    /// Consume boss completion signals from [`crate::ai::AiSubsystem::consume_boss_events`]
    /// into stage `EventFlags` and `Inventory` (e.g. PH stairwell siren clear + water drain,
    /// Dual PH Rust-Colored & Scarlet Eggs).
    pub fn apply_boss_events(&mut self, events: &crate::ai::AiBossEvents) {
        if events.first_tunnel_scu_defeated && !self.boss_events.first_tunnel_scu_defeated {
            // `enSCUCtrlDamage` (`SLUS_202.28` `0x00162bf0:1247`): `_DAT_01126434 |= 0x200` -> `flag(41)`.
            self.flags
                .set(crate::events::STG5_FLAG_FIRST_SCU_DEFEATED, true);
            self.event_flags
                .insert(crate::events::STG5_FLAG_FIRST_SCU_DEFEATED as u32);
            self.boss_events.first_tunnel_scu_defeated = true;
        }
        if events.ph_battle_end_started && !self.boss_events.ph_battle_end_started {
            // `enREDCtrlBattleEnd` case 0 (`SLUS_202.28` `0x0015eeb0:921`, `sh2pc_004c0000.c:444`):
            // `flag_work[4] |= 0x10000` -> `flag(144)` (`0x90`), which triggers Stage 12 `ev_prog[6]`
            // (`0x005962f0`: air-raid siren SE `0x2716` & `flag(145)`).
            self.set_flag(144);
            self.boss_events.ph_battle_end_started = true;
        }
        if events.ph_battle_end_complete && !self.boss_events.ph_battle_end_complete {
            // `enREDCtrlBattleEnd` case 9 (`SLUS_202.28` `0x0015eeb0:1016`, `sh2pc_004c0000.c:580`):
            // `flag_work[4] |= 0x40000` -> `flag(146)` (`0x92`), which triggers Stage 12 `ev_prog[7]`
            // (`0x00596310`: water drain SE `0x4a4f`/`0x3e95` & `flag(147)` -> `HH_Class_Water_30` drain).
            self.set_flag(146);
            self.boss_events.ph_battle_end_complete = true;
        }
        if events.flesh_lips_battle_cleared && !self.boss_events.flesh_lips_battle_cleared {
            // `stg_hospital_1fw_b.c` `EvAllTimeFunc` (`sh2pc.exe` `0x0058bece`, `ACT1_HOSPITAL_1FW_B_EVENT_LIST[3]`):
            // `flag(210)` (`0xd2`, `0x01f7a9f8 & 0x40000`) triggers `ev_prog #3` (`go_to_ura_a.dds`) -> `#4` (`go_to_ura_b.dds`).
            self.flags.set(210, true);
            self.event_flags.insert(210);
            self.boss_events.flesh_lips_battle_cleared = true;
        }
        if events.abstract_daddy_defeated && !self.boss_events.abstract_daddy_defeated {
            // `enPAPCtrlDown` (`SLUS_202.28` `0x0015baf0:1156`): `_DAT_01126458 |= 0x4000` -> `flag(334)`.
            // Automatically fires Stage 35 `STAGE_LABYRINTH_E_EV[4]` (`prog[4]`, `demo 68` `papa_agl`).
            self.set_flag(334);
            self.boss_events.abstract_daddy_defeated = true;
        }
        if events.eddie_room1_escaped && !self.boss_events.eddie_room1_escaped {
            // `enEDBCtrlEscape2` (`SLUS_202.28` `0x0014c2b0:1433`): `_DAT_0112645c |= 0x200000` -> `flag(373)`.
            // Automatically fires Stage 37 `STAGE_EDDIE_BOSS_EV[1]` (`prog[2]`, `demo 73`).
            self.set_flag(373);
            self.boss_events.eddie_room1_escaped = true;
        }
        if events.eddie_room2_dead && !self.boss_events.eddie_room2_dead {
            // `enEDBCtrlDead` (`SLUS_202.28` `0x0014c750:1531`): `_DAT_0112645c |= 0x400000` -> `flag(374)`.
            // Automatically fires Stage 37 `STAGE_EDDIE_BOSS_EV[3]` (`prog[4]`, `demo 75`).
            self.set_flag(374);
            self.boss_events.eddie_room2_dead = true;
        }
        if events.twin_ph_suicide_ready && !self.boss_events.twin_ph_suicide_ready {
            // `SLUS_202.28` `enONICtrlSuicide` (`Enemy/en_oni.c:1146`): `_DAT_0112646c |= 0x8` ->
            // `flag(483)` (`0x1e3`). Rust-colored & Scarlet Eggs (`72`/`73`) are picked up via
            // Stage 44 `#3`/`#4` (`0x005761a0`/`0x00576270`), not auto-granted here.
            self.set_flag(483);
            self.boss_events.twin_ph_suicide_ready = true;
        }
        if events.mary_phase1_cleared && !self.boss_events.mary_phase1_cleared {
            // `SLUS_202.28` `enBOSCtrlDead` Phase 1 (`Enemy/en_bos.c:600, 632`):
            // `_DAT_0112646c |= 0x4000000` -> `flag(506)` (`0x1fa`, triggers `STAGE_END_*_EV[7]` demo `87`).
            self.set_flag(506);
            self.boss_events.mary_phase1_cleared = true;
        }
        if events.mary_ending_triggered && !self.boss_events.mary_ending_triggered {
            // `SLUS_202.28` `enBOSCtrlDead` Phase 2 (`Enemy/en_bos.c:576`):
            // `_DAT_0112646c |= 0x10000000` -> `flag(508)` (`0x1fc`, triggers `STAGE_END_*_EV[8]` epilogue).
            self.set_flag(508);
            self.boss_events.mary_ending_triggered = true;
        }
    }
}

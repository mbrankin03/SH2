//! Retail PC Pause Menu Save / Quicksave Lock Gate (`sh2pc.exe` `DAT_0079b830` & `FUN_0044c630`).
//!
//! On retail PC (`sh2pc.exe`), the Pause Menu exposes entry `[2]` ("Save") which is gated by
//! `FUN_0044c630` (`0x0044c630`, 70 bytes; called from Pause Menu draw/navigation at
//! `sh2pc_00400000.c:1140, 1164, 1421, 1623, 1641, 3069, 3271, 3289, 4756, 4780`).
//!
//! `DAT_0079b830` (`.data` file offset `0x39b830`, initial `u32 = 1`) is a PC-only runtime lock
//! flag (`can_quicksave`). Complete 25-reference audit across `sh2pc.exe`:
//!
//! 1. **Initialization & Reset:**
//!    - `.data` `0x0079b830` (initial `1`)
//!    - `0x00408315` (`FUN_00408260`, Game Over / Return to Title / New Game reset): `= 1`
//! 2. **Pause Menu Gate (`FUN_0044c630`, `0x0044c630`):**
//!    - `0x0044c639`: if `DAT_01fb8117 != 0` (player dying/dead), writes `DAT_0079b830 = 0`
//!    - `0x0044c645..0x0044c663`: denies Save on [`QUICKSAVE_FORBIDDEN_STAGES`]
//!      (`playing.stage` `(char)DAT_01dbbf80` in `{27, 37, 48, 49, 50, 51, 52}`)
//!    - `0x0044c664`: returns `1` iff `DAT_0079b830 == 1`, else `0`
//! 3. **7 Stage Boss / Uninterruptible Sequence Lock Pairs (wired in `sh2-core`):**
//!    - Stage 12 (`stg_apart_e1f`, Blue Creek PH Boss):
//!      `0x00596076` (`ev_prog[5]` `demo 19` -> `0`), `0x00596365` (`ev_prog[7]` retreat -> `1`)
//!    - Stage 21 (`stg_hospital_rf`, Brookhaven Roof Ambush):
//!      `0x0058d0eb` (`ev_prog[6]` roof door locks -> `0`), `0x0058cb90` (`ev_prog[3]` `demo 35` -> `1`)
//!    - Stage 22 (`stg_hospital_1f_b`, Flesh Lips & Otherworld Transition):
//!      `0x0058b505` (`ev_prog[1]` `demo 40` -> `0`), `0x0058b922` (`ev_prog[4]` `demo 43` -> `1`)
//!    - Stage 34 (`stg_labyrinth_w`, Labyrinth Long Elevator Descent):
//!      `0x00583159` (`FUN_00582d60` descending -> `0`), `0x005831ba` (`FUN_00582d60` arrived -> `1`)
//!    - Stage 35 (`stg_labyrinth_e`, Abstract Daddy Boss):
//!      `0x00580c7f` (`ev_prog[3]` `demo 67` -> `0`), `0x00580fae` (`ev_prog[4]` `demo 68` -> `1`)
//!    - Stage 38 (`stg_lake`, Toluca Lake Rowboat Crossing):
//!      `0x0057dbff` (`ev_prog[1]` `demo 76` -> `0`), `0x0057dd27` (`ev_prog[2]` `demo 77` -> `1`)
//!    - Stage 44 (`stg_hotel_1f_b`, Twin Pyramid Head Boss):
//!      `0x00575f7b` (`ev_prog[1]` `demo 84` -> `0`), `0x005760e6` (`ev_prog[2]` `demo 85` -> `1`)
//!
//!    Note on unlock timing: Pause Menu entry is unconditionally suppressed during
//!    `CampaignPhase::DramaDemo` (`suppresses_gameplay_hotkeys_for_phase` in `sh2-app`), so
//!    `Stage 21 #3` (`demo 35`), `Stage 22 #4` (`demo 43`), and `Stage 35 #4` (`demo 68`) cannot
//!    open the Pause Menu mid-cutscene even though they emit `set_can_quicksave = Some(true)` on
//!    `ev_prog` handoff; `Stage 38 #2` (`demo 77`) and `Stage 44 #2` (`demo 85`) unlock in
//!    `apply_post_demo_stage_effects` alongside their post-cutscene entity/pose updates.
//! 4. **4 Transient Event-Subroutine Pairs (item pickup/use animations):**
//!    - `FUN_0048bef0` (`EventExecItem`: `0x0048bf20` -> `0`, `0x0048c18c` -> `1`)
//!    - `FUN_004a23a0` (`EvSubItemGet`: `0x004a240b` -> `0`, `0x004a23f1` -> `1`)
//!    - `FUN_004a2440` (`EvSubItemGetAndAnim`: `0x004a245d` -> `0`, `0x004a2619` -> `1`)
//!    - `FUN_004a33b0` (`EvSubItemUse0`: `0x004a3488` -> `0`, `0x004a33ce` -> `1`)
//!
//!    In the port, pause-menu entry is already suppressed whenever an active event/item coroutine
//!    locks gameplay (`StageProgramRunner::is_player_locked` / `EventMain` lock), so transient
//!    pickup/use windows cannot open the Pause Menu anyway and do not clobber boss locks.

/// Retail PC stage IDs on which `FUN_0044c630` (`sh2pc.exe` `0x0044c645..0x0044c665`)
/// unconditionally disables Pause Menu Save (`(char)DAT_01dbbf80` = `playing.stage`):
///
/// - `27` (`0x1b`): `stg_hospital_pass` (Brookhaven Hospital Basement PH chase with Maria)
/// - `37` (`0x25`): `stg_eddie_boss` (Meat Locker — Eddie Boss)
/// - `48` (`0x30`): `stg_end_recovery` (Final Boss — Leave)
/// - `49` (`0x31`): `stg_end_maria` (Final Boss — Maria)
/// - `50` (`0x32`): `stg_end_suicide` (Final Boss — In Water)
/// - `51` (`0x33`): `stg_end_rebirth` (Final Boss — Rebirth)
/// - `52` (`0x34`): `stg_end_dog` (Observation Room — Dog Ending)
pub const QUICKSAVE_FORBIDDEN_STAGES: [u16; 7] = [27, 37, 48, 49, 50, 51, 52];

/// Returns `true` if `stage_id` is unconditionally barred from Pause Menu Save by retail PC
/// `FUN_0044c630` (`sh2pc.exe` `0x0044c645..0x0044c665`).
#[must_use]
pub fn is_quicksave_forbidden_stage(stage_id: u16) -> bool {
    QUICKSAVE_FORBIDDEN_STAGES.contains(&stage_id)
}

/// Pure evaluation of retail PC `FUN_0044c630` (`sh2pc.exe` `0x0044c630`) composed with the
/// user-configurable `save_anywhere` Options toggle (`AppConfig::game.save_anywhere`).
///
/// - When `save_anywhere_enabled` is `false` (strict 1:1 PS2 mode), returns `false`.
/// - When `player_dying_or_dead` (`DAT_01fb8117 != 0`, `0x0044c639`) is `true`, returns `false`.
/// - When `stage_id` is in [`QUICKSAVE_FORBIDDEN_STAGES`], returns `false`.
/// - Otherwise returns `can_quicksave` (`DAT_0079b830 == 1`, `0x0044c664`).
#[must_use]
pub fn can_pause_quicksave(
    can_quicksave: bool,
    stage_id: u16,
    player_dying_or_dead: bool,
    save_anywhere_enabled: bool,
) -> bool {
    if !save_anywhere_enabled || player_dying_or_dead || is_quicksave_forbidden_stage(stage_id) {
        return false;
    }
    can_quicksave
}

/// Evaluates retail PC `FUN_0044c630` (`sh2pc.exe` `0x0044c630`) with its exact `DAT_01fb8117`
/// side effect (`0x0044c639`: clears `*can_quicksave = false` if `player_dying_or_dead` is `true`),
/// composed with the `save_anywhere_enabled` Options toggle.
#[must_use]
pub fn evaluate_pause_quicksave(
    can_quicksave: &mut bool,
    stage_id: u16,
    player_dying_or_dead: bool,
    save_anywhere_enabled: bool,
) -> bool {
    if player_dying_or_dead {
        // `sh2pc.exe` `FUN_0044c630` (`0x0044c639`): `if (DAT_01fb8117 != 0) DAT_0079b830 = 0;`
        *can_quicksave = false;
    }
    can_pause_quicksave(
        *can_quicksave,
        stage_id,
        player_dying_or_dead,
        save_anywhere_enabled,
    )
}

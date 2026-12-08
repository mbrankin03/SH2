use super::{compute_hard_audio_pause, should_tick_3d_room};
use crate::rooms::combat_arena::render::should_step_combat_arena_simulation;

#[test]
fn hard_audio_pause_truth_table_matches_retail_subscreen_and_modal_rules() {
    // 1. Normal active gameplay -> false (audio plays).
    assert!(!compute_hard_audio_pause(false, false, true, false, false));

    // 2. Title screen / non-game without modals -> false (title BGM / attract FMV plays).
    assert!(!compute_hard_audio_pause(false, false, false, false, false));

    // 3. Pause Menu open during gameplay (keyboard Esc or gamepad Start) -> true.
    assert!(compute_hard_audio_pause(false, false, true, true, false));

    // 4. Bug Reporter (F10) open during gameplay -> true.
    assert!(compute_hard_audio_pause(true, false, true, false, false));

    // 5. Bug Reporter (F10) open on Title Screen / Attract FMV / Credits FMV -> true.
    assert!(compute_hard_audio_pause(true, false, false, false, false));

    // 6. Dev Console open during gameplay or Title Screen -> true.
    assert!(compute_hard_audio_pause(false, true, true, false, false));
    assert!(compute_hard_audio_pause(false, true, false, false, false));

    // 7. Nested Bug Reporter (F10) over Pause Menu -> true, and closing F10 while
    //    Pause Menu remains open stays true (no premature unpause).
    assert!(compute_hard_audio_pause(true, false, true, true, false));
    assert!(compute_hard_audio_pause(false, false, true, true, false));

    // 8. In-game retail subscreens (`game_mode` 5..=9: Inventory, Map, Memo, Options, Save)
    //    do NOT set `pause_menu_open` -> false so `SeBgmManager` (`0x00194300`) ramps BGM
    //    toward 0.5 at ±dt/2.0 cleanly.
    assert!(!compute_hard_audio_pause(false, false, true, false, false));
    // Opening Bug Reporter (F10) over a retail subscreen -> true.
    assert!(compute_hard_audio_pause(true, false, true, false, false));

    // 9. Standalone `FmvViewer` room -> false normally (`fmv_viewer.is_paused` owns Space-pause),
    //    but true when Bug Reporter (F10) or Dev Console is open over it.
    assert!(!compute_hard_audio_pause(false, false, true, false, true));
    assert!(!compute_hard_audio_pause(false, false, true, true, true));
    assert!(compute_hard_audio_pause(true, false, true, false, true));
    assert!(compute_hard_audio_pause(false, true, true, false, true));
}

#[test]
fn sh2_277_title_menu_never_ticks_3d_room_or_combat_simulation() {
    // On Title Screen / Main Menu (`is_in_game == false`), 3D room dispatch and combat/footstep
    // simulation must stay disabled even when `!is_paused` so controller/stick movement on the
    // title menu never walks James around or triggers footsteps in the background.
    assert!(!should_tick_3d_room(false));
    assert!(should_tick_3d_room(true));

    assert!(!should_step_combat_arena_simulation(false, false));
    assert!(!should_step_combat_arena_simulation(true, false));
    assert!(!should_step_combat_arena_simulation(true, true));
    assert!(should_step_combat_arena_simulation(false, true));
}

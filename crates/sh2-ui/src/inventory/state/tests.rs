use super::*;
use crate::inventory::InventoryAction;
use crate::menu::{MenuNavAction, MenuSoundCue};

#[test]
fn test_inventory_command_window_mouse_fix_and_secret_weapons() {
    let mut inv = InventoryManager::new();
    inv.item_get_now(4); // Handgun
    inv.item_get_now(5); // Handgun bullets
    inv.item_get_now(16); // Chainsaw (SecretItem, still equippable!)
    inv.item_get_now(18); // Flashlight
    inv.item_get_now(19); // Radio
    inv.item_get_now(0x24); // Combinable puzzle item (sh2pc.exe FUN_0046a110 case 10: Use, Combine, Examine)

    let snap = InventoryPlayerSnapshot::default();
    let mut screen = InventoryScreen::new();
    screen.open(&inv);

    // Chainsaw (#16) must offer Equip & Examine, NOT Flashlight ON/OFF!
    assert_eq!(
        screen.commands_for_item(16, &inv, &snap),
        vec![ItemCommand::Equip, ItemCommand::Look]
    );
    // Flashlight (#18) offers ON, Examine; Radio (#19) offers OFF, Volume, Examine
    assert_eq!(
        screen.commands_for_item(18, &inv, &snap),
        vec![ItemCommand::TurnOn, ItemCommand::Look]
    );
    assert_eq!(
        screen.commands_for_item(19, &inv, &snap),
        vec![ItemCommand::TurnOff, ItemCommand::Volume, ItemCommand::Look]
    );

    // Open command window on combinable puzzle item (0x24) -> 3 options (Use, Combine, Examine)
    screen.selected_index = 5;
    screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    assert_eq!(screen.focus, InventoryFocus::CommandWindow);
    assert_eq!(screen.active_commands.len(), 3);
    assert_eq!(
        screen.active_commands,
        vec![ItemCommand::Use, ItemCommand::Combine, ItemCommand::Look]
    );

    // SH2:EE CommandWindowMouseFix 3-option hitboxes inside a 4:3 (640x480) viewport:
    // Retail PC `512x480` maps `y_448 -> y_448 + 16.0` (`FUN_004707b0:526`).
    let sx = 640.0 / 512.0;
    screen.handle_mouse_move(390.0 * sx, 75.0 + 16.0, 640.0, 480.0);
    assert_eq!(screen.command_index, 0);
    screen.handle_mouse_move(390.0 * sx, 100.0 + 16.0, 640.0, 480.0);
    assert_eq!(screen.command_index, 1);
    screen.handle_mouse_move(390.0 * sx, 128.0 + 16.0, 640.0, 480.0);
    assert_eq!(screen.command_index, 2);

    // Click row 1 (`Combine`) at y = 100 -> enters CombineTarget preserving command_index == 1
    let (cue, _) = screen.handle_mouse_click(390.0 * sx, 100.0 + 16.0, 640.0, 480.0, &inv, &snap);
    assert_eq!(cue, MenuSoundCue::Confirm);
    assert_eq!(screen.focus, InventoryFocus::CombineTarget);
    assert_eq!(screen.command_index, 1);

    // Mouse click while in `RadioVolume` exits cleanly back to `Carousel` without hitting corner buttons
    screen.focus = InventoryFocus::RadioVolume;
    let (vol_cue, vol_act) =
        screen.handle_mouse_click(60.0 * sx, 420.0 + 16.0, 640.0, 480.0, &inv, &snap);
    assert_eq!(vol_cue, MenuSoundCue::Confirm);
    assert_eq!(vol_act, InventoryAction::None);
    assert_eq!(screen.focus, InventoryFocus::Carousel);
}

#[test]
fn test_inventory_memo_gating_and_revolver_reload_action() {
    let mut inv = InventoryManager::new();
    inv.item_get_now(10); // Maria's Revolver
    inv.item_get_now(11); // Revolver bullets
    let snap = InventoryPlayerSnapshot {
        has_any_memo: false,
        ..Default::default()
    };
    let mut screen = InventoryScreen::new();
    screen.open(&inv);

    // Revolver bullets (#11) reload Revolver (#10)
    screen.handle_nav(MenuNavAction::Right, &inv, &snap);
    screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    let (_, action) = screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    assert_eq!(
        action,
        InventoryAction::ReloadFirearm {
            ammo_id: 11,
            firearm_id: 10,
        }
    );

    // CornerButton::Memo is gated when has_any_memo == false
    screen.focus = InventoryFocus::Corner(CornerButton::Memo);
    let (cue, memo_act) = screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    assert_eq!(cue, MenuSoundCue::Cancel);
    assert_eq!(memo_act, InventoryAction::None);
}

#[test]
fn test_sh2_152_retail_labels_non_combinable_mary_items_and_examine_pagination() {
    // Retail PC `sh2pc.exe` (`0x00472c20..0x00472c50`): `Options | Memo | Map`
    assert_eq!(
        CornerButton::ALL.map(|b| b.label()),
        ["Options", "Memo", "Map"]
    );
    // Retail `item_msg_e.mes` (`0x06`): `"Examine"`
    assert_eq!(ItemCommand::Look.label(), "Examine");

    let mut inv = InventoryManager::new();
    inv.item_get_now(20); // Photo of Mary (0x14)
    inv.item_get_now(21); // Letter from Mary (0x15)
    let snap = InventoryPlayerSnapshot::default();
    let mut screen = InventoryScreen::new();
    screen.open(&inv);

    // `sh2pc.exe` `FUN_0046a110` (`0x0046a110`): Photo & Letter expose `Use` + `Examine` ONLY (no `Combine`)
    assert_eq!(
        screen.commands_for_item(20, &inv, &snap),
        vec![ItemCommand::Use, ItemCommand::Look]
    );
    assert_eq!(
        screen.commands_for_item(21, &inv, &snap),
        vec![ItemCommand::Use, ItemCommand::Look]
    );

    // Select Photo of Mary (idx 0), Examine -> InlinePopup (`sh2pc.exe` `FUN_0046af30` `case 0xc`)
    screen.selected_index = 0;
    screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    screen.handle_nav(MenuNavAction::Down, &inv, &snap); // row 1 = Examine
    screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    assert_eq!(screen.focus, InventoryFocus::ExamineOverlay);
    assert_eq!(screen.examine_phase, ExaminePhase::InlinePopup);
    assert!(!screen.is_fullscreen_examine());
    for _ in 0..20 {
        screen.tick(1.0 / 30.0, &snap);
    }
    assert!((screen.examine_popup_rect[0] - EXAMINE_POPUP_OPEN_RECT[0]).abs() < 1.0);
    assert!((screen.examine_popup_rect[1] - EXAMINE_POPUP_OPEN_RECT[1]).abs() < 1.0);
    // Dismissing InlinePopup plays `case 0xd` vertical flip-collapse into the 4 px slit `(201,172)..(311,176)`
    let (close_cue, _) = screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    assert_eq!(close_cue, MenuSoundCue::Cancel);
    assert_eq!(screen.examine_phase, ExaminePhase::InlineClosing);
    for _ in 0..25 {
        screen.tick(1.0 / 30.0, &snap);
    }
    assert_eq!(screen.focus, InventoryFocus::Carousel);
    assert_eq!(screen.examine_popup_rect, EXAMINE_POPUP_DISMISS_SLIT_RECT);

    // Select Letter from Mary (idx 1), open CommandWindow, choose Examine -> 2-phase `examine_main`:
    // `0.5` s fade-out (`command_main` `0x001cf9e0:1053`) -> Phase 0 (`FullscreenInspect`, bright
    // image, fades in over `0.5` s) -> Confirm -> Phase 1 (`FullscreenReading`, dims `examine_rgb`
    // 128 -> 69 and paginates 4 `\x0c` pages) -> `0.5` s fade-out back to Carousel.
    screen.selected_index = 1;
    screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    assert_eq!(screen.focus, InventoryFocus::CommandWindow);
    screen.handle_nav(MenuNavAction::Down, &inv, &snap); // row 1 = Examine
    screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    assert_eq!(
        screen.fade_transition,
        InventoryFadeTransition::EnteringFullscreenExamine
    );
    for _ in 0..10 {
        screen.tick(0.06, &snap);
    }
    assert_eq!(screen.fade_transition, InventoryFadeTransition::None);
    assert_eq!(screen.focus, InventoryFocus::ExamineOverlay);
    assert_eq!(screen.examine_phase, ExaminePhase::FullscreenInspect);
    assert!((screen.examine_rgb - 128.0).abs() < 1e-3);

    // Confirm enters Phase 1 (`FullscreenReading`, page 0)
    let (cue0, _) = screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    assert_eq!(cue0, MenuSoundCue::Confirm);
    assert_eq!(screen.examine_phase, ExaminePhase::FullscreenReading);
    assert_eq!(screen.examine_page, 0);
    // Tick dims `examine_rgb` down to `69.0` (`0x45`) at `-300.0 * dt`
    for _ in 0..10 {
        screen.tick(0.05, &snap);
    }
    assert!((screen.examine_rgb - 69.0).abs() < 1e-3);

    for expected_page in 1..=3 {
        let (cue, _) = screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
        assert_eq!(cue, MenuSoundCue::Confirm);
        assert_eq!(screen.focus, InventoryFocus::ExamineOverlay);
        assert_eq!(screen.examine_page, expected_page);
    }
    // Final Confirm after page 3 triggers `0.5` s fade-out back to Carousel
    let (cue, _) = screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    assert_eq!(cue, MenuSoundCue::Cancel);
    assert_eq!(
        screen.fade_transition,
        InventoryFadeTransition::ExitingFullscreenExamine
    );
    for _ in 0..10 {
        screen.tick(0.06, &snap);
    }
    assert_eq!(screen.fade_transition, InventoryFadeTransition::None);
    assert_eq!(screen.focus, InventoryFocus::Carousel);
    assert_eq!(screen.examine_page, 0);

    // Confirming a bottom subscreen (`Options` / `Map` / `Memo`) fades out over `0.5` s before emitting the action
    screen.focus = InventoryFocus::Corner(CornerButton::Option);
    let (opt_cue, opt_act) = screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    assert_eq!(opt_cue, MenuSoundCue::Confirm);
    assert_eq!(opt_act, InventoryAction::None);
    assert_eq!(
        screen.fade_transition,
        InventoryFadeTransition::OpeningSubscreen(CornerButton::Option)
    );
    let mut deferred = None;
    for _ in 0..12 {
        if let Some(act) = screen.tick(0.05, &snap) {
            deferred = Some(act);
            break;
        }
    }
    assert_eq!(deferred, Some(InventoryAction::OpenOptions));
    assert_eq!(screen.fade_transition, InventoryFadeTransition::None);

    // Exiting Inventory (`Cancel` on Carousel) fades to black over `0.5` s then emits `InventoryAction::Close`
    screen.focus = InventoryFocus::Carousel;
    screen.screen_fade_alpha = 0.0;
    let (exit_cue, exit_act) = screen.handle_nav(MenuNavAction::Cancel, &inv, &snap);
    assert_eq!(exit_cue, MenuSoundCue::Cancel);
    assert_eq!(exit_act, InventoryAction::None);
    assert_eq!(
        screen.fade_transition,
        InventoryFadeTransition::ClosingToGameplay
    );
    let mut close_deferred = None;
    for _ in 0..12 {
        if let Some(act) = screen.tick(0.05, &snap) {
            close_deferred = Some(act);
            break;
        }
    }
    assert_eq!(close_deferred, Some(InventoryAction::Close));
    assert!(!screen.is_open);
    // Re-open for subsequent Carousel <-> Corner checks
    screen.open(&inv);
    screen.screen_fade_alpha = 0.0;

    // Mouse click during ExamineOverlay advances/closes pages instead of hitting corner buttons
    screen.focus = InventoryFocus::ExamineOverlay;
    screen.examine_phase = ExaminePhase::FullscreenReading;
    screen.examine_page = 0;
    let (mcue, mact) = screen.handle_mouse_click(60.0, 420.0, 512.0, 448.0, &inv, &snap);
    assert_eq!(mcue, MenuSoundCue::Confirm);
    assert_eq!(mact, InventoryAction::None);
    assert_eq!(screen.focus, InventoryFocus::ExamineOverlay);
    assert_eq!(screen.examine_page, 1);

    // Carousel Down -> center bottom button `Memo` (`sh2pc.exe` `0x00473fd9`) regardless of `has_any_memo`,
    // plus Left/Right wraparound across `Options | Memo | Map`
    screen.focus = InventoryFocus::Carousel;
    for has_memo in [false, true] {
        let s = InventoryPlayerSnapshot {
            has_any_memo: has_memo,
            ..Default::default()
        };
        screen.handle_nav(MenuNavAction::Down, &inv, &s);
        assert_eq!(screen.focus, InventoryFocus::Corner(CornerButton::Memo));
        screen.handle_nav(MenuNavAction::Left, &inv, &s);
        assert_eq!(screen.focus, InventoryFocus::Corner(CornerButton::Option));
        screen.handle_nav(MenuNavAction::Left, &inv, &s);
        assert_eq!(screen.focus, InventoryFocus::Corner(CornerButton::Map));
        screen.handle_nav(MenuNavAction::Right, &inv, &s);
        assert_eq!(screen.focus, InventoryFocus::Corner(CornerButton::Option));
        screen.handle_nav(MenuNavAction::Right, &inv, &s);
        assert_eq!(screen.focus, InventoryFocus::Corner(CornerButton::Memo));
        screen.handle_nav(MenuNavAction::Up, &inv, &s);
        assert_eq!(screen.focus, InventoryFocus::Carousel);
    }
    // 2-sided Wood Side Apartments coin (`0x33` Coin [Old Man] in retail PC `sh2pc_00460000.c:4874-4876`,
    // shifted `+3` from `SLUS_202.28` `0x2f..=0x31`) flips front (`0`) -> back (`1`) on first dismiss
    // and exits to Carousel on second dismiss.
    inv.item_get_now(0x33);
    screen.open(&inv);
    screen.screen_fade_alpha = 0.0;
    screen.selected_index = screen
        .owned_items
        .iter()
        .position(|&id| id == 0x33)
        .expect("coin 0x33 must be owned");
    screen.handle_nav(MenuNavAction::Right, &inv, &snap);
    // `SH2-318`: stepping Right kicks `carousel_anim_offset` to `+1.0` so the promoted right
    // neighbor glides leftward into center (`ofs + carousel_anim_offset` in `panels.rs`).
    assert!((screen.carousel_anim_offset - 1.0).abs() < 1e-4);
    assert!(screen.carousel_scroll_locked);
    for _ in 0..20 {
        screen.tick(1.0 / 30.0, &snap);
    }
    assert!(screen.carousel_anim_offset.abs() < 0.05);
    assert!(!screen.carousel_scroll_locked);
    screen.selected_index = screen
        .owned_items
        .iter()
        .position(|&id| id == 0x33)
        .expect("coin 0x33 must be owned");
    screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    screen.handle_nav(MenuNavAction::Down, &inv, &snap); // Examine
    screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    assert_eq!(screen.examine_coin_side, 0);
    for _ in 0..20 {
        screen.tick(1.0 / 30.0, &snap);
    }
    screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    for _ in 0..25 {
        screen.tick(1.0 / 30.0, &snap);
    }
    assert_eq!(screen.focus, InventoryFocus::ExamineOverlay);
    assert_eq!(screen.examine_coin_side, 1);
    screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    for _ in 0..25 {
        screen.tick(1.0 / 30.0, &snap);
    }
    assert_eq!(screen.focus, InventoryFocus::Carousel);
    assert_eq!(screen.examine_coin_side, 0);
}

#[test]
fn test_sh2_166_three_item_combine_toluca_prison_hatch() {
    // Toluca Prison Hatch: Horseshoe (62) + Lighter (63) + Wax doll (64) -> combo #96
    // (`SLUS_202.28` `combine_item_use` `0x001d38d0`, `otn_itemmain.c:1624-1656`).
    let mut inv = InventoryManager::new();
    inv.item_get_now(35); // Purple Bull key
    inv.item_get_now(36); // Lapis Eye key
    inv.item_get_now(62); // Horseshoe
    inv.item_get_now(63); // Lighter
    inv.item_get_now(64); // Wax doll

    let snap = InventoryPlayerSnapshot::default();
    let mut screen = InventoryScreen::new();
    screen.open(&inv);
    screen.screen_fade_alpha = 0.0;

    // Select Wax doll (64), open CommandWindow, choose Combine (row 1)
    let idx_wax = screen.owned_items.iter().position(|&id| id == 64).unwrap();
    let idx_shoe = screen.owned_items.iter().position(|&id| id == 62).unwrap();
    let idx_lighter = screen.owned_items.iter().position(|&id| id == 63).unwrap();
    screen.selected_index = idx_wax;
    screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    assert_eq!(screen.focus, InventoryFocus::CommandWindow);
    screen.handle_nav(MenuNavAction::Down, &inv, &snap); // Combine
    let (cue1, act1) = screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    assert_eq!(cue1, MenuSoundCue::Confirm);
    assert_eq!(act1, InventoryAction::None);
    assert_eq!(screen.focus, InventoryFocus::CombineTarget);
    assert_eq!(screen.combine_slots, [Some(64), None, None]);

    // Select 2nd item: Horseshoe (62) -> partial combo #94, must stage into combine_slots[1]
    // and stay in CombineTarget (NO softlock!).
    screen.selected_index = idx_shoe;
    let (cue2, act2) = screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    assert_eq!(cue2, MenuSoundCue::Confirm);
    assert_eq!(act2, InventoryAction::None);
    assert_eq!(screen.focus, InventoryFocus::CombineTarget);
    assert_eq!(screen.combine_slots, [Some(64), Some(62), None]);

    // Tick must preserve staged slot 1 while updating combine_fade
    screen.tick(1.0 / 30.0, &snap);
    assert_eq!(screen.combine_slots, [Some(64), Some(62), None]);

    // Select 3rd item: Lighter (63) -> completes 3-item combo #96!
    screen.selected_index = idx_lighter;
    let (cue3, act3) = screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    assert_eq!(cue3, MenuSoundCue::Confirm);
    assert_eq!(
        act3,
        InventoryAction::CombinedItems {
            first_id: 64,
            second_id: 62,
            third_id: Some(63),
            result_id: 96,
        }
    );
    assert_eq!(screen.active_combo_id, Some(96));
    assert_eq!(screen.focus, InventoryFocus::Carousel);
    assert_eq!(screen.combine_slots, [None, None, None]);

    // 2-item complete combo (Purple Bull 35 + Lapis Eye 36 -> 86) still completes in 2 steps
    let idx_bull = screen.owned_items.iter().position(|&id| id == 35).unwrap();
    let idx_lapis = screen.owned_items.iter().position(|&id| id == 36).unwrap();
    screen.selected_index = idx_bull;
    screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    screen.handle_nav(MenuNavAction::Down, &inv, &snap); // Combine
    screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    screen.selected_index = idx_lapis;
    let (cue_2, act_2) = screen.handle_nav(MenuNavAction::Confirm, &inv, &snap);
    assert_eq!(cue_2, MenuSoundCue::Confirm);
    assert_eq!(
        act_2,
        InventoryAction::CombinedItems {
            first_id: 35,
            second_id: 36,
            third_id: None,
            result_id: 86,
        }
    );

    // 3-item Prison Tablets (59 + 60 + 61 -> #92) when all 3 tablets are owned
    let mut inv_tab = InventoryManager::new();
    inv_tab.item_get_now(59); // Tablet of "The Oppressor"
    inv_tab.item_get_now(60); // Tablet of "Gluttonous Pig"
    inv_tab.item_get_now(61); // Tablet of "The Seductress"
    let mut tab_screen = InventoryScreen::new();
    tab_screen.open(&inv_tab);
    tab_screen.screen_fade_alpha = 0.0;
    let idx_59 = tab_screen
        .owned_items
        .iter()
        .position(|&id| id == 59)
        .unwrap();
    let idx_60 = tab_screen
        .owned_items
        .iter()
        .position(|&id| id == 60)
        .unwrap();
    let idx_61 = tab_screen
        .owned_items
        .iter()
        .position(|&id| id == 61)
        .unwrap();
    tab_screen.selected_index = idx_59;
    tab_screen.handle_nav(MenuNavAction::Confirm, &inv_tab, &snap);
    tab_screen.handle_nav(MenuNavAction::Down, &inv_tab, &snap); // Combine
    tab_screen.handle_nav(MenuNavAction::Confirm, &inv_tab, &snap);
    assert_eq!(tab_screen.focus, InventoryFocus::CombineTarget);
    tab_screen.selected_index = idx_60;
    let (tc2, ta2) = tab_screen.handle_nav(MenuNavAction::Confirm, &inv_tab, &snap);
    assert_eq!(tc2, MenuSoundCue::Confirm);
    assert_eq!(ta2, InventoryAction::None);
    assert_eq!(tab_screen.focus, InventoryFocus::CombineTarget);
    assert_eq!(tab_screen.combine_slots, [Some(59), Some(60), None]);
    tab_screen.selected_index = idx_61;
    let (tc3, ta3) = tab_screen.handle_nav(MenuNavAction::Confirm, &inv_tab, &snap);
    assert_eq!(tc3, MenuSoundCue::Confirm);
    assert_eq!(
        ta3,
        InventoryAction::CombinedItems {
            first_id: 59,
            second_id: 60,
            third_id: Some(61),
            result_id: 92,
        }
    );
    assert_eq!(tab_screen.active_combo_id, Some(92));

    // 2-item Prison Tablets (59 + 60 -> #89) completes in 2 steps when 3rd tablet is NOT owned
    let mut inv_tab2 = InventoryManager::new();
    inv_tab2.item_get_now(59);
    inv_tab2.item_get_now(60);
    let mut tab2_screen = InventoryScreen::new();
    tab2_screen.open(&inv_tab2);
    tab2_screen.screen_fade_alpha = 0.0;
    tab2_screen.selected_index = 0; // 59
    tab2_screen.handle_nav(MenuNavAction::Confirm, &inv_tab2, &snap);
    tab2_screen.handle_nav(MenuNavAction::Down, &inv_tab2, &snap); // Combine
    tab2_screen.handle_nav(MenuNavAction::Confirm, &inv_tab2, &snap);
    tab2_screen.selected_index = 1; // 60
    let (t2c, t2a) = tab2_screen.handle_nav(MenuNavAction::Confirm, &inv_tab2, &snap);
    assert_eq!(t2c, MenuSoundCue::Confirm);
    assert_eq!(
        t2a,
        InventoryAction::CombinedItems {
            first_id: 59,
            second_id: 60,
            third_id: None,
            result_id: 89,
        }
    );
}

#[test]
fn test_inventory_mouse_carousel_scroll_wide_command_hitbox_and_empty_row_guard() {
    let mut inv = InventoryManager::new();
    inv.give_raw(4, 1); // Handgun (idx 0)
    inv.give_raw(6, 1); // Shotgun (idx 1)
    inv.give_raw(14, 1); // Steel Pipe (idx 2, 2-command melee: [Equip, Examine])

    let snap = InventoryPlayerSnapshot::default();
    let mut screen = InventoryScreen::new();
    screen.open(&inv);
    screen.screen_fade_alpha = 0.0;
    assert_eq!(screen.selected_item_id(), Some(4));

    // 4:3 viewport (640x480): `ps2_x = mouse_x / sx`, `ps2_y = mouse_y - 16.0`
    let sx = 640.0 / 512.0;

    // Clicking right of center reticle (`x = 360 > 311`) scrolls carousel Right -> Shotgun (6)
    let (cue, act) = screen.handle_mouse_click(360.0 * sx, 224.0 + 16.0, 640.0, 480.0, &inv, &snap);
    assert_eq!(cue, MenuSoundCue::CursorMove);
    assert_eq!(act, InventoryAction::None);
    assert_eq!(screen.focus, InventoryFocus::Carousel);
    assert_eq!(screen.selected_item_id(), Some(6));
    for _ in 0..10 {
        screen.tick(1.0 / 30.0, &snap);
    }

    // Mouse wheel down (`steps > 0`) scrolls carousel Right -> Steel Pipe (14)
    let (w_cue, w_act) = screen.handle_mouse_wheel(1, &inv, &snap);
    assert_eq!(w_cue, MenuSoundCue::CursorMove);
    assert_eq!(w_act, InventoryAction::None);
    assert_eq!(screen.selected_item_id(), Some(14));
    for _ in 0..10 {
        screen.tick(1.0 / 30.0, &snap);
    }

    // Clicking left of center reticle (`x = 120 < 201`) scrolls carousel Left -> Shotgun (6)
    let (l_cue, _) = screen.handle_mouse_click(120.0 * sx, 224.0 + 16.0, 640.0, 480.0, &inv, &snap);
    assert_eq!(l_cue, MenuSoundCue::CursorMove);
    assert_eq!(screen.selected_item_id(), Some(6));
    for _ in 0..10 {
        screen.tick(1.0 / 30.0, &snap);
    }

    // Mouse wheel down back to Steel Pipe (14), then click center reticle (`x = 256`) -> CommandWindow
    screen.handle_mouse_wheel(1, &inv, &snap);
    assert_eq!(screen.selected_item_id(), Some(14));
    for _ in 0..10 {
        screen.tick(1.0 / 30.0, &snap);
    }
    let (c_cue, c_act) =
        screen.handle_mouse_click(256.0 * sx, 224.0 + 16.0, 640.0, 480.0, &inv, &snap);
    assert_eq!(c_cue, MenuSoundCue::Confirm);
    assert_eq!(c_act, InventoryAction::None);
    assert_eq!(screen.focus, InventoryFocus::CommandWindow);
    assert_eq!(
        screen.active_commands,
        vec![ItemCommand::Equip, ItemCommand::Look]
    );

    // Clicking empty 3rd row (`y = 128`) on a 2-command melee weapon must NOT confirm a stale command
    let (empty_cue, empty_act) =
        screen.handle_mouse_click(400.0 * sx, 128.0 + 16.0, 640.0, 480.0, &inv, &snap);
    assert_eq!(empty_cue, MenuSoundCue::None);
    assert_eq!(empty_act, InventoryAction::None);
    assert_eq!(screen.focus, InventoryFocus::CommandWindow);

    // Clicking right side of the rendered Command column (`x = 460`, inside `346..=486`) on row 0
    // confirms `EquipWeapon(14)` instead of cancelling!
    let (eq_cue, eq_act) =
        screen.handle_mouse_click(460.0 * sx, 75.0 + 16.0, 640.0, 480.0, &inv, &snap);
    assert_eq!(eq_cue, MenuSoundCue::Confirm);
    assert_eq!(eq_act, InventoryAction::EquipWeapon(14));
    assert_eq!(screen.focus, InventoryFocus::Carousel);
}

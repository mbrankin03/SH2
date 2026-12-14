//! SH2-303 regression tests for multi-page `ev_prog` messages and 1:1 PS2 `Yes/No` prompts
//! (`stage_apart_e3fw_msg_e.mes` `msg[3]` in `ap104` Laura key event, `EvSubQuestion` `0x004a2330`).

use sh2_assets::formats::mes::{DialogueMessage, MesLayoutOp, MesPageMeta, MessageTable};
use sh2_core::campaign::CampaignTickInput;

use super::super::apply_campaign_confirm_or_cancel;
use super::super::messages::CampaignMessageState;

fn laura_key_test_table() -> MessageTable {
    MessageTable {
        messages: vec![DialogueMessage {
            id: 0,
            pages: vec![
                "There's a key on the ground on\nthe other side of the bars.".to_owned(),
                "If I stretch my arm out, I just\nmight be able to reach it.".to_owned(),
                "Will you pick it up?".to_owned(),
            ],
            colored_pages: vec![
                vec![(
                    0,
                    "There's a key on the ground on\nthe other side of the bars.".to_owned(),
                )],
                vec![(
                    0,
                    "If I stretch my arm out, I just\nmight be able to reach it.".to_owned(),
                )],
                vec![(0, "Will you pick it up?".to_owned())],
            ],
            page_meta: vec![
                MesPageMeta::from_end_ctrl(0x1000, vec![]),
                MesPageMeta::from_end_ctrl(0x1000, vec![]),
                MesPageMeta::from_end_ctrl(
                    0x8000,
                    vec![MesLayoutOp::YesNoPrompt { default_no: false }],
                ),
            ],
            text: String::new(),
        }],
    }
}

#[test]
fn sh2_303_multipage_ev_prog_yes_no_advances_pages_and_routes_choice() {
    let mut msgs = CampaignMessageState::default();
    msgs.set_tables_for_test(8, laura_key_test_table(), MessageTable::default());
    msgs.apply_effects(8, false, Some(0), None, false, true);

    assert_eq!(
        msgs.active_page_text(),
        Some("There's a key on the ground on\nthe other side of the bars.")
    );
    assert_eq!(msgs.active_yes_no_selected(), None);

    // Page 0 -> Page 1: Confirm advances page without leaking `action_pressed` to `prog_runner`.
    let mut pending = CampaignTickInput::default();
    assert!(apply_campaign_confirm_or_cancel(
        &mut msgs,
        &mut pending,
        false,
        true,
        false
    ));
    assert!(!pending.action_pressed);
    assert!(!pending.cancel_pressed);
    assert_eq!(
        msgs.active_page_text(),
        Some("If I stretch my arm out, I just\nmight be able to reach it.")
    );
    assert_eq!(msgs.active_yes_no_selected(), None);

    // Page 1 -> Page 2 (`YesNoPrompt { default_no: false }` -> defaults to Yes = `0`).
    let mut pending = CampaignTickInput::default();
    assert!(apply_campaign_confirm_or_cancel(
        &mut msgs,
        &mut pending,
        false,
        true,
        false
    ));
    assert!(!pending.action_pressed);
    assert_eq!(msgs.active_page_text(), Some("Will you pick it up?"));
    assert_eq!(msgs.active_yes_no_selected(), Some(0));

    // Toggle Left/Right -> selects No (`1`), Confirm routes `cancel_pressed` (`PROG_KEY_B`).
    assert!(msgs.toggle_yes_no_selection());
    assert_eq!(msgs.active_yes_no_selected(), Some(1));
    let mut pending = CampaignTickInput::default();
    assert!(apply_campaign_confirm_or_cancel(
        &mut msgs,
        &mut pending,
        false,
        true,
        false
    ));
    assert!(pending.cancel_pressed);
    assert!(!pending.action_pressed);

    // Toggle back -> selects Yes (`0`), Confirm routes `action_pressed` (`PROG_KEY_A`).
    assert!(msgs.toggle_yes_no_selection());
    assert_eq!(msgs.active_yes_no_selected(), Some(0));
    let mut pending = CampaignTickInput::default();
    assert!(apply_campaign_confirm_or_cancel(
        &mut msgs,
        &mut pending,
        false,
        true,
        false
    ));
    assert!(pending.action_pressed);
    assert!(!pending.cancel_pressed);

    // Clearing message when `kagikeri.dds` starts removes the subtitle cleanly.
    msgs.apply_effects(8, false, None, None, true, false);
    assert_eq!(msgs.active_page_text(), None);
    assert_eq!(msgs.active_yes_no_selected(), None);
}

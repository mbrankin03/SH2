//! Interactive Developer Console GUI overlay, global playtest hotkeys (`F4`/`F6`/`F7`/`F8`/`F9`),
//! and checkpoint warper for `sh2-app`.
//!
//! Strictly gated behind `state.dev_console.enabled` (`Options -> Debug -> Developer Console & Cheats`
//! or `--dev`), keeping strict 1:1 Vanilla PS2 play completely untouched (`AGENTS.md` §3.4).

pub(crate) mod assists;
mod exec;
mod input;
pub(crate) mod qa_launcher;
mod render;

pub(crate) use assists::{resolve_dev_frame_dt, sync_dev_assists_to_combat};
pub(crate) use exec::{apply_dev_cheats_tick, execute_dev_command, warp_to_stage_raw};
pub(crate) use input::{handle_dev_console_key_event, handle_global_dev_hotkeys};
pub(crate) use qa_launcher::{
    handle_dev_console_gamepad, handle_dev_console_mouse_click, handle_dev_console_mouse_wheel,
    QaLauncherRuntime,
};
pub(crate) use render::{render_dev_console_if_open, DevConsoleSurface};

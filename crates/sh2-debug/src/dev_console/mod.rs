//! Interactive Developer Console GUI state machine, checkpoint browser, and playtest cheat manager.
//!
//! Pure UI-independent state in `sh2-debug` (`AGENTS.md` §1); rendered by `sh2-ui::dev_console`
//! and wired to live `AppState` in `sh2-app::dev_console_hud`.

pub mod cheats;
pub mod checkpoints;
pub mod commands;
pub mod save_pack;

pub use cheats::{DevCheatsState, DEV_SPEED_MULTIPLIERS};
pub use checkpoints::{
    find_checkpoint, CheckpointPreset, ACT_START_CHECKPOINT_IDS, PLAYTEST_CHECKPOINTS,
};
pub use commands::{parse_dev_command, DevCommand, COMMAND_HELP, HOTKEY_HELP};
pub use save_pack::{
    build_checkpoint_save_snapshot, generate_act_start_save_pack, generate_checkpoint_save_pack,
};

/// Active tab inside the Developer Console GUI (`[Tab]` or `1`/`2`/`3`/`4` when input is empty).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DevConsoleTab {
    /// Curated 24 story checkpoints spanning Act 1, Act 2, Bosses, and Born From a Wish.
    #[default]
    Checkpoints,
    /// Full 1..=58 retail stage warper list.
    Stages,
    /// Full command reference and global hotkey cheat-sheet.
    Commands,
    /// In-game QA Launcher for Tours, F10 Repro Queues, Speed Assists, and Sweeps (`SH2-383`).
    QaLauncher,
}

impl DevConsoleTab {
    /// Cycles to the next tab (`Checkpoints -> Stages -> Commands -> QaLauncher -> Checkpoints`).
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Checkpoints => Self::Stages,
            Self::Stages => Self::Commands,
            Self::Commands => Self::QaLauncher,
            Self::QaLauncher => Self::Checkpoints,
        }
    }

    /// Cycles to the previous tab (`Checkpoints -> QaLauncher -> Commands -> Stages -> Checkpoints`).
    #[must_use]
    pub const fn prev(self) -> Self {
        match self {
            Self::Checkpoints => Self::QaLauncher,
            Self::Stages => Self::Checkpoints,
            Self::Commands => Self::Stages,
            Self::QaLauncher => Self::Commands,
        }
    }

    /// Display title for the tab bar.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Checkpoints => "CHECKPOINTS",
            Self::Stages => "STAGES (1-58)",
            Self::Commands => "COMMANDS & HOTKEYS",
            Self::QaLauncher => "QA LAUNCHER",
        }
    }
}

/// Maximum number of log lines retained in the console output ring.
pub const MAX_CONSOLE_LOG_LINES: usize = 32;

/// Maximum number of previously executed commands retained in [`DevConsoleState::history`]
/// (modern developer tool cache with no PS2 counterpart, `SH2-294`).
pub const MAX_CONSOLE_HISTORY: usize = 128;

/// Interactive Developer Console state owned by `AppState`.
#[derive(Debug, Clone)]
pub struct DevConsoleState {
    /// Whether the Developer Console & cheat hotkeys are enabled (gated by `Options -> Debug` or `--dev`).
    pub enabled: bool,
    /// Whether the GUI overlay is currently open and capturing keyboard input.
    pub is_open: bool,
    /// Active GUI tab.
    pub active_tab: DevConsoleTab,
    /// Selected row index on the active tab (`0..list_len`).
    pub selected_index: usize,
    /// Scroll offset (top visible row) on the active tab.
    pub scroll_offset: usize,
    /// Active command-line text input buffer.
    pub input_buffer: String,
    /// Previously executed commands (most recent last).
    pub history: Vec<String>,
    /// Cursor into `history` when pressing Up/Down while typing.
    pub history_cursor: Option<usize>,
    /// Output log lines displayed at the bottom of the GUI.
    pub output_log: Vec<String>,
    /// Live cheat flags (`noclip`, `god_mode`, `speed_multiplier`, `free_cam`).
    pub cheats: DevCheatsState,
    /// Monotonic revision counter bumped on any visual state change so `sh2-app` only re-rasterizes when dirty.
    pub dirty_revision: u64,
}

impl DevConsoleState {
    /// Creates a new [`DevConsoleState`] with `enabled` matching `DebugOptions::enable_dev_console || cli.enable_dev_console`.
    #[must_use]
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            is_open: false,
            active_tab: DevConsoleTab::Checkpoints,
            selected_index: 0,
            scroll_offset: 0,
            input_buffer: String::new(),
            history: Vec::new(),
            history_cursor: None,
            output_log: vec![
                "SH2 Developer Console ready. Pick a checkpoint/stage or type a command (e.g. 'help').".to_string(),
            ],
            cheats: DevCheatsState::default(),
            dirty_revision: 1,
        }
    }

    /// Enables or disables developer console & cheat access; disabling closes the GUI and resets cheats.
    pub fn set_enabled(&mut self, enabled: bool) {
        if self.enabled != enabled {
            self.enabled = enabled;
            if !enabled {
                self.is_open = false;
                self.cheats.reset_to_vanilla();
            }
            self.mark_dirty();
        }
    }

    /// Toggles the console overlay open/closed (only when `enabled` is true).
    pub fn toggle_open(&mut self) -> bool {
        if !self.enabled {
            return false;
        }
        self.is_open = !self.is_open;
        self.mark_dirty();
        self.is_open
    }

    /// Switches to `tab`, resetting selection/scroll to 0.
    pub fn set_tab(&mut self, tab: DevConsoleTab) {
        if self.active_tab != tab {
            self.active_tab = tab;
            self.selected_index = 0;
            self.scroll_offset = 0;
            self.mark_dirty();
        }
    }

    /// Cycles to the next GUI tab.
    pub fn cycle_tab(&mut self) {
        self.set_tab(self.active_tab.next());
    }

    /// Cycles to the previous GUI tab.
    pub fn cycle_tab_prev(&mut self) {
        self.set_tab(self.active_tab.prev());
    }

    /// Number of selectable rows on the active tab (`QaLauncher` rows are supplied dynamically).
    #[must_use]
    pub fn current_list_len(&self) -> usize {
        match self.active_tab {
            DevConsoleTab::Checkpoints => PLAYTEST_CHECKPOINTS.len(),
            DevConsoleTab::Stages => 58,
            DevConsoleTab::Commands => COMMAND_HELP.len(),
            DevConsoleTab::QaLauncher => 0,
        }
    }

    /// Moves the selection cursor by `delta` (`-1` up, `+1` down) and updates `scroll_offset`
    /// for a viewport of `visible_rows`.
    pub fn move_selection(&mut self, delta: isize, visible_rows: usize) {
        let len = self.current_list_len();
        self.move_selection_with_len(delta, visible_rows, len);
    }

    /// Moves the selection cursor by `delta` within a dynamic `list_len` (used by `QaLauncher`).
    pub fn move_selection_with_len(&mut self, delta: isize, visible_rows: usize, list_len: usize) {
        if list_len == 0 {
            self.selected_index = 0;
            self.scroll_offset = 0;
            return;
        }
        let clamped_cur = self.selected_index.min(list_len.saturating_sub(1));
        let next = (clamped_cur as isize + delta).rem_euclid(list_len as isize) as usize;
        self.selected_index = next;
        let vis = visible_rows.max(1);
        if self.selected_index < self.scroll_offset {
            self.scroll_offset = self.selected_index;
        } else if self.selected_index >= self.scroll_offset + vis {
            self.scroll_offset = self.selected_index + 1 - vis;
        }
        self.mark_dirty();
    }

    /// Clamps `selected_index` and `scroll_offset` to fit a dynamic `list_len`.
    pub fn clamp_selection(&mut self, list_len: usize, visible_rows: usize) {
        if list_len == 0 {
            self.selected_index = 0;
            self.scroll_offset = 0;
            return;
        }
        let vis = visible_rows.max(1);
        if self.selected_index >= list_len {
            self.selected_index = list_len - 1;
        }
        if self.selected_index < self.scroll_offset {
            self.scroll_offset = self.selected_index;
        } else if self.selected_index >= self.scroll_offset + vis {
            self.scroll_offset = self.selected_index + 1 - vis;
        }
    }

    /// Appends a printable ASCII character to the command input buffer.
    pub fn push_char(&mut self, ch: char) {
        if ch.is_ascii() && !ch.is_ascii_control() && self.input_buffer.len() < 96 {
            self.input_buffer.push(ch);
            self.history_cursor = None;
            self.mark_dirty();
        }
    }

    /// Removes the last character from the command input buffer.
    pub fn backspace(&mut self) {
        if self.input_buffer.pop().is_some() {
            self.history_cursor = None;
            self.mark_dirty();
        }
    }

    /// Appends a status/response line to the console output log.
    pub fn push_log(&mut self, msg: impl Into<String>) {
        self.output_log.push(msg.into());
        if self.output_log.len() > MAX_CONSOLE_LOG_LINES {
            let excess = self.output_log.len() - MAX_CONSOLE_LOG_LINES;
            self.output_log.drain(0..excess);
        }
        self.mark_dirty();
    }

    /// Submits either the typed `input_buffer` command OR activates the highlighted GUI row
    /// when `input_buffer` is empty.
    pub fn submit(&mut self) -> Option<Result<DevCommand, String>> {
        if !self.input_buffer.trim().is_empty() {
            let raw = self.input_buffer.trim().to_string();
            self.input_buffer.clear();
            self.history_cursor = None;
            if self.history.last().map(String::as_str) != Some(raw.as_str()) {
                self.history.push(raw.clone());
                if self.history.len() > MAX_CONSOLE_HISTORY {
                    let excess = self.history.len() - MAX_CONSOLE_HISTORY;
                    self.history.drain(0..excess);
                }
            }
            self.push_log(format!("> {raw}"));
            return Some(parse_dev_command(&raw));
        }

        match self.active_tab {
            DevConsoleTab::Checkpoints => PLAYTEST_CHECKPOINTS
                .get(self.selected_index)
                .map(|cp| Ok(DevCommand::Checkpoint(cp.id.to_string()))),
            DevConsoleTab::Stages => {
                let stage_id = (self.selected_index + 1).clamp(1, 58) as u16;
                Some(Ok(DevCommand::WarpStage {
                    stage_id,
                    pos_override: None,
                }))
            }
            DevConsoleTab::Commands => Some(Ok(DevCommand::Help)),
            DevConsoleTab::QaLauncher => None,
        }
    }

    /// Bumps `dirty_revision` so `sh2-app` re-rasterizes the console overlay.
    pub fn mark_dirty(&mut self) {
        self.dirty_revision = self.dirty_revision.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_console_cannot_open_and_resets_cheats() {
        let mut c = DevConsoleState::new(false);
        assert!(!c.toggle_open());
        assert!(!c.is_open);

        c.set_enabled(true);
        assert!(c.toggle_open());
        c.cheats.god_mode = true;
        c.set_enabled(false);
        assert!(!c.is_open);
        assert!(!c.cheats.god_mode);
    }

    #[test]
    fn empty_submit_activates_selected_checkpoint_or_stage() {
        let mut c = DevConsoleState::new(true);
        c.move_selection(4, 10); // index 4 = woodside-1f
        let cmd = c.submit().unwrap().unwrap();
        assert_eq!(cmd, DevCommand::Checkpoint("woodside-1f".to_string()));

        c.set_tab(DevConsoleTab::Stages);
        c.move_selection(17, 10); // index 17 = Stage 18 (Hospital 1F)
        let cmd = c.submit().unwrap().unwrap();
        assert_eq!(
            cmd,
            DevCommand::WarpStage {
                stage_id: 18,
                pos_override: None
            }
        );
    }

    #[test]
    fn dev_console_history_caps_at_max_console_history() {
        let mut c = DevConsoleState::new(true);
        for i in 0..(MAX_CONSOLE_HISTORY + 32) {
            c.input_buffer = format!("cmd_{i}");
            let _ = c.submit();
        }
        assert_eq!(c.history.len(), MAX_CONSOLE_HISTORY);
        assert_eq!(c.history.first().map(String::as_str), Some("cmd_32"));
        assert_eq!(
            c.history.last().map(String::as_str),
            Some(format!("cmd_{}", MAX_CONSOLE_HISTORY + 31).as_str())
        );
    }
}

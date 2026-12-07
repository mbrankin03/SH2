//! Gameplay difficulty, language, and PS2 Extra Options enum types.

use serde::{Deserialize, Serialize};

/// Default PS2 brightness level (`PlayingInfoColdInit` `0x0020a680`, `DAT_0122b386 = 3`).
pub const PS2_DEFAULT_BRIGHTNESS_LEVEL: u8 = 3;

/// Maximum PS2 brightness level (`bright_main` `0x00212ec0`, range `0..=7`).
pub const PS2_MAX_BRIGHTNESS_LEVEL: u8 = 7;

/// Retail PC brightness multiplier LUT for `level = 0..=7` (`sh2pc.exe` `FUN_0047b770` `0x0047b770`).
pub const PS2_BRIGHTNESS_MULTIPLIERS: [f32; 8] = [0.5, 0.6, 0.7, 1.0, 1.2, 1.4, 1.7, 2.0];

/// Game action difficulty level (`sh2pc.exe` `DAT_01dbbff4` / `titleGetBattleLevelFromCursor`
/// `0x00495b70`: `0 = Beginner`, `1 = Easy`, `2 = Normal`, `3 = Hard`).
///
/// Prototype drift: Jul 13, 2001 `SLUS_202.28` (`0x001c2a40`) only exposes 3 levels
/// (`Easy = 1`, `Normal = 2`, `Hard = 3`); retail PS2 & PC add `Beginner = 0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ActionDifficulty {
    /// Retail code `0` (`sh2pc.exe` `0x00495b70`, cursor row 4).
    Beginner,
    /// Retail code `1` (`SLUS_202.28` `0x001c2a40` / `sh2pc.exe` `0x00495b70`, cursor row 3).
    Easy,
    /// Retail code `2` (default in `PlayingInfoColdInit` `0x0020a680`, cursor row 2).
    #[default]
    Normal,
    /// Retail code `3` (`SLUS_202.28` `0x001c2a40` / `sh2pc.exe` `0x00495b70`, cursor row 1).
    Hard,
}

impl ActionDifficulty {
    /// Retail numeric code (`DAT_01dbbff4`: `0 = Beginner`, `1 = Easy`, `2 = Normal`, `3 = Hard`).
    #[must_use]
    pub const fn to_retail_code(self) -> u8 {
        match self {
            Self::Beginner => 0,
            Self::Easy => 1,
            Self::Normal => 2,
            Self::Hard => 3,
        }
    }

    /// Decodes a retail numeric code (`DAT_01dbbff4`) into [`ActionDifficulty`].
    #[must_use]
    pub const fn from_retail_code(code: u8) -> Self {
        match code {
            0 => Self::Beginner,
            1 => Self::Easy,
            3 => Self::Hard,
            _ => Self::Normal,
        }
    }

    /// User-facing label.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Beginner => "Beginner",
            Self::Easy => "Easy",
            Self::Normal => "Normal",
            Self::Hard => "Hard",
        }
    }

    /// Cycle to next difficulty (`Beginner -> Easy -> Normal -> Hard -> Beginner`).
    pub fn next(&self) -> Self {
        match self {
            Self::Beginner => Self::Easy,
            Self::Easy => Self::Normal,
            Self::Normal => Self::Hard,
            Self::Hard => Self::Beginner,
        }
    }

    /// Cycle to previous difficulty (`Beginner -> Hard -> Normal -> Easy -> Beginner`).
    pub fn prev(&self) -> Self {
        match self {
            Self::Beginner => Self::Hard,
            Self::Easy => Self::Beginner,
            Self::Normal => Self::Easy,
            Self::Hard => Self::Normal,
        }
    }
}

/// Game riddle difficulty level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RiddleDifficulty {
    Easy,
    #[default]
    Normal,
    Hard,
    Extra,
}

impl RiddleDifficulty {
    /// User-facing label.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Easy => "Easy",
            Self::Normal => "Normal",
            Self::Hard => "Hard",
            Self::Extra => "Extra",
        }
    }

    /// Cycle to next riddle difficulty.
    pub fn next(&self) -> Self {
        match self {
            Self::Easy => Self::Normal,
            Self::Normal => Self::Hard,
            Self::Hard => Self::Extra,
            Self::Extra => Self::Easy,
        }
    }

    /// Cycle to previous riddle difficulty.
    pub fn prev(&self) -> Self {
        match self {
            Self::Easy => Self::Extra,
            Self::Normal => Self::Easy,
            Self::Hard => Self::Normal,
            Self::Extra => Self::Hard,
        }
    }
}

/// Subtitle language options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GameLanguage {
    #[default]
    English,
    Japanese,
    French,
    German,
    Italian,
    Spanish,
}

impl GameLanguage {
    /// Return single-letter code used in SH2 file naming (e.g. `start01e.tex`).
    pub fn code(&self) -> char {
        match self {
            Self::English => 'e',
            Self::Japanese => 'j',
            Self::French => 'f',
            Self::German => 'g',
            Self::Italian => 'i',
            Self::Spanish => 's',
        }
    }

    /// User-facing label.
    pub fn label(&self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Japanese => "Japanese",
            Self::French => "French",
            Self::German => "German",
            Self::Italian => "Italian",
            Self::Spanish => "Spanish",
        }
    }

    /// Cycle to next language.
    pub fn next(&self) -> Self {
        match self {
            Self::English => Self::Japanese,
            Self::Japanese => Self::French,
            Self::French => Self::German,
            Self::German => Self::Italian,
            Self::Italian => Self::Spanish,
            Self::Spanish => Self::English,
        }
    }

    /// Cycle to previous language.
    pub fn prev(&self) -> Self {
        match self {
            Self::English => Self::Spanish,
            Self::Japanese => Self::English,
            Self::French => Self::Japanese,
            Self::German => Self::French,
            Self::Italian => Self::German,
            Self::Spanish => Self::Italian,
        }
    }
}

/// Bullet multiplier settings.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum BulletMultiplier {
    Half,
    #[default]
    One,
    Two,
    Three,
}

impl BulletMultiplier {
    /// Numerical scale factor.
    pub fn value(&self) -> f32 {
        match self {
            Self::Half => 0.5,
            Self::One => 1.0,
            Self::Two => 2.0,
            Self::Three => 3.0,
        }
    }

    /// User-facing label.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Half => "0.5x",
            Self::One => "1.0x (Normal)",
            Self::Two => "2.0x",
            Self::Three => "3.0x",
        }
    }

    /// Next multiplier.
    pub fn next(&self) -> Self {
        match self {
            Self::Half => Self::One,
            Self::One => Self::Two,
            Self::Two => Self::Three,
            Self::Three => Self::Half,
        }
    }

    /// Previous multiplier.
    pub fn prev(&self) -> Self {
        match self {
            Self::Half => Self::Three,
            Self::One => Self::Half,
            Self::Two => Self::One,
            Self::Three => Self::Two,
        }
    }
}

/// PS2 Extra Options Blood Color (`Item/otn_option.c` `0x00210d50`, `DAT_0122b38f`, msgs `0x30/0x46/0x32/0x33/0x34`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BloodColor {
    /// `0` = Normal red (`msg 0x46`, default in `PlayingInfoColdInit` `0x0020a680`).
    #[default]
    Normal = 0,
    /// `1` = Green (`msg 0x32`).
    Green = 1,
    /// `2` = Violet (`msg 0x33`).
    Violet = 2,
    /// `3` = Black (`msg 0x34`).
    Black = 3,
}

impl BloodColor {
    /// User-facing label matching `option_msg_e.mes`.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Green => "Green",
            Self::Violet => "Violet",
            Self::Black => "Black",
        }
    }

    /// Cycle forward (`0 -> 1 -> 2 -> 3 -> 0`).
    pub const fn next(self) -> Self {
        match self {
            Self::Normal => Self::Green,
            Self::Green => Self::Violet,
            Self::Violet => Self::Black,
            Self::Black => Self::Normal,
        }
    }

    /// Cycle backward (`0 -> 3 -> 2 -> 1 -> 0`).
    pub const fn prev(self) -> Self {
        match self {
            Self::Normal => Self::Black,
            Self::Green => Self::Normal,
            Self::Violet => Self::Green,
            Self::Black => Self::Violet,
        }
    }
}

/// PS2 Extra Options View Control (`Item/otn_option.c` `0x00210d50`, `DAT_0122b390`, msgs `0x35/0x46/0x47`).
///
/// Retail PC drift: `sh2pc.exe` (`0x00462e50`, `DAT_01dbc000`) labels mode `1` as `"Switch"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ViewControlMode {
    /// `0` = Normal (default).
    #[default]
    Normal = 0,
    /// `1` = Reverse (PS2 `msg 0x47`) / Switch (PC `msg 0x2f`).
    Reverse = 1,
}

impl ViewControlMode {
    /// User-facing label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Reverse => "Reverse",
        }
    }

    /// Toggle between `Normal` and `Reverse`.
    pub const fn toggle(self) -> Self {
        match self {
            Self::Normal => Self::Reverse,
            Self::Reverse => Self::Normal,
        }
    }
}

/// PS2 Extra Options Retreat Turn (`Item/otn_option.c` `0x00210d50`, `DAT_0122b391`, msgs `0x37/0x46/0x47`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RetreatTurnMode {
    /// `0` = Normal (default).
    #[default]
    Normal = 0,
    /// `1` = Reverse (`msg 0x47`).
    Reverse = 1,
}

impl RetreatTurnMode {
    /// User-facing label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Reverse => "Reverse",
        }
    }

    /// Toggle between `Normal` and `Reverse`.
    pub const fn toggle(self) -> Self {
        match self {
            Self::Normal => Self::Reverse,
            Self::Reverse => Self::Normal,
        }
    }
}

/// PS2/PC Extra Options Walk/Run Control (`Item/otn_option.c` `0x00210d50`, `DAT_0122b392`,
/// retail PC `sh2pc.exe` `0x00462e50` `DAT_01dbc002`).
///
/// Prototype drift: `SLUS_202.28` has 2 states (`Normal = 0`, `Reverse = 1`); retail PC expands
/// to 3 states (`Walk = 0`, `Run = 1`, `Analog = 2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WalkRunControlMode {
    /// `0` = Normal (Walk default, hold Run).
    #[default]
    Normal = 0,
    /// `1` = Reverse (Run default, hold Walk).
    Reverse = 1,
    /// `2` = Analog (Retail PC `sh2pc.exe` `0x01dbc002 == 2`).
    Analog = 2,
}

impl WalkRunControlMode {
    /// User-facing label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal (Walk)",
            Self::Reverse => "Reverse (Run)",
            Self::Analog => "Analog",
        }
    }

    /// Cycle forward (`Normal -> Reverse -> Analog -> Normal`).
    pub const fn next(self) -> Self {
        match self {
            Self::Normal => Self::Reverse,
            Self::Reverse => Self::Analog,
            Self::Analog => Self::Normal,
        }
    }

    /// Cycle backward (`Normal -> Analog -> Reverse -> Normal`).
    pub const fn prev(self) -> Self {
        match self {
            Self::Normal => Self::Analog,
            Self::Reverse => Self::Normal,
            Self::Analog => Self::Reverse,
        }
    }
}

/// Live 1:1 PS2 Ending Tracker HUD overlay mode (`SH2-74`, native-upgrade debug option).
///
/// Defaults to [`Self::Off`] so strict 1:1 Vanilla PS2 presentation is completely untouched
/// (`AGENTS.md` §3.4). Cycled in-game via `F5` (`Off -> Minimal -> Detailed -> Off`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum EndingTrackerMode {
    /// Disabled (1:1 Vanilla PS2 presentation; default).
    #[default]
    Off,
    /// Compact corner badge showing predicted ending + live `L / M / W` scores + special badge.
    Minimal,
    /// Full translucent HUD panel showing scores, all 8 continuous counters vs thresholds,
    /// all 9 story flags, seen-ending tie-breaker biases, and Rebirth/Dog/UFO item status.
    Detailed,
}

impl EndingTrackerMode {
    /// User-facing label for the Options → Debug menu.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "OFF (F5)",
            Self::Minimal => "MINIMAL (F5)",
            Self::Detailed => "DETAILED (F5)",
        }
    }

    /// Cycle forward (`Off -> Minimal -> Detailed -> Off`).
    pub const fn next(self) -> Self {
        match self {
            Self::Off => Self::Minimal,
            Self::Minimal => Self::Detailed,
            Self::Detailed => Self::Off,
        }
    }

    /// Cycle backward (`Off -> Detailed -> Minimal -> Off`).
    pub const fn prev(self) -> Self {
        match self {
            Self::Off => Self::Detailed,
            Self::Minimal => Self::Off,
            Self::Detailed => Self::Minimal,
        }
    }
}

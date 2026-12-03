//! Silent Hill 2 `.mes` Control-Code Interpreter, Palette, Dictionary & Yes/No Prompt Engine.
//!
//! 1:1 port of `SLUS_202.28` `Font/font.c` & `Font/dic.c`:
//! - `fontPrintStrMain` (`0x001b4a10`): 2-pass layout & control-code interpreter (`0x0000`,
//!   `0x0001..0x7FFE`, `0x8000` byte-packed mode, `0xF800..0xFFFF` opcodes).
//! - `fontSetColor` (`0x001b73a0`): 17-entry top/bottom gradient palette (`@1369` at `0x002baec0`,
//!   noting `sh2pc.exe` `0x0047e7f0` index 10 drift `0x00909090` -> `0x00808080`).
//! - `dicSetStr` (`0x00171220`) & `fontSetMes` (`0x001b9850`): backslash escape compiler & 10
//!   dynamic substitution slots (`\v0`..`\v9`, `0xFFE0..0xFFE9`).
//! - `fontSetYesNo` (`0x001b5d00`) & `fontPutYesNoSelectBar` (`0x001b90a0`): Yes (`x=200`) /
//!   No (`x=312`) layout & pulsing blue selection bar (`RGB(16, 32, 192)`, `alpha 16..80` GS).
//! - `FontSize` (`0x002bacd8`): Type 0 Normal (`20×30`) vs Type 1 Small (`16×24`, `fontCrushOn` `0x001b9f60`).

/// Font size type (`SLUS_202.28` `FontSize` at `0x002bacd8`, `sh2pc.exe` `0x00803898`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MesFontType {
    /// Type 0 (`fontCrushOff` `0x001b9f80`): `20 × 30` px base glyph cell.
    #[default]
    Normal = 0,
    /// Type 1 (`fontCrushOn` `0x001b9f60`): `16 × 24` px small/crushed glyph cell.
    Small = 1,
}

impl MesFontType {
    /// Returns `(base_width, base_height)` in virtual 512×448 pixels (`0x002bacd8`).
    #[must_use]
    pub const fn base_dimensions(self) -> (u16, u16) {
        match self {
            Self::Normal => (20, 30),
            Self::Small => (16, 24),
        }
    }
}

/// Exact 17-entry `(top_rgb, bot_rgb)` color palette from `SLUS_202.28` `fontSetColor` (`0x001b73a0`,
/// table `@1369` at `0x002baec0`). Stored as `(R, G, B)` tuples decoded from PS2 `0x00BBGGRR`.
///
/// Prototype vs Retail PC drift (`sh2pc.exe` `FUN_0047e7f0` `0x0047e7f0`):
/// Index `10` top color is `(144, 144, 144)` (`0x00909090`) in `SLUS_202.28` and `(128, 128, 128)`
/// (`0x00808080`) in retail `sh2pc.exe`; all other 16 entries are identical.
pub const FONT_COLOR_PALETTE_PS2: [([u8; 3], [u8; 3]); 17] = [
    ([128, 128, 128], [128, 128, 128]), // 0: White (PS2 1.0)
    ([96, 96, 128], [96, 96, 128]),     // 1: Blue-grey
    ([128, 48, 48], [128, 48, 48]),     // 2: Red
    ([96, 128, 96], [96, 128, 96]),     // 3: Green
    ([128, 128, 48], [128, 128, 48]),   // 4: Yellow
    ([48, 128, 128], [48, 128, 128]),   // 5: Cyan
    ([128, 48, 128], [128, 48, 128]),   // 6: Magenta
    ([80, 80, 160], [80, 160, 80]),     // 7: Blue -> Green vertical gradient
    ([48, 0, 0], [80, 32, 32]),         // 8: Dark crimson gradient
    ([0, 0, 0], [0, 0, 0]),             // 9: Black
    ([144, 144, 144], [32, 32, 32]),    // 10: White -> Dark grey gradient (PC top: 128,128,128)
    ([224, 16, 40], [224, 16, 40]),     // 11: Bright red
    ([112, 88, 160], [112, 88, 160]),   // 12: Lavender/purple
    ([136, 208, 56], [136, 208, 56]),   // 13: Lime green
    ([248, 248, 16], [248, 248, 16]),   // 14: Bright yellow
    ([32, 184, 168], [32, 184, 168]),   // 15: Teal
    ([32, 32, 32], [32, 32, 32]),       // 16: Dark grey
];

/// Returns the `(top_rgb, bot_rgb)` palette entry for `index` (`0..=16`, clamped to `0` if invalid,
/// `fontSetColor` `0x001b73a0`).
#[must_use]
pub const fn font_set_color(index: u8, retail_pc_palette: bool) -> ([u8; 3], [u8; 3]) {
    if index as usize >= FONT_COLOR_PALETTE_PS2.len() {
        return FONT_COLOR_PALETTE_PS2[0];
    }
    if retail_pc_palette && index == 10 {
        ([128, 128, 128], [32, 32, 32])
    } else {
        FONT_COLOR_PALETTE_PS2[index as usize]
    }
}

/// Horizontal alignment mode in `fontPrintStrMain` (`0x001b4a10`, `iStack_c0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MesAlign {
    /// `0` (`\l` `0xFFFC`): Block horizontal center (`anchor_x - max_line_w / 2`).
    #[default]
    BlockCenter = 0,
    /// `1` (`\c` `0xFFFB`): Per-line horizontal center (`anchor_x - line_w / 2`).
    LineCenter = 1,
    /// `2` (`\xN` `0xFA00..0xFBFF`): Explicit left-aligned X.
    Left = 2,
}

/// Page wait/advance mode decoded from the 16-bit word after `0xFFFF` (`fontNextMessage` `0x001b9cb0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MesWaitMode {
    /// `0`: None / immediate end.
    #[default]
    None,
    /// `1` (`\pk`/`\ek`): Wait for button press.
    WaitButton,
    /// `2` (`\pwN`/`\ewN`): Timed auto-advance, unskippable (`N` frames at 60 Hz).
    TimedUnskippable(u16),
    /// `3` (`\paN`/`\eaN`): Timed auto-advance, skippable (`N` frames at 60 Hz).
    TimedSkippable(u16),
    /// `4`: Interactive choice or Yes/No prompt (`_DAT_0115867a != 0`).
    InteractiveSelect,
}

/// A positioned glyph or primitive emitted by Pass 2 of `fontPrintStrMain` (`0x001b4a10`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MesDrawCmd {
    /// Glyph code (`0x0001..0x7FFE`) at virtual 512×448 `(x, y)` with palette index `0..=16`.
    Glyph {
        code: u16,
        x: i32,
        y: i32,
        color_idx: u8,
        font_type: MesFontType,
    },
    /// Horizontal rule (`0xFE00..0xFEFF` -> `fontSetLine` `0x001b47b0`).
    Rule {
        x: i32,
        y: i32,
        width: u16,
        color_idx: u8,
    },
    /// Redacted/blank box (`0xFFF7` pair -> `fontSetBlankBox` `0x001b46a0`).
    BlankBox { x0: i32, x1: i32, y: i32 },
    /// Yes/No prompt (`0xFFF5` / `0xFFF6` -> `fontSetYesNo` `0x001b5d00`: Yes at `x=200`, No at `x=312`).
    YesNoPrompt {
        y: i32,
        yes_center_x: i32,
        no_center_x: i32,
        default_index: u8,
    },
}

/// Result of executing `fontPrintStrMain` (`0x001b4a10`) on a `.mes` token stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MesLayoutResult {
    pub commands: Vec<MesDrawCmd>,
    pub line_count: usize,
    pub max_line_width: i32,
    pub is_final_page: bool,
    pub wait_mode: MesWaitMode,
    /// `Some((y, default_idx))` if a `0xFFF5` (`No=1`) or `0xFFF6` (`Yes=0`) prompt was emitted.
    pub yes_no: Option<(i32, u8)>,
    /// Selectable `\s` (`0xFFF9`) choice Y-bounds `(top_y, bot_y)`.
    pub choice_bounds: Vec<(i32, i32)>,
    /// Default highlighted choice index (`\d` `0xFFF8` or Yes/No default).
    pub default_selection: usize,
}

/// Exact `fontSetYesNo` (`0x001b5d00`) center X coordinates in 512×448 space.
pub const YES_NO_YES_CENTER_X: i32 = 200; // `0xC8`
pub const YES_NO_NO_CENTER_X: i32 = 312; // `0x138`

/// Exact `fontPutYesNoSelectBar` (`0x001b90a0`) RGB color (`0xC02010` ABGR -> `RGB(16, 32, 192)`).
pub const YES_NO_BAR_RGB: [u8; 3] = [0x10, 0x20, 0xC0];

/// Computes the exact `fontBarBlink` (`0x001b74c0`) + `fontPutYesNoSelectBar` (`0x001b90a0`)
/// pulsing alpha in PS2 GS `0..=128` scale (`[16, 80]`) for phase `t ∈ [0.0, 1.0)`.
#[must_use]
pub fn yes_no_bar_alpha_gs(phase_0_to_1: f32) -> u8 {
    let t = phase_0_to_1.rem_euclid(1.0);
    let tri = if t < 0.5 { t } else { 1.0 - t };
    ((tri / 0.5) * 64.0) as u8 + 16
}

/// Stateful `.mes` interpreter holding the 10 dynamic substitution slots (`\v0`..`\v9`,
mod interpreter;
pub use interpreter::MesInterpreter;

#[cfg(test)]
mod tests;

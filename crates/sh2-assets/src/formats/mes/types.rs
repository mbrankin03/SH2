//! Dialogue message, page metadata (`end_ctrl`), and layout opcode types for `.mes` files.
//!
//! Ground truth: `SLUS_202.28` `Font/font.c` `fontPrintStrMain` (`0x001b4a10`) and
//! `fontNextMessage` (`0x001b9cb0`).

/// Layout, alignment, kerning, or interactive-prompt opcode parsed from a `.mes` page stream
/// (`SLUS_202.28` `Font/font.c` `fontPrintStrMain` `0x001b4a10:683-743,868-909,952-1013`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MesLayoutOp {
    /// `0xF800..=0xF9FF`: Explicit Y position offset (`(word & 0x1FF)`, `0x001b4a10:737-739`).
    SetY(u16),
    /// `0xFA00..=0xFBFF` (`(word & 0xFE00) == 64000`): Explicit X position offset (`(word & 0x1FF)`, `0x001b4a10:733-736`).
    SetX(u16),
    /// `0xFC00..=0xFCFF`: Negative horizontal kerning (`uVar7 -= word & 0xFF`, `0x001b4a10:730-732`).
    KernLeft(u8),
    /// `0xFD00..=0xFDFF`: Positive horizontal kerning (`uVar7 += word & 0xFF`, `0x001b4a10:727-729`).
    KernRight(u8),
    /// `0xFE00..=0xFEFF`: Horizontal rule (`fontSetLine`, width = `word & 0xFF`, `0x001b4a10:724-726,897-900`).
    HorizontalRule(u8),
    /// `0xFFF5` (`default_no = true`) / `0xFFF6` (`default_no = false`): Yes/No prompt (`fontSetYesNo`, `0x001b4a10:986-995`).
    YesNoPrompt {
        /// `true` for `0xFFF5` (default selection = No, `_DAT_0115867c = 1`), `false` for `0xFFF6`.
        default_no: bool,
    },
    /// `0xFFF7`: Toggle blank redaction box (`fontSetBlankBox`, `0x001b4a10:870-880`).
    BlankBoxToggle,
    /// `0xFFF8`: Mark current choice item as default selection (`_DAT_0115867c = _DAT_0115867a`, `0x001b4a10:881-883`).
    SelectDefault,
    /// `0xFFF9`: Selectable choice list item boundary (`0x001b4a10:702-710,955-967`).
    SelectItemBreak,
    /// `0xFFFA`: Enable vertical screen centering (`bVar2 = true`, `0x001b4a10:711-713`).
    CenterVertical,
    /// `0xFFFB`: Enable per-line horizontal centering (`iStack_c0 = 1`, `0x001b4a10:714-716`).
    AlignCenter,
    /// `0xFFFC`: Enable block-width horizontal centering (`iStack_c0 = 0`, `0x001b4a10:717-719`).
    AlignBlockCenter,
}

impl MesLayoutOp {
    /// Decodes a 16-bit `.mes` control word (`0xF800..=0xFFFC`) into a [`MesLayoutOp`], if recognized.
    #[inline]
    #[must_use]
    pub const fn from_control_word(word: u16) -> Option<Self> {
        let hi = word & 0xFF00;
        if hi == 0xFF00 {
            match word {
                0xFFF5 => Some(Self::YesNoPrompt { default_no: true }),
                0xFFF6 => Some(Self::YesNoPrompt { default_no: false }),
                0xFFF7 => Some(Self::BlankBoxToggle),
                0xFFF8 => Some(Self::SelectDefault),
                0xFFF9 => Some(Self::SelectItemBreak),
                0xFFFA => Some(Self::CenterVertical),
                0xFFFB => Some(Self::AlignCenter),
                0xFFFC => Some(Self::AlignBlockCenter),
                _ => None,
            }
        } else if hi == 0xFE00 {
            Some(Self::HorizontalRule((word & 0xFF) as u8))
        } else if hi == 0xFD00 {
            Some(Self::KernRight((word & 0xFF) as u8))
        } else if hi == 0xFC00 {
            Some(Self::KernLeft((word & 0xFF) as u8))
        } else if (word & 0xFE00) == 0xFA00 {
            Some(Self::SetX(word & 0x1FF))
        } else if (word & 0xFE00) == 0xF800 {
            Some(Self::SetY(word & 0x1FF))
        } else {
            None
        }
    }
}

/// Per-page trailing `end_ctrl` and layout opcode metadata parsed from a `.mes` page
/// (`SLUS_202.28` `fontNextMessage` `0x001b9cb0:2961-2975` & `fontPrintStrMain` `0x001b4a10`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MesPageMeta {
    /// Raw 16-bit `end_ctrl` word immediately following the `0xFFFF` page terminator.
    pub end_ctrl: u16,
    /// Control mode nibble `(end_ctrl >> 12) & 0x7` (`_DAT_01157cf2 & 7` in `fontNextMessage` `0x001b9cb0:2963-2965`).
    pub end_mode: u8,
    /// `true` when bit 15 (`0x8000`) is set, marking the final page of the message.
    pub is_last_page: bool,
    /// Auto-advance timer in 60 Hz frames (`end_ctrl & 0x0FFF`) when `end_mode` is neither `0` nor `1`
    /// (`fontNextMessage` `0x001b9cb0:2965-2970`: modes `0`/`1` wait indefinitely with `0xFFFF`).
    pub auto_advance_frames: Option<u16>,
    /// Ordered layout/alignment/choice opcodes encountered while decoding this page.
    pub layout_ops: Vec<MesLayoutOp>,
}

impl MesPageMeta {
    /// Constructs [`MesPageMeta`] from a raw `end_ctrl` word and collected `layout_ops`
    /// matching `fontNextMessage` (`0x001b9cb0:2963-2970`).
    #[must_use]
    pub fn from_end_ctrl(end_ctrl: u16, layout_ops: Vec<MesLayoutOp>) -> Self {
        let end_mode = ((end_ctrl >> 12) & 0x7) as u8;
        let is_last_page = (end_ctrl & 0x8000) != 0;
        let auto_advance_frames = if end_mode == 0 || end_mode == 1 {
            None
        } else {
            Some(end_ctrl & 0x0FFF)
        };
        Self {
            end_ctrl,
            end_mode,
            is_last_page,
            auto_advance_frames,
            layout_ops,
        }
    }
}

/// A parsed dialogue message consisting of one or more formatted pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogueMessage {
    /// Zero-based message index in the `.mes` table.
    pub id: usize,
    /// Pages of plain text contained in this message.
    pub pages: Vec<String>,
    /// Pages with inline `fontSetColor` (`0x001b73a0`) palette indices `(color_idx, text)` preserved
    /// (e.g., `0` = white, `3` = green item-of-interest highlight from `0xFF 0x03`).
    pub colored_pages: Vec<Vec<(u8, String)>>,
    /// Per-page `end_ctrl` auto-advance and layout opcode metadata (`fontNextMessage` `0x001b9cb0`
    /// & `fontPrintStrMain` `0x001b4a10`), 1:1 aligned with [`Self::pages`].
    pub page_meta: Vec<MesPageMeta>,
    /// Full text with pages joined by form-feed (`\x0C`).
    pub text: String,
}

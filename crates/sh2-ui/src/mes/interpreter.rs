use super::{
    MesAlign, MesDrawCmd, MesFontType, MesLayoutResult, MesWaitMode, YES_NO_NO_CENTER_X,
    YES_NO_YES_CENTER_X,
};

/// `fontSetMes` `0x001b9850`) and active font type (`Normal` 20×30 vs `Small` 16×24).
#[derive(Debug, Clone)]
pub struct MesInterpreter {
    pub font_type: MesFontType,
    pub override_size: Option<(u16, u16)>,
    /// 10 dynamic substitution slots (`0x0115867e + slot * 0x80`, `fontSetMes` `0x001b9850`).
    pub slots: [Vec<u16>; 10],
}

impl Default for MesInterpreter {
    fn default() -> Self {
        Self::new()
    }
}

impl MesInterpreter {
    /// Creates a new interpreter initialized to Normal (`20×30`) font and empty dynamic slots.
    #[must_use]
    pub fn new() -> Self {
        Self {
            font_type: MesFontType::Normal,
            override_size: None,
            slots: std::array::from_fn(|_| vec![0xFFFF, 0x8000]),
        }
    }

    /// Sets a dynamic substitution slot (`0..=9`, `fontSetMes` `0x001b9850`). Out-of-range
    /// slot indices clamp to `0` matching `SLUS_202.28` `0x001b9850`.
    pub fn font_set_mes(&mut self, slot: usize, tokens: Vec<u16>) {
        let idx = if slot < 10 { slot } else { 0 };
        self.slots[idx] = tokens;
    }

    /// Compiles an ASCII string with Team Silent backslash escapes into a `0xFFFF`-terminated
    /// `u16` `.mes` token buffer (`Font/dic.c` `dicSetStr` `0x00171220`).
    #[must_use]
    pub fn dic_set_str(input: &str) -> Vec<u16> {
        let mut out = Vec::with_capacity(input.len() + 2);
        let bytes = input.as_bytes();
        let mut i = 0usize;
        let mut half_width = true;
        let mut end_ctrl: u16 = 0x8000;

        while i < bytes.len() {
            let b = bytes[i];
            if b == b'\\' && i + 1 < bytes.len() {
                i += 1;
                match bytes[i] {
                    b'h' | b'H' | b'!' => {
                        half_width = true;
                        i += 1;
                    }
                    b'z' | b'Z' => {
                        half_width = false;
                        i += 1;
                    }
                    b'n' => {
                        out.push(0xFFFD);
                        i += 1;
                    }
                    b'l' => {
                        out.push(0xFFFC);
                        i += 1;
                    }
                    b'c' => {
                        out.push(0xFFFB);
                        i += 1;
                    }
                    b'a' => {
                        out.push(0xFFFA);
                        i += 1;
                    }
                    b's' => {
                        out.push(0xFFF9);
                        i += 1;
                    }
                    b'd' => {
                        out.push(0xFFF8);
                        i += 1;
                    }
                    b'b' => {
                        out.push(0xFFF7);
                        i += 1;
                    }
                    b'v' => {
                        i += 1;
                        let slot = if i < bytes.len() && bytes[i].is_ascii_digit() {
                            let d = (bytes[i] - b'0') as u16;
                            i += 1;
                            d
                        } else {
                            0
                        };
                        out.push(0xFFE0 + slot);
                    }
                    b'+' | b'-' | b'_' | b'x' | b'y' => {
                        let tag = bytes[i];
                        i += 1;
                        let val = parse_decimal(bytes, &mut i);
                        let code = match tag {
                            b'+' => 0xFD00 | (val & 0xFF),
                            b'-' => 0xFC00 | (val & 0xFF),
                            b'_' => 0xFE00 | (val & 0xFF),
                            b'x' => 0xFA00 | (val & 0x1FF),
                            _ => 0xF800 | (val & 0x1FF),
                        };
                        out.push(code);
                    }
                    b'p' | b'e' => {
                        let is_end = bytes[i] == b'e';
                        i += 1;
                        let mut ctrl: u16 = if is_end { 0x8000 } else { 0 };
                        if i < bytes.len() {
                            match bytes[i] {
                                b'k' => {
                                    ctrl |= 0x1000;
                                    i += 1;
                                }
                                b'w' => {
                                    i += 1;
                                    let n = parse_decimal(bytes, &mut i) & 0x0FFF;
                                    ctrl |= 0x2000 | n;
                                }
                                b'a' => {
                                    i += 1;
                                    let n = parse_decimal(bytes, &mut i) & 0x0FFF;
                                    ctrl |= 0x3000 | n;
                                }
                                _ => {}
                            }
                        }
                        if is_end {
                            end_ctrl = ctrl;
                            break;
                        } else {
                            out.push(0xFFFF);
                            out.push(ctrl);
                        }
                    }
                    d if d.is_ascii_digit() => {
                        let color = parse_decimal(bytes, &mut i).min(99);
                        out.push(0xFF00 + color);
                    }
                    other => {
                        if other >= 0x20 {
                            out.push((other - 0x20) as u16);
                        }
                        i += 1;
                    }
                }
            } else if b == b'\n' {
                out.push(0xFFFD);
                i += 1;
            } else if b == b' ' {
                out.push(if half_width { 0x0000 } else { 0xFFFE });
                i += 1;
            } else if b >= 0x20 {
                out.push((b - 0x20) as u16);
                i += 1;
            } else {
                i += 1;
            }
        }

        out.push(0xFFFF);
        out.push(end_ctrl);
        out
    }

    /// Expands a `.mes` `u16` stream (supporting `0x8000` byte-packed mode and 1-level `0xFFE0..0xFFE9`
    /// dynamic slot substitution) and runs the 2-pass `fontPrintStrMain` (`0x001b4a10`) layout.
    #[must_use]
    pub fn font_print_str_main(
        &self,
        tokens: &[u16],
        explicit_x: Option<i32>,
        explicit_y: Option<i32>,
    ) -> MesLayoutResult {
        let (base_w, base_h) = self.font_type.base_dimensions();
        let (draw_w, draw_h) = self.override_size.unwrap_or((base_w, base_h));
        let (expanded, end_ctrl) = self.expand_page_tokens(tokens);

        // Pass 1: measure line widths, alignment, vertical center, and explicit X/Y
        let mut align = if explicit_x.is_some() {
            MesAlign::Left
        } else {
            MesAlign::BlockCenter
        };
        let mut anchor_x = explicit_x.unwrap_or(256); // 0x800 - 0x700 = 256
        let mut anchor_y = explicit_y;
        let mut vcenter = false;
        let mut line_widths: Vec<i32> = Vec::new();
        let mut cur_w = 0i32;

        for &code in &expanded {
            match code {
                0x0000 => cur_w += (draw_w as i32 * 5) / (base_w as i32) + 2,
                0x0001..=0x00DF => {
                    let adv = (draw_w as i32 * 10) / (base_w as i32)
                        + 2
                        + i32::from(self.font_type == MesFontType::Small);
                    cur_w += adv;
                }
                0x00E0..=0x7FFE | 0xFFFE => cur_w += draw_w as i32 + 2,
                0xF800..=0xF9FF => anchor_y = Some((code & 0x1FF) as i32),
                0xFA00..=0xFBFF => {
                    anchor_x = (code & 0x1FF) as i32;
                    align = MesAlign::Left;
                }
                0xFC00..=0xFCFF => cur_w -= (code & 0xFF) as i32,
                0xFD00..=0xFDFF => cur_w += (code & 0xFF) as i32,
                0xFE00..=0xFEFF => cur_w += (code & 0xFF) as i32 + 2,
                0xFFFA => vcenter = true,
                0xFFFB => align = MesAlign::LineCenter,
                0xFFFC => align = MesAlign::BlockCenter,
                0xFFFD | 0xFFF9 | 0xFFF5 | 0xFFF6 => {
                    line_widths.push((cur_w - 2).max(0));
                    cur_w = 0;
                }
                _ => {}
            }
        }
        line_widths.push((cur_w - 2).max(0));

        let line_count = line_widths.len();
        let max_line_width = line_widths.iter().copied().max().unwrap_or(0);
        let line_h = draw_h as i32;

        // Auto Y from `fontPrintStrMain` (`0x001b4a10`):
        // vcenter: `256 - (line_count * line_h) / 2`; default subtitle: `476 - ((line_count + 4) * line_h) / 2`
        let start_y = match (anchor_y, vcenter) {
            (Some(y), true) => y - (line_count as i32 * line_h) / 2,
            (Some(y), false) => y,
            (None, true) => 256 - (line_count as i32 * line_h) / 2,
            (None, false) => 476 - ((line_count as i32 + 4) * line_h) / 2,
        };

        let line_start_x = |line_idx: usize| -> i32 {
            match align {
                MesAlign::BlockCenter => anchor_x - max_line_width / 2,
                MesAlign::LineCenter => {
                    anchor_x - line_widths.get(line_idx).copied().unwrap_or(0) / 2
                }
                MesAlign::Left => anchor_x,
            }
        };

        // Pass 2: emit positioned commands
        let mut commands = Vec::new();
        let mut line_idx = 0usize;
        let mut x = line_start_x(0);
        let mut y = start_y;
        let mut color_idx = 0u8;
        let mut blank_start_x: Option<i32> = None;
        let mut yes_no: Option<(i32, u8)> = None;
        let mut choice_bounds: Vec<(i32, i32)> = Vec::new();
        let mut default_selection = 0usize;

        for &code in &expanded {
            match code {
                0x0000 => x += (draw_w as i32 * 5) / (base_w as i32) + 2,
                0x0001..=0x00DF => {
                    if blank_start_x.is_none() {
                        commands.push(MesDrawCmd::Glyph {
                            code,
                            x,
                            y,
                            color_idx,
                            font_type: self.font_type,
                        });
                    }
                    x += (draw_w as i32 * 10) / (base_w as i32)
                        + 2
                        + i32::from(self.font_type == MesFontType::Small);
                }
                0x00E0..=0x7FFE => {
                    if blank_start_x.is_none() {
                        commands.push(MesDrawCmd::Glyph {
                            code,
                            x,
                            y,
                            color_idx,
                            font_type: self.font_type,
                        });
                    }
                    x += draw_w as i32 + 2;
                }
                0xFC00..=0xFCFF => x -= (code & 0xFF) as i32,
                0xFD00..=0xFDFF => x += (code & 0xFF) as i32,
                0xFE00..=0xFEFF => {
                    let w = code & 0xFF;
                    commands.push(MesDrawCmd::Rule {
                        x,
                        y,
                        width: w,
                        color_idx,
                    });
                    x += w as i32 + 2;
                }
                0xFF00..=0xFF63 => {
                    color_idx = ((code - 0xFF00) as u8).min(16);
                }
                0xFFF5 | 0xFFF6 => {
                    let def_idx = if code == 0xFFF5 { 1 } else { 0 };
                    y += line_h;
                    yes_no = Some((y, def_idx));
                    default_selection = def_idx as usize;
                    commands.push(MesDrawCmd::YesNoPrompt {
                        y,
                        yes_center_x: YES_NO_YES_CENTER_X,
                        no_center_x: YES_NO_NO_CENTER_X,
                        default_index: def_idx,
                    });
                    line_idx += 1;
                    x = line_start_x(line_idx);
                }
                0xFFF7 => {
                    if let Some(sx) = blank_start_x.take() {
                        commands.push(MesDrawCmd::BlankBox {
                            x0: sx,
                            x1: x - 2,
                            y,
                        });
                    } else {
                        blank_start_x = Some(x);
                    }
                }
                0xFFF8 => {
                    default_selection = choice_bounds.len();
                }
                0xFFF9 => {
                    y += line_h;
                    choice_bounds.push((y, y + line_h));
                    line_idx += 1;
                    x = line_start_x(line_idx);
                }
                0xFFFD => {
                    y += line_h;
                    line_idx += 1;
                    x = line_start_x(line_idx);
                }
                0xFFFE => x += draw_w as i32 + 2,
                _ => {}
            }
        }

        let is_final_page = (end_ctrl & 0x8000) != 0;
        let wait_mode = if yes_no.is_some() || !choice_bounds.is_empty() {
            MesWaitMode::InteractiveSelect
        } else {
            let n = end_ctrl & 0x0FFF;
            match (end_ctrl >> 12) & 7 {
                1 => MesWaitMode::WaitButton,
                2 => MesWaitMode::TimedUnskippable(n),
                3 => MesWaitMode::TimedSkippable(n),
                _ => MesWaitMode::None,
            }
        };

        MesLayoutResult {
            commands,
            line_count,
            max_line_width,
            is_final_page,
            wait_mode,
            yes_no,
            choice_bounds,
            default_selection,
        }
    }

    /// Expands `0x8000` byte-packed streams and 1-level `0xFFE0..0xFFE9` dynamic slots up to `0xFFFF`.
    fn expand_page_tokens(&self, tokens: &[u16]) -> (Vec<u16>, u16) {
        let mut out = Vec::with_capacity(tokens.len());
        let mut i = 0usize;
        let mut end_ctrl = 0x8000u16;

        while i < tokens.len() {
            let code = tokens[i];
            i += 1;
            if code == 0xFFFF {
                end_ctrl = tokens.get(i).copied().unwrap_or(0x8000);
                break;
            }
            if code == 0x8000 {
                // Byte-packed stream mode (`fontPrintStrMain` `0x001b4a10`)
                let mut bytes = Vec::with_capacity((tokens.len() - i) * 2);
                for &w in &tokens[i..] {
                    bytes.push((w & 0xFF) as u8);
                    bytes.push((w >> 8) as u8);
                }
                let mut bi = 0usize;
                while bi < bytes.len() {
                    let b = bytes[bi];
                    bi += 1;
                    let decoded = if b < 0xE0 {
                        b as u16
                    } else if b == 0xE0 && bi + 1 < bytes.len() {
                        let v = u16::from_le_bytes([bytes[bi], bytes[bi + 1]]);
                        bi += 2;
                        v
                    } else if bi < bytes.len() {
                        let v = ((b as u16) << 8) | (bytes[bi] as u16);
                        bi += 1;
                        v
                    } else {
                        0xFFFF
                    };
                    if decoded == 0xFFFF {
                        let aligned = (bi + 1) & !1;
                        if aligned + 1 < bytes.len() {
                            end_ctrl = u16::from_le_bytes([bytes[aligned], bytes[aligned + 1]]);
                        }
                        break;
                    }
                    self.push_or_expand_slot(decoded, &mut out);
                }
                break;
            }
            self.push_or_expand_slot(code, &mut out);
        }

        (out, end_ctrl)
    }

    fn push_or_expand_slot(&self, code: u16, out: &mut Vec<u16>) {
        if (0xFFE0..=0xFFE9).contains(&code) {
            let slot = (code - 0xFFE0) as usize;
            for &sub in &self.slots[slot] {
                if sub == 0xFFFF {
                    break;
                }
                out.push(sub);
            }
        } else {
            out.push(code);
        }
    }
}

fn parse_decimal(bytes: &[u8], i: &mut usize) -> u16 {
    let mut val = 0u16;
    while *i < bytes.len() && bytes[*i].is_ascii_digit() {
        val = val
            .saturating_mul(10)
            .saturating_add((bytes[*i] - b'0') as u16);
        *i += 1;
    }
    val
}

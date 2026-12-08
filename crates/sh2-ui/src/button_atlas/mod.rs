//! Authentic 2D Title Button Atlas & Glyph Rasterizer from `start01e.tex`.
//! Ground truth references:
//! - PS2 July 13, 2001 Prototype: `title.c` (`TitleSpr` at `0x0033b880`, `titleDrawMainMenu`, `titleDrawSprite`).
//! - Retail PC / SH2:EE: `start01e.tex` (2048x2048 32-bit RGBA sprite atlas).

mod credits_sprite;
mod glow;

/// Bounding rectangle in the atlas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtlasRect {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

/// Identifiers for authentic sprite buttons in `start01e.tex`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthenticButtonSprite {
    /// Full-width `SILENT HILL 2 / ENHANCED EDITION` title logo (`TitleSpr[0]` in `start01e.tex`).
    TitleLogo,
    /// Original PS2 `SILENT HILL 2` title logo (`TitleSpr[0]` in `sh2e/ps2/etc/start01.tex`, `512×96`).
    TitleLogoOriginal,
    Load,
    Continue,
    NewGame,
    Options,
    Movies,
    /// Composed at runtime from `start01e.tex` button glyphs (`SH2-256`).
    Credits,
    Exit,
    ActionLevel,
    RiddleLevel,
    Hard,
    Normal,
    Easy,
    Beginner,
    GlowCursor,
    MainScenario,
    SubScenario,
    StartPrompt,
    TestRooms,
}

impl AuthenticButtonSprite {
    /// Exact trimmed pixel rects inside the 2048x2048 `start01e.tex` atlas.
    pub fn atlas_rect(&self) -> AtlasRect {
        match self {
            Self::TitleLogo => AtlasRect {
                x: 0,
                y: 0,
                width: 2048,
                height: 384,
            },
            Self::TitleLogoOriginal => AtlasRect {
                x: 0,
                y: 0,
                width: 512,
                height: 96,
            },
            Self::Load => AtlasRect {
                x: 257,
                y: 399,
                width: 263,
                height: 98,
            },
            Self::Continue => AtlasRect {
                x: 154,
                y: 531,
                width: 466,
                height: 98,
            },
            Self::NewGame => AtlasRect {
                x: 145,
                y: 655,
                width: 487,
                height: 98,
            },
            Self::Options => AtlasRect {
                x: 175,
                y: 783,
                width: 422,
                height: 98,
            },
            // Verified from `sh2e/pic/etc/start01e.tex` & `sh2e/pic/etc/start01.tex` (80-byte `.tex`
            // header + 2048x2048 RGBA32) inside `sh2pc.exe` `TitleSpr[22]` (`0x0088bea8`, 512-space
            // cell `u=384..512, v=160..191` -> 2048-space `x=1536..2048, y=640..764`):
            // exact tight `alpha > 0` bounds are `x=1616..=1963` (`w=348`), `y=658..=756` (`h=99`),
            // with `alpha == 0` on the entire 1 px outer perimeter.
            Self::Movies => AtlasRect {
                x: 1616,
                y: 658,
                width: 348,
                height: 99,
            },
            // Nominal 2048-space bounding box for the runtime-composed `CREDITS` button sprite.
            Self::Credits => AtlasRect {
                x: 0,
                y: 0,
                width: 390,
                height: 98,
            },
            Self::Exit => AtlasRect {
                x: 283,
                y: 1685,
                width: 226,
                height: 97,
            },
            Self::ActionLevel => AtlasRect {
                x: 871,
                y: 401,
                width: 556,
                height: 92,
            },
            Self::RiddleLevel => AtlasRect {
                x: 881,
                y: 1045,
                width: 540,
                height: 91,
            },
            Self::Hard => AtlasRect {
                x: 1044,
                y: 530,
                width: 225,
                height: 90,
            },
            Self::Normal => AtlasRect {
                x: 993,
                y: 657,
                width: 329,
                height: 92,
            },
            Self::Easy => AtlasRect {
                x: 1052,
                y: 789,
                width: 211,
                height: 92,
            },
            Self::Beginner => AtlasRect {
                x: 961,
                y: 917,
                width: 375,
                height: 91,
            },
            Self::GlowCursor => AtlasRect {
                x: 792,
                y: 1665,
                width: 757,
                height: 126,
            },
            Self::MainScenario => AtlasRect {
                x: 70,
                y: 1804,
                width: 1400,
                height: 99,
            },
            Self::SubScenario => AtlasRect {
                x: 230,
                y: 1932,
                width: 1073,
                height: 99,
            },
            Self::StartPrompt => AtlasRect {
                x: 0,
                y: 0,
                width: 1102,
                height: 84,
            },
            Self::TestRooms => AtlasRect {
                x: 0,
                y: 0,
                width: 390,
                height: 98,
            },
        }
    }
}

/// Loaded button sprite sheet buffer (2048x2048 RGBA8).
pub struct ButtonSpriteSheet {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    pub start_prompt_rgba: Option<Vec<u8>>,
    pub start_prompt_width: usize,
    pub start_prompt_height: usize,
    pub test_rooms_rgba: Option<Vec<u8>>,
    pub test_rooms_width: usize,
    pub test_rooms_height: usize,
    pub orig_logo_rgba: Option<Vec<u8>>,
    pub orig_logo_width: usize,
    pub orig_logo_height: usize,
    /// Runtime-composed `CREDITS` button sprite from `start01e.tex` glyphs (`SH2-256`).
    pub credits_btn_rgba: Option<Vec<u8>>,
    pub credits_btn_width: usize,
    pub credits_btn_height: usize,
}

impl ButtonSpriteSheet {
    /// Load from raw RGBA8 pixels (2048x2048).
    pub fn new(width: usize, height: usize, rgba: Vec<u8>) -> Self {
        let (prompt_rgba, p_w, p_h) = Self::load_default_start_prompt();
        let (test_rooms_rgba, tr_w, tr_h) = Self::load_default_test_rooms();
        let (credits_btn_rgba, cr_w, cr_h) =
            match credits_sprite::compose_credits_button_from_atlas(&rgba, width, height) {
                Some((buf, w, h)) => (Some(buf), w, h),
                None => (None, 0, 0),
            };
        Self {
            width,
            height,
            rgba,
            start_prompt_rgba: prompt_rgba,
            start_prompt_width: p_w,
            start_prompt_height: p_h,
            test_rooms_rgba,
            test_rooms_width: tr_w,
            test_rooms_height: tr_h,
            orig_logo_rgba: None,
            orig_logo_width: 0,
            orig_logo_height: 0,
            credits_btn_rgba,
            credits_btn_width: cr_w,
            credits_btn_height: cr_h,
        }
    }

    /// Attaches the original PS2 `start01.tex` (`512×512`) so `TitleLogoOriginal` (`512×96`) renders without `"ENHANCED EDITION"`.
    pub fn set_original_title_logo(&mut self, width: usize, height: usize, rgba: Vec<u8>) {
        self.orig_logo_width = width;
        self.orig_logo_height = height;
        self.orig_logo_rgba = Some(rgba);
    }

    fn load_default_start_prompt() -> (Option<Vec<u8>>, usize, usize) {
        let bytes = include_bytes!("../../assets/start_prompt.png");
        if let Ok(img) = image::load_from_memory(bytes) {
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            (Some(rgba.into_raw()), w as usize, h as usize)
        } else {
            (None, 0, 0)
        }
    }

    fn load_default_test_rooms() -> (Option<Vec<u8>>, usize, usize) {
        let bytes = include_bytes!("../../assets/test_rooms_btn.png");
        if let Ok(img) = image::load_from_memory(bytes) {
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            (Some(rgba.into_raw()), w as usize, h as usize)
        } else {
            (None, 0, 0)
        }
    }

    /// Blit a button sprite with alpha-blending and tint onto a target RGBA8 buffer.
    /// Bilinearly scales and alpha-composites a sprite onto an RGBA8 framebuffer (`dst`).
    #[allow(clippy::too_many_arguments)]
    pub fn blit_sprite(
        &self,
        sprite: AuthenticButtonSprite,
        dst: &mut [u8],
        dst_width: usize,
        dst_height: usize,
        dst_x: i32,
        dst_y: i32,
        scale: f32,
        tint: [f32; 4],
    ) {
        self.blit_sprite_xy(
            sprite, dst, dst_width, dst_height, dst_x, dst_y, scale, scale, tint,
        );
    }

    /// Bilinearly scales with independent `(scale_x, scale_y)` and alpha-composites a sprite onto `dst`.
    #[allow(clippy::too_many_arguments)]
    pub fn blit_sprite_xy(
        &self,
        sprite: AuthenticButtonSprite,
        dst: &mut [u8],
        dst_width: usize,
        dst_height: usize,
        dst_x: i32,
        dst_y: i32,
        scale_x: f32,
        scale_y: f32,
        tint: [f32; 4],
    ) {
        if scale_x <= 0.0 || scale_y <= 0.0 || dst_width == 0 || dst_height == 0 {
            return;
        }
        let is_prompt = sprite == AuthenticButtonSprite::StartPrompt;
        let is_test_rooms = sprite == AuthenticButtonSprite::TestRooms;
        let (src_bytes, src_w, rect) = if is_prompt {
            if let Some(ref p_bytes) = self.start_prompt_rgba {
                (
                    p_bytes.as_slice(),
                    self.start_prompt_width,
                    AtlasRect {
                        x: 0,
                        y: 0,
                        width: self.start_prompt_width,
                        height: self.start_prompt_height,
                    },
                )
            } else {
                return;
            }
        } else if is_test_rooms {
            if let Some(ref tr_bytes) = self.test_rooms_rgba {
                (
                    tr_bytes.as_slice(),
                    self.test_rooms_width,
                    AtlasRect {
                        x: 0,
                        y: 0,
                        width: self.test_rooms_width,
                        height: self.test_rooms_height,
                    },
                )
            } else {
                return;
            }
        } else if sprite == AuthenticButtonSprite::Credits {
            if let Some(ref cr_bytes) = self.credits_btn_rgba {
                (
                    cr_bytes.as_slice(),
                    self.credits_btn_width,
                    AtlasRect {
                        x: 0,
                        y: 0,
                        width: self.credits_btn_width,
                        height: self.credits_btn_height,
                    },
                )
            } else {
                return;
            }
        } else if sprite == AuthenticButtonSprite::TitleLogoOriginal {
            if let Some(ref orig_bytes) = self.orig_logo_rgba {
                let scaled_h = ((96 * self.orig_logo_height) / 512).clamp(1, self.orig_logo_height);
                (
                    orig_bytes.as_slice(),
                    self.orig_logo_width,
                    AtlasRect {
                        x: 0,
                        y: 0,
                        width: self.orig_logo_width,
                        height: scaled_h,
                    },
                )
            } else {
                (
                    self.rgba.as_slice(),
                    self.width,
                    AtlasRect {
                        x: 0,
                        y: 0,
                        width: 2048,
                        height: 244,
                    },
                )
            }
        } else {
            (self.rgba.as_slice(), self.width, sprite.atlas_rect())
        };

        let scaled_w = (rect.width as f32 * scale_x).round() as usize;
        let scaled_h = (rect.height as f32 * scale_y).round() as usize;

        for dy in 0..scaled_h {
            let out_y = dst_y + dy as i32;
            if out_y < 0 || out_y >= dst_height as i32 {
                continue;
            }

            let continuous_y = rect.y as f32 + (dy as f32 / scale_y);
            let y0 = (continuous_y.floor() as usize).min(rect.y + rect.height - 1);
            let y1 = (y0 + 1).min(rect.y + rect.height - 1);
            let fy = continuous_y - y0 as f32;

            for dx in 0..scaled_w {
                let out_x = dst_x + dx as i32;
                if out_x < 0 || out_x >= dst_width as i32 {
                    continue;
                }

                let continuous_x = rect.x as f32 + (dx as f32 / scale_x);
                let x0 = (continuous_x.floor() as usize).min(rect.x + rect.width - 1);
                let x1 = (x0 + 1).min(rect.x + rect.width - 1);
                let fx = continuous_x - x0 as f32;

                let idx00 = (y0 * src_w + x0) * 4;
                let idx10 = (y0 * src_w + x1) * 4;
                let idx01 = (y1 * src_w + x0) * 4;
                let idx11 = (y1 * src_w + x1) * 4;

                let sample = |c: usize| -> f32 {
                    let v00 = src_bytes[idx00 + c] as f32;
                    let v10 = src_bytes[idx10 + c] as f32;
                    let v01 = src_bytes[idx01 + c] as f32;
                    let v11 = src_bytes[idx11 + c] as f32;
                    let top = v00 * (1.0 - fx) + v10 * fx;
                    let bot = v01 * (1.0 - fx) + v11 * fx;
                    top * (1.0 - fy) + bot * fy
                };

                let s_r = sample(0) * tint[0];
                let s_g = sample(1) * tint[1];
                let s_b = sample(2) * tint[2];
                let s_a = (sample(3) / 255.0) * tint[3];

                if s_a <= 0.005 {
                    continue;
                }

                let dst_idx = (out_y as usize * dst_width + out_x as usize) * 4;
                let d_r = dst[dst_idx] as f32;
                let d_g = dst[dst_idx + 1] as f32;
                let d_b = dst[dst_idx + 2] as f32;
                let d_a = dst[dst_idx + 3] as f32 / 255.0;

                // Alpha composite (over operator)
                let out_a = s_a + d_a * (1.0 - s_a);
                if out_a > 0.0 {
                    let out_r = (s_r * s_a + d_r * d_a * (1.0 - s_a)) / out_a;
                    let out_g = (s_g * s_a + d_g * d_a * (1.0 - s_a)) / out_a;
                    let out_b = (s_b * s_a + d_b * d_a * (1.0 - s_a)) / out_a;

                    dst[dst_idx] = out_r.clamp(0.0, 255.0) as u8;
                    dst[dst_idx + 1] = out_g.clamp(0.0, 255.0) as u8;
                    dst[dst_idx + 2] = out_b.clamp(0.0, 255.0) as u8;
                    dst[dst_idx + 3] = (out_a * 255.0).clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;

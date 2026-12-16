//! Delusion 3 Roach Room 3×3 keypad sprite overlay (`dls/p_panelrun_btn.tex`, `sh2pc.exe`
//! `FUN_00586180`, `0x00586180..0x00586556`, `docs/decomp/sh2pc/sh2pc_00580000.c:480-615`).

use crate::events::stages_act2::RoachKeypadState;
use crate::events::PuzzleState;

use super::CutawayOverlayEngine;

/// 9 keypad button tiles `(u0_px, v0_px, x0_124, y0_124)` inside `256×256`
/// `data/pic/dls/p_panelrun_btn.tex` (`sh2pc.exe` `FUN_00586180` `0x00586180..0x005862af`).
///
/// Row UV stride is `0x320 >> 4 = 50.0` px (`v0 = 0, 50, 100`), while each rendered button tile
/// is `32×40` px (`0x200 >> 4 = 32.0`, `0x280 >> 4 = 40.0`, `sh2pc_00580000.c:503,509`).
const ROACH_BTN_TILES: [(f32, f32, i16, i16); 9] = [
    (0.0, 0.0, -545, -252),   // 0x005861e0: 0xfffffddf, 0xffffff04
    (32.0, 0.0, -111, -299),  // 0x005861f8: 0xffffff91, 0xfffffed5
    (64.0, 0.0, 351, -296),   // 0x00586210: 0x0000015f, 0xfffffed8
    (0.0, 50.0, -585, 333),   // 0x00586224: 0xfffffdb7, 0x0000014d
    (32.0, 50.0, -99, 302),   // 0x00586238: 0xffffff9d, 0x0000012e
    (64.0, 50.0, 365, 286),   // 0x0058624c: 0x0000016d, 0x0000011e
    (0.0, 100.0, -575, 955),  // 0x00586263: 0xfffffdc1, 0x000003bb
    (32.0, 100.0, -109, 927), // 0x00586280: 0xffffff93, 0x0000039f
    (64.0, 100.0, 354, 902),  // 0x0058629d: 0x00000162, 0x00000386
];

/// Width in PS2 pixels of each Roach Keypad button tile (`0x200 >> 4 = 32.0`, `0x005861c3`).
const ROACH_BTN_W: f32 = 32.0;
/// Height in PS2 pixels of each Roach Keypad button tile (`0x280 >> 4 = 40.0`,
/// `sh2pc.exe` `FUN_00586180`, `docs/decomp/sh2pc/sh2pc_00580000.c:503,509`).
const ROACH_BTN_H: f32 = 40.0;

/// Top 3-lamp entered-digit progress indicator quads `(x0_124, y0_124, x1_124, y1_124, v0_px, v1_px)`
/// inside `256×256` `data/pic/dls/p_panelrun_btn.tex` (`u = 100.0..200.0`, `sh2pc.exe`
/// `0x005863a1`, `0x00586465`, `0x00586516`).
///
/// Rendered cumulatively (`0..entered_len`): in `FUN_00586180`, `DAT_01d83698` (lamp 1 alpha)
/// and `DAT_01d8369c` (lamp 2 alpha) stay at `0x80` as `entered_len` advances through `2` and `3`.
const ROACH_LAMP_QUADS: [(i16, i16, i16, i16, f32, f32); 3] = [
    // Lamp 1 (`0x005863a1..0x005863ea`): x0=0xfd53, y0=0xf941, x1=0x0393, y1=0xfda1
    (-685, -1727, 915, -607, 0.0, 70.0),
    // Lamp 2 (`0x00586465..0x005864a7`): x0=0xfd49, y0=0xf990, x1=0x0389, y1=0xfdf0
    (-695, -1648, 905, -528, 85.0, 155.0),
    // Lamp 3 (`0x00586516..0x00586556`): x0=0xfd46, y0=0xf9fc, x1=0x0386, y1=0xfe5c
    (-698, -1540, 902, -420, 170.0, 240.0),
];

impl CutawayOverlayEngine {
    /// Emits the lit 3-button highlight sprites and cumulative entered-digit top indicator lamps
    /// from `data/pic/dls/p_panelrun_btn.tex` over `dls_p_panelrun` (`sh2pc.exe` `FUN_00586180`).
    pub(super) fn draw_roach_keypad(&mut self, puzzle: &PuzzleState, entered_len: i32) {
        let lit = RoachKeypadState::highlighted_buttons(puzzle);
        for &btn_idx in &lit {
            if let Some(&(u0, v0, x0_124, y0_124)) = ROACH_BTN_TILES.get(usize::from(btn_idx)) {
                let x0 = f32::from(x0_124) * 0.0625;
                let y0 = f32::from(y0_124) * 0.0625;
                self.emit_rect(
                    "dls/p_panelrun_btn",
                    x0,
                    y0,
                    x0 + ROACH_BTN_W,
                    y0 + ROACH_BTN_H,
                    u0,
                    v0,
                    u0 + ROACH_BTN_W,
                    v0 + ROACH_BTN_H,
                    1.0,
                );
            }
        }

        let lamp_count = entered_len.clamp(0, 3) as usize;
        for &(x0_124, y0_124, x1_124, y1_124, v0, v1) in ROACH_LAMP_QUADS.iter().take(lamp_count) {
            self.emit_rect(
                "dls/p_panelrun_btn",
                f32::from(x0_124) * 0.0625,
                f32::from(y0_124) * 0.0625,
                f32::from(x1_124) * 0.0625,
                f32::from(y1_124) * 0.0625,
                100.0,
                v0,
                200.0,
                v1,
                1.0,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::EventFlags;

    #[test]
    fn roach_keypad_emits_32x40_buttons_and_cumulative_lamps() {
        let flags = EventFlags::new();
        let mut puzzle = PuzzleState::new();
        // Set the 3 highlighted buttons (0-based indices 1, 4, 7 -> digits 2, 5, 8).
        puzzle.raw_mut()[crate::events::PZ_PANEL] = 1;
        puzzle.raw_mut()[crate::events::PZ_PANEL + 1] = 4;
        puzzle.raw_mut()[crate::events::PZ_PANEL + 2] = 7;

        let mut engine = CutawayOverlayEngine::new();
        engine.set_picture(Some("dls_p_panelrun"), &flags);

        for entered_len in 0..=3i32 {
            let quads = engine.evaluate_frame(&flags, &puzzle, 1, entered_len);
            assert_eq!(
                quads.len(),
                3 + entered_len as usize,
                "entered_len={entered_len} must emit 3 lit buttons + {entered_len} cumulative lamps"
            );

            // Verify first 3 quads are 32x40 button tiles on `dls/p_panelrun_btn`.
            for (i, &btn_idx) in [1usize, 4, 7].iter().enumerate() {
                let q = &quads[i];
                assert_eq!(q.sheet_name, "dls/p_panelrun_btn");
                let (u0, v0, x0_124, y0_124) = ROACH_BTN_TILES[btn_idx];
                let x0 = f32::from(x0_124) * 0.0625;
                let y0 = f32::from(y0_124) * 0.0625;
                assert!((q.vertices[0].0 - x0).abs() < 1e-4);
                assert!((q.vertices[0].1 - y0).abs() < 1e-4);
                assert!((q.vertices[2].0 - (x0 + 32.0)).abs() < 1e-4);
                assert!((q.vertices[2].1 - (y0 + 40.0)).abs() < 1e-4);
                assert!((q.vertices[0].2 - u0 / 256.0).abs() < 1e-5);
                assert!((q.vertices[0].3 - v0 / 256.0).abs() < 1e-5);
                assert!((q.vertices[2].2 - (u0 + 32.0) / 256.0).abs() < 1e-5);
                assert!((q.vertices[2].3 - (v0 + 40.0) / 256.0).abs() < 1e-5);
            }

            // Verify cumulative lamp quads 0..entered_len.
            for lamp_idx in 0..(entered_len as usize) {
                let q = &quads[3 + lamp_idx];
                let (x0_124, y0_124, x1_124, y1_124, v0, v1) = ROACH_LAMP_QUADS[lamp_idx];
                assert_eq!(q.sheet_name, "dls/p_panelrun_btn");
                assert!((q.vertices[0].0 - f32::from(x0_124) * 0.0625).abs() < 1e-4);
                assert!((q.vertices[0].1 - f32::from(y0_124) * 0.0625).abs() < 1e-4);
                assert!((q.vertices[2].0 - f32::from(x1_124) * 0.0625).abs() < 1e-4);
                assert!((q.vertices[2].1 - f32::from(y1_124) * 0.0625).abs() < 1e-4);
                assert!((q.vertices[0].2 - 100.0 / 256.0).abs() < 1e-5);
                assert!((q.vertices[0].3 - v0 / 256.0).abs() < 1e-5);
                assert!((q.vertices[2].2 - 200.0 / 256.0).abs() < 1e-5);
                assert!((q.vertices[2].3 - v1 / 256.0).abs() < 1e-5);
            }
        }
    }
}

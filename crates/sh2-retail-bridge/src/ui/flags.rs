//! Searchable `game_flag` (`0x01F7A9E0`, 8192 bits) viewer/editor with live 3-second change
//! highlighter, plus `ItemFlagBitfield` (`0x01F7A7E0`) and Flashlight toggle (`SH2-402`).

use std::time::{Duration, Instant};

use eframe::egui;

use crate::schema::RetailFrameSnapshot;
use crate::signatures::{GAME_FLAG_BYTES, ITEM_FLAG_BYTES};
use crate::trainer::{get_bit, set_flashlight, set_game_flag_bit, set_item_flag_bit};
use crate::Result;

use super::SessionRef;

const CHANGE_HIGHLIGHT_WINDOW: Duration = Duration::from_secs(3);

pub(super) struct FlagsTabState {
    search_query: String,
    only_set_bits: bool,
    only_recently_changed: bool,
    last_changed_at: Vec<Option<Instant>>,
    manual_bit_input: String,
}

impl FlagsTabState {
    pub(super) fn new() -> Self {
        Self {
            search_query: String::new(),
            only_set_bits: false,
            only_recently_changed: false,
            last_changed_at: vec![None; GAME_FLAG_BYTES * 8],
            manual_bit_input: String::new(),
        }
    }

    /// Compare previous and current `game_flag` buffers and stamp any flipped bits with `now`.
    pub(super) fn record_flag_changes(
        &mut self,
        prev: &[u8; GAME_FLAG_BYTES],
        curr: &[u8; GAME_FLAG_BYTES],
        now: Instant,
    ) {
        for byte_idx in 0..GAME_FLAG_BYTES {
            let diff = prev[byte_idx] ^ curr[byte_idx];
            if diff == 0 {
                continue;
            }
            for bit in 0..8 {
                if (diff & (1u8 << bit)) != 0 {
                    let bit_idx = byte_idx * 8 + bit;
                    self.last_changed_at[bit_idx] = Some(now);
                }
            }
        }
    }

    pub(super) fn draw(
        &mut self,
        ui: &mut egui::Ui,
        snap: Option<&RetailFrameSnapshot>,
        game_flags: &[u8; GAME_FLAG_BYTES],
        item_flags: &[u8; ITEM_FLAG_BYTES],
        session: SessionRef<'_>,
        write_armed: bool,
    ) -> Result<()> {
        let now = Instant::now();
        let can_write = write_armed && session.is_some();
        let mut res: Result<()> = Ok(());

        ui.horizontal(|ui| {
            ui.heading("Event Flags (ev_flag @ 0x01F7A9E0)");
            ui.separator();
            let mut fl = snap.is_some_and(|s| s.flashlight_on);
            if ui
                .add_enabled(can_write, egui::Checkbox::new(&mut fl, "Flashlight ON"))
                .changed()
            {
                if let Some(sess) = session {
                    if let Err(e) = set_flashlight(&sess.writer, sess.poller.addrs(), fl) {
                        res = Err(e);
                    }
                }
            }
        });

        ui.horizontal(|ui| {
            ui.label("Filter bit (dec or 0xHEX):");
            ui.add(egui::TextEdit::singleline(&mut self.search_query).desired_width(120.0));
            ui.checkbox(&mut self.only_set_bits, "Only SET (1)");
            ui.checkbox(&mut self.only_recently_changed, "Changed (< 3s)");
            ui.separator();
            ui.label("Quick toggle bit:");
            ui.add(egui::TextEdit::singleline(&mut self.manual_bit_input).desired_width(72.0));
            if ui
                .add_enabled(can_write, egui::Button::new("Toggle"))
                .clicked()
            {
                if let Some(bit) = parse_bit_query(self.manual_bit_input.trim()) {
                    if let Some(sess) = session {
                        let cur = get_bit(game_flags, bit);
                        if let Err(e) = set_game_flag_bit(
                            &sess.reader,
                            &sess.writer,
                            sess.poller.addrs(),
                            bit,
                            !cur,
                        ) {
                            res = Err(e);
                        }
                    }
                }
            }
        });

        let filter_num = parse_bit_query(self.search_query.trim());

        egui::ScrollArea::vertical()
            .id_salt("game_flags_scroll")
            .max_height(310.0)
            .show(ui, |ui| {
                egui::Grid::new("game_flags_grid")
                    .striped(true)
                    .num_columns(5)
                    .show(ui, |ui| {
                        ui.strong("Bit (Dec)");
                        ui.strong("Bit (Hex)");
                        ui.strong("Word[idx]");
                        ui.strong("Value");
                        ui.strong("Status");
                        ui.end_row();

                        let mut shown = 0usize;
                        for bit in 0..(GAME_FLAG_BYTES * 8) {
                            let val = get_bit(game_flags, bit);
                            let recent = self.last_changed_at[bit].is_some_and(|ts| {
                                now.duration_since(ts) <= CHANGE_HIGHLIGHT_WINDOW
                            });
                            if self.only_set_bits && !val {
                                continue;
                            }
                            if self.only_recently_changed && !recent {
                                continue;
                            }
                            if let Some(q) = filter_num {
                                if bit != q {
                                    continue;
                                }
                            } else if !self.search_query.trim().is_empty() {
                                let dec = bit.to_string();
                                let hex = format!("{bit:x}");
                                let q = self.search_query.trim().to_ascii_lowercase();
                                if !dec.contains(&q) && !hex.contains(&q) {
                                    continue;
                                }
                            }

                            let label_color = if recent {
                                egui::Color32::from_rgb(255, 210, 60)
                            } else if val {
                                egui::Color32::from_rgb(130, 230, 150)
                            } else {
                                ui.visuals().text_color()
                            };
                            ui.colored_label(label_color, format!("{bit}"));
                            ui.colored_label(label_color, format!("0x{bit:04X}"));
                            ui.label(format!("[{}] & 1<<{}", bit / 32, bit % 32));
                            let mut checked = val;
                            if ui
                                .add_enabled(can_write, egui::Checkbox::without_text(&mut checked))
                                .changed()
                            {
                                if let Some(sess) = session {
                                    if let Err(e) = set_game_flag_bit(
                                        &sess.reader,
                                        &sess.writer,
                                        sess.poller.addrs(),
                                        bit,
                                        checked,
                                    ) {
                                        res = Err(e);
                                    }
                                }
                            }
                            ui.label(if recent { "CHANGED" } else { "" });
                            ui.end_row();

                            shown += 1;
                            if shown >= 256 {
                                break;
                            }
                        }
                    });
            });

        ui.separator();
        ui.heading("Inventory / Acquired Items Bitfield (ItemFlagBitfield @ 0x01F7A7E0)");
        egui::ScrollArea::vertical()
            .id_salt("item_flags_scroll")
            .max_height(140.0)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for bit in 0..(ITEM_FLAG_BYTES * 8) {
                        let mut has = get_bit(item_flags, bit);
                        if ui
                            .add_enabled(
                                can_write,
                                egui::Checkbox::new(&mut has, format!("{bit:02X}")),
                            )
                            .changed()
                        {
                            if let Some(sess) = session {
                                if let Err(e) = set_item_flag_bit(
                                    &sess.reader,
                                    &sess.writer,
                                    sess.poller.addrs(),
                                    bit,
                                    has,
                                ) {
                                    res = Err(e);
                                }
                            }
                        }
                    }
                });
            });

        res
    }
}

fn parse_bit_query(s: &str) -> Option<usize> {
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        usize::from_str_radix(hex, 16).ok()
    } else {
        s.parse::<usize>().ok()
    }
}

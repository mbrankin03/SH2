//! Live SFX (`se_2d` / `se_3d` 120 Hz event log) and `Effect2` (`hh_class_manager`,
//! `FUN_004cabb0`) VFX Pool Inspector panel (`SH2-402`).

use std::collections::{BTreeMap, VecDeque};

use eframe::egui;

use crate::schema::{RetailAudioSnapshot, RetailEffect2Instance, RetailFrameSnapshot};

const MAX_SE_LOG_ENTRIES: usize = 200;

/// Single edge-triggered SFX event recorded by the 120 Hz audio poller.
#[derive(Debug, Clone)]
pub(super) struct SeEventEntry {
    pub elapsed_ms: u64,
    pub is_3d: bool,
    pub slot: u8,
    pub se_id: i32,
    pub pos_mm: Option<[f32; 3]>,
}

#[derive(Default)]
pub(super) struct AudioVfxTabState {
    pub recent_se_log: VecDeque<SeEventEntry>,
    prev_se_3d: [i32; 8],
    prev_se_2d: [i32; 4],
    effect2_filter: String,
}

impl AudioVfxTabState {
    /// Detect newly started 2D/3D SE IDs on each 120 Hz poll and push them into `recent_se_log`.
    pub(super) fn record_audio_diff(&mut self, audio: &RetailAudioSnapshot, elapsed_ms: u64) {
        let mut curr_3d = [0i32; 8];
        for ch in &audio.se_3d_channels {
            let idx = usize::from(ch.slot);
            if idx < curr_3d.len() {
                curr_3d[idx] = ch.se_id;
                if self.prev_se_3d[idx] != ch.se_id {
                    self.push_log(SeEventEntry {
                        elapsed_ms,
                        is_3d: true,
                        slot: ch.slot,
                        se_id: ch.se_id,
                        pos_mm: Some(ch.pos_mm),
                    });
                }
            }
        }
        self.prev_se_3d = curr_3d;

        let mut curr_2d = [0i32; 4];
        for ch in &audio.se_2d_channels {
            let idx = usize::from(ch.slot);
            if idx < curr_2d.len() {
                curr_2d[idx] = ch.se_id;
                if self.prev_se_2d[idx] != ch.se_id {
                    self.push_log(SeEventEntry {
                        elapsed_ms,
                        is_3d: false,
                        slot: ch.slot,
                        se_id: ch.se_id,
                        pos_mm: None,
                    });
                }
            }
        }
        self.prev_se_2d = curr_2d;
    }

    fn push_log(&mut self, entry: SeEventEntry) {
        if self.recent_se_log.len() >= MAX_SE_LOG_ENTRIES {
            self.recent_se_log.pop_front();
        }
        self.recent_se_log.push_back(entry);
    }

    pub(super) fn draw(
        &mut self,
        ui: &mut egui::Ui,
        snap: Option<&RetailFrameSnapshot>,
        effect2: &[RetailEffect2Instance],
    ) {
        ui.heading("Live SFX Channels (se_3d @ 0x01D7E9B8, se_2d @ 0x01D7EBD8)");
        if let Some(s) = snap {
            ui.label(format!(
                "Active 3D SE: {} (reported count={}) | Active 2D SE: {}",
                s.audio.se_3d_channels.len(),
                s.audio.se_3d_active_count,
                s.audio.se_2d_channels.len()
            ));
            for ch in &s.audio.se_3d_channels {
                ui.label(format!(
                    "  3D[{}] se_id={} pos=({:.0}, {:.0}, {:.0}) mm vol={:.2}",
                    ch.slot, ch.se_id, ch.pos_mm[0], ch.pos_mm[1], ch.pos_mm[2], ch.volume_param
                ));
            }
            for ch in &s.audio.se_2d_channels {
                ui.label(format!(
                    "  2D[{}] se_id={} timer_vol={:.2}",
                    ch.slot, ch.se_id, ch.timer_param
                ));
            }
        }

        ui.horizontal(|ui| {
            ui.strong("Recent SE Event Log (120 Hz poll):");
            if ui.button("Clear Log").clicked() {
                self.recent_se_log.clear();
            }
        });
        egui::ScrollArea::vertical()
            .id_salt("se_log_scroll")
            .max_height(130.0)
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for ev in &self.recent_se_log {
                    let kind = if ev.is_3d { "3D" } else { "2D" };
                    let pos = ev
                        .pos_mm
                        .map(|p| format!(" @ ({:.0}, {:.0}, {:.0})", p[0], p[1], p[2]))
                        .unwrap_or_default();
                    ui.monospace(format!(
                        "[{:>7}ms] {kind}[{}] se_id={}{pos}",
                        ev.elapsed_ms, ev.slot, ev.se_id
                    ));
                }
            });

        ui.separator();
        ui.horizontal(|ui| {
            ui.heading(format!(
                "Effect2 VFX Pool Inspector (hh_class_manager — {} active)",
                effect2.len()
            ));
            ui.label("Filter:");
            ui.add(
                egui::TextEdit::singleline(&mut self.effect2_filter)
                    .desired_width(150.0)
                    .hint_text("Water, Blood, Flame..."),
            );
        });

        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for inst in effect2 {
            *counts.entry(inst.class_name.as_str()).or_insert(0) += 1;
        }
        if !counts.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for (name, count) in counts {
                    ui.label(format!("{name}: {count}"));
                }
            });
        }

        let q = self.effect2_filter.trim().to_ascii_lowercase();
        egui::ScrollArea::vertical()
            .id_salt("effect2_table_scroll")
            .max_height(210.0)
            .show(ui, |ui| {
                egui::Grid::new("effect2_grid")
                    .striped(true)
                    .num_columns(5)
                    .show(ui, |ui| {
                        ui.strong("Class");
                        ui.strong("Name");
                        ui.strong("Handle");
                        ui.strong("Pos (mm)");
                        ui.strong("Timer (s)");
                        ui.end_row();

                        for inst in effect2 {
                            if !q.is_empty()
                                && !inst.class_name.to_ascii_lowercase().contains(&q)
                                && !inst.class_id.to_string().contains(&q)
                            {
                                continue;
                            }
                            ui.label(format!("{}", inst.class_id));
                            ui.label(&inst.class_name);
                            ui.label(format!("{}", inst.handle));
                            ui.label(format!(
                                "({:.0}, {:.0}, {:.0})",
                                inst.pos_mm[0], inst.pos_mm[1], inst.pos_mm[2]
                            ));
                            ui.label(format!("{:.2}", inst.timer_s));
                            ui.end_row();
                        }
                    });
            });
    }
}

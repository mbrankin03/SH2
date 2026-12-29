//! Stage/Room Warp, `(X, Y, Z, Yaw)` Teleport, and 1-click `reports/.../telemetry.json` sync
//! panel (`SH2-402`).

use std::path::PathBuf;

use eframe::egui;
use sh2_core::room_loader::stage_room_descriptor;

use crate::schema::RetailFrameSnapshot;
use crate::trainer::{
    check_fmv_playback_guard, import_playtest_telemetry_json, teleport_player,
    trigger_stage_room_warp, PlaytestReportImport,
};
use crate::Result;

use super::SessionRef;

pub(super) struct WarpTabState {
    target_stage_id: u8,
    pos_mm: [f32; 3],
    yaw_rad: f32,
    report_path_input: String,
    reports_root: PathBuf,
    recent_reports: Vec<PathBuf>,
    last_import: Option<PlaytestReportImport>,
    feedback: String,
    feedback_is_warning: bool,
}

impl WarpTabState {
    pub(super) fn new() -> Self {
        let reports_root = std::env::var("SH2_REPORTS_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("reports"));
        let mut s = Self {
            target_stage_id: 1,
            pos_mm: [0.0, 0.0, 0.0],
            yaw_rad: 0.0,
            report_path_input: String::new(),
            reports_root,
            recent_reports: Vec::new(),
            last_import: None,
            feedback: String::new(),
            feedback_is_warning: false,
        };
        s.refresh_recent_reports();
        s
    }

    fn refresh_recent_reports(&mut self) {
        self.recent_reports.clear();
        let Ok(days) = std::fs::read_dir(&self.reports_root) else {
            return;
        };
        let mut found = Vec::new();
        for day_entry in days.flatten() {
            let day_path = day_entry.path();
            if !day_path.is_dir() {
                continue;
            }
            if let Ok(bundles) = std::fs::read_dir(&day_path) {
                for bundle in bundles.flatten() {
                    let tel = bundle.path().join("telemetry.json");
                    if tel.is_file() {
                        found.push(tel);
                    }
                }
            }
        }
        found.sort();
        found.reverse();
        found.truncate(25);
        self.recent_reports = found;
    }

    pub(super) fn draw(
        &mut self,
        ui: &mut egui::Ui,
        snap: Option<&RetailFrameSnapshot>,
        session: SessionRef<'_>,
        write_armed: bool,
    ) -> Result<()> {
        ui.heading("Stage / Room Warp & Coordinate Teleport");

        if let Some(s) = snap {
            let stage_label = stage_room_descriptor(u16::from(s.stage_id))
                .map(|d| format!("{} ({})", d.stage_name, d.default_room_id))
                .unwrap_or_else(|| "Unknown".to_string());
            ui.label(format!(
                "Live: Stage {} [{}] | Room {:#04x} | EventIndex={} | Transition={}",
                s.stage_id, stage_label, s.room_id, s.event_index, s.transition_state
            ));
            if let Some(ref p) = s.player {
                ui.horizontal(|ui| {
                    ui.label(format!(
                        "Player: ({:.1}, {:.1}, {:.1}) mm | Yaw={:.3} rad ({:.1} deg) | Anim clip={} frame={:.2}",
                        p.pos_mm[0],
                        p.pos_mm[1],
                        p.pos_mm[2],
                        p.yaw_rad,
                        p.yaw_rad.to_degrees(),
                        p.anim_clip_id,
                        p.anim_frame_abs,
                    ));
                    if ui.button("Copy Current").clicked() {
                        self.target_stage_id = s.stage_id.clamp(1, 58);
                        self.pos_mm = p.pos_mm;
                        self.yaw_rad = p.yaw_rad;
                    }
                });
            }
        } else {
            ui.label("Attach to sh2pc.exe to view live coordinates.");
        }

        ui.separator();

        // Stage selector (all 58 canonical retail stages from sh2-core::room_loader)
        ui.horizontal(|ui| {
            ui.label("Target Stage (1..=58):");
            let selected_label = stage_room_descriptor(u16::from(self.target_stage_id))
                .map(|d| {
                    format!(
                        "{:02} — {} ({})",
                        d.stage_id, d.stage_name, d.default_room_id
                    )
                })
                .unwrap_or_else(|| format!("Stage {}", self.target_stage_id));
            egui::ComboBox::from_id_salt("stage_warp_combo")
                .selected_text(selected_label)
                .width(340.0)
                .show_ui(ui, |ui| {
                    for sid in 1..=58u8 {
                        if let Some(d) = stage_room_descriptor(u16::from(sid)) {
                            let label = format!(
                                "{:02} — {} ({})",
                                d.stage_id, d.stage_name, d.default_room_id
                            );
                            ui.selectable_value(&mut self.target_stage_id, sid, label);
                        }
                    }
                });
        });

        ui.horizontal(|ui| {
            ui.label("X (mm):");
            ui.add(egui::DragValue::new(&mut self.pos_mm[0]).speed(25.0));
            ui.label("Y (mm):");
            ui.add(egui::DragValue::new(&mut self.pos_mm[1]).speed(25.0));
            ui.label("Z (mm):");
            ui.add(egui::DragValue::new(&mut self.pos_mm[2]).speed(25.0));
            ui.label("Yaw (rad):");
            ui.add(egui::DragValue::new(&mut self.yaw_rad).speed(0.05));
        });

        let mut res: Result<()> = Ok(());
        ui.horizontal(|ui| {
            let can_write = write_armed && session.is_some();
            if ui
                .add_enabled(can_write, egui::Button::new("Teleport In-Place"))
                .clicked()
            {
                if let Some(sess) = session {
                    match check_fmv_playback_guard(&sess.reader, sess.poller.addrs(), false) {
                        Ok(Some(msg)) => {
                            self.feedback = format!("Warning: {msg}");
                            self.feedback_is_warning = true;
                        }
                        Ok(None) => match sess.poller.read_player_va(&sess.reader) {
                            Ok(Some(player_va)) => {
                                if let Err(e) = teleport_player(
                                    &sess.writer,
                                    player_va,
                                    self.pos_mm,
                                    self.yaw_rad,
                                ) {
                                    res = Err(e);
                                } else {
                                    self.feedback = "Teleported player in-place.".into();
                                    self.feedback_is_warning = false;
                                }
                            }
                            Ok(None) => {}
                            Err(e) => res = Err(e),
                        },
                        Err(e) => res = Err(e),
                    }
                }
            }
            if ui
                .add_enabled(
                    can_write,
                    egui::Button::new("Clean Stage/Room Warp (FUN_004017e0)"),
                )
                .clicked()
            {
                if let Some(sess) = session {
                    match check_fmv_playback_guard(&sess.reader, sess.poller.addrs(), false) {
                        Ok(Some(msg)) => {
                            self.feedback = format!("Warning: {msg}");
                            self.feedback_is_warning = true;
                        }
                        Ok(None) => {
                            let cur_stage = snap.map(|s| s.stage_id).unwrap_or(0);
                            if let Err(e) = trigger_stage_room_warp(
                                &sess.writer,
                                sess.poller.addrs(),
                                cur_stage,
                                self.target_stage_id,
                                self.pos_mm,
                                self.yaw_rad,
                            ) {
                                res = Err(e);
                            } else {
                                self.feedback = format!(
                                    "Triggered clean warp -> Stage {} at ({:.1}, {:.1}, {:.1})",
                                    self.target_stage_id,
                                    self.pos_mm[0],
                                    self.pos_mm[1],
                                    self.pos_mm[2]
                                );
                                self.feedback_is_warning = false;
                            }
                        }
                        Err(e) => res = Err(e),
                    }
                }
            }
        });

        if !self.feedback.is_empty() {
            let color = if self.feedback_is_warning {
                egui::Color32::from_rgb(245, 190, 75)
            } else {
                egui::Color32::from_rgb(130, 220, 150)
            };
            ui.colored_label(color, &self.feedback);
        }

        ui.separator();
        ui.heading("1-Click Playtest Report Sync (reports/.../telemetry.json)");
        ui.horizontal(|ui| {
            ui.label("Path:");
            ui.add(
                egui::TextEdit::singleline(&mut self.report_path_input)
                    .desired_width(480.0)
                    .hint_text("reports/YYYY-MM-DD/.../telemetry.json"),
            );
            if ui.button("Load JSON").clicked() {
                let p = PathBuf::from(self.report_path_input.trim());
                match import_playtest_telemetry_json(&p) {
                    Ok(imp) => self.apply_imported_report(imp),
                    Err(e) => res = Err(e),
                }
            }
            if ui.button("Refresh List").clicked() {
                self.refresh_recent_reports();
            }
        });

        if let Some(ref imp) = self.last_import {
            ui.label(format!(
                "Loaded: {} | stage={:?} room={:?} pos=({:.1}, {:.1}, {:.1}) yaw={:.2} | note: {}",
                imp.report_id,
                imp.stage_id,
                imp.room_id,
                imp.player_pos_mm[0],
                imp.player_pos_mm[1],
                imp.player_pos_mm[2],
                imp.resolved_yaw_rad(),
                imp.note
            ));
        }

        egui::ScrollArea::vertical()
            .id_salt("recent_reports_scroll")
            .max_height(220.0)
            .show(ui, |ui| {
                let paths = self.recent_reports.clone();
                for path in paths {
                    let display = path
                        .strip_prefix(&self.reports_root)
                        .unwrap_or(&path)
                        .display()
                        .to_string();
                    ui.horizontal(|ui| {
                        if ui.button("Load").clicked() {
                            self.report_path_input = path.display().to_string();
                            match import_playtest_telemetry_json(&path) {
                                Ok(imp) => self.apply_imported_report(imp),
                                Err(e) => res = Err(e),
                            }
                        }
                        if ui
                            .add_enabled(
                                write_armed && session.is_some(),
                                egui::Button::new("Load & Warp"),
                            )
                            .clicked()
                        {
                            self.report_path_input = path.display().to_string();
                            match import_playtest_telemetry_json(&path) {
                                Ok(imp) => {
                                    self.apply_imported_report(imp);
                                    if let Some(sess) = session {
                                        match check_fmv_playback_guard(
                                            &sess.reader,
                                            sess.poller.addrs(),
                                            false,
                                        ) {
                                            Ok(Some(msg)) => {
                                                self.feedback = format!(
                                                    "Report `{display}` loaded, but warp was refused: {msg}"
                                                );
                                                self.feedback_is_warning = true;
                                            }
                                            Ok(None) => {
                                                let cur_stage =
                                                    snap.map(|s| s.stage_id).unwrap_or(0);
                                                if let Err(e) = trigger_stage_room_warp(
                                                    &sess.writer,
                                                    sess.poller.addrs(),
                                                    cur_stage,
                                                    self.target_stage_id,
                                                    self.pos_mm,
                                                    self.yaw_rad,
                                                ) {
                                                    res = Err(e);
                                                } else {
                                                    self.feedback =
                                                        format!("Warped to report `{display}`");
                                                    self.feedback_is_warning = false;
                                                }
                                            }
                                            Err(e) => res = Err(e),
                                        }
                                    }
                                }
                                Err(e) => res = Err(e),
                            }
                        }
                        ui.label(display);
                    });
                }
            });

        res
    }

    fn apply_imported_report(&mut self, imp: PlaytestReportImport) {
        if let Some(sid) = imp.stage_id {
            if (1..=58).contains(&sid) {
                self.target_stage_id = sid;
            }
        }
        self.pos_mm = imp.player_pos_mm;
        self.yaw_rad = imp.resolved_yaw_rad();
        self.feedback = format!("Imported telemetry from `{}`", imp.report_id);
        self.feedback_is_warning = false;
        self.last_import = Some(imp);
    }
}

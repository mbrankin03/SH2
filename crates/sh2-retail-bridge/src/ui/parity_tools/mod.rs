//! Phase 4 (`SH2-403`) `egui` Trainer tab: Golden Trace Recording, Headless `--diff-trace`,
//! Scripted `warp-capture` (in-process thread for `ptrace_scope=1` compatibility), and
//! `compare-sweep` visual diffing.

mod jobs;

use std::fs::File;
use std::io::BufWriter;
use std::sync::mpsc::{Receiver, TryRecvError};

use eframe::egui;

use crate::schema::{GoldenTraceWriter, RetailFrameSnapshot};

use super::SessionRef;

/// Persistent UI state for the "Trace Diff & Capture" (`SH2-403`) Trainer tab.
pub struct ParityToolsTabState {
    // Golden Trace recording + --diff-trace
    pub trace_path: String,
    pub diff_json_out: String,
    pub pos_tol_mm: String,
    pub yaw_tol_deg: String,
    pub cam_tol_mm: String,
    recorder: Option<GoldenTraceWriter<BufWriter<File>>>,
    recorded_frames: u64,

    // Scripted warp-capture + compare-sweep
    pub use_custom_plan: bool,
    pub source_json_path: String,
    pub rooms_filter: String,
    pub settle_ms: String,
    pub retail_out_dir: String,
    pub capture_cmd_tpl: String,
    pub sweep_dir: String,

    // Background job output
    job_running: bool,
    job_label: String,
    job_rx: Option<Receiver<String>>,
    pub output_log: String,
}

impl Default for ParityToolsTabState {
    fn default() -> Self {
        Self {
            trace_path: "traces/retail_trace.jsonl".to_string(),
            diff_json_out: "reports/diff.json".to_string(),
            pos_tol_mm: "1.0".to_string(),
            yaw_tol_deg: "0.5".to_string(),
            cam_tol_mm: "5.0".to_string(),
            recorder: None,
            recorded_frames: 0,
            use_custom_plan: false,
            source_json_path: "reports/sweep/report.json".to_string(),
            rooms_filter: "er01,ob01".to_string(),
            settle_ms: "2500".to_string(),
            retail_out_dir: "reports/retail_ref".to_string(),
            capture_cmd_tpl: String::new(),
            sweep_dir: "reports/sweep".to_string(),
            job_running: false,
            job_label: String::new(),
            job_rx: None,
            output_log: String::new(),
        }
    }
}

impl ParityToolsTabState {
    /// Feed a freshly polled snapshot into the active Golden Trace recorder, if recording.
    pub fn on_polled_snapshot(&mut self, snap: &RetailFrameSnapshot) {
        if let Some(ref mut writer) = self.recorder {
            if writer.write_frame(snap.clone()).is_ok() {
                self.recorded_frames = self.recorded_frames.saturating_add(1);
            }
        }
    }

    /// Poll completion messages from any running background job (`--diff-trace`, `warp-capture`,
    /// or `compare-sweep`). Always clears `job_running` on channel disconnect so a worker exit or
    /// panic can never wedge the UI buttons.
    pub fn poll_background_job(&mut self) {
        let Some(ref rx) = self.job_rx else {
            return;
        };
        loop {
            match rx.try_recv() {
                Ok(msg) => {
                    if !self.output_log.is_empty() {
                        self.output_log.push('\n');
                    }
                    self.output_log.push_str(&msg);
                    if msg.starts_with("[DONE]") || msg.starts_with("[ERROR]") {
                        self.job_running = false;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.job_running = false;
                    break;
                }
            }
        }
        if !self.job_running {
            self.job_rx = None;
        }
    }

    /// Render the Phase 4 "Trace Diff & Capture" tab.
    pub fn draw(
        &mut self,
        ui: &mut egui::Ui,
        session: SessionRef<'_>,
        poll_hz: u32,
        write_mode_armed: bool,
    ) {
        self.poll_background_job();
        if self.job_running {
            ui.ctx().request_repaint();
        }

        egui::ScrollArea::vertical().show(ui, |ui| {
            self.draw_trace_diff_section(ui, session, poll_hz);
            ui.separator();
            self.draw_warp_capture_section(ui, session, write_mode_armed);
            ui.separator();

            ui.horizontal(|ui| {
                ui.heading("Output Log");
                if self.job_running {
                    ui.spinner();
                    ui.label(format!("Running {}...", self.job_label));
                }
                if ui.button("Clear").clicked() {
                    self.output_log.clear();
                }
            });
            egui::ScrollArea::vertical()
                .id_salt("parity_tools_log")
                .max_height(180.0)
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.output_log)
                            .code_editor()
                            .desired_width(f32::INFINITY)
                            .interactive(false),
                    );
                });
        });
    }

    fn draw_trace_diff_section(
        &mut self,
        ui: &mut egui::Ui,
        session: SessionRef<'_>,
        poll_hz: u32,
    ) {
        ui.heading("Golden Trace Recorder & Headless Diff (`sh2-app --diff-trace`)");
        ui.horizontal(|ui| {
            ui.label("Trace JSONL:");
            ui.text_edit_singleline(&mut self.trace_path);
            ui.label("Diff JSON:");
            ui.text_edit_singleline(&mut self.diff_json_out);
        });
        ui.horizontal(|ui| {
            ui.label("Pos tol (mm):");
            ui.add(egui::TextEdit::singleline(&mut self.pos_tol_mm).desired_width(48.0));
            ui.label("Yaw tol (deg):");
            ui.add(egui::TextEdit::singleline(&mut self.yaw_tol_deg).desired_width(48.0));
            ui.label("Cam tol (mm):");
            ui.add(egui::TextEdit::singleline(&mut self.cam_tol_mm).desired_width(48.0));
        });
        ui.horizontal(|ui| {
            if self.recorder.is_some() {
                if ui
                    .button(format!("Stop Recording ({} frames)", self.recorded_frames))
                    .clicked()
                {
                    if let Some(mut w) = self.recorder.take() {
                        let _ = w.flush();
                    }
                    self.append_log(format!(
                        "[DONE] Saved {} frames to {}",
                        self.recorded_frames, self.trace_path
                    ));
                }
            } else {
                let can_rec = session.is_some();
                if ui
                    .add_enabled(can_rec, egui::Button::new("Record Golden Trace"))
                    .clicked()
                {
                    if let Some(sess) = session {
                        self.start_recording(sess, poll_hz);
                    }
                }
            }

            let can_diff = !self.job_running && self.recorder.is_none();
            if ui
                .add_enabled(can_diff, egui::Button::new("Run --diff-trace"))
                .clicked()
            {
                self.spawn_diff_trace_job();
            }
        });
    }

    fn draw_warp_capture_section(
        &mut self,
        ui: &mut egui::Ui,
        session: SessionRef<'_>,
        write_mode_armed: bool,
    ) {
        ui.heading("Scripted Retail Warp-Capture & Visual Sweep Comparison");
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.use_custom_plan, false, "From Sweep report.json");
            ui.radio_value(&mut self.use_custom_plan, true, "Custom Plan JSON");
            ui.text_edit_singleline(&mut self.source_json_path);
        });
        ui.horizontal(|ui| {
            ui.label("Rooms (CSV):");
            ui.add(egui::TextEdit::singleline(&mut self.rooms_filter).desired_width(140.0));
            ui.label("Settle (ms):");
            ui.add(egui::TextEdit::singleline(&mut self.settle_ms).desired_width(60.0));
            ui.label("Out Dir:");
            ui.text_edit_singleline(&mut self.retail_out_dir);
        });
        ui.horizontal(|ui| {
            ui.label("Capture Cmd (optional, {out}):");
            ui.text_edit_singleline(&mut self.capture_cmd_tpl);
        });
        ui.horizontal(|ui| {
            ui.label("Sweep Dir:");
            ui.text_edit_singleline(&mut self.sweep_dir);
        });
        ui.horizontal(|ui| {
            let can_capture = !self.job_running && write_mode_armed && session.is_some();
            if ui
                .add_enabled(can_capture, egui::Button::new("Run Warp-Capture"))
                .on_disabled_hover_text("Attach to sh2pc.exe and arm Write Mode first")
                .clicked()
            {
                if let Some(sess) = session {
                    self.spawn_warp_capture_job(sess);
                }
            }

            let can_cmp = !self.job_running;
            if ui
                .add_enabled(can_cmp, egui::Button::new("Compare vs Sweep"))
                .clicked()
            {
                self.spawn_compare_sweep_job();
            }
        });
    }

    fn append_log(&mut self, msg: String) {
        if !self.output_log.is_empty() {
            self.output_log.push('\n');
        }
        self.output_log.push_str(&msg);
    }
}

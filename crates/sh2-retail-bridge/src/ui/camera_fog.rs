//! Camera (`vcWork`), Free-Cam / Camera Lock, Fog (`.fcl`), and Cutscene Inspector panel
//! (`SH2-402`).

use eframe::egui;

use crate::schema::RetailFrameSnapshot;
use crate::trainer::write_camera_pose;
use crate::Result;

use super::SessionRef;

pub(super) struct CameraFogTabState {
    pub camera_lock: bool,
    pub locked_eye_mm: [f32; 3],
    pub locked_target_mm: [f32; 3],
    pub locked_fov: f32,
}

impl Default for CameraFogTabState {
    fn default() -> Self {
        Self {
            camera_lock: false,
            locked_eye_mm: [0.0, -1500.0, 2000.0],
            locked_target_mm: [0.0, -1200.0, 0.0],
            locked_fov: 448.0,
        }
    }
}

impl CameraFogTabState {
    pub(super) fn draw(
        &mut self,
        ui: &mut egui::Ui,
        snap: Option<&RetailFrameSnapshot>,
        session: SessionRef<'_>,
        write_armed: bool,
    ) -> Result<()> {
        let can_write = write_armed && session.is_some();

        ui.heading("Camera (vcWork @ 0x01F8123C) & Free-Cam Lock");
        if let Some(s) = snap {
            let c = &s.camera;
            let fov_deg = sh2_core::camera::kinematics::fov_y_from_ps2_projection_unclamped(c.fov)
                .to_degrees();
            ui.label(format!(
                "Live Eye:    ({:.1}, {:.1}, {:.1}) mm",
                c.eye_mm[0], c.eye_mm[1], c.eye_mm[2]
            ));
            ui.label(format!(
                "Live Target: ({:.1}, {:.1}, {:.1}) mm",
                c.target_mm[0], c.target_mm[1], c.target_mm[2]
            ));
            ui.label(format!(
                "Angles: pitch={:.3} rad, yaw={:.3} rad | scr_z={:.1} ({fov_deg:.2} deg)",
                c.angles_xy_rad[0], c.angles_xy_rad[1], c.fov
            ));

            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        can_write,
                        egui::Checkbox::new(&mut self.camera_lock, "Lock / Free-Cam Override"),
                    )
                    .changed()
                    && self.camera_lock
                {
                    self.locked_eye_mm = c.eye_mm;
                    self.locked_target_mm = c.target_mm;
                    self.locked_fov = c.fov;
                }
                if ui.button("Snapshot Current Camera").clicked() {
                    self.locked_eye_mm = c.eye_mm;
                    self.locked_target_mm = c.target_mm;
                    self.locked_fov = c.fov;
                }
            });
        } else {
            ui.label("Attach to sh2pc.exe to view live camera state.");
        }

        ui.horizontal(|ui| {
            ui.label("Lock Eye:");
            ui.add(egui::DragValue::new(&mut self.locked_eye_mm[0]).speed(20.0));
            ui.add(egui::DragValue::new(&mut self.locked_eye_mm[1]).speed(20.0));
            ui.add(egui::DragValue::new(&mut self.locked_eye_mm[2]).speed(20.0));
        });
        ui.horizontal(|ui| {
            ui.label("Lock Target:");
            ui.add(egui::DragValue::new(&mut self.locked_target_mm[0]).speed(20.0));
            ui.add(egui::DragValue::new(&mut self.locked_target_mm[1]).speed(20.0));
            ui.add(egui::DragValue::new(&mut self.locked_target_mm[2]).speed(20.0));
        });
        let mut res: Result<()> = Ok(());
        ui.horizontal(|ui| {
            ui.label("Lock FOV (scr_z):");
            ui.add(
                egui::DragValue::new(&mut self.locked_fov)
                    .speed(2.0)
                    .range(100.0..=1500.0),
            );
            if ui
                .add_enabled(can_write, egui::Button::new("Write Once"))
                .clicked()
            {
                if let Some(sess) = session {
                    if let Err(e) = write_camera_pose(
                        &sess.writer,
                        sess.poller.addrs(),
                        self.locked_eye_mm,
                        self.locked_target_mm,
                        self.locked_fov,
                    ) {
                        res = Err(e);
                    }
                }
            }
        });
        res?;

        ui.separator();
        ui.heading("Depth Fog (.fcl) & Cutscene State");
        if let Some(s) = snap {
            let f = &s.fog;
            ui.label(format!(
                "Fog Near: {:.1} mm | Fog Far: {:.1} mm | Speed: {:.3}",
                f.near, f.far, f.speed
            ));
            ui.horizontal(|ui| {
                ui.label(format!("Active RGB: {:#08X}", f.active_rgb));
                draw_rgb_swatch(ui, f.active_rgb);
                ui.separator();
                ui.label(format!("Base RGB: {:#08X}", f.base_rgb));
                draw_rgb_swatch(ui, f.base_rgb);
            });
            ui.label(format!(
                "Cutscene: id={} | pos={:.2} | timer={:.2} | inventory_status={} | dying={}",
                s.cutscene_id,
                s.cutscene_pos,
                s.cutscene_timer,
                s.inventory_status,
                s.player_is_dying
            ));
        }
        Ok(())
    }
}

fn draw_rgb_swatch(ui: &mut egui::Ui, rgb: u32) {
    let r = ((rgb >> 16) & 0xFF) as u8;
    let g = ((rgb >> 8) & 0xFF) as u8;
    let b = (rgb & 0xFF) as u8;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(28.0, 14.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, 2.0, egui::Color32::from_rgb(r, g, b));
}

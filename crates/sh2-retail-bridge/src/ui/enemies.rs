//! Enemy & Combat Lab panel: live `SubCharacter` pool table, God Mode, Freeze Enemies, and
//! per-actor HP overrides (`SH2-402`).

use std::collections::HashMap;

use eframe::egui;

use crate::schema::RetailFrameSnapshot;
use crate::trainer::set_actor_hp;
use crate::Result;

use super::SessionRef;

#[derive(Default)]
pub(super) struct EnemiesTabState {
    pub god_mode: bool,
    pub freeze_enemies: bool,
    pub one_hit_kill: bool,
    pub frozen_positions: HashMap<i32, ([f32; 3], f32)>,
}

impl EnemiesTabState {
    pub(super) fn draw(
        &mut self,
        ui: &mut egui::Ui,
        snap: Option<&RetailFrameSnapshot>,
        session: SessionRef<'_>,
        write_armed: bool,
    ) -> Result<()> {
        let can_write = write_armed && session.is_some();

        ui.heading("Enemy & Combat Lab (SubCharacter Pool @ 0x01FB1000)");
        ui.horizontal(|ui| {
            ui.add_enabled(
                can_write,
                egui::Checkbox::new(&mut self.god_mode, "God Mode (Lock HP=100)"),
            );
            ui.add_enabled(
                can_write,
                egui::Checkbox::new(&mut self.freeze_enemies, "Freeze Enemy Positions"),
            );
            ui.add_enabled(
                can_write,
                egui::Checkbox::new(&mut self.one_hit_kill, "1-Hit Kill (HP=1)"),
            );
        });

        let Some(s) = snap else {
            ui.label("Attach to sh2pc.exe to inspect active SubCharacter slots.");
            return Ok(());
        };

        let player_pos = s.player.as_ref().map(|p| p.pos_mm).unwrap_or([0.0; 3]);
        ui.label(format!("Active SubCharacter actors: {}", s.actors.len()));
        ui.separator();

        let mut res: Result<()> = Ok(());
        egui::ScrollArea::vertical()
            .id_salt("subchar_table_scroll")
            .show(ui, |ui| {
                egui::Grid::new("subchar_grid")
                    .striped(true)
                    .num_columns(9)
                    .show(ui, |ui| {
                        ui.strong("Slot");
                        ui.strong("Kind");
                        ui.strong("HP");
                        ui.strong("Dmg");
                        ui.strong("Status");
                        ui.strong("Dist (m)");
                        ui.strong("Pos (mm)");
                        ui.strong("Anim (clip/frame)");
                        ui.strong("Actions");
                        ui.end_row();

                        for actor in &s.actors {
                            let dx = actor.pos_mm[0] - player_pos[0];
                            let dy = actor.pos_mm[1] - player_pos[1];
                            let dz = actor.pos_mm[2] - player_pos[2];
                            let dist_m = (dx * dx + dy * dy + dz * dz).sqrt() / 1000.0;

                            ui.label(format!("{}", actor.index));
                            ui.label(format!(
                                "{:#06x} ({})",
                                actor.kind,
                                subchar_kind_label(actor.kind)
                            ));
                            ui.label(format!("{:.1}", actor.hp));
                            ui.label(format!("{:.1}", actor.pending_damage));
                            ui.label(format!("{:#06x}", actor.status));
                            ui.label(format!("{dist_m:.2}"));
                            ui.label(format!(
                                "({:.0}, {:.0}, {:.0})",
                                actor.pos_mm[0], actor.pos_mm[1], actor.pos_mm[2]
                            ));
                            ui.label(format!(
                                "{} / {:.1}",
                                actor.anim_clip_id, actor.anim_frame_abs
                            ));
                            ui.horizontal(|ui| {
                                if ui
                                    .add_enabled(can_write, egui::Button::new("HP=1"))
                                    .clicked()
                                {
                                    if let Some(sess) = session {
                                        if let Some(va) = sess.poller.subchar_slot_va(actor.index) {
                                            if let Err(e) =
                                                set_actor_hp(&sess.writer, va, 1.0, false)
                                            {
                                                res = Err(e);
                                            }
                                        }
                                    }
                                }
                                if ui
                                    .add_enabled(can_write, egui::Button::new("HP=350"))
                                    .clicked()
                                {
                                    if let Some(sess) = session {
                                        if let Some(va) = sess.poller.subchar_slot_va(actor.index) {
                                            if let Err(e) =
                                                set_actor_hp(&sess.writer, va, 350.0, true)
                                            {
                                                res = Err(e);
                                            }
                                        }
                                    }
                                }
                            });
                            ui.end_row();
                        }
                    });
            });

        res
    }
}

/// Verified Team Silent `SubCharacter.kind` archetype labels (`SLUS_202.28` / `sh2pc.exe`).
fn subchar_kind_label(kind: i16) -> &'static str {
    match kind {
        0x0100 => "James",
        0x0101 => "James_Alt",
        0x010E => "Maria",
        0x0200 => "LyingFigure",
        0x0201 => "Mannequin",
        0x0202 => "Creeper",
        0x0203 => "BubbleHeadNurse",
        0x0204 => "PyramidHead",
        0x0205 => "FleshLip",
        0x0206 => "Mandarin",
        0x0207 => "AbstractDaddy",
        0x0208 => "Eddie",
        0x0209 => "MaryBoss",
        _ => "Actor",
    }
}

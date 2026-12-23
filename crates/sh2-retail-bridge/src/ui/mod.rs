//! Modular `egui` Retail Debug Trainer & Live Inspector (`SH2-402`, Phase 3 of
//! `docs/10_RETAIL_PARITY_BRIDGE_AND_DEBUG_SPEC.md`).
//!
//! Attaches read-only by default (`process_vm_readv`). All memory mutations require explicitly
//! arming **Write Mode** (`process_vm_writev`), which displays a persistent save-slot warning.

mod audio_vfx;
mod camera_fog;
mod enemies;
mod flags;
mod parity_tools;
mod warp;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui;

use crate::control::{ControlServer, DEFAULT_CONTROL_PORT};
use crate::env::{find_running_sh2pc_pid, inspect_linux_process_env, RetailEnvironmentInfo};
use crate::mirror::{RetailMirrorSender, DEFAULT_MIRROR_PORT};
use crate::pe::PeImage;
use crate::poller::RetailPoller;
use crate::process::{launch_wine_sh2pc, LinuxProcessReader, LinuxProcessWriter};
use crate::schema::{RetailEffect2Instance, RetailFrameSnapshot};
use crate::signatures::{resolve_addresses, GAME_FLAG_BYTES, ITEM_FLAG_BYTES};
use crate::trainer::{set_actor_hp, teleport_player, write_camera_pose};
use crate::{BridgeError, Result};

use self::audio_vfx::AudioVfxTabState;
use self::camera_fog::CameraFogTabState;
use self::enemies::EnemiesTabState;
use self::flags::FlagsTabState;
use self::parity_tools::ParityToolsTabState;
use self::warp::WarpTabState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrainerTab {
    Warp,
    Flags,
    Enemies,
    CameraFog,
    AudioVfx,
    ParityTools,
}

struct AttachedSession {
    env_info: RetailEnvironmentInfo,
    poller: RetailPoller,
    reader: LinuxProcessReader,
    writer: LinuxProcessWriter,
}

/// Launch the standalone Linux `egui` Retail Debug Trainer window.
pub fn launch_trainer_ui(
    initial_pid: Option<u32>,
    initial_launch_exe: Option<PathBuf>,
    disable_sh2ee: bool,
) -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SH2 Retail Parity Bridge — Debug Trainer (SH2-402)")
            .with_inner_size([960.0, 680.0])
            .with_min_inner_size([720.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "SH2 Retail Debug Trainer",
        options,
        Box::new(move |_cc| {
            let mut app = RetailTrainerApp::new(initial_pid, initial_launch_exe, disable_sh2ee);
            app.try_auto_attach();
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| BridgeError::InvalidArgs(format!("eframe exited with error: {e}")))
}

struct RetailTrainerApp {
    session: Option<AttachedSession>,
    child_proc: Option<std::process::Child>,
    manual_pid_input: String,
    launch_exe_input: String,
    disable_sh2ee: bool,
    write_mode_armed: bool,
    poll_hz: u32,
    mirror_enabled: bool,
    mirror_target_str: String,
    mirror_sender: Option<RetailMirrorSender>,
    control_server: Option<ControlServer>,

    active_tab: TrainerTab,
    status_line: String,
    last_error: Option<String>,

    start_time: Instant,
    last_poll_at: Instant,
    last_audio_poll_at: Instant,
    frame_idx: u64,

    latest_snapshot: Option<RetailFrameSnapshot>,
    latest_effect2: Vec<RetailEffect2Instance>,
    game_flags: [u8; GAME_FLAG_BYTES],
    item_flags: [u8; ITEM_FLAG_BYTES],

    warp_tab: WarpTabState,
    flags_tab: FlagsTabState,
    enemies_tab: EnemiesTabState,
    camera_fog_tab: CameraFogTabState,
    audio_vfx_tab: AudioVfxTabState,
    parity_tools_tab: ParityToolsTabState,
}

impl RetailTrainerApp {
    fn new(
        initial_pid: Option<u32>,
        initial_launch_exe: Option<PathBuf>,
        disable_sh2ee: bool,
    ) -> Self {
        let now = Instant::now();
        Self {
            session: None,
            child_proc: None,
            manual_pid_input: initial_pid.map(|p| p.to_string()).unwrap_or_default(),
            launch_exe_input: initial_launch_exe
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| {
                    std::env::var("SH2PC_EXE_PATH").unwrap_or_else(|_| {
                        "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/sh2pc.exe"
                            .to_string()
                    })
                }),
            disable_sh2ee,
            write_mode_armed: false,
            poll_hz: 60,
            mirror_enabled: false,
            mirror_target_str: format!("127.0.0.1:{DEFAULT_MIRROR_PORT}"),
            mirror_sender: None,
            control_server: ControlServer::bind(SocketAddr::from((
                [127, 0, 0, 1],
                DEFAULT_CONTROL_PORT,
            )))
            .ok(),
            active_tab: TrainerTab::Warp,
            status_line: "Not attached — click Attach or Launch Wine".to_string(),
            last_error: None,
            start_time: now,
            last_poll_at: now - Duration::from_secs(1),
            last_audio_poll_at: now - Duration::from_secs(1),
            frame_idx: 0,
            latest_snapshot: None,
            latest_effect2: Vec::new(),
            game_flags: [0u8; GAME_FLAG_BYTES],
            item_flags: [0u8; ITEM_FLAG_BYTES],
            warp_tab: WarpTabState::new(),
            flags_tab: FlagsTabState::new(),
            enemies_tab: EnemiesTabState::default(),
            camera_fog_tab: CameraFogTabState::default(),
            audio_vfx_tab: AudioVfxTabState::default(),
            parity_tools_tab: ParityToolsTabState::default(),
        }
    }

    fn try_auto_attach(&mut self) {
        let pid_res = if let Ok(p) = self.manual_pid_input.trim().parse::<u32>() {
            Ok(p)
        } else {
            find_running_sh2pc_pid()
        };
        if let Ok(pid) = pid_res {
            let _ = self.attach_to_pid(pid, None);
        }
    }

    fn attach_to_pid(&mut self, pid: u32, fallback_exe: Option<&std::path::Path>) -> Result<()> {
        let env_info = inspect_linux_process_env(pid, fallback_exe)?;
        let pe_bytes = std::fs::read(&env_info.exe_path)?;
        let pe = PeImage::parse(pe_bytes)?;
        let addrs = resolve_addresses(&pe)?;
        let poller = RetailPoller::new(addrs.clone());
        let reader = LinuxProcessReader::new(pid);
        let mut writer = LinuxProcessWriter::new(pid);
        writer.set_armed(self.write_mode_armed);

        let badge = if env_info.sh2ee_loaded {
            "SH2:EE"
        } else {
            "VANILLA"
        };
        self.status_line = format!(
            "Attached PID {pid} ({:?}, {badge}, MD5 {})",
            addrs.version,
            &addrs.binary_md5[..8]
        );
        self.last_error = None;
        self.session = Some(AttachedSession {
            env_info,
            poller,
            reader,
            writer,
        });
        Ok(())
    }

    fn poll_live(&mut self) {
        let now = Instant::now();
        let Some(ref mut sess) = self.session else {
            return;
        };
        sess.writer.set_armed(self.write_mode_armed);
        if let Some(ref srv) = self.control_server {
            srv.poll_once(&sess.poller, &sess.reader, &mut sess.writer, |w, armed| {
                w.set_armed(armed);
            });
            sess.writer.set_armed(self.write_mode_armed);
        }

        // 120 Hz lightweight SFX poll to catch short one-shot sound effects.
        if now.duration_since(self.last_audio_poll_at) >= Duration::from_millis(8) {
            self.last_audio_poll_at = now;
            if let Ok(audio) = sess.poller.poll_audio_only(&sess.reader) {
                let elapsed_ms = self.start_time.elapsed().as_millis() as u64;
                self.audio_vfx_tab.record_audio_diff(&audio, elapsed_ms);
            }
        }

        let poll_interval = Duration::from_secs_f64(1.0 / f64::from(self.poll_hz.clamp(1, 120)));
        if now.duration_since(self.last_poll_at) < poll_interval {
            return;
        }
        self.last_poll_at = now;

        let elapsed_ms = self.start_time.elapsed().as_millis() as u64;
        match sess
            .poller
            .poll_snapshot(&sess.reader, self.frame_idx, elapsed_ms)
        {
            Ok(snap) => {
                self.frame_idx += 1;
                self.last_error = None;

                if self.mirror_enabled {
                    if let Some(ref sender) = self.mirror_sender {
                        let _ = sender.send_snapshot(
                            sess.poller.addrs().version,
                            sess.env_info.sh2ee_loaded,
                            snap.clone(),
                        );
                    }
                }

                // Poll flags & Effect2 when their tabs are open (or every 6 ticks).
                if self.active_tab == TrainerTab::Flags || self.frame_idx.is_multiple_of(6) {
                    if let Ok(new_flags) = sess.poller.poll_game_flags(&sess.reader) {
                        self.flags_tab
                            .record_flag_changes(&self.game_flags, &new_flags, now);
                        self.game_flags = new_flags;
                    }
                    if let Ok(items) = sess.poller.poll_item_flags(&sess.reader) {
                        self.item_flags = items;
                    }
                }
                if self.active_tab == TrainerTab::AudioVfx {
                    if let Ok(fx) = sess.poller.poll_effect2(&sess.reader) {
                        self.latest_effect2 = fx;
                    }
                }

                // Continuous Write Mode assists (only when Write Mode is explicitly armed).
                if self.write_mode_armed {
                    self.apply_continuous_assists(&snap);
                }

                // Feed live Golden Trace recorder when active on the Trace Diff & Capture tab.
                self.parity_tools_tab.on_polled_snapshot(&snap);

                self.latest_snapshot = Some(snap);
            }
            Err(err) => {
                let msg = err.to_string();
                if msg.contains("No such process") {
                    self.status_line = "sh2pc.exe exited — detached".to_string();
                    self.session = None;
                }
                self.last_error = Some(msg);
            }
        }
    }

    fn apply_continuous_assists(&mut self, snap: &RetailFrameSnapshot) {
        let Some(ref sess) = self.session else {
            return;
        };
        if self.enemies_tab.god_mode {
            if let Ok(Some(player_va)) = sess.poller.read_player_va(&sess.reader) {
                let _ = set_actor_hp(&sess.writer, player_va, 100.0, true);
            }
        }
        if self.enemies_tab.one_hit_kill || self.enemies_tab.freeze_enemies {
            let player_idx = snap.player.as_ref().map(|p| p.index);
            for actor in &snap.actors {
                if Some(actor.index) == player_idx || actor.kind < 0x0200 {
                    continue;
                }
                if let Some(va) = sess.poller.subchar_slot_va(actor.index) {
                    if self.enemies_tab.one_hit_kill && actor.hp > 1.0 {
                        let _ = set_actor_hp(&sess.writer, va, 1.0, false);
                    }
                    if self.enemies_tab.freeze_enemies {
                        let frozen = *self
                            .enemies_tab
                            .frozen_positions
                            .entry(actor.index)
                            .or_insert((actor.pos_mm, actor.yaw_rad));
                        let _ = teleport_player(&sess.writer, va, frozen.0, frozen.1);
                    }
                }
            }
        } else {
            self.enemies_tab.frozen_positions.clear();
        }
        if self.camera_fog_tab.camera_lock {
            let _ = write_camera_pose(
                &sess.writer,
                sess.poller.addrs(),
                self.camera_fog_tab.locked_eye_mm,
                self.camera_fog_tab.locked_target_mm,
                self.camera_fog_tab.locked_fov,
            );
        }
    }

    fn draw_top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("PID:");
            ui.add(egui::TextEdit::singleline(&mut self.manual_pid_input).desired_width(64.0));
            if ui.button("Attach").clicked() {
                let pid_res = if let Ok(p) = self.manual_pid_input.trim().parse::<u32>() {
                    Ok(p)
                } else {
                    find_running_sh2pc_pid()
                };
                match pid_res.and_then(|p| self.attach_to_pid(p, None)) {
                    Ok(()) => {}
                    Err(e) => self.last_error = Some(e.to_string()),
                }
            }
            if ui.button("Launch Wine").clicked() {
                let exe = PathBuf::from(self.launch_exe_input.trim());
                match launch_wine_sh2pc(&exe, self.disable_sh2ee) {
                    Ok(child) => {
                        self.child_proc = Some(child);
                        self.status_line =
                            "Launched Wine sh2pc.exe — click Attach once window appears".into();
                        self.last_error = None;
                    }
                    Err(e) => self.last_error = Some(e.to_string()),
                }
            }
            ui.checkbox(&mut self.disable_sh2ee, "Vanilla (no SH2:EE)");
            ui.separator();
            ui.label("Hz:");
            ui.selectable_value(&mut self.poll_hz, 30, "30");
            ui.selectable_value(&mut self.poll_hz, 60, "60");
            ui.separator();
            if ui
                .checkbox(&mut self.mirror_enabled, "Mirror UDP")
                .changed()
            {
                if self.mirror_enabled {
                    match self
                        .mirror_target_str
                        .parse::<SocketAddr>()
                        .map_err(|e| BridgeError::InvalidArgs(e.to_string()))
                        .and_then(RetailMirrorSender::bind)
                    {
                        Ok(s) => self.mirror_sender = Some(s),
                        Err(e) => {
                            self.mirror_enabled = false;
                            self.last_error = Some(e.to_string());
                        }
                    }
                } else {
                    self.mirror_sender = None;
                }
            }
            ui.separator();
            let prev = self.write_mode_armed;
            ui.checkbox(&mut self.write_mode_armed, "ARM WRITE MODE");
            if prev != self.write_mode_armed {
                if let Some(ref mut sess) = self.session {
                    sess.writer.set_armed(self.write_mode_armed);
                }
            }
        });

        ui.horizontal(|ui| {
            ui.strong(&self.status_line);
            if let Some(ref err) = self.last_error {
                ui.colored_label(egui::Color32::from_rgb(240, 95, 95), format!("| {err}"));
            }
        });

        if self.write_mode_armed {
            egui::Frame::none()
                .fill(egui::Color32::from_rgb(130, 24, 24))
                .inner_margin(6.0)
                .show(ui, |ui| {
                    ui.colored_label(
                        egui::Color32::WHITE,
                        "WARNING: WRITE MODE ARMED (process_vm_writev ENABLED) — DO NOT OVERWRITE RETAIL SAVE SLOTS WHILE DEBUG FLAGS OR INVENTORY ARE MODIFIED!",
                    );
                });
        }
    }
}

impl eframe::App for RetailTrainerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_live();

        egui::TopBottomPanel::top("trainer_top").show(ctx, |ui| {
            self.draw_top_bar(ui);
            ui.separator();
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.active_tab, TrainerTab::Warp, "Warp & Reports");
                ui.selectable_value(&mut self.active_tab, TrainerTab::Flags, "Flags & Items");
                ui.selectable_value(
                    &mut self.active_tab,
                    TrainerTab::Enemies,
                    "Enemies & Combat",
                );
                ui.selectable_value(&mut self.active_tab, TrainerTab::CameraFog, "Camera & Fog");
                ui.selectable_value(
                    &mut self.active_tab,
                    TrainerTab::AudioVfx,
                    "Audio & Effect2 VFX",
                );
                ui.selectable_value(
                    &mut self.active_tab,
                    TrainerTab::ParityTools,
                    "Trace Diff & Capture",
                );
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            let snap = self.latest_snapshot.as_ref();
            let session = self.session.as_ref();
            match self.active_tab {
                TrainerTab::Warp => {
                    if let Err(e) = self.warp_tab.draw(ui, snap, session, self.write_mode_armed) {
                        self.last_error = Some(e.to_string());
                    }
                }
                TrainerTab::Flags => {
                    if let Err(e) = self.flags_tab.draw(
                        ui,
                        snap,
                        &self.game_flags,
                        &self.item_flags,
                        session,
                        self.write_mode_armed,
                    ) {
                        self.last_error = Some(e.to_string());
                    }
                }
                TrainerTab::Enemies => {
                    if let Err(e) = self
                        .enemies_tab
                        .draw(ui, snap, session, self.write_mode_armed)
                    {
                        self.last_error = Some(e.to_string());
                    }
                }
                TrainerTab::CameraFog => {
                    if let Err(e) =
                        self.camera_fog_tab
                            .draw(ui, snap, session, self.write_mode_armed)
                    {
                        self.last_error = Some(e.to_string());
                    }
                }
                TrainerTab::AudioVfx => {
                    self.audio_vfx_tab.draw(ui, snap, &self.latest_effect2);
                }
                TrainerTab::ParityTools => {
                    self.parity_tools_tab
                        .draw(ui, session, self.poll_hz, self.write_mode_armed);
                }
            }
        });

        ctx.request_repaint_after(Duration::from_millis(8));
    }
}

type SessionRef<'a> = Option<&'a AttachedSession>;

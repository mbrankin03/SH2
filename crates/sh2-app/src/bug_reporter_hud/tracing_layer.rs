//! `tracing_subscriber` ring-buffer layer and unhandled panic crash hook (`SH2-43`).

use std::fmt::Write as _;
use std::path::Path;

use tracing::field::{Field, Visit};
use tracing::{Event, Subscriber};
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::Layer;

use sh2_debug::{record_log_line, write_crash_report_bundle, UtcTimestamp, DEFAULT_REPORTS_DIR};

/// `tracing_subscriber::Layer` that mirrors every log event into `sh2_debug`'s bounded
/// in-memory ring buffer so bug and crash bundles include the last 200 engine log lines.
struct LogRingBufferLayer;

struct MessageVisitor {
    message: String,
    extra_fields: String,
}

impl MessageVisitor {
    fn new() -> Self {
        Self {
            message: String::new(),
            extra_fields: String::new(),
        }
    }
}

impl Visit for MessageVisitor {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            let _ = write!(&mut self.message, "{value:?}");
        } else {
            if !self.extra_fields.is_empty() {
                self.extra_fields.push(' ');
            }
            let _ = write!(&mut self.extra_fields, "{}={value:?}", field.name());
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message.push_str(value);
        } else {
            if !self.extra_fields.is_empty() {
                self.extra_fields.push(' ');
            }
            let _ = write!(&mut self.extra_fields, "{}={value}", field.name());
        }
    }
}

impl<S: Subscriber> Layer<S> for LogRingBufferLayer {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let meta = event.metadata();
        let mut visitor = MessageVisitor::new();
        event.record(&mut visitor);

        let ts = UtcTimestamp::now();
        let mut line = format!(
            "{:02}:{:02}:{:02} [{:<5} {}] {}",
            ts.hour,
            ts.minute,
            ts.second,
            meta.level(),
            meta.target(),
            visitor.message
        );
        if !visitor.extra_fields.is_empty() {
            line.push(' ');
            line.push_str(&visitor.extra_fields);
        }
        record_log_line(line);
    }
}

/// Initializes `tracing` with standard console formatting plus the `SH2-43` diagnostic ring buffer.
pub(crate) fn init_tracing_with_ring_buffer() {
    let _ = tracing_subscriber::registry()
        .with(LevelFilter::INFO)
        .with(tracing_subscriber::fmt::layer())
        .with(LogRingBufferLayer)
        .try_init();
}

/// Installs a `std::panic::set_hook` wrapper that dumps a local crash bundle under `reports/`
/// (containing cached telemetry, recent log lines, and panic message/location) before invoking
/// the previous panic hook.
pub(crate) fn install_crash_panic_hook() {
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        let payload = if let Some(s) = panic_info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = panic_info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".to_string()
        };
        let location = panic_info
            .location()
            .map(|loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()));

        match write_crash_report_bundle(
            Path::new(DEFAULT_REPORTS_DIR),
            &payload,
            location.as_deref(),
        ) {
            Ok(saved) => {
                eprintln!(
                    "\n[SH2-43 CRASH REPORTER] Saved crash diagnostic bundle to: {}\n",
                    saved.bundle_dir.display()
                );
            }
            Err(err) => {
                eprintln!("\n[SH2-43 CRASH REPORTER] Failed to write crash bundle: {err}\n");
            }
        }

        prev_hook(panic_info);
    }));
}

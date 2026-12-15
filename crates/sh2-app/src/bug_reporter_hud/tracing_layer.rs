//! `tracing_subscriber` ring-buffer layer and unhandled panic crash hook (`SH2-43`).

use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};

use tracing::field::{Field, Visit};
use tracing::{Event, Subscriber};
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::Layer;

use sh2_debug::{
    mark_pending_crash_upload, record_log_line, write_crash_report_bundle, UtcTimestamp,
};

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

/// Initializes `tracing` with standard console formatting plus the `SH2-43` diagnostic ring buffer
/// and the shared `SH2-311` [`tracing_subscriber::EnvFilter`].
pub(crate) fn init_tracing_with_ring_buffer() {
    let _ = tracing_subscriber::registry()
        .with(crate::startup::default_env_filter())
        .with(tracing_subscriber::fmt::layer())
        .with(LogRingBufferLayer)
        .try_init();
}

static IN_CRASH_HOOK: AtomicBool = AtomicBool::new(false);

/// Installs a `std::panic::set_hook` wrapper that dumps a local crash bundle under `reports/`
/// (containing cached telemetry, recent log lines, and panic message/location) before invoking
/// the previous panic hook.
///
/// Guarded against re-entrancy and wrapped in `catch_unwind` so `prev_hook(panic_info)` always
/// executes even if writing the crash bundle fails or panics.
pub(crate) fn install_crash_panic_hook() {
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        if !IN_CRASH_HOOK.swap(true, Ordering::SeqCst) {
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

            let dump_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let root = super::upload_dispatch::resolve_platform_reports_root();
                let saved = write_crash_report_bundle(&root, &payload, location.as_deref())?;
                if super::upload_dispatch::is_crash_upload_opted_in() {
                    let _ = mark_pending_crash_upload(&saved.bundle_dir);
                }
                Ok::<_, sh2_debug::BugReportError>(saved)
            }));

            match dump_result {
                Ok(Ok(saved)) => {
                    eprintln!(
                        "\n[SH2-43 CRASH REPORTER] Saved crash diagnostic bundle to: {}\n",
                        saved.bundle_dir.display()
                    );
                }
                Ok(Err(err)) => {
                    eprintln!("\n[SH2-43 CRASH REPORTER] Failed to write crash bundle: {err}\n");
                }
                Err(_) => {
                    eprintln!(
                        "\n[SH2-43 CRASH REPORTER] Crash bundle writer panicked; skipping.\n"
                    );
                }
            }
            IN_CRASH_HOOK.store(false, Ordering::SeqCst);
        }

        prev_hook(panic_info);
    }));
}

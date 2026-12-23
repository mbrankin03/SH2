//! Retail PC (`sh2pc.exe`) memory bridge, `.text` signature resolver, live inspector,
//! and Golden Trace recorder (`SH2-400`, Phase 1 of `docs/10_RETAIL_PARITY_BRIDGE_AND_DEBUG_SPEC.md`).
//!
//! All addresses and struct offsets are verified against `sh2pc.exe` (PE32 x86, `SH2V_10`),
//! `docs/decomp/sh2pc/`, and `Silent-Hill-2-Enhancements/Patches/Common.cpp`.

pub mod cli_trainer;
pub mod control;
pub mod env;
pub mod md5;
pub mod mirror;
pub mod pe;
pub mod poller;
pub mod process;
pub mod schema;
pub mod signatures;
pub mod trainer;
#[cfg(all(target_os = "linux", feature = "gui"))]
pub mod ui;
pub mod warp_capture;

use thiserror::Error;

/// Typed error boundary for PE parsing, signature resolution, process attachment, and trace I/O.
#[derive(Debug, Error)]
pub enum BridgeError {
    /// Underlying filesystem or process I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// Malformed or unsupported PE32 binary header/section table.
    #[error("invalid PE32 binary: {0}")]
    InvalidPe(String),

    /// Required `.text` signature could not be resolved uniquely in `sh2pc.exe`.
    #[error("failed to resolve signature `{symbol}`: {reason}")]
    SignatureNotFound {
        /// Human-readable symbol name.
        symbol: &'static str,
        /// Reason the pattern match failed.
        reason: String,
    },

    /// No running `sh2pc.exe` process was found under Wine.
    #[error(
        "no running sh2pc.exe process found (use --pid <PID> or --launch <path/to/sh2pc.exe>)"
    )]
    ProcessNotFound,

    /// Memory read failed (e.g., `EPERM` from Yama `ptrace_scope` or unmapped virtual address).
    #[error("memory read failed at 0x{va:08X} ({len} bytes): {reason}")]
    MemoryRead {
        /// 32-bit virtual address inside `sh2pc.exe`.
        va: u32,
        /// Requested byte length.
        len: usize,
        /// OS error detail or actionable permissions hint.
        reason: String,
    },

    /// Attempted to write to `sh2pc.exe` while Write Mode is disarmed.
    #[error("write mode is disarmed — explicitly arm Write Mode before mutating retail memory")]
    WriteModeDisarmed,

    /// Memory write failed (`process_vm_writev`).
    #[error("memory write failed at 0x{va:08X} ({len} bytes): {reason}")]
    MemoryWrite {
        /// 32-bit virtual address inside `sh2pc.exe`.
        va: u32,
        /// Requested byte length.
        len: usize,
        /// OS error detail or actionable permissions hint.
        reason: String,
    },

    /// JSON/JSONL serialization error when writing Golden Traces.
    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),

    /// Operation is only supported on Linux (Wine `process_vm_readv`).
    #[error("live process attachment is only supported on Linux")]
    UnsupportedPlatform,

    /// Invalid or missing CLI arguments.
    #[error("invalid arguments: {0}")]
    InvalidArgs(String),
}

/// Convenience `Result` alias for `sh2-retail-bridge`.
pub type Result<T> = std::result::Result<T, BridgeError>;

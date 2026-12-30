//! Windows-safe atomic file rename helper with transient-lock retry (`native-upgrade`, `SH2-507`).
//!
//! On Windows, `std::fs::rename` (`MoveFileExW` with `MOVEFILE_REPLACE_EXISTING`) can fail
//! transiently with `ErrorKind::PermissionDenied` or `ERROR_SHARING_VIOLATION` when antivirus
//! scanners (e.g. Windows Defender) or Explorer previews momentarily hold a handle on the
//! destination or freshly written `.tmp` file. Retrying with a short linear backoff prevents
//! spurious save/config/cache write failures.

use std::io;
use std::path::Path;
use std::time::Duration;

/// Maximum number of retry attempts on transient rename lock errors (`native-upgrade`, `SH2-507`).
pub const ATOMIC_RENAME_MAX_RETRIES: usize = 4;

/// Linear backoff step in milliseconds between transient rename retries (`10, 20, 30, 40 ms`)
/// (`native-upgrade`, `SH2-507`).
pub const ATOMIC_RENAME_BACKOFF_STEP_MS: u64 = 10;

#[cfg(windows)]
/// Win32 `ERROR_SHARING_VIOLATION` (`winerror.h`, `native-upgrade`, `SH2-507`).
const WIN32_ERROR_SHARING_VIOLATION: i32 = 32;

#[cfg(windows)]
/// Win32 `ERROR_LOCK_VIOLATION` (`winerror.h`, `native-upgrade`, `SH2-507`).
const WIN32_ERROR_LOCK_VIOLATION: i32 = 33;

/// Returns `true` when `err` represents a transient file-lock error that may succeed after a brief
/// retry (primarily Windows Defender / Explorer sharing violations).
fn is_transient_rename_error(err: &io::Error) -> bool {
    #[cfg(windows)]
    {
        err.kind() == io::ErrorKind::PermissionDenied
            || matches!(
                err.raw_os_error(),
                Some(WIN32_ERROR_SHARING_VIOLATION | WIN32_ERROR_LOCK_VIOLATION)
            )
    }
    #[cfg(not(windows))]
    {
        err.kind() == io::ErrorKind::PermissionDenied
    }
}

/// Atomically renames `from` over `to`, retrying transient `PermissionDenied` / sharing-violation
/// lock errors up to [`ATOMIC_RENAME_MAX_RETRIES`] times with linear backoff
/// (`10..=40 ms`) (`native-upgrade`, `SH2-507`).
pub fn rename_replacing_with_retry(from: &Path, to: &Path) -> io::Result<()> {
    rename_with_retry_impl(
        from,
        to,
        ATOMIC_RENAME_MAX_RETRIES,
        Duration::from_millis(ATOMIC_RENAME_BACKOFF_STEP_MS),
        |src, dst| std::fs::rename(src, dst),
    )
}

fn rename_with_retry_impl<F>(
    from: &Path,
    to: &Path,
    max_retries: usize,
    backoff_step: Duration,
    mut rename_fn: F,
) -> io::Result<()>
where
    F: FnMut(&Path, &Path) -> io::Result<()>,
{
    let mut attempt = 0usize;
    loop {
        match rename_fn(from, to) {
            Ok(()) => return Ok(()),
            Err(err) if attempt < max_retries && is_transient_rename_error(&err) => {
                attempt += 1;
                if !backoff_step.is_zero() {
                    let delay = backoff_step.saturating_mul(attempt as u32);
                    std::thread::sleep(delay);
                }
            }
            Err(err) => return Err(err),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn unique_test_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sh2_507_fs_atomic_{}_{}_{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp test dir");
        dir
    }

    #[test]
    fn rename_replacing_overwrites_existing_file_cleanly() {
        let dir = unique_test_dir("overwrite");
        let dst = dir.join("config.json");
        let src = dir.join("config.json.tmp");

        fs::write(&dst, b"old-content").expect("write existing dst");
        fs::write(&src, b"new-content").expect("write tmp src");

        rename_replacing_with_retry(&src, &dst).expect("atomic rename should replace existing");

        assert!(!src.exists(), "temp source should be moved away");
        assert_eq!(fs::read(&dst).expect("read dst"), b"new-content");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rename_replacing_propagates_missing_source_error() {
        let dir = unique_test_dir("missing_src");
        let src = dir.join("does_not_exist.tmp");
        let dst = dir.join("target.json");

        let err = rename_replacing_with_retry(&src, &dst).expect_err("missing source must fail");
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
        assert!(!dst.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rename_retries_transient_permission_denied_until_success() {
        let mut attempts = 0usize;
        let res = rename_with_retry_impl(
            Path::new("src"),
            Path::new("dst"),
            ATOMIC_RENAME_MAX_RETRIES,
            Duration::ZERO,
            |_, _| {
                attempts += 1;
                if attempts < 3 {
                    Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "simulated defender lock",
                    ))
                } else {
                    Ok(())
                }
            },
        );
        assert!(res.is_ok());
        assert_eq!(attempts, 3);
    }

    #[test]
    fn rename_stops_after_max_retries_on_persistent_permission_denied() {
        let mut attempts = 0usize;
        let err = rename_with_retry_impl(
            Path::new("src"),
            Path::new("dst"),
            ATOMIC_RENAME_MAX_RETRIES,
            Duration::ZERO,
            |_, _| {
                attempts += 1;
                Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "persistent lock",
                ))
            },
        )
        .expect_err("persistent permission denied must fail");
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(attempts, ATOMIC_RENAME_MAX_RETRIES + 1);
    }

    #[test]
    fn rename_does_not_retry_non_transient_errors() {
        let mut attempts = 0usize;
        let err = rename_with_retry_impl(
            Path::new("src"),
            Path::new("dst"),
            ATOMIC_RENAME_MAX_RETRIES,
            Duration::ZERO,
            |_, _| {
                attempts += 1;
                Err(io::Error::new(io::ErrorKind::NotFound, "missing"))
            },
        )
        .expect_err("not found must fail immediately");
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
        assert_eq!(attempts, 1);
    }
}

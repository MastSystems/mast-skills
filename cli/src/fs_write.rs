//! Shared on-disk drift classifier with atomic-write routing.
//!
//! `compare_and_maybe_write` is the single drift surface consumed by every
//! writer in `cli/` (per `agents-import` R5 `via_compare_helper`,
//! `context-onboard` R5 `via_compare_helper`). It reads the destination, emits
//! a structural verdict, and — when the caller is not in check mode — routes
//! through `mast_internal_utils::fs::atomic_write` so crash-safety is uniform.
//!
//! Callers MUST NOT inline read-then-compare-then-write loops; doing so
//! reintroduces a parallel drift-detection surface that the shared-helpers
//! invariant of `agents-import` forbids.

#![forbid(unsafe_code)]

use std::fs;
use std::io;
use std::io::ErrorKind;
use std::path::Path;

/// Per-file drift verdict — the sole drift surface for callers.
///
/// `Unchanged`: destination exists and its bytes already equal `content`.
/// `Wrote`: destination existed (or did not) and was atomically rewritten.
/// `WouldChange`: in check mode, the destination differs from `content` and
/// would have been rewritten. Includes the `Missing` case (no file present).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Unchanged,
    Wrote,
    WouldChange,
}

/// Mode for [`compare_and_maybe_write`]: `Write` mutates on drift, `Check`
/// only reports the verdict and never touches disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteMode {
    Write,
    Check,
}

/// Read `path`, compare its bytes to `content`, and (in `Write` mode) atomic-
/// rename `content` into place when they differ. The destination parent is
/// created on demand. Symbolic links are followed by `atomic_write`.
///
/// Returns the verdict; never panics on a missing destination (that maps to
/// `Wrote` in write mode and `WouldChange` in check mode).
pub fn compare_and_maybe_write(
    path: &Path,
    content: &[u8],
    mode: WriteMode,
) -> io::Result<Verdict> {
    let existing = match fs::read(path) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    if let Some(bytes) = &existing {
        if bytes == content {
            return Ok(Verdict::Unchanged);
        }
    }
    match mode {
        WriteMode::Check => Ok(Verdict::WouldChange),
        WriteMode::Write => {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            mast_internal_utils::fs::atomic_write(path, content)?;
            Ok(Verdict::Wrote)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!(
            "mast-cli-fswrite-{}-{}-{}",
            name,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
        ));
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn unchanged_when_bytes_match() {
        let d = temp_dir("unchanged");
        let p = d.join("a.txt");
        fs::write(&p, b"same").unwrap();
        let v = compare_and_maybe_write(&p, b"same", WriteMode::Write).unwrap();
        assert_eq!(v, Verdict::Unchanged);
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn wrote_when_missing() {
        let d = temp_dir("missing");
        let p = d.join("nested/a.txt");
        let v = compare_and_maybe_write(&p, b"new", WriteMode::Write).unwrap();
        assert_eq!(v, Verdict::Wrote);
        assert_eq!(fs::read(&p).unwrap(), b"new");
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn wrote_when_drift_in_write_mode() {
        let d = temp_dir("drift");
        let p = d.join("a.txt");
        fs::write(&p, b"old").unwrap();
        let v = compare_and_maybe_write(&p, b"new", WriteMode::Write).unwrap();
        assert_eq!(v, Verdict::Wrote);
        assert_eq!(fs::read(&p).unwrap(), b"new");
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn would_change_in_check_mode_for_drift() {
        let d = temp_dir("check_drift");
        let p = d.join("a.txt");
        fs::write(&p, b"old").unwrap();
        let v = compare_and_maybe_write(&p, b"new", WriteMode::Check).unwrap();
        assert_eq!(v, Verdict::WouldChange);
        assert_eq!(fs::read(&p).unwrap(), b"old", "check must not mutate");
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn would_change_in_check_mode_for_missing() {
        let d = temp_dir("check_missing");
        let p = d.join("a.txt");
        let v = compare_and_maybe_write(&p, b"new", WriteMode::Check).unwrap();
        assert_eq!(v, Verdict::WouldChange);
        assert!(!p.exists(), "check must not create files");
        fs::remove_dir_all(&d).ok();
    }
}

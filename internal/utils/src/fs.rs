//! Atomic filesystem write primitive and advisory write lock shared across
//! writers.
//!
//! The mast workspace has two writers that need crash-safe replace semantics
//! (`cli/src/spec.rs::run_spec_write` and `lint/src/cite.rs::write_lockfile`)
//! and a third (`cli/src/init.rs`) that benefits from the same shape. Before
//! this module, both rolled their own — the spec writer carried the stronger
//! pattern (symlink-aware, `O_CREAT|O_EXCL` tempfile, `fsync`, mode 0o644,
//! cleanup on rename failure) while the lockfile writer used a weaker
//! `fs::write` + `fs::rename` that drops the partial-tempfile guarantees.
//!
//! This helper is the **single** atomic-write entry point. Every existing
//! call site has been migrated, and new writers should call this rather than
//! reaching for `std::fs::write` directly.
//!
//! # Cross-process write serialization
//!
//! [`lock_spec_writes`] acquires an advisory exclusive file lock on
//! `<root>/.mast/write.lock`, serializing concurrent writers across OS
//! processes.  The returned [`WriteLockGuard`] releases the lock on drop.
//!
//! Lock ordering rule (must be respected at every call site): acquire the
//! **in-process `Mutex`** first, then call [`lock_spec_writes`].  Never
//! acquire the file lock before the in-process Mutex or on a thread that does
//! not hold (and will hold) the Mutex — this prevents deadlock between the
//! two locking mechanisms.
//!
//! The lock file (`<root>/.mast/write.lock`) is **never deleted** — deletion
//! races with concurrent `open()` calls and would re-introduce the very bug
//! the lock prevents.  Advisory `flock` semantics do not require the file to
//! be removed for the lock to be released; the OS releases it on
//! `File::unlock()` or when the file descriptor is dropped.
//!
//! # Atomic-write semantics, in order:
//! 1. Resolve `path` through any leading symlink so the temp file lands in
//!    the *real* parent directory and `rename(2)` stays on one filesystem
//!    (avoids `EXDEV`).
//! 2. Create a tempfile next to the resolved path with `O_CREAT|O_EXCL`,
//!    incrementing a counter on `EEXIST`. The tempfile name pattern is
//!    `<basename>.<pid>.<n>.tmp`.
//! 3. Write `data`, `fsync` the file (`File::sync_all`), drop the handle.
//! 4. On Unix, set tempfile mode to `0o644` before rename.
//! 5. `rename(2)` the tempfile over `path`. If anything between steps 2
//!    and 5 fails, the tempfile is removed before propagating the error so
//!    a partial `<…>.tmp` does not litter the directory.

use std::io;
use std::path::Path;

// ── Cross-process advisory write lock ────────────────────────────────────────

/// RAII guard that holds an exclusive advisory file lock on
/// `<root>/.mast/write.lock`.
///
/// The lock is released when this guard is dropped (via [`std::fs::File`]
/// drop semantics on Unix, or `File::unlock` on Windows).  The lock file
/// itself is **never deleted** — see module docs for the rationale.
///
/// Obtain a guard via [`lock_spec_writes`].
pub struct WriteLockGuard {
    _file: std::fs::File,
}

impl Drop for WriteLockGuard {
    fn drop(&mut self) {
        // `File::unlock()` is best-effort on drop; ignore the error because
        // the OS will release the lock when the fd is closed anyway.
        let _ = self._file.unlock();
    }
}

/// Acquire an exclusive advisory file lock for spec writes under `root`.
///
/// Creates `<root>/.mast/write.lock` (and `<root>/.mast/` if needed), then
/// calls `File::lock()` — blocking until the lock is available.  Returns a
/// [`WriteLockGuard`] that releases the lock on drop.
///
/// # Lock ordering
///
/// **In-process `Mutex` FIRST, then this function.**  Never call
/// `lock_spec_writes` on a thread that does not already hold (or will
/// immediately hold) the in-process `Mutex` — that ordering prevents
/// deadlock when two code paths (pipeline and transact) may be racing.
///
/// # Errors
///
/// Propagates `io::Error` from `create_dir_all`, `File::create`, or
/// `File::lock`.
pub fn lock_spec_writes(root: &Path) -> io::Result<WriteLockGuard> {
    let mast_dir = root.join(".mast");
    std::fs::create_dir_all(&mast_dir)?;
    let lock_path = mast_dir.join("write.lock");
    let file = std::fs::File::create(&lock_path)?;
    file.lock()?;
    Ok(WriteLockGuard { _file: file })
}

/// Atomically replaces (or creates) the file at `path` with `data`.
///
/// Crash safety: if the process is killed mid-write the destination at
/// `path` is either fully old or fully new — never partial. Symlinks are
/// followed: writing to a symlink updates the link's target, preserving
/// structural symlinks across worktree-sharing / monorepo-split workflows.
///
/// Errors propagate as `std::io::Error`. Cleanup of the tempfile on the
/// error path is best-effort.
pub fn atomic_write(path: &Path, data: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let resolved = resolve_symlink_target(path)?;
    let target = resolved.as_path();
    let dir = target.parent().unwrap_or_else(|| Path::new("."));
    let base = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "tmp".to_string());
    let pid = std::process::id();
    let mut counter = 0u32;
    let (tmp_path, mut f) = loop {
        let name = format!("{}.{}.{}.tmp", base, pid, counter);
        let p = dir.join(&name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&p)
        {
            Ok(file) => break (p, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                counter += 1;
                continue;
            }
            Err(e) => return Err(e),
        }
    };
    let result = (|| -> io::Result<()> {
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o644))?;
        }
        std::fs::rename(&tmp_path, target)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp_path);
    }
    result
}

fn resolve_symlink_target(path: &Path) -> io::Result<std::path::PathBuf> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => std::fs::canonicalize(path),
        _ => Ok(path.to_path_buf()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!(
            "mast-utils-fs-{}-{}-{}",
            name,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn writes_new_file() {
        let d = temp_dir("new");
        let p = d.join("a.txt");
        atomic_write(&p, b"hello").unwrap();
        let mut s = String::new();
        std::fs::File::open(&p)
            .unwrap()
            .read_to_string(&mut s)
            .unwrap();
        assert_eq!(s, "hello");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn replaces_existing_file() {
        let d = temp_dir("replace");
        let p = d.join("a.txt");
        std::fs::write(&p, b"old").unwrap();
        atomic_write(&p, b"new").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "new");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn no_tmp_left_behind_on_success() {
        let d = temp_dir("clean");
        let p = d.join("a.txt");
        atomic_write(&p, b"x").unwrap();
        let leftovers: Vec<_> = std::fs::read_dir(&d)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "tmp files: {:?}", leftovers);
        std::fs::remove_dir_all(&d).ok();
    }

    #[cfg(unix)]
    #[test]
    fn unix_mode_is_0o644() {
        use std::os::unix::fs::PermissionsExt;
        let d = temp_dir("mode");
        let p = d.join("a.txt");
        atomic_write(&p, b"x").unwrap();
        let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o644, "expected 0o644, got 0o{:o}", mode);
        std::fs::remove_dir_all(&d).ok();
    }

    #[cfg(unix)]
    #[test]
    fn follows_symlink_to_target() {
        use std::os::unix::fs::symlink;
        let d = temp_dir("symlink");
        let real = d.join("real.txt");
        let link = d.join("link.txt");
        std::fs::write(&real, b"original").unwrap();
        symlink(&real, &link).unwrap();
        atomic_write(&link, b"updated").unwrap();
        // Link still points at the real file; the real file has the new bytes.
        assert!(std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "updated");
        std::fs::remove_dir_all(&d).ok();
    }
}

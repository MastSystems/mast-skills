//! Slash/canonical path helpers consolidated from `inspect/`, `config/`, and
//! `cli/init.rs`. All helpers are stdlib-only; only the `to_slash`/`rel_slash`
//! family touches `Path` for component-iteration. None of them perform IO
//! (no `canonicalize`/`metadata`/`exists` calls — that's the caller's job).
//!
//! ## Why slash, not native separator
//!
//! Output paths emitted by `mast` (CLI text rows, JSON wire bytes, lint
//! findings) are slash-form. Go's `filepath.ToSlash` enforces this on
//! Windows; the Rust port mirrors the choice. None of the helpers here read
//! the filesystem.
//!
//! ## Migration map (from M30)
//!
//! - `to_slash`        — replaces ad-hoc `replace('\\', "/")` (~29 sites)
//! - `rel_slash`       — was `inspect/src/lib.rs::rel_slash`
//! - `clean_slash`     — was `inspect/src/lib.rs::clean_slash`
//! - `normalize_lexical` — was `config/src/lib.rs::normalize_path`
//! - `within_root`     — was `config/src/lib.rs::within_root`
//! - `strip_dot_prefix` — was `cli/src/init.rs::display_path` body

use std::path::{Component, Path, PathBuf};

/// Converts a `Path` to its slash-form `String` (`\\` → `/`).
///
/// Use whenever a path is going onto stdout/stderr or into the wire bytes;
/// never use `Path::display()` for that purpose because Windows would emit
/// backslashes.
pub fn to_slash(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// Returns `path` rendered relative to `root`, in slash form.
///
/// If `path` does not start with `root` (e.g. an absolute path outside the
/// corpus), returns `path` in slash form unchanged.
pub fn rel_slash(root: &Path, path: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
        Err(_) => path.to_string_lossy().replace('\\', "/"),
    }
}

/// String-only normalization: removes `.` segments, resolves `..` lexically
/// (no FS), keeps absolute-vs-relative shape, and emits slash form.
///
/// Used by `inspect` to compare relative file paths against changed-file lists
/// without hitting the filesystem.
pub fn clean_slash(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    let slash_path = path.replace('\\', "/");
    let is_abs = slash_path.starts_with('/');
    for part in slash_path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    let joined = parts.join("/");
    if is_abs {
        format!("/{}", joined)
    } else {
        joined
    }
}

/// Lexically resolves `..` and removes `.` from a `Path` without touching the
/// filesystem (mirrors Go's `filepath.Clean`).
///
/// `Path::components().collect()` alone does NOT resolve `..` — that's why
/// this helper exists.
pub fn normalize_lexical(path: &Path) -> PathBuf {
    let mut parts: Vec<Component> = Vec::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                let last = parts.last();
                if matches!(last, Some(Component::Normal(_))) {
                    parts.pop();
                } else {
                    parts.push(component);
                }
            }
            Component::CurDir => {}
            c => parts.push(c),
        }
    }
    parts.iter().collect()
}

/// Returns `true` iff `candidate` is `root` itself or lives strictly under
/// it. Used by `config` to enforce the path-escape-root invariant after
/// `normalize_lexical`.
pub fn within_root(root: &Path, candidate: &Path) -> bool {
    candidate == root || candidate.starts_with(root)
}

/// Typed error returned by [`ensure_within_root`] when a candidate path
/// resolves outside the supplied root.
///
/// Containment violation is a *distinct* failure category from generic IO
/// — the OS isn't denying access, the caller is. Modelling it as its own
/// type lets writers pattern-match without inspecting `io::ErrorKind` and
/// keeps `io::Error` reserved for actual filesystem failures. Callers that
/// already return `io::Result<_>` can lift via `io::Error::from(err)`,
/// which produces an `ErrorKind::PermissionDenied` error preserving the
/// original message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutsideRootError {
    pub root: PathBuf,
    pub candidate: PathBuf,
}

impl std::fmt::Display for OutsideRootError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "path escapes project root: {} is not within {}",
            self.candidate.display(),
            self.root.display(),
        )
    }
}

impl std::error::Error for OutsideRootError {}

impl From<OutsideRootError> for std::io::Error {
    fn from(e: OutsideRootError) -> Self {
        std::io::Error::new(std::io::ErrorKind::PermissionDenied, e.to_string())
    }
}

/// Containment gate for write call sites: returns `Ok(())` iff `candidate`
/// is `root` itself or lives strictly under it after **lexical**
/// normalization, otherwise an [`OutsideRootError`] carrying both paths.
///
/// The mast workspace already validates `Config::specs_dir` containment at
/// `mast_config::load` time. This helper closes the corresponding gap at
/// the *write* site so any future writer that takes a caller-supplied path
/// (or that derives a path from user input) cannot escape the project root,
/// regardless of how the path was constructed. Pair with
/// [`crate::fs::atomic_write`].
///
/// # Scope and limitations
///
/// The check is **lexical only**. `root` and `candidate` are normalized via
/// [`normalize_lexical`] before the containment check, so
/// `<root>/specs/../../../etc/passwd` is rejected even with no
/// `canonicalize` call. **Symlinks are not resolved** — a symlinked entry
/// inside `<root>` whose target is outside `<root>` will pass the gate but
/// [`crate::fs::atomic_write`] follows symlinks and will write to the
/// out-of-root target. This is the documented behavior of `atomic_write`
/// (worktree-sharing / monorepo-split workflows rely on it); callers that
/// need post-symlink containment must canonicalize before calling this
/// helper.
pub fn ensure_within_root(root: &Path, candidate: &Path) -> Result<(), OutsideRootError> {
    let nroot = normalize_lexical(root);
    let nc = normalize_lexical(candidate);
    if within_root(&nroot, &nc) {
        Ok(())
    } else {
        Err(OutsideRootError {
            root: nroot,
            candidate: nc,
        })
    }
}

/// Strips a leading `./` from a path string so display/output matches Go's
/// `filepath.Join(".", x)` (which collapses to plain `x`).
pub fn strip_dot_prefix(s: &str) -> &str {
    s.strip_prefix("./").unwrap_or(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_slash_replaces_backslash() {
        let p = Path::new("a\\b\\c");
        assert_eq!(to_slash(p), "a/b/c");
    }

    #[test]
    fn rel_slash_strips_root() {
        let root = Path::new("/tmp/corpus");
        let path = Path::new("/tmp/corpus/specs/core.mspec");
        assert_eq!(rel_slash(root, path), "specs/core.mspec");
    }

    #[test]
    fn rel_slash_passthrough_outside_root() {
        let root = Path::new("/tmp/a");
        let path = Path::new("/etc/b");
        assert_eq!(rel_slash(root, path), "/etc/b");
    }

    #[test]
    fn clean_slash_collapses_dot_dot() {
        assert_eq!(clean_slash("a/b/../c"), "a/c");
        assert_eq!(clean_slash("./foo"), "foo");
        assert_eq!(clean_slash("/a/./b"), "/a/b");
    }

    #[test]
    fn normalize_lexical_resolves_parent() {
        let p = Path::new("/a/b/../c");
        assert_eq!(normalize_lexical(p), PathBuf::from("/a/c"));
    }

    #[test]
    fn within_root_self_or_under() {
        let root = Path::new("/r");
        assert!(within_root(root, root));
        assert!(within_root(root, Path::new("/r/x")));
        assert!(!within_root(root, Path::new("/s")));
    }

    #[test]
    fn ensure_within_root_accepts_paths_inside_root() {
        let root = Path::new("/r");
        assert!(ensure_within_root(root, root).is_ok());
        assert!(ensure_within_root(root, Path::new("/r/specs/x.mspec")).is_ok());
        assert!(ensure_within_root(root, Path::new("/r/specs/../specs/x.mspec")).is_ok());
    }

    #[test]
    fn ensure_within_root_rejects_escape_via_dotdot() {
        let root = Path::new("/r");
        let escape = Path::new("/r/specs/../../etc/passwd");
        let err = ensure_within_root(root, escape).expect_err("must reject");
        // Typed error exposes both paths for diagnostics + pattern matching.
        assert_eq!(err.root, PathBuf::from("/r"));
        assert!(err.candidate != escape.to_path_buf()); // normalized
        assert!(
            err.to_string().contains("escapes project root"),
            "msg: {}",
            err
        );
        // io::Error lift preserves the kind we want for filesystem composers.
        let io_err: std::io::Error = err.into();
        assert_eq!(io_err.kind(), std::io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn ensure_within_root_rejects_unrelated_path() {
        let root = Path::new("/r");
        assert!(ensure_within_root(root, Path::new("/s/x")).is_err());
    }

    #[test]
    fn strip_dot_prefix_removes_leading_dot_slash() {
        assert_eq!(strip_dot_prefix("./foo"), "foo");
        assert_eq!(strip_dot_prefix("foo"), "foo");
        assert_eq!(strip_dot_prefix("./"), "");
    }
}

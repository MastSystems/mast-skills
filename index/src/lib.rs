#![forbid(unsafe_code)]
use std::fs::Metadata;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

// ── Recognized extensions (index-discovery v2 / lang-march R3) ────────────
//
// The closed three-set `{.mspec , .march , .mtypes}` from
// `index-discovery` v2 `recognized_extensions` — the three spec kinds.
//
// **Wave 7.0 (mast/3 corpus migration):** discovery recognizes a file as a
// spec by its EXTENSION alone. The per-extension first-line `lang: <name>/N`
// signature check was retired here: PR6c made the `lang:` header optional, so
// a migrated (lang-less) spec keeps its recognized extension but no longer
// carries a `lang:` line. Gating discovery on the signature would silently
// drop the entire migrated corpus. The kind is carried by the extension; any
// `lang:`/`kind:` validation is the linter's job, not discovery's.
//
// Files whose suffix is not in this set are silently skipped by discovery,
// matching `extension_check` in R4.
const RECOGNIZED_EXTENSIONS: &[&str] = &[".mspec", ".march", ".mtypes"];

/// Returns whether `name` ends with any extension in [`RECOGNIZED_EXTENSIONS`].
/// Used by [`classify_entry`] and [`is_spec_file`] as the single recognition
/// filter — adding a new recognized layer is a one-line extension to the
/// constant rather than a shotgun edit across the walker.
fn has_recognized_extension(name: &str) -> bool {
    RECOGNIZED_EXTENSIONS.iter().any(|ext| name.ends_with(ext))
}

// ── DiscoverError (M29 / synthesis-notes.md §1.7 + §8.4) ──────────────────
//
// Pre-M29: `Result<T, Box<dyn std::error::Error>>` from `discover` and
// `visit_dir`. Post-M29: typed enum with a single variant for filesystem
// failures (the only error path today). The `#[from]` from `io::Error`
// keeps `?`-chain ergonomics in `visit_dir`.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum DiscoverError {
    /// Filesystem read/stat error during the recursive walk.
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

// ── DiscoverEntry (H4 / M4) ───────────────────────────────────────────────
//
// Models the per-path discovery decision as an exhaustive enum. Centralising
// the "include / skip / surface-issue" choice here means the walker filter
// is one `match` rather than a tangle of `is_dir`/`is_file`/`is_symlink`
// branches — and it forces every new file-type case (devices, sockets,
// future kinds) through `classify_entry` rather than letting it leak into
// `visit_dir`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiscoverEntry {
    /// Regular file with a recognized extension (`.mspec`, `.march`, or
    /// `.mtypes` per `RECOGNIZED_EXTENSIONS`); safe to read. Wave 7.0:
    /// recognition is by extension alone — no first-line `lang:` signature is
    /// consulted, so lang-less migrated specs land here too.
    Spec(PathBuf),
    /// Path was inspected but deliberately excluded (with the reason).
    Skipped(SkipReason),
    /// Path has a recognized extension but cannot be classified or read; the
    /// caller should surface this as a `LoadIssue` so unreadable specs are
    /// not silently masked from CI (M4).
    Issue(LoadIssue),
}

/// Reason a path inside the walked tree was skipped. Each variant maps 1-1
/// to a structurally identifiable file-system situation, so the `match` in
/// `visit_dir` stays exhaustive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipReason {
    /// Extension not in `RECOGNIZED_EXTENSIONS` (e.g. plain `.txt`, `.md`).
    /// Per `index-discovery` v2 R4 `extension_check`, files whose suffix is
    /// not one of `.mspec` / `.march` / `.mtypes` are silently skipped.
    /// Variant name preserved for back-compat; semantics now cover the
    /// full closed extension set.
    NotMspec,
    /// A recognized-extension regular file that could not be opened for a
    /// reason other than `PermissionDenied` (e.g. a `NotFound` race between
    /// the directory listing and the open). Wave 7.0 retired the first-line
    /// `lang:` signature check, so this is no longer used for signature
    /// mismatches — those files are now `Spec` candidates. Variant name
    /// preserved for back-compat with the typed `DiscoverEntry` discriminator.
    NotSpecSignature,
    /// Listed in `.mastignore`.
    Ignored,
    /// FIFO (named pipe). Opening for read would block on the writer (H4).
    Fifo,
    /// Unix domain socket. Cannot be opened as a regular file.
    Socket,
    /// Block / character device.
    Device,
    /// Symlink whose target is not a regular file (FIFO, dir, dangling, …).
    SymlinkToNonRegular,
}

/// Discovery-time issue surfaced for a path that *looks* like a spec
/// candidate but cannot be processed. Mirrors the shape `lint::Result`
/// expects so callers can lift it into a finding without translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadIssue {
    pub path: PathBuf,
    pub kind: LoadIssueKind,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadIssueKind {
    /// Regular `.mspec` file that exists but cannot be opened for read
    /// (e.g. `chmod 000`). Discovery returns the path so downstream
    /// readers — `lint::load_from_config`, `cli::run_lint_ci` — produce a
    /// visible IO error instead of silently dropping the spec (M4).
    ReadError,
}

/// Reports whether `path` is a mast spec file by its EXTENSION alone:
/// `.mspec`, `.march`, or `.mtypes` (the three spec kinds in
/// [`RECOGNIZED_EXTENSIONS`]). Files with any other suffix return `false`.
///
/// **Wave 7.0 (mast/3 corpus migration):** recognition no longer reads the
/// file's first line for a `lang: <name>/N` signature. PR6c made the `lang:`
/// header optional, so a migrated (lang-less) spec still has a recognized
/// extension and MUST remain discoverable; gating on the first-line signature
/// would silently drop the entire migrated corpus from `mast list`/`check`/
/// `fmt`. The kind is now carried by the extension, and any `lang:` /
/// `kind:`-level validation is the linter's job, not discovery's.
pub fn is_spec_file(path: &str) -> bool {
    let name = Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    has_recognized_extension(name)
}

/// Walks `root` recursively and returns sorted paths of all files whose
/// extension is in `RECOGNIZED_EXTENSIONS` (`.mspec`, `.march`, `.mtypes`).
/// Skips hidden directories, `testdata/` directories, and paths matching
/// `.mastignore` patterns.
///
/// **Wave 7.0 (mast/3 corpus migration):** recognition is by extension alone.
/// The retired per-extension first-line `lang:` signature check is gone — a
/// migrated, lang-less spec keeps its recognized extension but carries no
/// `lang:` line and MUST stay discoverable. The kind is carried by the
/// extension; any `lang:`/`kind:` validation is the linter's job, not
/// discovery's.
///
/// **M29:** error type is now the typed `DiscoverError` enum.
///
/// **H4 / M4:** non-regular files (FIFOs, sockets, devices, symlinks
/// resolving to any of the above) are silently skipped to avoid blocking
/// `is_spec_file` on a missing FIFO writer; regular `.mspec` files that
/// exist but cannot be opened for read are still returned so downstream
/// readers surface a visible IO error rather than masking missing content.
pub fn discover(root: &str) -> Result<Vec<String>, DiscoverError> {
    let entries = discover_entries(root)?;
    let mut paths: Vec<String> = entries
        .into_iter()
        .filter_map(|e| match e {
            DiscoverEntry::Spec(p) => Some(p.to_string_lossy().into_owned()),
            DiscoverEntry::Issue(i) => Some(i.path.to_string_lossy().into_owned()),
            DiscoverEntry::Skipped(_) => None,
        })
        .collect();
    paths.sort();
    Ok(paths)
}

/// Walks `root` recursively and returns paths whose base filename satisfies
/// `accept`. Applies the same `.mastignore` / hidden-dir / `testdata/` /
/// non-regular-file filters as `discover`, but does NOT apply the `.mspec`
/// extension filter or the spec-file signature check.
///
/// Consumers (today: `mast context import`, `mast context onboard`) get a
/// single discovery surface — the operation specifies the filename predicate
/// and the walker enforces every other invariant (sort order, ignore rules,
/// regular-file-only). This is the `$discover_with_filter` shared helper of
/// the `agents-import` spec; reimplementing a parallel walker inside any new
/// operation is disallowed.
pub fn discover_with_filter<F>(root: &str, accept: F) -> Result<Vec<String>, DiscoverError>
where
    F: Fn(&str) -> bool,
{
    let root_path = Path::new(root);
    let ignore_patterns = load_ignore_file(&root_path.join(".mastignore"));
    let mut out: Vec<String> = Vec::new();
    visit_dir_filtered(root_path, root_path, &ignore_patterns, &accept, &mut out)?;
    out.sort();
    Ok(out)
}

fn visit_dir_filtered<F>(
    root: &Path,
    dir: &Path,
    ignore: &[String],
    accept: &F,
    out: &mut Vec<String>,
) -> Result<(), DiscoverError>
where
    F: Fn(&str) -> bool,
{
    let read = std::fs::read_dir(dir)?;
    let mut children: Vec<PathBuf> = read.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    children.sort();
    for path in children {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let lmeta = match std::fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if lmeta.file_type().is_dir() {
            if name.starts_with('.') && path != root {
                continue;
            }
            if name == "testdata" {
                continue;
            }
            if let Ok(rel) = path.strip_prefix(root) {
                if matches_ignore(rel.to_string_lossy().as_ref(), ignore) {
                    continue;
                }
            }
            visit_dir_filtered(root, &path, ignore, accept, out)?;
            continue;
        }
        if !accept(name) {
            continue;
        }
        if let Ok(rel) = path.strip_prefix(root) {
            if matches_ignore(rel.to_string_lossy().as_ref(), ignore) {
                continue;
            }
        }
        // Only regular files (resolving symlinks) are surfaced; non-regular
        // entries (FIFO, socket, device, symlink-to-non-regular) are silently
        // skipped to match `discover`'s policy.
        let ftype = lmeta.file_type();
        if ftype.is_symlink() {
            match std::fs::metadata(&path) {
                Ok(target) if target.file_type().is_file() => {}
                _ => continue,
            }
        } else if !ftype.is_file() {
            continue;
        }
        out.push(path.to_string_lossy().into_owned());
    }
    Ok(())
}

/// Walks `root` recursively and returns the typed [`DiscoverEntry`] for
/// every candidate path under it. This is the structural counterpart to
/// [`discover`]: callers that need to distinguish `Spec` / `Skipped` /
/// `Issue` (e.g. to lift `Issue` into a `LoadIssue` finding) can use this
/// directly; callers that just need paths can stay on `discover`.
pub fn discover_entries(root: &str) -> Result<Vec<DiscoverEntry>, DiscoverError> {
    let root_path = Path::new(root);
    let ignore_patterns = load_ignore_file(&root_path.join(".mastignore"));

    let mut entries: Vec<DiscoverEntry> = Vec::new();
    visit_dir(root_path, root_path, &ignore_patterns, &mut entries)?;
    Ok(entries)
}

fn visit_dir(
    root: &Path,
    dir: &Path,
    ignore: &[String],
    out: &mut Vec<DiscoverEntry>,
) -> Result<(), DiscoverError> {
    let read = std::fs::read_dir(dir)?;

    let mut children: Vec<PathBuf> = read.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    children.sort();

    for path in children {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();

        // `symlink_metadata` does NOT follow symlinks, so we can identify a
        // bare symlink before any stat call has the chance to dereference
        // (and potentially block on) its target.
        let lmeta = match std::fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(_) => {
                // Race or permissions on the entry itself — silently skip,
                // matching the pre-fix behaviour for non-stat-able children.
                continue;
            }
        };

        if lmeta.file_type().is_dir() {
            // Skip hidden dirs (except root itself) and testdata/.
            if name.starts_with('.') && path != root {
                continue;
            }
            if name == "testdata" {
                continue;
            }
            // Skip dirs matching ignore patterns.
            if let Ok(rel) = path.strip_prefix(root) {
                if matches_ignore(rel.to_string_lossy().as_ref(), ignore) {
                    continue;
                }
            }
            visit_dir(root, &path, ignore, out)?;
            continue;
        }

        // File-type-aware classification: drives the typed `DiscoverEntry`
        // discriminator instead of an `is_dir` else-branch with implicit
        // "treat as file" semantics. Symlinks-to-dirs land in `Skipped`
        // here rather than recursing (Go's `filepath.Walk` likewise does
        // not follow symlinks by default).
        let entry = classify_entry(root, &path, &lmeta, name, ignore);
        out.push(entry);
    }
    Ok(())
}

/// Pure (modulo `metadata` IO for symlink resolution) decision function:
/// given the path's `symlink_metadata` and ignore set, return the typed
/// [`DiscoverEntry`] verdict. Centralising this keeps `visit_dir` a thin
/// recursive walker and the file-type policy testable by inspection.
fn classify_entry(
    root: &Path,
    path: &Path,
    lmeta: &Metadata,
    name: &str,
    ignore: &[String],
) -> DiscoverEntry {
    // Extension filter applies regardless of file type. The closed set is
    // `RECOGNIZED_EXTENSIONS` per `index-discovery` v2 R4 `extension_check`.
    if !has_recognized_extension(name) {
        return DiscoverEntry::Skipped(SkipReason::NotMspec);
    }

    // File-level ignore patterns.
    if let Ok(rel) = path.strip_prefix(root) {
        if matches_ignore(rel.to_string_lossy().as_ref(), ignore) {
            return DiscoverEntry::Skipped(SkipReason::Ignored);
        }
    }

    let ftype = lmeta.file_type();

    if ftype.is_symlink() {
        // Resolve through the symlink to learn the target's kind. If the
        // target is gone, `metadata` errors → skip silently.
        let target_meta = match std::fs::metadata(path) {
            Ok(m) => m,
            Err(_) => return DiscoverEntry::Skipped(SkipReason::SymlinkToNonRegular),
        };
        let target_ft = target_meta.file_type();
        if !target_ft.is_file() {
            return DiscoverEntry::Skipped(SkipReason::SymlinkToNonRegular);
        }
        // Symlink → regular file: fall through to the regular-file branch
        // using the resolved metadata.
        return classify_regular_file(path, name);
    }

    if ftype.is_file() {
        return classify_regular_file(path, name);
    }

    // Anything else: typed skip with the specific reason. On Unix the
    // FileType extension trait gives us FIFO/socket/device discrimination;
    // on other platforms we collapse to a single non-regular bucket.
    classify_non_regular(&ftype)
}

/// Regular-file branch: a file with a recognized extension IS a spec (Wave
/// 7.0 — recognition is by extension, not by a first-line `lang:` signature;
/// see [`is_spec_file`]). The only open performed here is to detect the M4
/// "exists but cannot be read" case (`chmod 000`), which is surfaced as an
/// `Issue` so CI shows a visible IO error instead of silently dropping the
/// spec. The extension filter has already run in [`classify_entry`], so any
/// path reaching this function is a recognized-extension candidate.
fn classify_regular_file(path: &Path, _name: &str) -> DiscoverEntry {
    match std::fs::File::open(path) {
        Ok(_file) => DiscoverEntry::Spec(path.to_path_buf()),
        Err(e) if is_unreadable(&e) => DiscoverEntry::Issue(LoadIssue {
            path: path.to_path_buf(),
            kind: LoadIssueKind::ReadError,
            message: e.to_string(),
        }),
        // Other errors (NotFound after a race, etc.) — treat as skipped.
        Err(_) => DiscoverEntry::Skipped(SkipReason::NotSpecSignature),
    }
}

/// Whether the open error indicates the file exists but cannot be read by
/// the current user. `PermissionDenied` is the canonical M4 case
/// (`chmod 000`); any other error type is treated as "absent" by the
/// calling site.
fn is_unreadable(e: &std::io::Error) -> bool {
    matches!(e.kind(), std::io::ErrorKind::PermissionDenied)
}

#[cfg(unix)]
fn classify_non_regular(ftype: &std::fs::FileType) -> DiscoverEntry {
    use std::os::unix::fs::FileTypeExt;
    if ftype.is_fifo() {
        DiscoverEntry::Skipped(SkipReason::Fifo)
    } else if ftype.is_socket() {
        DiscoverEntry::Skipped(SkipReason::Socket)
    } else if ftype.is_block_device() || ftype.is_char_device() {
        DiscoverEntry::Skipped(SkipReason::Device)
    } else {
        // Unknown non-regular kind — default to the same bucket as a
        // dangling symlink so callers see a uniform "skipped" verdict.
        DiscoverEntry::Skipped(SkipReason::SymlinkToNonRegular)
    }
}

#[cfg(not(unix))]
fn classify_non_regular(_ftype: &std::fs::FileType) -> DiscoverEntry {
    // Non-Unix platforms don't expose FIFO/socket/device discrimination
    // through `std::fs::FileType`; collapse to a single non-regular bucket.
    DiscoverEntry::Skipped(SkipReason::SymlinkToNonRegular)
}

fn load_ignore_file(path: &Path) -> Vec<String> {
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return Vec::new(),
    };
    let reader = BufReader::new(file);
    reader
        .lines()
        .map_while(std::io::Result::ok)
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect()
}

fn matches_ignore(rel: &str, patterns: &[String]) -> bool {
    for p in patterns {
        if p.ends_with('/') {
            let dir = p.trim_end_matches('/');
            if rel == dir || rel.starts_with(&format!("{}/", dir)) {
                return true;
            }
        } else {
            // Glob pattern — use simple glob matching (no external deps).
            if glob_match(p, rel) {
                return true;
            }
        }
    }
    false
}

/// Minimal glob matching supporting `*` (matches within path component)
/// and `?`. Mirrors Go's `filepath.Match`.
fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    glob_match_chars(&p, &t)
}

fn glob_match_chars(p: &[char], t: &[char]) -> bool {
    match (p.first(), t.first()) {
        (None, None) => true,
        (None, Some(_)) => false,
        (Some('*'), _) => {
            // * matches zero or more non-separator chars (filepath.Match semantics)
            (0..=t.len()).any(|i| {
                if t[..i].contains(&'/') {
                    return false;
                }
                glob_match_chars(&p[1..], &t[i..])
            })
        }
        (Some('?'), Some(c)) => *c != '/' && glob_match_chars(&p[1..], &t[1..]),
        (Some(pc), Some(tc)) => pc == tc && glob_match_chars(&p[1..], &t[1..]),
        (Some(_), None) => false,
    }
}

/// R3: index — Discover + IsSpecFile + .mastignore + sig filter.
///
/// Tests mirror Go's index_test.go so parity can be verified by comparison.
use mast_index::{discover, is_spec_file};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir() -> String {
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("mast-index-test-{}-{}", std::process::id(), n));
    std::fs::create_dir_all(&dir).unwrap();
    // Resolve symlinks so macOS /tmp → /private/tmp doesn't confuse comparisons.
    std::fs::canonicalize(&dir)
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

fn write(dir: &str, rel: &str, content: &str) -> String {
    let path = PathBuf::from(dir).join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(&path, content).unwrap();
    std::fs::canonicalize(&path)
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

// ── Wave 7.0: extension-based recognition (lang: optional) ──────────────────────

/// Wave 7.0: `is_spec_file` recognizes a file as a spec by its EXTENSION
/// alone — `.mspec`, `.march`, `.mtypes` — independent of any `lang:` first
/// line. Non-spec extensions are rejected.
#[test]
fn is_spec_file_recognizes_by_extension() {
    let dir = temp_dir();
    let mspec = write(&dir, "foo.mspec", "spec: foo\n");
    let march = write(&dir, "bar.march", "");
    let mtypes = write(&dir, "baz.mtypes", "");
    let md = write(&dir, "README.md", "lang: mast/2\n");
    let rs = write(&dir, "x.rs", "fn main() {}\n");

    assert!(is_spec_file(&mspec), "foo.mspec must be recognized");
    assert!(is_spec_file(&march), "bar.march must be recognized");
    assert!(is_spec_file(&mtypes), "baz.mtypes must be recognized");
    assert!(!is_spec_file(&md), "README.md must NOT be recognized");
    assert!(!is_spec_file(&rs), "x.rs must NOT be recognized");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Wave 7.0 key regression: a `.mspec` file whose contents have NO `lang:`
/// first line (a migrated, lang-less spec) is STILL discovered by `discover`.
/// Under the old first-line-signature gate this file would be silently
/// dropped, making the whole migrated corpus disappear from
/// `mast list`/`check`/`fmt`.
#[test]
fn discover_finds_langless_mspec() {
    let dir = temp_dir();
    write(
        &dir,
        "langless.mspec",
        "spec: langless\nTitle: no lang line\n",
    );
    write(&dir, "withlang.mspec", "lang: mast/2\nspec: withlang\n");

    let paths = discover(&dir).expect("discover should succeed");
    let names: Vec<&str> = paths
        .iter()
        .map(|p| p.rsplit('/').next().unwrap())
        .collect();
    assert!(
        names.contains(&"langless.mspec"),
        "a lang-less .mspec must still be discovered: {:?}",
        names
    );
    assert!(
        names.contains(&"withlang.mspec"),
        "a .mspec with a lang line must still be discovered: {:?}",
        names
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ── is_spec_file (Wave 7.0: extension-based) ────────────────────────────────────
//
// Recognition is by EXTENSION alone — the file's contents (including any
// first-line `lang:` signature) are never read. Files with a recognized
// suffix are specs regardless of body; files with any other suffix are not.

#[test]
fn is_spec_file_accepts_recognized_extension_regardless_of_body() {
    let dir = temp_dir();
    // A `lang:` line is no longer required, present, or consulted.
    let with_lang = write(&dir, "a.mspec", "lang: mast/2\nspec: a\n");
    let comment_body = write(&dir, "not.mspec", "# just a comment\n");
    let empty = write(&dir, "empty.mspec", "");
    let no_digit = write(&dir, "bad.mspec", "lang: mast/\nspec: x\n");

    assert!(is_spec_file(&with_lang), ".mspec with lang: line accepted");
    assert!(
        is_spec_file(&comment_body),
        "a .mspec with a comment body is accepted (extension-based)"
    );
    assert!(
        is_spec_file(&empty),
        "an empty .mspec is accepted (extension-based)"
    );
    assert!(
        is_spec_file(&no_digit),
        "a lang-less / malformed-lang .mspec is accepted (extension-based)"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn is_spec_file_recognizes_by_suffix_not_disk_presence() {
    // Recognition reads only the path's suffix, so a path that does not exist
    // on disk is still classified by its extension — `.mspec` is a spec name,
    // `.txt` is not. (Discovery's `discover` only ever passes real paths; this
    // pins the pure suffix semantics.)
    assert!(is_spec_file("/nonexistent/path/spec.mspec"));
    assert!(is_spec_file("/nonexistent/path/a.march"));
    assert!(is_spec_file("/nonexistent/path/a.mtypes"));
    assert!(!is_spec_file("/nonexistent/path/notes.txt"));
}

// ── discover — basic ──────────────────────────────────────────────────────────

#[test]
fn discover_finds_mspec_files_sorted() {
    let dir = temp_dir();
    write(&dir, "b.mspec", "lang: mast/2\nspec: b\n");
    write(&dir, "a.mspec", "lang: mast/2\nspec: a\n");
    write(&dir, "c.mspec", "lang: mast/2\nspec: c\n");

    let paths = discover(&dir).expect("discover should succeed");
    let names: Vec<&str> = paths
        .iter()
        .map(|p| p.rsplit('/').next().unwrap())
        .collect();
    assert_eq!(names, ["a.mspec", "b.mspec", "c.mspec"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Wave 7.0: `discover` no longer judges a `.mspec`'s body. A file with a
/// recognized extension is discovered regardless of whether its content looks
/// like a spec — rejecting malformed content is the linter's job, not
/// discovery's. (Pre-Wave-7.0 the first-line `lang:` signature gate dropped
/// the "this is not a spec" file here.)
#[test]
fn discover_finds_recognized_extension_regardless_of_body() {
    let dir = temp_dir();
    write(&dir, "valid.mspec", "lang: mast/2\nspec: valid\n");
    write(&dir, "bodyless.mspec", "this is not a spec\n");

    let paths = discover(&dir).expect("discover should succeed");
    let names: Vec<&str> = paths
        .iter()
        .map(|p| p.rsplit('/').next().unwrap())
        .collect();
    assert_eq!(
        names,
        ["bodyless.mspec", "valid.mspec"],
        "both .mspec files are discovered (extension-based): {:?}",
        names
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn discover_skips_non_mspec_extensions() {
    let dir = temp_dir();
    write(&dir, "spec.md", "lang: mast/2\nspec: md\n");
    write(&dir, "spec.txt", "lang: mast/2\nspec: txt\n");
    write(&dir, "real.mspec", "lang: mast/2\nspec: real\n");

    let paths = discover(&dir).expect("discover should succeed");
    assert_eq!(paths.len(), 1);
    assert!(paths[0].ends_with("real.mspec"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn discover_recurses_into_subdirectories() {
    let dir = temp_dir();
    write(&dir, "root.mspec", "lang: mast/2\nspec: root\n");
    write(&dir, "sub/nested.mspec", "lang: mast/2\nspec: nested\n");

    let paths = discover(&dir).expect("discover should succeed");
    assert_eq!(paths.len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn discover_skips_hidden_directories() {
    let dir = temp_dir();
    write(&dir, "visible.mspec", "lang: mast/2\nspec: visible\n");
    write(&dir, ".hidden/secret.mspec", "lang: mast/2\nspec: secret\n");

    let paths = discover(&dir).expect("discover should succeed");
    assert_eq!(paths.len(), 1, "hidden dirs must be excluded");
    assert!(paths[0].ends_with("visible.mspec"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn discover_skips_testdata_directories() {
    let dir = temp_dir();
    write(&dir, "real.mspec", "lang: mast/2\nspec: real\n");
    write(
        &dir,
        "testdata/fixture.mspec",
        "lang: mast/2\nspec: fixture\n",
    );

    let paths = discover(&dir).expect("discover should succeed");
    assert_eq!(paths.len(), 1, "testdata/ dirs must be excluded");
    assert!(paths[0].ends_with("real.mspec"));
    let _ = std::fs::remove_dir_all(&dir);
}

// ── discover — .mastignore ────────────────────────────────────────────────────

#[test]
fn discover_respects_mastignore_glob() {
    let dir = temp_dir();
    write(&dir, "keep.mspec", "lang: mast/2\nspec: keep\n");
    write(&dir, "skip.mspec", "lang: mast/2\nspec: skip\n");
    write(&dir, ".mastignore", "skip.mspec\n");

    let paths = discover(&dir).expect("discover should succeed");
    assert_eq!(paths.len(), 1, "ignored file must be excluded");
    assert!(paths[0].ends_with("keep.mspec"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn discover_respects_mastignore_directory() {
    let dir = temp_dir();
    write(&dir, "root.mspec", "lang: mast/2\nspec: root\n");
    write(&dir, "ignored_dir/a.mspec", "lang: mast/2\nspec: a\n");
    write(&dir, "ignored_dir/b.mspec", "lang: mast/2\nspec: b\n");
    write(&dir, ".mastignore", "ignored_dir/\n");

    let paths = discover(&dir).expect("discover should succeed");
    assert_eq!(paths.len(), 1, "ignored directory must be excluded");
    assert!(paths[0].ends_with("root.mspec"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn discover_ignores_mastignore_comments_and_blanks() {
    let dir = temp_dir();
    write(&dir, "keep.mspec", "lang: mast/2\nspec: keep\n");
    write(&dir, ".mastignore", "# this is a comment\n\n  \n");

    let paths = discover(&dir).expect("discover should succeed");
    assert_eq!(
        paths.len(),
        1,
        "comment/blank lines in .mastignore must not ignore anything"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn discover_empty_directory_returns_empty() {
    let dir = temp_dir();
    let paths = discover(&dir).expect("discover should succeed on empty dir");
    assert!(paths.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

// ── discover — file-type filter (H4 / M4) ─────────────────────────────────────

/// H4: a FIFO named `*.mspec` in the walked tree must NOT be discovered as a
/// spec. Pre-fix, `is_spec_file` opened the FIFO and blocked indefinitely
/// waiting for a writer; post-fix, the walker filters by file type before
/// touching the path, so the call returns promptly with the regular-file
/// siblings only.
#[cfg(unix)]
#[test]
fn discover_skips_fifo() {
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    let dir = temp_dir();
    write(&dir, "ok.mspec", "lang: mast/2\nspec: ok\n");

    // Create the FIFO via the `mkfifo(1)` shell command — keeps the test
    // dependency-free (no `libc`/`nix` crate, no `unsafe`).
    let fifo_path = PathBuf::from(&dir).join("blocking.mspec");
    let status = std::process::Command::new("mkfifo")
        .arg(&fifo_path)
        .status()
        .expect("mkfifo binary on PATH");
    assert!(status.success(), "mkfifo failed");

    // Run discover on a worker thread with a 5s deadline so that a regression
    // (re-introducing the blocking open) fails the test instead of hanging the
    // whole suite.
    let dir_for_thread = dir.clone();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let result = discover(&dir_for_thread);
        let _ = tx.send(result);
    });
    let result = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("discover hung on FIFO — H4 regression");
    let paths = result.expect("discover should succeed");

    assert_eq!(
        paths.len(),
        1,
        "FIFO must be skipped, only the regular .mspec sibling should be returned: {:?}",
        paths
    );
    assert!(paths[0].ends_with("ok.mspec"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// `discover` should follow symlinks that resolve to a regular `.mspec` file
/// (so deliberately-symlinked specs still load) but skip symlinks whose
/// target is not a regular file (FIFO, directory, missing).
#[cfg(unix)]
#[test]
fn discover_skips_symlinks_to_non_regular() {
    use std::os::unix::fs::symlink;

    let dir = temp_dir();
    // Real regular file (the control).
    write(&dir, "real.mspec", "lang: mast/2\nspec: real\n");

    // Symlink to a regular file → should be discovered.
    let target = PathBuf::from(&dir).join("real.mspec");
    let good_link = PathBuf::from(&dir).join("alias.mspec");
    symlink(&target, &good_link).expect("symlink to file");

    // Symlink to a FIFO → must be skipped (not blocked on).
    let fifo_path = PathBuf::from(&dir).join("blocking_target");
    let status = std::process::Command::new("mkfifo")
        .arg(&fifo_path)
        .status()
        .expect("mkfifo binary on PATH");
    assert!(status.success(), "mkfifo failed");
    let bad_link = PathBuf::from(&dir).join("link_to_fifo.mspec");
    symlink(&fifo_path, &bad_link).expect("symlink to fifo");

    // Symlink to a non-existent path → must be skipped silently.
    let dangling = PathBuf::from(&dir).join("dangling.mspec");
    symlink(PathBuf::from(&dir).join("does-not-exist"), &dangling).expect("dangling symlink");

    let paths = discover(&dir).expect("discover should succeed");
    let names: Vec<&str> = paths
        .iter()
        .map(|p| p.rsplit('/').next().unwrap())
        .collect();
    // `real.mspec` and `alias.mspec` are both regular-file-resolving; FIFO
    // symlink and dangling link are skipped.
    assert!(
        names.contains(&"real.mspec"),
        "real.mspec missing: {:?}",
        names
    );
    assert!(
        names.contains(&"alias.mspec"),
        "alias.mspec (symlink to regular file) missing: {:?}",
        names
    );
    assert!(
        !names.contains(&"link_to_fifo.mspec"),
        "FIFO-targeted symlink must be skipped: {:?}",
        names
    );
    assert!(
        !names.contains(&"dangling.mspec"),
        "dangling symlink must be skipped: {:?}",
        names
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ── discover — multi-extension (index-discovery v2 / lang-march R3) ──────────

/// `index-discovery` `recognized_extensions = {.mspec, .march, .mtypes}`:
/// all three suffixes are surfaced by `discover`. Wave 7.0: recognition is by
/// extension alone — no per-extension `lang:` signature is consulted. The
/// returned slice is alphabetically sorted per R7 `deterministic`.
#[test]
fn discover_finds_all_recognized_extensions() {
    let dir = temp_dir();
    write(&dir, "foo.mspec", "lang: mast/2\nspec: foo\n");
    write(&dir, "bar.march", "lang: march/1\nspec: bar\n");
    write(&dir, "arch.mtypes", "lang: march-types/1\n");

    let paths = discover(&dir).expect("discover should succeed");
    let names: Vec<&str> = paths
        .iter()
        .map(|p| p.rsplit('/').next().unwrap())
        .collect();
    assert_eq!(
        names,
        ["arch.mtypes", "bar.march", "foo.mspec"],
        "all three recognized extensions must be discovered in alpha order: {:?}",
        names
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Wave 7.0: discovery no longer cross-checks the first-line `lang:` value
/// against the extension. A `.march` carrying `lang: mast/2` (the "wrong"
/// signature under the retired R4 `signature_check`) is STILL discovered,
/// because the kind is now carried by the extension and any signature/kind
/// validation is the linter's job. Likewise a lang-less `.march`/`.mtypes`.
#[test]
fn discover_finds_extensions_regardless_of_lang_line() {
    let dir = temp_dir();
    write(&dir, "good.march", "lang: march/1\nspec: good\n");
    write(&dir, "crosssig.march", "lang: mast/2\nspec: crosssig\n");
    write(&dir, "langless.march", "spec: langless\n");
    write(&dir, "good.mtypes", "lang: march-types/1\n");
    write(&dir, "crosssig.mtypes", "lang: march/1\nspec: x\n");

    let paths = discover(&dir).expect("discover should succeed");
    let names: Vec<&str> = paths
        .iter()
        .map(|p| p.rsplit('/').next().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "crosssig.march",
            "crosssig.mtypes",
            "good.march",
            "good.mtypes",
            "langless.march",
        ],
        "all recognized-extension files are discovered regardless of lang: line: {:?}",
        names
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `index-discovery` v2 R4 `extension_check`: a file whose suffix is not in
/// `RECOGNIZED_EXTENSIONS = {.mspec, .march, .mtypes}` is silently skipped,
/// regardless of how convincingly its first line looks like a `lang:` header.
#[test]
fn discover_skips_unrecognized_extensions() {
    let dir = temp_dir();
    write(&dir, "notes.txt", "lang: mast/2\nspec: notes\n");
    write(&dir, "readme.md", "lang: march/1\nspec: readme\n");
    write(&dir, "real.mspec", "lang: mast/2\nspec: real\n");

    let paths = discover(&dir).expect("discover should succeed");
    let names: Vec<&str> = paths
        .iter()
        .map(|p| p.rsplit('/').next().unwrap())
        .collect();
    assert_eq!(
        names,
        ["real.mspec"],
        "only files with recognized extensions must be discovered: {:?}",
        names
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `.mastignore` semantics extend uniformly across all recognized extensions:
/// a glob entry `*.march` in `.mastignore` prunes `.march` files in the same
/// way it would prune `.mspec` files (`index-discovery` R6 `file_pattern`).
#[test]
fn discover_respects_mastignore_across_extensions() {
    let dir = temp_dir();
    write(&dir, "keep.mspec", "lang: mast/2\nspec: keep\n");
    write(&dir, "drop.march", "lang: march/1\nspec: drop\n");
    write(&dir, "arch.mtypes", "lang: march-types/1\n");
    write(&dir, ".mastignore", "*.march\n");

    let paths = discover(&dir).expect("discover should succeed");
    let names: Vec<&str> = paths
        .iter()
        .map(|p| p.rsplit('/').next().unwrap())
        .collect();
    assert_eq!(
        names,
        ["arch.mtypes", "keep.mspec"],
        ".mastignore `*.march` must prune the .march file but leave .mspec/.mtypes: {:?}",
        names
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Wave 7.0: `is_spec_file` recognizes each of the three extensions purely by
/// suffix. The first-line `lang:` value is never consulted, so a `.march` and
/// `.mtypes` are accepted whatever their (or absent) `lang:` line says — the
/// kind is carried by the extension and any signature/kind check is the
/// linter's job.
#[test]
fn is_spec_file_per_extension_by_suffix() {
    let dir = temp_dir();
    let march_lang = write(&dir, "ok.march", "lang: march/1\nspec: ok\n");
    let mtypes_lang = write(&dir, "ok.mtypes", "lang: march-types/1\n");
    let march_crosssig = write(&dir, "x.march", "lang: mast/2\nspec: x\n");
    let mtypes_crosssig = write(&dir, "x.mtypes", "lang: march/1\nspec: x\n");
    let march_langless = write(&dir, "y.march", "spec: y\n");

    for (p, label) in [
        (&march_lang, ".march with lang: march/1"),
        (&mtypes_lang, ".mtypes with lang: march-types/1"),
        (&march_crosssig, ".march with cross-signature lang: mast/2"),
        (
            &mtypes_crosssig,
            ".mtypes with cross-signature lang: march/1",
        ),
        (&march_langless, "lang-less .march"),
    ] {
        assert!(is_spec_file(p), "{label} must be accepted by extension");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

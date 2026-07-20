//! `mast lint fmt` routes the canonical format through the corpus-free
//! `StatelessExec` seam (Cards F3+F4).
//!
//! Before F3/F4 the fmt path called the engine formatter directly in-process
//! (the Card 2.3 carve-out). Now it sends a `formatText(text, kind, width)`
//! query through the injected `StatelessExec`. These tests pin two contracts:
//!
//! 1. The format genuinely flows through the seam — a *recording* fake exec
//!    that delegates to the real `run_in_process_stateless` observes the call
//!    and the output is still byte-correct (exit 0, canonical bytes).
//! 2. The seam is corpus-free: `lint fmt <file>` against a directory with NO
//!    resolvable `mast.toml` still formats cleanly (exit 0, default width per
//!    cli-api-contract R24 `NoConfigFound` fallback) — the very case the
//!    carve-out routed around, which an eager-corpus executor would fail.

use std::cell::Cell;

use mast_cli::run_lint_fmt_with_root;
use mast_lang_testutil::{write_file, TempProject};

/// The real corpus-free executor, used directly where recording is not needed.
const STATELESS: &mast_cli::StatelessExec = &mast_executor::run_in_process_stateless;

#[test]
fn fmt_routes_canonical_format_through_stateless_seam() {
    // A non-canonical spec (extra blank lines) that parses cleanly: the only
    // change the formatter makes is collapsing whitespace, so `--write` will
    // canonicalize it and `--check` then exits 0.
    let proj = TempProject::new();
    let file_path = write_file(
        &proj.path,
        "messy.mspec",
        "lang: mast/2\nspec: messy\ntitle: Messy\nstatus: draft\nversion: 1\n\n\n\n\
         Rule R1 [pending]\n  Given the system is ready\n  Then it works\n",
    );

    // A recording fake: counts invocations, then delegates to the real
    // stateless executor so the formatted bytes are genuine (no mock data).
    let calls = Cell::new(0u32);
    let recording = |query: &str, vars: serde_json::Value| {
        calls.set(calls.get() + 1);
        // The fmt path sends exactly the `formatText` query.
        assert!(
            query.contains("formatText"),
            "fmt must route a formatText query through the seam; got: {query}"
        );
        mast_executor::run_in_process_stateless(query, vars)
    };
    let recording_exec: &mast_cli::StatelessExec = &recording;

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_fmt_with_root(
        std::slice::from_ref(&file_path),
        true,  // write
        false, // check
        false, // diff
        false, // stdout
        false, // wrap
        &proj.path,
        &mut out,
        &mut err,
        recording_exec,
    );

    assert_eq!(
        code,
        0,
        "fmt --write through the seam must succeed; stderr: {}",
        String::from_utf8_lossy(&err)
    );
    assert!(
        calls.get() >= 1,
        "the stateless seam must be invoked at least once for the formatted file"
    );

    // The bytes the seam produced are canonical: a re-check via the real exec
    // exits 0 (fixpoint), proving the seam-formatted output is byte-correct.
    let mut out2 = Vec::<u8>::new();
    let mut err2 = Vec::<u8>::new();
    let recheck = run_lint_fmt_with_root(
        &[file_path],
        false,
        true, // check
        false,
        false,
        false,
        &proj.path,
        &mut out2,
        &mut err2,
        STATELESS,
    );
    assert_eq!(
        recheck,
        0,
        "seam-formatted file must be canonical (re-check exits 0); stdout: {} stderr: {}",
        String::from_utf8_lossy(&out2),
        String::from_utf8_lossy(&err2)
    );
}

#[test]
fn fmt_in_dir_with_no_mast_toml_exits_zero_via_stateless_path() {
    // The carve-out's motivating case: a bare directory with NO `mast.toml`
    // (and no ancestor `mast.toml`, under the OS temp root outside this repo).
    // The corpus-free stateless executor must still format the file cleanly at
    // the default width — an eager-corpus executor would `Err` on the load and
    // regress this to exit 2.
    let dir = std::env::temp_dir().join(format!(
        "mast-card-f4-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("create bare temp dir");
    let file_path = dir.join("solo.mspec");
    // Already-canonical content so `--check` exits 0 iff the format succeeds.
    std::fs::write(
        &file_path,
        "lang: mast/2\nspec: solo\ntitle: Solo\nstatus: draft\nversion: 1\n",
    )
    .expect("write solo.mspec");
    let file_str = file_path.to_string_lossy().into_owned();
    let dir_str = dir.to_string_lossy().into_owned();

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_fmt_with_root(
        &[file_str],
        false,
        true, // check
        false,
        false,
        false,
        &dir_str,
        &mut out,
        &mut err,
        STATELESS,
    );

    let stdout = String::from_utf8_lossy(&out);
    let stderr = String::from_utf8_lossy(&err);
    assert_eq!(
        code, 0,
        "fmt --check in a dir with no mast.toml must exit 0 via the stateless path; \
         stdout={stdout} stderr={stderr}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

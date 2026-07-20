//! diagnostic-surface non-ascii-content -- `mast lint check` on a file
//! containing a byte outside the ASCII-only corpus convention.
//!
//! Pin the contract for the lsp-adapter ASCII-only refinement
//! (`AsciiBuffer::parse` plus the per-file `FindingCode::NonAsciiContent`
//! variant):
//!
//!   * A `.mspec` file containing the byte `0xE2` (the UTF-8 lead byte
//!     for the smart-quote glyphs `U+2018`, `U+2019`, `U+201C`, `U+201D`)
//!     produces exactly one Error finding with `code = "non-ascii-content"`.
//!   * The finding is attributed to the named file path.
//!   * The exit code is 2 (cli-api-contract R7 `exit_finding`).

use mast_cli::run_lint_check;

const EXEC: &mast_cli::InProcessExec = &mast_executor::run_in_process;
use mast_lang_testutil::{write_file, TempProject};

/// A `.mspec` file whose `title:` value contains a U+2019 smart quote
/// (UTF-8 `0xE2 0x80 0x99`). Pre-refinement the lexer accepted this and
/// produced codepoint-indexed `Pos.col` values that diverged from the
/// LSP `Position.character` UTF-16 default; post-refinement the file is
/// rejected at the AsciiBuffer boundary.
const SMART_QUOTE_SPEC: &str =
    "lang: mast/2\nspec: smart-quote\ntitle: It\u{2019}s broken\nstatus: pending\nversion: 1\n";

#[test]
fn smart_quote_produces_one_non_ascii_content_finding() {
    let proj = TempProject::new();
    let file_path = write_file(&proj.path, "smart_quote.mspec", SMART_QUOTE_SPEC);

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_check(
        &proj.path,
        std::slice::from_ref(&file_path),
        false, // strict
        &mut out,
        &mut err,
        EXEC,
    );

    let stdout = String::from_utf8_lossy(&out);
    let stderr = String::from_utf8_lossy(&err);
    let combined = format!("{stdout}{stderr}");

    assert_eq!(
        code, 2,
        "non-ASCII content must exit 2 (exit_finding); \
         stdout={stdout} stderr={stderr}"
    );
    assert!(
        combined.contains("non-ASCII byte"),
        "output must surface the structured non-ASCII diagnostic; \
         stdout={stdout} stderr={stderr}"
    );
    assert!(
        combined.contains(&file_path),
        "the finding must be attributed to the named file ({file_path}); \
         stdout={stdout} stderr={stderr}"
    );
    // The structured `NonAsciiByte` diagnostic carries the offending byte
    // value; the renderer surfaces it so the user can locate the byte.
    // 0xE2 is the lead byte for the smart-quote glyphs.
    assert!(
        combined.contains("0xe2"),
        "output must name the offending byte 0xe2; \
         stdout={stdout} stderr={stderr}"
    );
    // Exit code 2 + error severity confirms the finding was Error-level
    // (Warning-only findings exit 0 under non-strict invocations per
    // diagnostic-surface R2). The rendered line carries the stable finding
    // code in brackets: `error[non-ascii-content]:`.
    assert!(
        combined.contains("error[non-ascii-content]:"),
        "the finding must be Error-severity and carry the non-ascii-content code; \
         stdout={stdout} stderr={stderr}"
    );
}

#[test]
fn ascii_clean_file_is_not_flagged() {
    // Negative case: a deliberately broken (missing `title:`) but ASCII-clean
    // file MUST NOT produce a `non-ascii-content` finding. This guards the
    // implementation from emitting the new code on every parse failure.
    // (mast/3 PR6c: `lang:`/`version:` are optional, so brokenness comes from
    // the still-required `title:` field instead.)
    let proj = TempProject::new();
    let content = "lang: mast/2\nspec: clean\nstatus: draft\nversion: 1\n";
    let file_path = write_file(&proj.path, "clean.mspec", content);

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_lint_check(
        &proj.path,
        std::slice::from_ref(&file_path),
        false,
        &mut out,
        &mut err,
        EXEC,
    );

    let stdout = String::from_utf8_lossy(&out);
    let stderr = String::from_utf8_lossy(&err);
    let combined = format!("{stdout}{stderr}");

    // Exit 2 is expected (missing required field), but the message must
    // NOT be a non-ASCII byte diagnostic.
    assert_eq!(code, 2);
    assert!(
        !combined.contains("non-ASCII byte"),
        "ASCII-clean files must never surface a non-ASCII-byte diagnostic; \
         stdout={stdout} stderr={stderr}"
    );
}

//! P5-T1: `pipeline_tail` accepts `&Ast` for any kind.
//!
//! Verifies that `pipeline_tail` with an `Ast::March` input:
//! - Formats the `.march` AST and returns canonical bytes (no `UnsupportedKind`).
//! - Runs per-file lint validators for the march kind.
//! - Respects the dry-run seam (no bytes written on dry_run=true).
//!
//! `Ast::Mspec` paths are covered by the existing `manager` integration tests;
//! this file adds the `Ast::March` coverage required by the card's Done-when.

#![forbid(unsafe_code)]

use mast_lang_ast::Ast;
use mast_lang_testutil::{write_file, TempProject};
use mast_manager_core::pipeline::pipeline_tail;

// ── Helper ─────────────────────────────────────────────────────────────────

/// Parse a `.march` snippet into `Ast::March`.  The march parser is unified
/// under `parse_str` with `FileKind::March` (lang-march R4).
fn parse_march(src: &str) -> Ast {
    use mast_lang_ast::{AsciiBuffer, FileKind};
    let buf = AsciiBuffer::parse(src.to_string()).expect("ascii");
    let (ast, errs) = mast_lang_parser::parse_str(&buf, FileKind::March);
    assert!(errs.is_empty(), "march source must parse clean: {errs:?}");
    ast
}

// ── Test 1: pipeline_tail with Ast::March on an existing .march file ───────

/// `pipeline_tail` with `Ast::March` input MUST format the march AST and
/// return canonical bytes on dry_run=true — no `UnsupportedKind` error
/// (P5-T1 `pipeline_tail_ast_generalized`).
///
/// Uses a minimal march file with a single `Edges` block (capital-E keyword),
/// which is the body-level keyword recognized by the march parser.
#[test]
fn pipeline_tail_march_dry_run_returns_canonical() {
    let proj = TempProject::new();

    // Stage a minimal valid .march file so the path resolver finds it.
    // The spec_id is "demo-arch"; the file is "demo-arch.march".
    //
    // march body: `Edges` (capital E) is a body-level keyword; the header
    // parser terminates at it (HEADER_TERMINATORS includes KW_EDGES). The
    // march body then sees an empty `Edges` block — valid.
    let march_content = concat!(
        "spec: demo-arch\n",
        "title: Demo Arch\n",
        "status: pending\n",
        "version: 1\n",
        "\n",
        "Edges\n",
    );
    write_file(&proj.path, "demo-arch.march", march_content);

    let ast = parse_march(march_content);
    assert!(
        matches!(ast, Ast::March(_)),
        "expected Ast::March variant from march parser"
    );

    // pipeline_tail in dry_run mode MUST succeed and return canonical bytes.
    // The lint gate may produce errors for missing required fields (e.g. `lang:`),
    // but the key invariant is that it does NOT return `UnsupportedKind`.
    // Since we want the test to succeed end-to-end, use content that passes lint.
    // The lint_ast for march checks required core fields (spec, lang, title,
    // status, version). We include them all.
    let march_content_full = concat!(
        "lang: march/1\n",
        "spec: demo-arch\n",
        "title: Demo Arch\n",
        "status: pending\n",
        "version: 1\n",
        "\n",
        "Edges\n",
    );
    write_file(&proj.path, "demo-arch.march", march_content_full);
    let ast_full = parse_march(march_content_full);

    let result = pipeline_tail(
        &proj.path,
        "demo-arch",
        &ast_full,
        false, // run_link
        false, // strict
        None,  // base_fingerprint
        true,  // dry_run
    )
    .expect("pipeline_tail with Ast::March must not return UnsupportedKind");

    let canonical = result
        .canonical
        .expect("dry-run pipeline_tail must return canonical bytes for Ast::March");

    // The canonical output must be a non-empty string.
    assert!(
        !canonical.is_empty(),
        "canonical output for Ast::March must be non-empty"
    );

    // The .march file on disk must be byte-identical (dry_run — nothing written).
    let on_disk = std::fs::read_to_string(std::path::Path::new(&proj.path).join("demo-arch.march"))
        .expect("read march file after dry-run");
    assert_eq!(
        on_disk, march_content_full,
        "dry-run must not modify the .march file on disk"
    );
}

// ── Test 2: pipeline_tail with Ast::March committed write ──────────────────

/// A committed `pipeline_tail` with `Ast::March` MUST write the canonical
/// bytes to disk and return `canonical: None` (non-dry-run path).
#[test]
fn pipeline_tail_march_committed_write_lands_canonical() {
    let proj = TempProject::new();

    let march_content = concat!(
        "lang: march/1\n",
        "spec: arch-write\n",
        "title: Arch Write\n",
        "status: pending\n",
        "version: 1\n",
        "\n",
        "Edges\n",
    );
    write_file(&proj.path, "arch-write.march", march_content);

    let ast = parse_march(march_content);

    let result = pipeline_tail(
        &proj.path,
        "arch-write",
        &ast,
        false, // run_link
        false, // strict
        None,  // base_fingerprint
        false, // dry_run — committed write
    )
    .expect("pipeline_tail committed write with Ast::March must succeed");

    // Committed write: canonical is None; bytes are on disk.
    assert!(
        result.canonical.is_none(),
        "committed write must return canonical=None"
    );

    let on_disk =
        std::fs::read_to_string(std::path::Path::new(&proj.path).join("arch-write.march"))
            .expect("read arch-write.march after committed write");

    assert!(
        !on_disk.is_empty(),
        "committed write must land non-empty bytes on disk"
    );
}

// ── Tests 3–5: CAS enforcement in dry-run (POLISH-2) ─────────────────────────
//
// Manager-layer R26 `dry_run_seam` requires the DryRun seam to remain
// free of side-effects while STILL enforcing the CAS gate when a
// `base_fingerprint` is supplied. A stale fingerprint in dry-run MUST
// be rejected with the same `BaselineMismatch` error (real hex, no writes)
// as a non-dry-run stale fingerprint.  When no fingerprint is supplied,
// dry-run remains permissive (unchanged).

/// Helper: parse a minimal valid `.mspec` into an `Ast::Mspec`.
fn parse_mspec(src: &str) -> mast_lang_ast::Ast {
    use mast_lang_ast::AsciiBuffer;
    let buf = AsciiBuffer::parse(src.to_string()).expect("ascii");
    let (sf, errs) = mast_lang_parser::parse(&buf);
    assert!(errs.is_empty(), "mspec source must parse clean: {errs:?}");
    mast_lang_ast::Ast::Mspec(sf)
}

/// `--dry-run` WITH a STALE `base_fingerprint` MUST be rejected with a
/// `BaselineMismatch` error carrying real hex values — identical to the
/// non-dry-run path. The file on disk MUST NOT be modified.
///
/// TDD-RED target (POLISH-2): before the fix this test FAILS because
/// `pipeline_tail` returns `Ok(…)` instead of `Err(BaselineMismatch)`.
#[test]
fn dry_run_with_stale_base_fingerprint_is_rejected() {
    use mast_manager_core::pipeline::PipelineError;

    let proj = TempProject::new();

    let content = concat!(
        "lang: mast/2\n",
        "spec: cas-test\n",
        "title: CAS Test\n",
        "status: draft\n",
        "version: 1\n",
    );
    write_file(&proj.path, "cas-test.mspec", content);

    // Read the REAL current fingerprint so we know a stale one.
    let on_disk_bytes = std::fs::read(std::path::Path::new(&proj.path).join("cas-test.mspec"))
        .expect("read on-disk bytes");
    let real_fp = mast_internal_utils::content_fingerprint(&on_disk_bytes);

    // Craft a fingerprint that is definitely NOT the current one.
    let stale_fp = "cafebabecafebabe";
    assert_ne!(stale_fp, real_fp, "stale_fp must differ from real_fp");

    let ast = parse_mspec(content);

    let err = pipeline_tail(
        &proj.path,
        "cas-test",
        &ast,
        false,          // run_link
        false,          // strict
        Some(stale_fp), // stale base_fingerprint
        true,           // dry_run
    )
    .expect_err("dry-run with stale base_fingerprint must be rejected");

    match err {
        PipelineError::BaselineMismatch { expected, found } => {
            assert_eq!(
                expected, stale_fp,
                "error must echo the supplied stale fingerprint as `expected`"
            );
            // `found` must be the real on-disk fingerprint (real hex, not "?").
            assert_eq!(
                found, real_fp,
                "error must carry the real on-disk fingerprint as `found`"
            );
        }
        other => panic!("expected BaselineMismatch, got: {other:?}"),
    }

    // Verify: nothing written — file on disk is byte-identical to the original.
    let after = std::fs::read_to_string(std::path::Path::new(&proj.path).join("cas-test.mspec"))
        .expect("read file after dry-run");
    assert_eq!(after, content, "dry-run must not modify the file on disk");
}

/// `--dry-run` WITH the CORRECT `base_fingerprint` MUST return a clean preview
/// and write nothing.
#[test]
fn dry_run_with_correct_base_fingerprint_previews_successfully() {
    let proj = TempProject::new();

    let content = concat!(
        "lang: mast/2\n",
        "spec: cas-ok\n",
        "title: CAS OK\n",
        "status: draft\n",
        "version: 1\n",
    );
    write_file(&proj.path, "cas-ok.mspec", content);

    let on_disk_bytes = std::fs::read(std::path::Path::new(&proj.path).join("cas-ok.mspec"))
        .expect("read on-disk bytes");
    let real_fp = mast_internal_utils::content_fingerprint(&on_disk_bytes);

    let ast = parse_mspec(content);

    let result = pipeline_tail(
        &proj.path,
        "cas-ok",
        &ast,
        false,
        false,
        Some(&real_fp), // correct fingerprint
        true,           // dry_run
    )
    .expect("dry-run with correct base_fingerprint must succeed");

    assert!(
        result.canonical.is_some(),
        "dry-run with correct fp must return canonical preview"
    );

    // Nothing written.
    let after = std::fs::read_to_string(std::path::Path::new(&proj.path).join("cas-ok.mspec"))
        .expect("read file after dry-run");
    assert_eq!(after, content, "dry-run must not modify the file on disk");
}

/// `--dry-run` with NO `base_fingerprint` MUST still preview successfully
/// (permissive — unchanged behavior).
#[test]
fn dry_run_with_no_base_fingerprint_is_permissive() {
    let proj = TempProject::new();

    let content = concat!(
        "lang: mast/2\n",
        "spec: cas-nofp\n",
        "title: CAS NoFP\n",
        "status: draft\n",
        "version: 1\n",
    );
    write_file(&proj.path, "cas-nofp.mspec", content);

    let ast = parse_mspec(content);

    let result = pipeline_tail(
        &proj.path, "cas-nofp", &ast, false, false, None, // no fingerprint supplied
        true, // dry_run
    )
    .expect("dry-run with no fingerprint must succeed");

    assert!(
        result.canonical.is_some(),
        "dry-run without fp must return canonical preview"
    );

    // Nothing written.
    let after = std::fs::read_to_string(std::path::Path::new(&proj.path).join("cas-nofp.mspec"))
        .expect("read file after dry-run");
    assert_eq!(after, content, "dry-run must not modify the file on disk");
}

// ── Test 3: Ast::Mspec still works through the generalized tail ────────────

/// `pipeline_tail` with `Ast::Mspec` continues to work after the
/// generalization — existing `.mspec` paths are not broken.
#[test]
fn pipeline_tail_mspec_still_works_after_generalization() {
    use mast_lang_ast::AsciiBuffer;

    let proj = TempProject::new();

    let mspec_content = concat!(
        "lang: mast/2\n",
        "spec: still-works\n",
        "title: Still Works\n",
        "status: draft\n",
        "version: 1\n",
    );
    write_file(&proj.path, "still-works.mspec", mspec_content);

    let buf = AsciiBuffer::parse(mspec_content.to_string()).expect("ascii");
    let (sf, errs) = mast_lang_parser::parse(&buf);
    assert!(errs.is_empty(), "mspec content must parse clean: {errs:?}");

    let ast = Ast::Mspec(sf);
    let result = pipeline_tail(
        &proj.path,
        "still-works",
        &ast,
        false,
        false,
        None,
        true, // dry_run
    )
    .expect("pipeline_tail with Ast::Mspec must still succeed");

    assert!(
        result.canonical.is_some(),
        "dry-run pipeline_tail with Ast::Mspec must return canonical bytes"
    );
}

// ── ASCII-gate symmetry (ASCIIGATE) ──────────────────────────────────────────
//
// The corpus is ASCII-only (`corpus-encoding.mspec`): the loader runs
// `AsciiBuffer::parse` over every byte before the lexer ever sees it, rejecting
// any byte >= 0x80 or any control/DEL char outside `{0x09,0x0A,0x0D,0x20..=0x7E}`.
//
// The mask write path merges raw scalar `String`s (title/design/plan, define
// name/value) directly into the AST and serializes them WITHOUT re-entering the
// lexer -- so the ASCII gate was skipped, and a non-ASCII scalar persisted as
// raw UTF-8, exit 0, bricking the spec (load rejects it forever after).
//
// `pipeline_tail` / `batch_pipeline` format the AST to canonical bytes just
// before persist. Validating those canonical bytes against the SAME ASCII rule
// the loader uses closes the write-accepts-what-read-rejects asymmetry for ALL
// fields and ALL kinds (.mspec/.march/.mtypes) in ONE place. These tests are
// TDD-RED: they fail (the corrupting write succeeds) before the gate lands.

/// Build an `Ast::Mspec` from valid-ASCII source, then poke a non-ASCII scalar
/// directly into `spec_title` -- exactly what the `ScalarTitle` mask resolver
/// does (`sf.spec_title = v`), bypassing the parser/lexer ASCII gate.
fn mspec_with_nonascii_title() -> mast_lang_ast::Ast {
    use mast_lang_ast::AsciiBuffer;
    let src = concat!(
        "lang: mast/2\n",
        "spec: brick\n",
        "title: OK\n",
        "status: draft\n",
        "version: 1\n",
    );
    let buf = AsciiBuffer::parse(src.to_string()).expect("ascii base");
    let (mut sf, errs) = mast_lang_parser::parse(&buf);
    assert!(errs.is_empty(), "base mspec must parse clean: {errs:?}");
    // The smuggled non-ASCII scalar (U+00E9 'e-acute' -> 0xC3 0xA9 in UTF-8).
    sf.spec_title = "caf\u{00e9}".to_string();
    mast_lang_ast::Ast::Mspec(sf)
}

/// A committed `pipeline_tail` write whose formatted canonical bytes contain a
/// non-ASCII byte MUST be rejected with `PipelineError::NonAscii`, and the file
/// on disk MUST be byte-identical (no corrupting write).
#[test]
fn pipeline_tail_rejects_nonascii_scalar_committed() {
    use mast_manager_core::pipeline::PipelineError;

    let proj = TempProject::new();
    let original = concat!(
        "lang: mast/2\n",
        "spec: brick\n",
        "title: OK\n",
        "status: draft\n",
        "version: 1\n",
    );
    write_file(&proj.path, "brick.mspec", original);

    let ast = mspec_with_nonascii_title();

    let err = pipeline_tail(
        &proj.path, "brick", &ast, false, false, None, /* dry_run */ false,
    )
    .expect_err("non-ASCII scalar must be rejected before bytes land");

    assert!(
        matches!(err, PipelineError::NonAscii(_)),
        "expected PipelineError::NonAscii, got: {err:?}"
    );

    // Byte-identical: nothing was written.
    let after = std::fs::read_to_string(std::path::Path::new(&proj.path).join("brick.mspec"))
        .expect("read after rejected write");
    assert_eq!(after, original, "rejected write must not modify the file");
}

/// DRY-RUN must ALSO reject non-ASCII -- the preview must not green-light a
/// corrupting write (POLISH parity with the CAS dry-run gate).
#[test]
fn pipeline_tail_rejects_nonascii_scalar_dry_run() {
    use mast_manager_core::pipeline::PipelineError;

    let proj = TempProject::new();
    let original = concat!(
        "lang: mast/2\n",
        "spec: brick\n",
        "title: OK\n",
        "status: draft\n",
        "version: 1\n",
    );
    write_file(&proj.path, "brick.mspec", original);

    let ast = mspec_with_nonascii_title();

    let err = pipeline_tail(
        &proj.path, "brick", &ast, false, false, None, /* dry_run */ true,
    )
    .expect_err("dry-run must reject non-ASCII, not preview it");

    assert!(
        matches!(err, PipelineError::NonAscii(_)),
        "expected PipelineError::NonAscii on dry-run, got: {err:?}"
    );

    let after = std::fs::read_to_string(std::path::Path::new(&proj.path).join("brick.mspec"))
        .expect("read after rejected dry-run");
    assert_eq!(after, original, "dry-run must not modify the file");
}

/// A DEL byte (0x7F) is outside the allowed set and MUST also be rejected -- the
/// gate is the loader's exact rule, not just "byte >= 0x80".
#[test]
fn pipeline_tail_rejects_del_control_byte() {
    use mast_lang_ast::AsciiBuffer;
    use mast_manager_core::pipeline::PipelineError;

    let proj = TempProject::new();
    let original = concat!(
        "lang: mast/2\n",
        "spec: ctrl\n",
        "title: OK\n",
        "status: draft\n",
        "version: 1\n",
    );
    write_file(&proj.path, "ctrl.mspec", original);

    let buf = AsciiBuffer::parse(original.to_string()).expect("ascii base");
    let (mut sf, errs) = mast_lang_parser::parse(&buf);
    assert!(errs.is_empty());
    sf.spec_title = "bad\u{007f}title".to_string(); // embedded DEL
    let ast = Ast::Mspec(sf);

    let err = pipeline_tail(&proj.path, "ctrl", &ast, false, false, None, false)
        .expect_err("DEL byte must be rejected");
    assert!(
        matches!(err, PipelineError::NonAscii(_)),
        "expected PipelineError::NonAscii for DEL byte, got: {err:?}"
    );

    let after = std::fs::read_to_string(std::path::Path::new(&proj.path).join("ctrl.mspec"))
        .expect("read after rejected write");
    assert_eq!(
        after, original,
        "rejected DEL write must not modify the file"
    );
}

/// `.march` scalar header non-ASCII MUST be gated too -- the same merge path
/// serves all three kinds. We poke a non-ASCII `title:` header value into the
/// MarchFile, mimicking the march mask scalar resolver.
#[test]
fn pipeline_tail_rejects_nonascii_march_scalar() {
    use mast_manager_core::pipeline::PipelineError;

    let proj = TempProject::new();
    let original = concat!(
        "lang: march/1\n",
        "spec: arch-brick\n",
        "title: OK\n",
        "status: pending\n",
        "version: 1\n",
        "\n",
        "Edges\n",
    );
    write_file(&proj.path, "arch-brick.march", original);

    let mut ast = parse_march(original);
    if let Ast::March(mf) = &mut ast {
        let hf = mf
            .header_fields
            .iter_mut()
            .find(|h| h.key == "title")
            .expect("march has a title header");
        hf.value = "caf\u{00e9}".to_string();
    } else {
        panic!("expected Ast::March");
    }

    let err = pipeline_tail(&proj.path, "arch-brick", &ast, false, false, None, false)
        .expect_err("non-ASCII march scalar must be rejected");
    assert!(
        matches!(err, PipelineError::NonAscii(_)),
        "expected PipelineError::NonAscii for march, got: {err:?}"
    );

    let after = std::fs::read_to_string(std::path::Path::new(&proj.path).join("arch-brick.march"))
        .expect("read after rejected march write");
    assert_eq!(
        after, original,
        "rejected march write must not modify the file"
    );
}

/// `.mtypes` scalar header non-ASCII MUST be gated too.
#[test]
fn pipeline_tail_rejects_nonascii_mtypes_scalar() {
    use mast_lang_ast::{AsciiBuffer, FileKind};
    use mast_manager_core::pipeline::PipelineError;

    let proj = TempProject::new();
    let original = concat!(
        "lang: mtypes/1\n",
        "spec: types-brick\n",
        "title: OK\n",
        "status: pending\n",
        "version: 1\n",
    );
    write_file(&proj.path, "types-brick.mtypes", original);

    let buf = AsciiBuffer::parse(original.to_string()).expect("ascii base");
    let (mut ast, errs) = mast_lang_parser::parse_str(&buf, FileKind::MarchTypes);
    assert!(errs.is_empty(), "base mtypes must parse clean: {errs:?}");
    if let Ast::MarchTypes(mf) = &mut ast {
        let hf = mf
            .header_fields
            .iter_mut()
            .find(|h| h.key == "title")
            .expect("mtypes has a title header");
        hf.value = "caf\u{00e9}".to_string();
    } else {
        panic!("expected Ast::MarchTypes");
    }

    let err = pipeline_tail(&proj.path, "types-brick", &ast, false, false, None, false)
        .expect_err("non-ASCII mtypes scalar must be rejected");
    assert!(
        matches!(err, PipelineError::NonAscii(_)),
        "expected PipelineError::NonAscii for mtypes, got: {err:?}"
    );

    let after =
        std::fs::read_to_string(std::path::Path::new(&proj.path).join("types-brick.mtypes"))
            .expect("read after rejected mtypes write");
    assert_eq!(
        after, original,
        "rejected mtypes write must not modify the file"
    );
}

/// Valid ASCII writes stay GREEN -- the gate must not over-reject.
#[test]
fn pipeline_tail_accepts_valid_ascii_after_gate() {
    use mast_lang_ast::AsciiBuffer;

    let proj = TempProject::new();
    let content = concat!(
        "lang: mast/2\n",
        "spec: clean\n",
        "title: Clean Title\n",
        "status: draft\n",
        "version: 1\n",
    );
    write_file(&proj.path, "clean.mspec", content);

    let buf = AsciiBuffer::parse(content.to_string()).expect("ascii");
    let (sf, errs) = mast_lang_parser::parse(&buf);
    assert!(errs.is_empty());
    let ast = Ast::Mspec(sf);

    pipeline_tail(&proj.path, "clean", &ast, false, false, None, false)
        .expect("valid ASCII write must still succeed after the gate");
}

// ── DRYRUNFP tests ────────────────────────────────────────────────────────────
//
// The documented preview→commit chaining contract:
//   1. Agent calls `--dry-run` → gets back `baseFingerprint: X`
//   2. Agent commits the SAME patch with `--base-fingerprint X` → must succeed
//
// Before DRYRUNFP fix: dry-run returns the PRE-patch on-disk fp, so X = pre_fp.
// After the real commit, on-disk = POST-patch bytes, so the next chain using X
// spuriously mismatches.
//
// Fix: dry-run MUST return the fp of the would-be POST-patch canonical bytes
// (i.e. what a real commit of the same patch would produce), so X = post_fp.
//
// TDD-RED: these tests FAIL before the fix because dry-run returns pre_fp.

/// `pipeline_tail` dry-run MUST return a `base_fingerprint` equal to the fp
/// produced by actually committing the same patch for `.mspec` files.
///
/// Invariants tested (DRYRUNFP):
/// - `dry_run_fp == post_commit_fp`  (chaining works)
/// - `dry_run_fp != pre_patch_fp`    (not the stale pre-patch fp)
/// - The file on disk is byte-identical (dry-run never writes)
/// - Chaining: using `dry_run_fp` as `--base-fingerprint` for a SECOND
///   committed write of the same patch SUCCEEDS without BaselineMismatch.
#[test]
fn dry_run_returns_post_patch_fingerprint_mspec() {
    use mast_lang_ast::AsciiBuffer;

    let proj = TempProject::new();

    // Stage the ORIGINAL spec on disk.
    let original = concat!(
        "lang: mast/2\n",
        "spec: chain-test\n",
        "title: Original Title\n",
        "status: draft\n",
        "version: 1\n",
    );
    write_file(&proj.path, "chain-test.mspec", original);

    let on_disk_bytes = std::fs::read(std::path::Path::new(&proj.path).join("chain-test.mspec"))
        .expect("read on-disk bytes");
    let pre_patch_fp = mast_internal_utils::content_fingerprint(&on_disk_bytes);

    // Build the MODIFIED AST (simulating a mask patch that changes the title).
    let modified = concat!(
        "lang: mast/2\n",
        "spec: chain-test\n",
        "title: Patched Title\n",
        "status: draft\n",
        "version: 1\n",
    );
    let buf = AsciiBuffer::parse(modified.to_string()).expect("ascii");
    let (sf, errs) = mast_lang_parser::parse(&buf);
    assert!(errs.is_empty(), "modified mspec must parse clean: {errs:?}");
    let modified_ast = Ast::Mspec(sf);

    // ── Step 1: dry-run ──────────────────────────────────────────────────────
    let dry_result = pipeline_tail(
        &proj.path,
        "chain-test",
        &modified_ast,
        false, // run_link
        false, // strict
        None,  // base_fingerprint (permissive dry-run)
        true,  // dry_run
    )
    .expect("dry-run of valid mspec must succeed");

    let dry_fp = dry_result
        .base_fingerprint
        .expect("dry-run must return a base_fingerprint");

    // The dry-run fp must NOT be the pre-patch fp.
    assert_ne!(
        dry_fp, pre_patch_fp,
        "DRYRUNFP: dry-run must return POST-patch fp, not pre-patch fp (got same value)"
    );

    // The on-disk file must be unchanged.
    let on_disk_after_dry =
        std::fs::read_to_string(std::path::Path::new(&proj.path).join("chain-test.mspec"))
            .expect("read after dry-run");
    assert_eq!(
        on_disk_after_dry, original,
        "dry-run must not modify the file on disk"
    );

    // ── Step 2: commit the SAME patch ────────────────────────────────────────
    let commit_result = pipeline_tail(
        &proj.path,
        "chain-test",
        &modified_ast,
        false, // run_link
        false, // strict
        None,  // base_fingerprint (first commit, no CAS needed)
        false, // dry_run = false (real commit)
    )
    .expect("committed write of valid mspec must succeed");
    // Committed path returns canonical: None.
    assert!(
        commit_result.canonical.is_none(),
        "committed write must return canonical=None"
    );

    // Read the resulting on-disk bytes to compute the post-commit fp.
    let post_commit_bytes =
        std::fs::read(std::path::Path::new(&proj.path).join("chain-test.mspec"))
            .expect("read post-commit bytes");
    let post_commit_fp = mast_internal_utils::content_fingerprint(&post_commit_bytes);

    // Core invariant: dry-run fp == post-commit fp (chaining works).
    assert_eq!(
        dry_fp, post_commit_fp,
        "DRYRUNFP: dry-run fp must equal the post-commit on-disk fp for chaining"
    );

    // ── Step 3: chain — use dry_fp as base_fingerprint for a SECOND commit ──
    // This simulates: agent previews patch → gets dry_fp → commits with dry_fp
    // The second commit's on-disk state has post_commit_fp, and we use dry_fp
    // (which equals post_commit_fp) — so this MUST succeed without mismatch.
    let buf2 = AsciiBuffer::parse(modified.to_string()).expect("ascii");
    let (sf2, errs2) = mast_lang_parser::parse(&buf2);
    assert!(errs2.is_empty());
    let ast2 = Ast::Mspec(sf2);

    // A trivially different second patch (bump version) so it produces new bytes.
    let v2 = concat!(
        "lang: mast/2\n",
        "spec: chain-test\n",
        "title: Patched Title\n",
        "status: draft\n",
        "version: 2\n",
    );
    let buf3 = AsciiBuffer::parse(v2.to_string()).expect("ascii");
    let (sf3, errs3) = mast_lang_parser::parse(&buf3);
    assert!(errs3.is_empty());
    let ast3 = Ast::Mspec(sf3);
    let _ = ast2; // consumed above parse path

    let chain_result = pipeline_tail(
        &proj.path,
        "chain-test",
        &ast3,
        false,         // run_link
        false,         // strict
        Some(&dry_fp), // ← use the dry-run fp as CAS token
        false,         // dry_run = false (real commit)
    );

    assert!(
        chain_result.is_ok(),
        "DRYRUNFP: chaining with dry-run fp must succeed (no spurious BaselineMismatch); got: {:?}",
        chain_result.err()
    );
}

/// Same invariant for `.march` files (DRYRUNFP covers both .mspec and .march).
#[test]
fn dry_run_returns_post_patch_fingerprint_march() {
    let proj = TempProject::new();

    // Stage the ORIGINAL march on disk.
    let original = concat!(
        "lang: march/1\n",
        "spec: chain-arch\n",
        "title: Original Arch\n",
        "status: pending\n",
        "version: 1\n",
        "\n",
        "Edges\n",
    );
    write_file(&proj.path, "chain-arch.march", original);

    let on_disk_bytes = std::fs::read(std::path::Path::new(&proj.path).join("chain-arch.march"))
        .expect("read on-disk bytes");
    let pre_patch_fp = mast_internal_utils::content_fingerprint(&on_disk_bytes);

    // Build the MODIFIED march AST (title change).
    let modified = concat!(
        "lang: march/1\n",
        "spec: chain-arch\n",
        "title: Patched Arch\n",
        "status: pending\n",
        "version: 1\n",
        "\n",
        "Edges\n",
    );
    let modified_ast = parse_march(modified);

    // ── dry-run ──────────────────────────────────────────────────────────────
    let dry_result = pipeline_tail(
        &proj.path,
        "chain-arch",
        &modified_ast,
        false, // run_link
        false, // strict
        None,  // base_fingerprint (permissive)
        true,  // dry_run
    )
    .expect("dry-run of valid march must succeed");

    let dry_fp = dry_result
        .base_fingerprint
        .expect("dry-run must return a base_fingerprint for .march");

    assert_ne!(
        dry_fp, pre_patch_fp,
        "DRYRUNFP: dry-run must return POST-patch fp, not pre-patch fp (.march)"
    );

    // On-disk unchanged.
    let on_disk_after_dry =
        std::fs::read_to_string(std::path::Path::new(&proj.path).join("chain-arch.march"))
            .expect("read after dry-run");
    assert_eq!(
        on_disk_after_dry, original,
        "dry-run must not modify .march file"
    );

    // ── commit the SAME patch ─────────────────────────────────────────────────
    let modified_ast2 = parse_march(modified);
    pipeline_tail(
        &proj.path,
        "chain-arch",
        &modified_ast2,
        false, // run_link
        false, // strict
        None,  // no CAS for first commit
        false, // dry_run = false
    )
    .expect("committed write of valid march must succeed");

    let post_commit_bytes =
        std::fs::read(std::path::Path::new(&proj.path).join("chain-arch.march"))
            .expect("read post-commit bytes");
    let post_commit_fp = mast_internal_utils::content_fingerprint(&post_commit_bytes);

    assert_eq!(
        dry_fp, post_commit_fp,
        "DRYRUNFP: dry-run fp must equal post-commit on-disk fp for .march"
    );
}

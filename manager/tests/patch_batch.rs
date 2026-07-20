//! P6-T1 — `batch_pipeline` batch-atomicity tests (mast-manager level).
//!
//! Tests are at the manager-core `batch_pipeline` level — no `WritePersist`
//! or `FilePersistBackend` in scope; those live in `cmd/mast`.
//!
//! Verifies:
//! 1. A cross-entity batch applied inside one transact lands atomically:
//!    both files are on disk with the updated content after `batch_pipeline` Ok.
//! 2. A mid-batch failure (per-file lint error on op 2) rolls back ALL files:
//!    every file is byte-identical to its pre-batch state.
//! 3. (RT-6 / D7) A jointly-invalid batch (two ops minting the same spec ID)
//!    is rejected as a set by the cross-spec linker — nothing persists.
//! 4. (RT-6 / D7) A mid-WRITE I/O failure (op-2's target dir is read-only)
//!    leaves op-1's file byte-identical — exercises the Step-5 rollback path.

use mast_lang_ast::SpecFile;
use mast_lang_testutil::{write_file, TempProject};
use mast_manager::pipeline::{batch_pipeline, BatchItem, PipelineError};
use mast_manager::write::parse_spec_from_text;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

// ── Test helpers ──────────────────────────────────────────────────────────────

/// Minimal pending mspec content with the given spec ID and title.
fn pending_spec(spec_id: &str, title: &str) -> String {
    format!("lang: mast/2\nspec: {spec_id}\ntitle: {title}\nstatus: pending\nversion: 1\n")
}

// ── Case 1: successful cross-entity batch lands atomically ────────────────────

/// Two specs in a batch: both get their title updated.  After `batch_pipeline`
/// both files are on disk with the updated titles.
///
/// This proves "one transact" atomicity — both writes land or neither does.
#[test]
fn batch_cross_entity_lands_atomically() {
    let proj = TempProject::new();

    // Stage two pending specs.
    write_file(
        &proj.path,
        "spec-a.mspec",
        &pending_spec("spec-a", "Spec A Original"),
    );
    write_file(
        &proj.path,
        "spec-b.mspec",
        &pending_spec("spec-b", "Spec B Original"),
    );

    // Build BatchItems: parse each spec, mutate the title in-memory.
    let mut sf_a: SpecFile =
        parse_spec_from_text(&pending_spec("spec-a", "Spec A Original")).expect("parse spec-a");
    sf_a.spec_title = "Spec A Updated".to_string();
    // Sync the header field so the formatter emits the new title.
    for hf in &mut sf_a.header_fields {
        if hf.key == "title" {
            hf.value = "Spec A Updated".to_string();
        }
    }

    let mut sf_b: SpecFile =
        parse_spec_from_text(&pending_spec("spec-b", "Spec B Original")).expect("parse spec-b");
    sf_b.spec_title = "Spec B Updated".to_string();
    for hf in &mut sf_b.header_fields {
        if hf.key == "title" {
            hf.value = "Spec B Updated".to_string();
        }
    }

    let items = vec![
        BatchItem {
            spec_id: "spec-a".to_string(),
            sf: sf_a,
        },
        BatchItem {
            spec_id: "spec-b".to_string(),
            sf: sf_b,
        },
    ];

    let result = batch_pipeline(&proj.path, items, false, false);
    assert!(
        result.is_ok(),
        "batch with two valid ops must succeed, got: {:?}",
        result.err()
    );

    // Verify both files are on disk with updated titles.
    let a = std::fs::read_to_string(std::path::Path::new(&proj.path).join("spec-a.mspec"))
        .expect("spec-a must exist");
    assert!(
        a.contains("Spec A Updated"),
        "spec-a must have updated title, got:\n{a}"
    );

    let b = std::fs::read_to_string(std::path::Path::new(&proj.path).join("spec-b.mspec"))
        .expect("spec-b must exist");
    assert!(
        b.contains("Spec B Updated"),
        "spec-b must have updated title, got:\n{b}"
    );
}

// ── Case 2: mid-batch failure rolls back ALL files ────────────────────────────

/// Op 1 is valid (title update on spec-a).
/// Op 2 produces a per-file lint error by setting spec-b's title to empty
/// (a required field violation) — this triggers the Write-barrier gate.
///
/// The batch must be rejected entirely: spec-a must remain byte-identical to
/// its pre-batch state, and spec-b must remain byte-identical too.
#[test]
fn batch_mid_failure_rolls_back_all_files() {
    let proj = TempProject::new();

    let spec_a_content = pending_spec("spec-a", "Spec A Original");
    let spec_b_content = pending_spec("spec-b", "Spec B Original");
    write_file(&proj.path, "spec-a.mspec", &spec_a_content);
    write_file(&proj.path, "spec-b.mspec", &spec_b_content);

    // Record the exact bytes before the batch.
    let a_before = std::fs::read(std::path::Path::new(&proj.path).join("spec-a.mspec"))
        .expect("read spec-a before");
    let b_before = std::fs::read(std::path::Path::new(&proj.path).join("spec-b.mspec"))
        .expect("read spec-b before");

    // Op 1: valid — title update on spec-a.
    let mut sf_a: SpecFile = parse_spec_from_text(&spec_a_content).expect("parse spec-a");
    sf_a.spec_title = "Spec A Changed".to_string();
    for hf in &mut sf_a.header_fields {
        if hf.key == "title" {
            hf.value = "Spec A Changed".to_string();
        }
    }

    // Op 2: invalid — clear spec-b's title (empty required field → lint error).
    let mut sf_b: SpecFile = parse_spec_from_text(&spec_b_content).expect("parse spec-b");
    sf_b.spec_title = String::new(); // empty title is a lint error (Write-barrier)
    for hf in &mut sf_b.header_fields {
        if hf.key == "title" {
            hf.value = String::new();
        }
    }

    let items = vec![
        BatchItem {
            spec_id: "spec-a".to_string(),
            sf: sf_a,
        },
        BatchItem {
            spec_id: "spec-b".to_string(),
            sf: sf_b,
        },
    ];

    let result = batch_pipeline(&proj.path, items, false, false);

    // The batch must fail — op 2 has a lint error (empty title).
    assert!(result.is_err(), "batch with an invalid op must fail");

    // Verify the batch failure variant is the expected lint error.
    match result.unwrap_err() {
        PipelineError::Lint(_) | PipelineError::InvalidSpecId(_) => {
            // Expected: batch rejected by per-file lint (Write-barrier).
        }
        other => {
            panic!("expected PipelineError::Lint or InvalidSpecId, got: {other:?}");
        }
    }

    // CRITICAL: spec-a and spec-b must be byte-identical to pre-batch state.
    let a_after = std::fs::read(std::path::Path::new(&proj.path).join("spec-a.mspec"))
        .expect("read spec-a after");
    let b_after = std::fs::read(std::path::Path::new(&proj.path).join("spec-b.mspec"))
        .expect("read spec-b after");

    assert_eq!(
        a_after, a_before,
        "spec-a must be byte-identical after a failed batch (rollback)"
    );
    assert_eq!(
        b_after, b_before,
        "spec-b must be byte-identical after a failed batch (rollback)"
    );
}

// ── Case 3 (RT-6 / D7): jointly-invalid batch rejected by cross-spec linker ──

/// Two batch items both claim the SAME spec ID in their content headers
/// (spec-a-file.mspec and spec-b-file.mspec both say `spec: shared-id`).
/// Per-file lint passes for each in isolation, but the cross-spec linker
/// detects a duplicate-spec-id collision.
///
/// The batch MUST be rejected as a set: neither file persists.
#[test]
fn batch_jointly_invalid_dup_spec_id_rejected() {
    let proj = TempProject::new();

    // Two existing specs with distinct IDs (normal, valid).
    write_file(
        &proj.path,
        "spec-a-file.mspec",
        &pending_spec("spec-a-file", "File A"),
    );
    write_file(
        &proj.path,
        "spec-b-file.mspec",
        &pending_spec("spec-b-file", "File B"),
    );

    let a_before = std::fs::read(std::path::Path::new(&proj.path).join("spec-a-file.mspec"))
        .expect("read spec-a-file before");
    let b_before = std::fs::read(std::path::Path::new(&proj.path).join("spec-b-file.mspec"))
        .expect("read spec-b-file before");

    // Op 1: write spec-a-file.mspec with `spec: shared-id` (ID collision plant).
    // Per-file lint is fine with this — the spec itself is structurally valid.
    let sf_a: SpecFile =
        parse_spec_from_text(&pending_spec("shared-id", "File A Renamed")).expect("parse op1 spec");

    // Op 2: write spec-b-file.mspec also with `spec: shared-id` — duplicate.
    let sf_b: SpecFile =
        parse_spec_from_text(&pending_spec("shared-id", "File B Renamed")).expect("parse op2 spec");

    let items = vec![
        BatchItem {
            spec_id: "spec-a-file".to_string(),
            sf: sf_a,
        },
        BatchItem {
            spec_id: "spec-b-file".to_string(),
            sf: sf_b,
        },
    ];

    let result = batch_pipeline(&proj.path, items, false, false);

    // The batch MUST fail — cross-spec linker sees two files claiming spec-id
    // "shared-id" and emits a DuplicateSpecId finding (Barrier::Link).
    assert!(
        result.is_err(),
        "jointly-invalid batch (dup spec ID) must be rejected, but got Ok"
    );

    // Neither file must have changed.
    let a_after = std::fs::read(std::path::Path::new(&proj.path).join("spec-a-file.mspec"))
        .expect("read spec-a-file after");
    let b_after = std::fs::read(std::path::Path::new(&proj.path).join("spec-b-file.mspec"))
        .expect("read spec-b-file after");

    assert_eq!(
        a_after, a_before,
        "spec-a-file must be byte-identical after cross-spec-gate rejection"
    );
    assert_eq!(
        b_after, b_before,
        "spec-b-file must be byte-identical after cross-spec-gate rejection"
    );
}

// ── Case 4 (RT-6 / D7): mid-WRITE I/O failure exercises Step-5 rollback ──────

/// Op-1 is valid.  Op-2's target directory is made read-only so the
/// `atomic_write` call fails mid-batch — this exercises the rollback path
/// at pipeline.rs Step 5 (`:420-435`), which no previous test reached.
///
/// After the I/O failure, op-1's file MUST be byte-identical to its pre-batch
/// state (the rollback restored it from prior_bytes).
///
/// Only runs on Unix (permission manipulation is POSIX-specific).
#[test]
#[cfg(unix)]
fn batch_mid_write_io_failure_rolls_back() {
    let proj = TempProject::new();

    // Op 1: a valid update to spec-a.
    let spec_a_content = pending_spec("spec-a", "Spec A Original");
    write_file(&proj.path, "spec-a.mspec", &spec_a_content);

    // Op 2: target a new file in a sub-directory we'll make read-only.
    // Create the sub-directory first, then lock it.
    let sub_dir = std::path::Path::new(&proj.path).join("ro-sub");
    std::fs::create_dir_all(&sub_dir).expect("create ro-sub");

    // stage a placeholder file so atomic_write is not creating a new file
    // (atomic_write requires the parent to exist, but we want the write itself
    // to fail — so write a valid spec there first, then lock the directory).
    write_file(
        &sub_dir.to_string_lossy(),
        "spec-b.mspec",
        &pending_spec("spec-b", "Spec B Original"),
    );

    let a_before = std::fs::read(std::path::Path::new(&proj.path).join("spec-a.mspec"))
        .expect("read spec-a before");
    let b_before = std::fs::read(sub_dir.join("spec-b.mspec")).expect("read spec-b before");

    // Make sub_dir read-only — atomic_write into it will fail with EACCES.
    std::fs::set_permissions(&sub_dir, std::fs::Permissions::from_mode(0o555))
        .expect("set ro-sub read-only");

    let sf_a: SpecFile =
        parse_spec_from_text(&pending_spec("spec-a", "Spec A Updated")).expect("parse spec-a");

    // Build op-2's SpecFile content targeting the read-only directory.
    // We need to tell batch_pipeline to write to ro-sub/spec-b.mspec.
    // The corpus won't know about this path (it's not in specs/ root), so we
    // need to get it into the corpus.  Simplest: use a spec whose resolve path
    // lands in ro-sub.  Since resolve_spec_path probes the filesystem for an
    // existing file, the already-staged spec-b.mspec in ro-sub won't be found
    // via the corpus (wrong dir).  We need a simpler approach: make spec-b live
    // under the project root's specs dir but target it via a known path.
    //
    // Actually, let's use a different approach: write the second op to a SECOND
    // read-only directory that IS under the project root but with 0o555.
    // We'll stage it as a real spec under specs_root, then chmod the dir.
    //
    // For simplicity: op-2 targets "spec-b" which the corpus will resolve to
    // specs_dir/spec-b.mspec — but we need that write to FAIL.  Make the
    // specs_dir itself temporarily non-writable.  That would break op-1 too.
    //
    // Better: create a sub-specs dir, set its mast.toml specs_dir, make the
    // write fail for op-2 only.  This is complex.
    //
    // Simplest correct approach: put spec-a AND spec-b both in proj root.
    // Op-1 updates spec-a (written successfully, then rolled back).
    // For op-2 to fail, its target file's PARENT dir must be non-writable.
    // We need spec-b to live in a subdir we can make non-writable.
    //
    // However, mast_index::discover only finds specs under the configured
    // specs_dir.  The TempProject sets specs_dir = proj.path.  We CAN't
    // easily make a sub-dir's write fail without affecting spec-a too.
    //
    // Alternative: make op-2's SpecFile itself have a lint error that fires
    // only when the write lock is held but BEFORE the write — but that's the
    // same as Case 2.
    //
    // The REAL way: we need the write of op-2 to succeed for op-1 but fail at
    // the filesystem level.  The key insight is the ORDER: prepared[0] = spec-a,
    // prepared[1] = spec-b.  If spec-a is written first (success), then spec-b
    // fails (EACCES), the rollback must restore spec-a.
    //
    // So: spec-a goes to proj.path (writable), spec-b goes to ro-sub (which IS
    // under proj.path — the discover walk WILL find specs in subdirs).
    // But the corpus's specs_dir is proj.path; resolve_spec_path would look in
    // proj.path/spec-b.mspec, not ro-sub/spec-b.mspec.
    //
    // We need spec-b to be known to the corpus so resolve gives ro-sub/spec-b.mspec.
    // The corpus is loaded from disk at Step 1, before we stage the file.
    // So the only way corpus.spec_by_id("spec-b") returns a path under ro-sub
    // is if a file with `spec: spec-b` exists there BEFORE load_corpus.
    //
    // We staged it above!  But mast_index only discovers files at proj.path top
    // level (one-level-deep for TempProject).  Let's check:
    //
    // Actually mast_index::discover is recursive — it walks the full tree.
    // So ro-sub/spec-b.mspec IS discovered.  The corpus WILL have a record for
    // "spec-b" pointing to ro-sub/spec-b.mspec.
    //
    // Let's proceed: op-1 = spec-a (in proj.path, writable), op-2 = spec-b
    // (in ro-sub, now 0o555 → not writable).

    // restore sub_dir permissions so we can verify b_before; we'll re-lock
    // after setting up.  Actually we already staged spec-b and captured b_before
    // before locking.  The lock is already set.  Proceed.

    let sf_b: SpecFile =
        parse_spec_from_text(&pending_spec("spec-b", "Spec B Updated")).expect("parse spec-b");

    let items = vec![
        BatchItem {
            spec_id: "spec-a".to_string(),
            sf: sf_a,
        },
        BatchItem {
            spec_id: "spec-b".to_string(),
            sf: sf_b,
        },
    ];

    let result = batch_pipeline(&proj.path, items, false, false);

    // Restore ro-sub permissions so cleanup can proceed (must happen regardless).
    let _ = std::fs::set_permissions(&sub_dir, std::fs::Permissions::from_mode(0o755));

    // The batch MUST fail due to an I/O error on spec-b's write.
    assert!(
        result.is_err(),
        "batch must fail when op-2's write fails with EACCES"
    );
    match result.unwrap_err() {
        PipelineError::Io(_) => {
            // Expected: the Step-5 write of spec-b failed.
        }
        other => panic!("expected PipelineError::Io from mid-write failure, got: {other:?}"),
    }

    // Critical: spec-a MUST have been rolled back to its pre-batch state.
    let a_after = std::fs::read(std::path::Path::new(&proj.path).join("spec-a.mspec"))
        .expect("read spec-a after");
    assert_eq!(
        a_after, a_before,
        "spec-a must be byte-identical after mid-write rollback (Step-5 rollback)"
    );

    // spec-b must also be unchanged (the write to it failed, so it kept prior bytes).
    let b_after = std::fs::read(sub_dir.join("spec-b.mspec")).expect("read spec-b after");
    assert_eq!(
        b_after, b_before,
        "spec-b must be byte-identical (write failed before it started)"
    );
}

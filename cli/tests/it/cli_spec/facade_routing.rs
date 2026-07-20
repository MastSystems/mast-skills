//! Card 2.1 — narrow-waist write routing.
//!
//! `mast spec create`/`write`/`delete` now route through the
//! `createSpec`/`writeSpec`/`deleteSpec` GraphQL facade mutations, executed via
//! the injected in-process executor seam, instead of calling
//! `mast_manager_core::write::*` directly. These tests assert two things:
//!
//! 1. ROUTING — a recording fake executor proves the verbs actually dispatch
//!    the expected GraphQL mutation document (not the direct manager call).
//! 2. E2E — with the REAL in-process executor, create/write/delete land bytes
//!    on `.mspec` AND `.march` AND `.mtypes`, and the confirm-gate (delete) and
//!    CAS (write `--base-fingerprint`) behaviors are preserved.

use std::cell::RefCell;
use std::path::Path;

use mast_cli::{run_spec_create, run_spec_delete, run_spec_write, SpecCreateKind};
use mast_lang_testutil::{write_file, TempProject};

/// The real in-process executor (same one `cmd/mast` injects).
const EXEC: &mast_cli::InProcessExec = &mast_executor::run_in_process;

// ─── 1. Routing: the verbs dispatch the GraphQL mutation document ─────────────

/// A recording fake executor: captures the query string it was handed and
/// returns a canned success `MutationResult`, proving the CLI verb routed
/// through the facade rather than calling the manager directly.
fn recording_exec<'a>(
    log: &'a RefCell<Vec<String>>,
) -> impl Fn(&str, serde_json::Value, &str) -> Result<serde_json::Value, String> + 'a {
    move |query: &str, vars: serde_json::Value, _root: &str| {
        log.borrow_mut().push(query.to_string());
        // The write/create/delete mutations all return the same envelope.
        // Echo the mutation field name back so the renderer's `data.get(field)`
        // lookup succeeds for whichever verb is under test.
        let field = if query.contains("createSpec(") {
            "createSpec"
        } else if query.contains("writeSpec(") {
            "writeSpec"
        } else if query.contains("deleteSpec(") {
            "deleteSpec"
        } else {
            "unknown"
        };
        let _ = vars;
        Ok(serde_json::json!({
            field: {
                "success": true,
                "message": null,
                "findings": [],
                "baseFingerprint": "deadbeef",
                "baselineMismatch": null,
                "warnings": [],
            }
        }))
    }
}

#[test]
fn create_routes_through_create_spec_mutation() {
    let proj = TempProject::new();
    let log = RefCell::new(Vec::new());
    let exec = recording_exec(&log);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_create(
        &proj.path,
        "routed",
        "Routed",
        "",
        SpecCreateKind::Mspec,
        &mut out,
        &mut err,
        &exec,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let queries = log.borrow();
    assert_eq!(queries.len(), 1, "exactly one mutation dispatched");
    assert!(
        queries[0].contains("createSpec(input: $input)"),
        "must dispatch the createSpec mutation; got: {}",
        queries[0]
    );
}

#[test]
fn write_routes_through_write_spec_mutation() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "alpha.mspec",
        "lang: mast/2\nspec: alpha\ntitle: Alpha\nstatus: draft\nversion: 1\n",
    );
    let log = RefCell::new(Vec::new());
    let exec = recording_exec(&log);
    let mut content =
        b"lang: mast/2\nspec: alpha\ntitle: Alpha\nstatus: draft\nversion: 1\n".as_slice();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_write(
        &proj.path,
        "alpha",
        &mut content,
        false,
        false,
        None,
        &mut out,
        &mut err,
        &exec,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let queries = log.borrow();
    assert!(
        queries
            .iter()
            .any(|q| q.contains("writeSpec(input: $input)")),
        "must dispatch the writeSpec mutation; got: {:?}",
        queries
    );
}

#[test]
fn delete_routes_through_delete_spec_mutation() {
    let proj = TempProject::new();
    let log = RefCell::new(Vec::new());
    let exec = recording_exec(&log);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_delete(&proj.path, "gone", true, &mut out, &mut err, &exec);
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let queries = log.borrow();
    assert_eq!(queries.len(), 1, "exactly one mutation dispatched");
    assert!(
        queries[0].contains("deleteSpec(input: $input)"),
        "must dispatch the deleteSpec mutation; got: {}",
        queries[0]
    );
}

/// `--confirm` is a CLI-side gate enforced BEFORE the mutation — no GraphQL is
/// dispatched when it is absent, and no bytes are touched.
#[test]
fn delete_without_confirm_does_not_dispatch_mutation() {
    let proj = TempProject::new();
    let log = RefCell::new(Vec::new());
    let exec = recording_exec(&log);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_delete(&proj.path, "gone", false, &mut out, &mut err, &exec);
    assert_ne!(code, 0, "delete without --confirm must fail");
    assert!(
        log.borrow().is_empty(),
        "no mutation must be dispatched without --confirm"
    );
    assert!(
        String::from_utf8_lossy(&err).contains("confirm"),
        "diagnostic mentions --confirm"
    );
}

// ─── 2. E2E with the real executor across all three kinds ─────────────────────

#[test]
fn create_lands_bytes_on_mspec_march_and_mtypes() {
    for (kind, ext) in [
        (SpecCreateKind::Mspec, "mspec"),
        (SpecCreateKind::March, "march"),
        (SpecCreateKind::Mtypes, "mtypes"),
    ] {
        let proj = TempProject::new();
        let mut out = Vec::<u8>::new();
        let mut err = Vec::<u8>::new();
        let code = run_spec_create(
            &proj.path, "thing", "Thing", "", kind, &mut out, &mut err, EXEC,
        );
        assert_eq!(
            code,
            0,
            "create .{ext} via facade failed; stderr: {}",
            String::from_utf8_lossy(&err)
        );
        let path = Path::new(&proj.path).join(format!("thing.{ext}"));
        assert!(
            path.exists(),
            "create must land bytes on .{ext} via the facade route"
        );
        assert!(
            String::from_utf8_lossy(&out).contains(&format!("thing.{ext}")),
            "stdout prints the created path for .{ext}"
        );
    }
}

#[test]
fn write_then_read_back_via_facade_mspec() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "alpha.mspec",
        "lang: mast/2\nspec: alpha\ntitle: Alpha\nstatus: draft\nversion: 1\n",
    );
    let new_body =
        b"lang: mast/2\nspec: alpha\ntitle: Alpha Two\nstatus: draft\nversion: 1\n".as_slice();
    let mut content = new_body;
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_write(
        &proj.path,
        "alpha",
        &mut content,
        false,
        false,
        None,
        &mut out,
        &mut err,
        EXEC,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let on_disk =
        std::fs::read_to_string(Path::new(&proj.path).join("alpha.mspec")).expect("read back");
    assert!(
        on_disk.contains("title: Alpha Two"),
        "facade write must land the new title: {on_disk}"
    );
}

#[test]
fn write_cas_stale_fingerprint_rejected_via_facade() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "alpha.mspec",
        "lang: mast/2\nspec: alpha\ntitle: Alpha\nstatus: draft\nversion: 1\n",
    );
    // Out-of-band change so a stale fingerprint mismatches.
    std::fs::write(
        Path::new(&proj.path).join("alpha.mspec"),
        "lang: mast/2\nspec: alpha\ntitle: Alpha\nstatus: draft\nversion: 9\n",
    )
    .unwrap();
    let mut content =
        b"lang: mast/2\nspec: alpha\ntitle: Stale\nstatus: draft\nversion: 1\n".as_slice();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_write(
        &proj.path,
        "alpha",
        &mut content,
        false,
        false,
        Some("0000000000000000"), // deliberately stale
        &mut out,
        &mut err,
        EXEC,
    );
    assert_eq!(code, 1, "stale CAS via facade must exit 1");
    assert!(
        String::from_utf8_lossy(&err).contains("baseline mismatch")
            || String::from_utf8_lossy(&err).contains("mismatch"),
        "stderr describes the mismatch: {}",
        String::from_utf8_lossy(&err)
    );
    // The out-of-band write is preserved (stale write did not land).
    let on_disk =
        std::fs::read_to_string(Path::new(&proj.path).join("alpha.mspec")).expect("read back");
    assert!(
        on_disk.contains("version: 9"),
        "stale write must not have landed: {on_disk}"
    );
}

#[test]
fn delete_confirm_removes_file_via_facade() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "doomed.mspec",
        "lang: mast/2\nspec: doomed\ntitle: Doomed\nstatus: draft\nversion: 1\n",
    );
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_delete(&proj.path, "doomed", true, &mut out, &mut err, EXEC);
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    assert!(
        !Path::new(&proj.path).join("doomed.mspec").exists(),
        "facade delete must remove the file"
    );
    assert!(
        String::from_utf8_lossy(&out).contains("deleted"),
        "stdout confirms deletion: {}",
        String::from_utf8_lossy(&out)
    );
}

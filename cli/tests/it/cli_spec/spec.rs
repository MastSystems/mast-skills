use mast_cli::{run_spec_create, run_spec_delete, run_spec_read, run_spec_write, SpecCreateKind};
use mast_lang_testutil::{write_file, TempProject};
use std::path::Path;

/// The real in-process GraphQL executor, used by the facade-routed write verbs
/// (Card 2.1). `mast spec create/write/delete` now route through
/// `createSpec`/`writeSpec`/`deleteSpec` mutations executed via this seam, so
/// the e2e tests inject the real executor exactly as `cmd/mast` does.
const EXEC: &mast_cli::InProcessExec = &mast_executor::run_in_process;

fn spec_corpus(proj: &TempProject) {
    // Use concat! to ensure exact 2-space indentation (not source-alignment spaces).
    // Use status: draft so no-rule specs don't trigger lint errors.
    write_file(
        &proj.path,
        "alpha.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: alpha\n",
            "title: Alpha spec\n",
            "status: draft\n",
            "version: 1\n",
            "\n",
            "Define\n",
            "  widget: the reusable component\n",
        ),
    );
    write_file(
        &proj.path,
        "beta.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: beta\n",
            "title: Beta spec\n",
            "status: draft\n",
            "version: 1\n",
            "\n",
            "Depends on\n",
            "  alpha >= 1\n",
        ),
    );
}

// ─── spec create ─────────────────────────────────────────────────────────────

#[test]
fn spec_create_scaffolds_valid_file() {
    let proj = TempProject::new();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_create(
        &proj.path,
        "my-spec",
        "My Spec",
        "",
        SpecCreateKind::Mspec,
        &mut out,
        &mut err,
        EXEC,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));

    let path = Path::new(&proj.path).join("my-spec.mspec");
    let content = std::fs::read_to_string(&path).expect("created file exists");
    assert!(content.contains("spec: my-spec"), "spec header in file");
    assert!(content.contains("title: My Spec"), "title in file");
    assert!(content.contains("status: draft"), "default status is draft");
    assert!(content.contains("version: 1"), "version in file");

    let stdout = String::from_utf8_lossy(&out);
    assert!(stdout.contains("my-spec.mspec"), "stdout includes path");
}

#[test]
fn spec_create_status_override() {
    let proj = TempProject::new();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_create(
        &proj.path,
        "s",
        "S",
        "pending",
        SpecCreateKind::Mspec,
        &mut out,
        &mut err,
        EXEC,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let path = Path::new(&proj.path).join("s.mspec");
    let content = std::fs::read_to_string(&path).expect("created file");
    assert!(
        content.contains("status: pending"),
        "custom status preserved"
    );
}

#[test]
fn spec_create_rejects_missing_title() {
    let proj = TempProject::new();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_create(
        &proj.path,
        "x",
        "",
        "",
        SpecCreateKind::Mspec,
        &mut out,
        &mut err,
        EXEC,
    );
    assert_ne!(code, 0, "should fail without title");
    let stderr = String::from_utf8_lossy(&err);
    assert!(
        stderr.contains("title"),
        "diagnostic mentions title: {}",
        stderr
    );
}

#[test]
fn spec_create_refuses_overwrite() {
    let proj = TempProject::new();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    assert_eq!(
        run_spec_create(
            &proj.path,
            "dup",
            "Dup",
            "",
            SpecCreateKind::Mspec,
            &mut out,
            &mut err,
            EXEC
        ),
        0
    );
    out.clear();
    err.clear();
    let code = run_spec_create(
        &proj.path,
        "dup",
        "Dup",
        "",
        SpecCreateKind::Mspec,
        &mut out,
        &mut err,
        EXEC,
    );
    assert_ne!(code, 0, "second create should fail");
    assert!(
        String::from_utf8_lossy(&err).contains("already exists"),
        "mentions already exists"
    );
}

#[test]
fn spec_create_rejects_path_traversal() {
    let proj = TempProject::new();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_create(
        &proj.path,
        "../secret",
        "X",
        "",
        SpecCreateKind::Mspec,
        &mut out,
        &mut err,
        EXEC,
    );
    assert_ne!(code, 0, "traversal should fail");
    assert!(
        String::from_utf8_lossy(&err).contains("invalid spec ID"),
        "mentions invalid spec ID: {}",
        String::from_utf8_lossy(&err)
    );
    // sentinel file in parent must not exist
    let parent = Path::new(&proj.path).parent().unwrap();
    assert!(
        !parent.join("secret.mspec").exists(),
        "no file written outside project"
    );
}

// ─── M3 — reserved-keyword / leading-digit / empty rejection ────────────────

/// Spec IDs that collide with the grammar's top-level keywords would create
/// `.mspec` filenames whose stem (`lang.mspec`, `spec.mspec`, …) shares a
/// name with a reserved header field. These cannot be valid spec IDs even
/// though `[a-z0-9][a-z0-9-]*` accepts them.
#[test]
fn spec_create_rejects_grammar_keyword() {
    // Sample several reserved keywords; each must be rejected.
    for id in [
        "lang",
        "spec",
        "title",
        "status",
        "version",
        "extends",
        "references",
        "targets",
        "depends",
        "exports",
        "define",
        "boundary",
        "invariants",
        "rule",
        "given",
        "when",
        "then",
        "on",
        "open",
    ] {
        let proj = TempProject::new();
        let mut out = Vec::<u8>::new();
        let mut err = Vec::<u8>::new();
        let code = run_spec_create(
            &proj.path,
            id,
            "T",
            "",
            SpecCreateKind::Mspec,
            &mut out,
            &mut err,
            EXEC,
        );
        let stderr = String::from_utf8_lossy(&err).into_owned();
        assert_ne!(
            code, 0,
            "reserved keyword {:?} accepted; stderr={}",
            id, stderr
        );
        assert!(
            stderr.contains("reserved") || stderr.contains("invalid spec ID"),
            "diagnostic for {:?} should mention reserved/invalid: {}",
            id,
            stderr,
        );
        let path = Path::new(&proj.path).join(format!("{}.mspec", id));
        assert!(
            !path.exists(),
            "no file should have been created for reserved id {:?} ({:?})",
            id,
            path,
        );
    }
}

/// `1abc` is currently accepted by the regex `^[a-z0-9][a-z0-9-]*$` but
/// produces a confusing filename and would clash with parser look-ahead in
/// future extensions (digit-prefixed integer literals). Reject it explicitly.
#[test]
fn spec_create_rejects_leading_digit() {
    let proj = TempProject::new();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_create(
        &proj.path,
        "1abc",
        "T",
        "",
        SpecCreateKind::Mspec,
        &mut out,
        &mut err,
        EXEC,
    );
    let stderr = String::from_utf8_lossy(&err).into_owned();
    assert_ne!(code, 0, "leading digit accepted; stderr={}", stderr);
    assert!(
        stderr.contains("digit") || stderr.contains("invalid spec ID"),
        "diagnostic should mention leading digit / invalid spec ID: {}",
        stderr,
    );
    let path = Path::new(&proj.path).join("1abc.mspec");
    assert!(!path.exists(), "no file should have been created for 1abc");
}

/// Empty spec IDs were already rejected ("spec ID is required") but verify
/// it still fails after the validator refactor — and that no file is written
/// to a path with an empty stem.
#[test]
fn spec_create_rejects_empty_id() {
    let proj = TempProject::new();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_create(
        &proj.path,
        "",
        "T",
        "",
        SpecCreateKind::Mspec,
        &mut out,
        &mut err,
        EXEC,
    );
    assert_ne!(code, 0, "empty id should fail");
    let path = Path::new(&proj.path).join(".mspec");
    assert!(!path.exists(), "no file written for empty id");
}

/// Existing oracle byte-parity case: `INVALID ID!` contains characters
/// outside `[a-z0-9-]`. The diagnostic must remain `spec create: invalid
/// spec ID "INVALID ID!"` so the byte-parity oracle keeps passing.
#[test]
fn spec_create_invalid_char_keeps_legacy_diagnostic() {
    let proj = TempProject::new();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_create(
        &proj.path,
        "INVALID ID!",
        "T",
        "",
        SpecCreateKind::Mspec,
        &mut out,
        &mut err,
        EXEC,
    );
    let stderr = String::from_utf8_lossy(&err).into_owned();
    assert_ne!(code, 0, "invalid char should fail");
    assert!(
        stderr.contains("spec create: invalid spec ID \"INVALID ID!\""),
        "must keep legacy oracle bytes: {}",
        stderr,
    );
}

// ─── spec read (R20 inbound MUST) ────────────────────────────────────────────

#[test]
fn spec_read_includes_inbound_by_default() {
    let proj = TempProject::new();
    spec_corpus(&proj);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_read(
        &proj.path, "alpha", false, // no_inbound = false → include inbound
        false, "", false, false, false, &mut out, &mut err,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let got = String::from_utf8_lossy(&out);
    assert!(got.contains("spec: alpha"), "spec content present");
    assert!(
        got.contains("--- Inbound ---"),
        "inbound section header present"
    );
    assert!(
        got.contains("beta"),
        "beta listed as importer of alpha: {}",
        got
    );
}

#[test]
fn spec_read_no_inbound_suppresses_section() {
    let proj = TempProject::new();
    spec_corpus(&proj);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_read(
        &proj.path, "alpha", true, // no_inbound = true → suppress
        false, "", false, false, false, &mut out, &mut err,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    assert!(
        !String::from_utf8_lossy(&out).contains("--- Inbound ---"),
        "inbound suppressed by no_inbound"
    );
}

#[test]
fn spec_read_unknown_spec_exits_nonzero() {
    let proj = TempProject::new();
    spec_corpus(&proj);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_read(
        &proj.path,
        "does-not-exist-999",
        false,
        false,
        "",
        false,
        false,
        false,
        &mut out,
        &mut err,
    );
    assert_ne!(code, 0);
    assert!(
        String::from_utf8_lossy(&err).contains("unknown spec"),
        "mentions unknown spec: {}",
        String::from_utf8_lossy(&err)
    );
}

fn blocked_corpus(proj: &TempProject) {
    // core (active, leaf) ; mid (new, no deps) ; child (new, extends mid +
    // Depends on core). `spec read child --with-blocked-by` should surface
    // mid as a transitive blocker; core is filtered (Active).
    write_file(&proj.path, "c.go", "package x\n");
    write_file(
        &proj.path,
        "core.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: core\n",
            "title: Core\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "Targets\n  $c @file=c.go\n",
            "\n",
            "Define\n  thing: a thing\n",
            "\n",
            "Rule R1 [active $c]\n  Given a {thing}\n  Then done\n",
        ),
    );
    write_file(
        &proj.path,
        "mid.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: mid\n",
            "title: Mid\n",
            "status: pending\n",
            "version: 1\n",
            "\n",
            "Define\n  thing: a thing\n",
            "\n",
            "Rule R1 [pending]\n  Given a {thing}\n  Then done\n    open: pending\n",
        ),
    );
    write_file(
        &proj.path,
        "child.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: child\n",
            "title: Child\n",
            "status: pending\n",
            "version: 1\n",
            "\n",
            "extends: mid >= 1\n",
            "\n",
            "Depends on\n  core >= 1\n",
            "\n",
            "Define\n  thing: a thing\n",
            "\n",
            "Rule R1 [pending]\n  Given a {thing}\n  Then done\n    open: pending\n",
        ),
    );
}

#[test]
fn spec_read_with_blocked_by_appends_section() {
    let proj = TempProject::new();
    blocked_corpus(&proj);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_read(
        &proj.path, "child", true,  // no_inbound
        false, // with_stats
        "",    // with_cited_by
        false, // with_rules
        true,  // with_blocked_by
        false, // json_output
        &mut out, &mut err,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let got = String::from_utf8_lossy(&out);
    assert!(
        got.contains("--- Blocked by ---"),
        "blocked-by section header present: {}",
        got
    );
    assert!(
        got.contains("mid\tstatus=pending"),
        "mid surfaced as blocker with status: {}",
        got
    );
    assert!(
        !got.lines().any(|l| l.trim_start().starts_with("core\t")),
        "core (Active) must be filtered out: {}",
        got
    );
}

#[test]
fn spec_read_with_blocked_by_empty_for_ready_spec() {
    let proj = TempProject::new();
    blocked_corpus(&proj);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    // core has zero deps and is Active itself — its blocker set is empty.
    let code = run_spec_read(
        &proj.path, "core", true, false, "", false, true, false, &mut out, &mut err,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let got = String::from_utf8_lossy(&out);
    assert!(got.contains("--- Blocked by ---"), "section header present");
    assert!(
        got.contains("(none"),
        "empty case surfaces the (none ...) sentinel: {}",
        got
    );
}

#[test]
fn spec_read_without_blocked_by_omits_section() {
    let proj = TempProject::new();
    blocked_corpus(&proj);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_read(
        &proj.path, "child", true, false, "", false, false, false, &mut out, &mut err,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    assert!(
        !String::from_utf8_lossy(&out).contains("--- Blocked by ---"),
        "section absent when flag is off"
    );
}

// ─── spec write (R20 write-pipeline + atomic-rename MUSTs) ───────────────────

#[test]
fn spec_write_pipeline_succeeds_on_valid_content() {
    let proj = TempProject::new();
    spec_corpus(&proj);

    // Read canonical form via spec read
    let mut read_buf = Vec::<u8>::new();
    let mut read_err = Vec::<u8>::new();
    let rc = run_spec_read(
        &proj.path,
        "alpha",
        true,
        false,
        "",
        false,
        false,
        false,
        &mut read_buf,
        &mut read_err,
    );
    assert_eq!(rc, 0, "read failed: {}", String::from_utf8_lossy(&read_err));

    // Write back the same content — must succeed and produce the same bytes
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_write(
        &proj.path,
        "alpha",
        &mut read_buf.as_slice(),
        false,
        false,
        None,
        &mut out,
        &mut err,
        EXEC,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));

    // File on disk must equal the content we wrote
    let written =
        std::fs::read_to_string(Path::new(&proj.path).join("alpha.mspec")).expect("read back");
    assert_eq!(
        written,
        String::from_utf8_lossy(&read_buf),
        "round-trip content matches"
    );

    // Stdout emits the path
    assert!(
        String::from_utf8_lossy(&out).contains("alpha.mspec"),
        "stdout contains path"
    );
}

#[test]
fn spec_write_parse_error_leaves_file_unchanged() {
    let proj = TempProject::new();
    spec_corpus(&proj);

    let before = std::fs::read(Path::new(&proj.path).join("alpha.mspec")).expect("read before");

    let mut garbage = b"this is not a valid spec file at all".as_slice();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_write(
        &proj.path,
        "alpha",
        &mut garbage,
        false,
        false,
        None,
        &mut out,
        &mut err,
        EXEC,
    );
    assert_ne!(code, 0, "parse failure should exit non-zero");

    let after = std::fs::read(Path::new(&proj.path).join("alpha.mspec")).expect("read after");
    assert_eq!(before, after, "file unchanged after failed parse write");
}

/// P3 (foreign-blind eval): a `--lint` write that hits post-write link errors
/// must PRINT the actual linker findings before the rollback notice — the
/// bare "rolled back" line alone forced agents to plain-write + `lint check`
/// to see what was wrong. Exit 2 (finding path), file restored.
#[test]
fn spec_write_lint_rollback_prints_linker_findings_before_notice() {
    let proj = TempProject::new();
    spec_corpus(&proj);

    let before = std::fs::read(Path::new(&proj.path).join("alpha.mspec")).expect("read before");

    // Per-file valid, cross-spec broken: depends on a spec that does not exist.
    let mut content = concat!(
        "lang: mast/2\n",
        "spec: alpha\n",
        "title: Alpha spec\n",
        "status: draft\n",
        "version: 1\n",
        "\n",
        "Depends on\n",
        "  no-such-spec >= 1\n",
    )
    .as_bytes();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_write(
        &proj.path,
        "alpha",
        &mut content,
        true, // --lint
        false,
        None,
        &mut out,
        &mut err,
        EXEC,
    );
    let stderr = String::from_utf8_lossy(&err);
    assert_eq!(
        code, 2,
        "link-error rollback is a finding (exit 2): {stderr}"
    );

    // The real diagnostic is echoed, attributed to the spec...
    let finding_at = stderr
        .find("imports unknown spec no-such-spec")
        .unwrap_or_else(|| panic!("linker finding must be printed; stderr: {stderr}"));
    assert!(
        stderr.contains("alpha: imports unknown spec no-such-spec"),
        "finding names the erroring spec; stderr: {stderr}"
    );
    // ...BEFORE the rollback notice.
    let notice_at = stderr
        .find("cross-spec link errors after write; rolled back")
        .unwrap_or_else(|| panic!("rollback notice must still be printed; stderr: {stderr}"));
    assert!(
        finding_at < notice_at,
        "diagnostics come before the rollback notice; stderr: {stderr}"
    );

    // Rolled back: the on-disk bytes are the pre-write bytes.
    let after = std::fs::read(Path::new(&proj.path).join("alpha.mspec")).expect("read after");
    assert_eq!(before, after, "file restored after link-error rollback");
}

#[test]
fn spec_write_rejects_spec_id_mismatch() {
    let proj = TempProject::new();
    spec_corpus(&proj);

    let mut content =
        b"lang: mast/2\nspec: wrong-id\ntitle: Wrong\nstatus: draft\nversion: 1\n".as_slice();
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
    assert_ne!(code, 0, "mismatch should exit non-zero");
    assert!(
        String::from_utf8_lossy(&err).contains("mismatch"),
        "diagnostic mentions mismatch: {}",
        String::from_utf8_lossy(&err)
    );
}

#[test]
fn spec_write_atomic_rename_no_temp_files_left() {
    let proj = TempProject::new();
    spec_corpus(&proj);

    let mut content =
        b"lang: mast/2\nspec: alpha\ntitle: Alpha spec\nstatus: draft\nversion: 1\n".as_slice();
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

    // No .tmp files left in the project directory after a successful atomic write
    let tmp_files: Vec<_> = std::fs::read_dir(&proj.path)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(tmp_files.is_empty(), "no temp files left: {:?}", tmp_files);
}

// ─── M6 — atomic-rename must not break symlinks ─────────────────────────────

/// When `<specs_dir>/<id>.mspec` is a symlink to a file outside the project,
/// `mast spec write` must follow the symlink and update the resolved target,
/// preserving the symlink relationship. The pre-fix behaviour replaced the
/// symlink with a regular file (option A from the M6 brief).
#[cfg(unix)]
#[test]
fn spec_write_through_symlink_preserves_link() {
    use std::os::unix::fs::symlink;

    let proj = TempProject::new();
    spec_corpus(&proj);

    // Move alpha.mspec out of the project tree, then re-create it as a symlink
    // pointing at the relocated file.
    let alpha_in_project = Path::new(&proj.path).join("alpha.mspec");
    // Co-locate the real file in the same parent dir as the project so the
    // TempProject Drop cleans it up; use a sibling subdir.
    let parent = Path::new(&proj.path).parent().unwrap();
    let real_dir = parent.join(format!(
        "mast-symlink-target-{}-{}",
        std::process::id(),
        proj.path.rsplit('-').next().unwrap_or("0"),
    ));
    let _ = std::fs::remove_dir_all(&real_dir);
    std::fs::create_dir_all(&real_dir).expect("mkdir real_dir");
    let real_target = real_dir.join("alpha.mspec");
    std::fs::rename(&alpha_in_project, &real_target).expect("relocate real file");
    symlink(&real_target, &alpha_in_project).expect("create symlink");

    // Sanity: alpha.mspec is a symlink right now.
    let pre_meta = std::fs::symlink_metadata(&alpha_in_project).expect("symlink_metadata");
    assert!(
        pre_meta.file_type().is_symlink(),
        "test setup: alpha.mspec must be a symlink before the write"
    );

    // Round-trip canonical bytes through `mast spec write`.
    let mut content = Vec::<u8>::new();
    content.extend_from_slice(
        b"lang: mast/2\nspec: alpha\ntitle: Alpha spec\nstatus: draft\nversion: 1\n\nDefine\n  widget: the reusable component\n",
    );
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_write(
        &proj.path,
        "alpha",
        &mut content.as_slice(),
        false,
        false,
        None,
        &mut out,
        &mut err,
        EXEC,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));

    // Symlink must still be a symlink after the write.
    let post_meta = std::fs::symlink_metadata(&alpha_in_project).expect("post symlink_metadata");
    assert!(
        post_meta.file_type().is_symlink(),
        "alpha.mspec must remain a symlink after the write (got {:?})",
        post_meta.file_type(),
    );

    // The real target file must reflect the new bytes.
    let real_after = std::fs::read_to_string(&real_target).expect("read real target");
    assert!(
        real_after.contains("spec: alpha"),
        "real target updated: {}",
        real_after,
    );
    assert!(
        real_after.contains("widget"),
        "real target carries the freshly-written body: {}",
        real_after,
    );

    // Cleanup symlink target dir explicitly (TempProject only cleans its own root).
    let _ = std::fs::remove_dir_all(&real_dir);
}

#[test]
fn spec_write_rejects_path_traversal() {
    let proj = TempProject::new();
    spec_corpus(&proj);

    let mut content =
        b"lang: mast/2\nspec: ../secret\ntitle: X\nstatus: draft\nversion: 1\n".as_slice();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_write(
        &proj.path,
        "../secret",
        &mut content,
        false,
        false,
        None,
        &mut out,
        &mut err,
        EXEC,
    );
    assert_ne!(code, 0, "traversal should fail");
    let parent = Path::new(&proj.path).parent().unwrap();
    assert!(
        !parent.join("secret.mspec").exists(),
        "no file written outside project"
    );
}

// ─── spec delete ─────────────────────────────────────────────────────────────

#[test]
fn spec_delete_requires_confirm() {
    let proj = TempProject::new();
    spec_corpus(&proj);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_delete(&proj.path, "alpha", false, &mut out, &mut err, EXEC);
    assert_ne!(code, 0, "delete without confirm should fail");
    assert!(
        String::from_utf8_lossy(&err).contains("confirm"),
        "mentions --confirm: {}",
        String::from_utf8_lossy(&err)
    );
    assert!(
        Path::new(&proj.path).join("alpha.mspec").exists(),
        "file still present"
    );
}

#[test]
fn spec_delete_removes_file() {
    let proj = TempProject::new();
    spec_corpus(&proj);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_delete(&proj.path, "alpha", true, &mut out, &mut err, EXEC);
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
    assert!(
        !Path::new(&proj.path).join("alpha.mspec").exists(),
        "file removed"
    );
    assert!(
        String::from_utf8_lossy(&out).contains("deleted"),
        "stdout confirms deletion"
    );
}

#[test]
fn spec_delete_unknown_spec_exits_nonzero() {
    let proj = TempProject::new();
    spec_corpus(&proj);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_delete(
        &proj.path,
        "does-not-exist-999",
        true,
        &mut out,
        &mut err,
        EXEC,
    );
    assert_ne!(code, 0);
    assert!(
        String::from_utf8_lossy(&err).contains("unknown spec"),
        "mentions unknown spec: {}",
        String::from_utf8_lossy(&err)
    );
}

#[test]
fn spec_delete_rejects_path_traversal() {
    let proj = TempProject::new();
    spec_corpus(&proj);
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_delete(&proj.path, "../secret", true, &mut out, &mut err, EXEC);
    assert_ne!(code, 0);
    assert!(
        String::from_utf8_lossy(&err).contains("invalid spec ID"),
        "mentions invalid spec ID: {}",
        String::from_utf8_lossy(&err)
    );
}

// ─── T3.A — compare-and-swap spec writes via --base-fingerprint ──────────────

/// Test 1: spec read (json mode) emits a fingerprint field.
///
/// `run_spec_read` with `json_output = true` must emit a single JSON object
/// on stdout containing a `"fingerprint"` key with a 16-char hex value.
#[test]
fn spec_read_json_emits_fingerprint() {
    let proj = TempProject::new();
    spec_corpus(&proj);

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_read(
        &proj.path, "alpha", true,  // no_inbound
        false, // with_stats
        "",    // with_cited_by
        false, // with_rules
        false, // with_blocked_by
        true,  // json_output = true — this is the CAS read mode
        &mut out, &mut err,
    );
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));

    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("\"fingerprint\""),
        "JSON output must contain fingerprint key: {}",
        stdout
    );
    // Parse the JSON and verify the fingerprint is a 16-char lowercase hex string.
    let parsed: serde_json::Value =
        serde_json::from_str(stdout.trim()).expect("output is valid JSON");
    let fp = parsed["fingerprint"]
        .as_str()
        .expect("fingerprint key present");
    assert_eq!(
        fp.len(),
        16,
        "fingerprint must be 16 hex chars, got: {fp:?}"
    );
    assert!(
        fp.chars().all(|c| c.is_ascii_hexdigit()),
        "fingerprint must be lowercase hex: {fp:?}"
    );
    assert!(
        stdout.contains("\"content\""),
        "JSON output must contain content key: {}",
        stdout
    );
}

/// Test 2: write with a stale fingerprint exits 1 and leaves the file untouched.
///
/// Encodes the lost-update incident: read spec → modify file out-of-band →
/// attempt write with stale fingerprint → must fail.
#[test]
fn spec_write_stale_fingerprint_exits_1_and_leaves_file_unchanged() {
    let proj = TempProject::new();
    spec_corpus(&proj);

    // Step 1: read the current content and fingerprint via run_spec_read (json).
    let mut read_out = Vec::<u8>::new();
    let mut read_err = Vec::<u8>::new();
    let rc = run_spec_read(
        &proj.path,
        "alpha",
        true,
        false,
        "",
        false,
        false,
        true, // json mode
        &mut read_out,
        &mut read_err,
    );
    assert_eq!(rc, 0, "read failed: {}", String::from_utf8_lossy(&read_err));

    let json_str = String::from_utf8_lossy(&read_out);
    let parsed: serde_json::Value =
        serde_json::from_str(json_str.trim()).expect("read output is valid JSON");
    let stale_fingerprint = parsed["fingerprint"]
        .as_str()
        .expect("fingerprint in read output")
        .to_string();

    // Step 2: modify the file out-of-band (simulates a concurrent write).
    let concurrent_bytes =
        b"lang: mast/2\nspec: alpha\ntitle: Alpha spec\nstatus: draft\nversion: 99\n\nDefine\n  widget: the reusable component\n";
    std::fs::write(Path::new(&proj.path).join("alpha.mspec"), concurrent_bytes)
        .expect("out-of-band write");

    // Step 3: attempt to write back with the stale fingerprint — must fail.
    let mut stale_content =
        b"lang: mast/2\nspec: alpha\ntitle: Alpha spec\nstatus: draft\nversion: 1\n\nDefine\n  widget: the reusable component\n"
            .as_slice();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_write(
        &proj.path,
        "alpha",
        &mut stale_content,
        false,
        false,
        Some(stale_fingerprint.as_str()),
        &mut out,
        &mut err,
        EXEC,
    );

    assert_eq!(code, 1, "stale fingerprint write must exit 1");

    // CARD FIX-2: the stale-CAS write path now routes through the structured
    // PersistError::BaselineMismatch and the shared `render_cas_mismatch`
    // helper, so the diagnostic MUST be the EXACT cli-api-contract R25
    // `mismatch_message` — byte-for-byte identical to the mask/typed-patch
    // CAS paths. `expected` is the caller's stale fingerprint; `found` is the
    // server's current (concurrently-written) fingerprint.
    let concurrent_fp = mast_internal_utils::content_fingerprint(concurrent_bytes);
    let expected_line = format!(
        "spec write: baseline mismatch -- spec changed since read (expected {stale_fingerprint}, found {concurrent_fp})"
    );
    let stderr = String::from_utf8_lossy(&err);
    assert_eq!(
        stderr.trim_end(),
        expected_line,
        "stale-CAS write must emit the EXACT R25 mismatch_message line"
    );

    // The concurrent write must be preserved — stale bytes must NOT have landed.
    let on_disk = std::fs::read_to_string(Path::new(&proj.path).join("alpha.mspec"))
        .expect("read after rejected write");
    assert!(
        on_disk.contains("version: 99"),
        "concurrent write preserved; stale write must not have landed: {on_disk}"
    );
}

/// CARD FIX-2: a write to an ABSENT spec with a `--base-fingerprint` supplied
/// must fail the CAS gate with the R25 `missing` token, now wrapped in the
/// compliant `-- spec changed since read (...)` form (NOT the old flat
/// `baseline mismatch: expected … found missing` string).
#[test]
fn spec_write_absent_file_with_fingerprint_reports_found_missing() {
    let proj = TempProject::new();
    spec_corpus(&proj);

    let stale_fp = "deadbeefdeadbeef";
    // `ghost` has no file on disk; supplying a base-fingerprint forces the CAS
    // gate, which maps an absent file to `found = "missing"`.
    let mut ghost_content =
        b"lang: mast/2\nspec: ghost\ntitle: Ghost spec\nstatus: draft\nversion: 1\n\nDefine\n  widget: the reusable component\n"
            .as_slice();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_write(
        &proj.path,
        "ghost",
        &mut ghost_content,
        false,
        false,
        Some(stale_fp),
        &mut out,
        &mut err,
        EXEC,
    );

    assert_eq!(code, 1, "write of absent file with fingerprint must exit 1");

    let expected_line =
        format!("spec write: baseline mismatch -- spec changed since read (expected {stale_fp}, found missing)");
    let stderr = String::from_utf8_lossy(&err);
    assert_eq!(
        stderr.trim_end(),
        expected_line,
        "write-of-absent must emit the EXACT R25 mismatch_message with the `missing` token"
    );

    // No file must have been created on the failed CAS write.
    assert!(
        !Path::new(&proj.path).join("ghost.mspec").exists(),
        "no file must be written when the CAS gate rejects an absent-file write"
    );
}

/// Test 3: write with the current (non-stale) fingerprint succeeds.
#[test]
fn spec_write_current_fingerprint_succeeds() {
    let proj = TempProject::new();
    spec_corpus(&proj);

    // Obtain the current on-disk fingerprint (as a real CAS round-trip would).
    let on_disk_bytes =
        std::fs::read(Path::new(&proj.path).join("alpha.mspec")).expect("read alpha.mspec");
    let current_fp = mast_internal_utils::content_fingerprint(&on_disk_bytes);

    // Write back the same content with the matching fingerprint — must succeed.
    let mut content =
        b"lang: mast/2\nspec: alpha\ntitle: Alpha spec\nstatus: draft\nversion: 1\n\nDefine\n  widget: the reusable component\n"
            .as_slice();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_write(
        &proj.path,
        "alpha",
        &mut content,
        false,
        false,
        Some(current_fp.as_str()),
        &mut out,
        &mut err,
        EXEC,
    );
    assert_eq!(
        code,
        0,
        "write with current fingerprint must succeed; stderr: {}",
        String::from_utf8_lossy(&err)
    );
    assert!(
        String::from_utf8_lossy(&out).contains("alpha.mspec"),
        "stdout contains written path"
    );
}

/// Test 4: write without --base-fingerprint behaves exactly as before (last-writer-wins).
#[test]
fn spec_write_without_base_fingerprint_is_last_writer_wins() {
    let proj = TempProject::new();
    spec_corpus(&proj);

    // Before: read the original bytes.
    let before = std::fs::read(Path::new(&proj.path).join("alpha.mspec")).expect("read before");

    // Write without base_fingerprint — must succeed regardless.
    let mut content =
        b"lang: mast/2\nspec: alpha\ntitle: Alpha spec\nstatus: draft\nversion: 1\n\nDefine\n  widget: the reusable component\n"
            .as_slice();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_spec_write(
        &proj.path,
        "alpha",
        &mut content,
        false,
        false,
        None, // no base_fingerprint — last-writer-wins
        &mut out,
        &mut err,
        EXEC,
    );
    assert_eq!(
        code,
        0,
        "write without base_fingerprint must succeed; stderr: {}",
        String::from_utf8_lossy(&err)
    );

    // The file must have been written (it may be canonically reformatted — that
    // is fine; we just verify the write happened and the spec is still valid).
    let after = std::fs::read(Path::new(&proj.path).join("alpha.mspec")).expect("read after");
    // At minimum the file exists and is non-empty.
    assert!(!after.is_empty(), "file must be written");
    let _ = before; // suppress unused warning — we only checked it's still there
}

//! ADR-009 Lane U / US-scope + US-D byte-parity tests.
//!
//! These two items close the last two deferred read subcommands by rerouting
//! them through the unified in-process GraphQL transport
//! (`ReadTransport::InProcess` driven by the real `mast_schema` executor
//! injected at the binary entrypoint):
//!
//!   - `list scope` (US-scope) — the new `Query.scope(root:, files:)` resolver,
//!     backed by the `mast_inspect::catalog::Scope` catalog entry, reproduces
//!     the inspector-scope rows (`{specId}\t{reason}\t{path}`) and `--count`.
//!   - `describe graduate` (US-D) — the documented thin pass-through
//!     `Query.graduate(specId:, anchors:)` resolver, which pulls the live
//!     `Spec<Linked>` AST from the injected `GraduateContext` and delegates to
//!     `mast_inspect::graduate_by_id`, reproduces the canonical re-formatted
//!     spec text plus every error path (MissingAnchors, unknown spec,
//!     not-an-.mspec).
//!
//! Each test asserts the NEW in-process GraphQL transport produces output
//! **byte-identical** to the OLD direct-Corpus oracle. The graduate oracle was
//! re-anchored to call `mast_lint::link` + `mast_inspect::graduate_by_id`
//! directly (Card 2.5b: `mast_cli::run_inspect_graduate` was deleted as dead
//! production code; using `mast_lint` in test code is fine — the narrow-waist
//! fence is `cli/src/` only).

use std::io::Write;
use std::process::Command;

use mast_lang_testutil::{write_file, TempProject};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_mast"))
}

/// Run the real `mast` binary (unified in-process GraphQL path) for the given
/// top-level args against `root`, asserting exit 0 and returning stdout.
fn unified_ok(root: &str, args: &[&str]) -> String {
    let out = bin()
        .args(["--root", root])
        .args(args)
        .output()
        .expect("run mast");
    assert!(
        out.status.success(),
        "mast {:?} must exit 0; stderr: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("mast stdout is utf8")
}

fn oracle<F: FnOnce(&mut Vec<u8>, &mut Vec<u8>) -> i32>(f: F) -> String {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = f(&mut out, &mut err);
    assert_eq!(
        code,
        0,
        "oracle must exit 0; stderr: {}",
        String::from_utf8_lossy(&err)
    );
    String::from_utf8(out).expect("oracle output is utf8")
}

// ── US-scope: list scope ──────────────────────────────────────────────────────

/// A small two-spec project where spec A targets a code file and spec B's
/// `.mspec` is itself in the diff — exercising both target-touched and
/// spec-touched scope reasons.
fn scope_project() -> TempProject {
    let p = TempProject::new();
    write_file(
        &p.path,
        "specs/alpha.mspec",
        "spec: alpha\n\
         title: Alpha spec\n\
         status: active\n\
         version: 1\n\
         \n\
         Targets\n  $impl @file=src/alpha.rs\n\
         \n\
         Rule R1 [active $impl]\n  Given a request\n  Then it MUST succeed\n",
    );
    write_file(
        &p.path,
        "specs/beta.mspec",
        "spec: beta\n\
         title: Beta spec\n\
         status: active\n\
         version: 1\n\
         \n\
         Targets\n  $impl @file=src/beta.rs\n\
         \n\
         Rule R1 [active $impl]\n  Given a request\n  Then it MUST hold\n",
    );
    p
}

#[test]
fn list_scope_target_touched_parity() {
    let p = scope_project();
    let root = p.path.as_str();
    // A changed code file targeted by alpha → target-touched scope.
    let oracle_out = oracle(|o, e| {
        mast_cli::run_inspect_scope(root, &["src/alpha.rs".to_string()], false, o, e)
    });
    let actual = unified_ok(root, &["list", "scope", "--file", "src/alpha.rs"]);
    assert_eq!(
        actual, oracle_out,
        "list scope (target-touched) must be byte-identical to the oracle"
    );
    assert!(
        actual.contains("alpha\ttarget-touched\t"),
        "expected a target-touched row for alpha, got:\n{actual}"
    );
}

#[test]
fn list_scope_spec_touched_parity() {
    let p = scope_project();
    let root = p.path.as_str();
    // The .mspec file itself is in the diff → spec-touched scope.
    let oracle_out = oracle(|o, e| {
        mast_cli::run_inspect_scope(root, &["specs/beta.mspec".to_string()], false, o, e)
    });
    let actual = unified_ok(root, &["list", "scope", "--file", "specs/beta.mspec"]);
    assert_eq!(
        actual, oracle_out,
        "list scope (spec-touched) must match oracle"
    );
    assert!(
        actual.contains("beta\tspec-touched\tspecs/beta.mspec"),
        "expected a spec-touched row for beta, got:\n{actual}"
    );
}

#[test]
fn list_scope_count_parity() {
    let p = scope_project();
    let root = p.path.as_str();
    let files = ["src/alpha.rs".to_string(), "src/beta.rs".to_string()];
    let oracle_out = oracle(|o, e| mast_cli::run_inspect_scope(root, &files, true, o, e));
    let actual = unified_ok(
        root,
        &[
            "list",
            "scope",
            "--file",
            "src/alpha.rs",
            "--file",
            "src/beta.rs",
            "--count",
        ],
    );
    assert_eq!(actual, oracle_out, "list scope --count must match oracle");
    assert_eq!(actual.trim(), "2", "two specs in scope");
}

#[test]
fn list_scope_empty_parity() {
    let p = scope_project();
    let root = p.path.as_str();
    // No changed files (and no stdin in the subprocess): empty scope, exit 0.
    let oracle_out = oracle(|o, e| mast_cli::run_inspect_scope(root, &[], false, o, e));
    let out = bin()
        .args(["--root", root, "list", "scope"])
        .output()
        .expect("run mast list scope");
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        out.stdout,
        oracle_out.as_bytes(),
        "empty scope must match oracle"
    );
    assert!(out.stdout.is_empty(), "empty scope emits no rows");
}

// ── US-D: describe graduate ───────────────────────────────────────────────────

/// A project with one `[pending]` spec carrying two `[pending]` rules anchored to
/// declared Targets, plus a `.march` domain file (for the not-an-.mspec path).
///
/// The anchor-target source files are written too so the linker raises no
/// `@file=` path-missing Error — keeping the oracle's stderr clean so the
/// graduate error-path parity is over the graduate wording alone, not the
/// orthogonal load-diagnostic surface.
fn graduate_project() -> TempProject {
    let p = TempProject::new();
    write_file(
        &p.path,
        "specs/widget.mspec",
        "spec: widget\n\
         title: Widget spec\n\
         status: pending\n\
         version: 1\n\
         \n\
         Targets\n  $build @file=src/widget.rs\n  $check @file=src/check.rs\n\
         \n\
         Rule R1 [pending]\n  Given a widget\n  Then it MUST build\n\
         \n\
         Rule R2 [pending]\n  Given a built widget\n  Then it MUST check\n",
    );
    write_file(&p.path, "src/widget.rs", "pub fn build() {}\n");
    write_file(&p.path, "src/check.rs", "pub fn check() {}\n");
    write_file(
        &p.path,
        "specs/shop.march",
        "spec: shop\n\
         title: Shop domain\n\
         status: active\n\
         version: 1\n\
         roots: shopsrc/\n\
         \n\
         library Counter\n  port: tally\n  expose: tally\n",
    );
    p
}

/// Parse anchor flags of the form `"R<n>=sym[,sym...]"` into the
/// `(rule_id, symbols)` primitive pairs that [`mast_inspect::graduate_by_id`]
/// expects. Mirrors the parsing in the deleted `run_inspect_graduate`.
fn parse_oracle_anchors(flags: &[String]) -> Result<Vec<(u32, Vec<String>)>, String> {
    let mut out: Vec<(u32, Vec<String>)> = Vec::new();
    for f in flags {
        let eq = f
            .find('=')
            .ok_or_else(|| format!("inspect graduate: malformed --anchor {:?}", f))?;
        if eq <= 1 || !f.starts_with('R') {
            return Err(format!("inspect graduate: malformed --anchor {:?}", f));
        }
        let id_u32: u32 = f[1..eq]
            .parse()
            .map_err(|_| format!("inspect graduate: malformed --anchor {:?}", f))?;
        if id_u32 == 0 {
            return Err(format!(
                "inspect graduate: rule ID must be positive in {:?}",
                f
            ));
        }
        let rhs = &f[eq + 1..];
        if rhs.is_empty() {
            return Err(format!("inspect graduate: empty anchor in {:?}", f));
        }
        let syms: Vec<String> = rhs.split(',').map(str::to_owned).collect();
        out.push((id_u32, syms));
    }
    Ok(out)
}

/// Oracle for `describe graduate`: calls `mast_lint::link` + `mast_inspect::graduate_by_id`
/// directly (using `mast_lint` in test code is fine — the narrow-waist fence
/// is `cli/src/` only, not test code). This replaces the deleted
/// `mast_cli::run_inspect_graduate` so parity byte-assertions are unchanged.
fn graduate_oracle(root: &str, spec_id: &str, anchors: &[String]) -> (i32, Vec<u8>, Vec<u8>) {
    let mut out: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();

    let graph = mast_lint::link(root);
    // Emit load errors to stderr (mirrors old run_inspect_graduate behaviour).
    for e in &graph.errors {
        if e.severity == mast_lint::Severity::Error {
            if !e.spec_id.is_empty() {
                writeln!(err, "load: {}: {}", e.spec_id, e.message).ok();
            } else {
                writeln!(err, "load: {}", e.message).ok();
            }
        }
    }

    let anchor_pairs = match parse_oracle_anchors(anchors) {
        Ok(a) => a,
        Err(e) => {
            writeln!(err, "{}", e).ok();
            return (1, out, err);
        }
    };

    let inputs = mast_inspect::GraduateInputs::new(
        graph.specs,
        graph.archs.into_keys(),
        graph.vocabs.into_keys(),
    );

    match mast_inspect::graduate_by_id(&inputs, spec_id, &anchor_pairs) {
        Err(e) => {
            writeln!(err, "{}", e).ok();
            (1, out, err)
        }
        Ok(res) => {
            write!(out, "{}", res.canonical_text).ok();
            (0, out, err)
        }
    }
}

fn graduate_unified(root: &str, spec_id: &str, anchor_flags: &[&str]) -> std::process::Output {
    let mut args: Vec<&str> = vec!["--root", root, "describe", "graduate", spec_id];
    for a in anchor_flags {
        args.push("--anchor");
        args.push(a);
    }
    bin()
        .args(&args)
        .output()
        .expect("run mast describe graduate")
}

#[test]
fn describe_graduate_success_parity() {
    let p = graduate_project();
    let root = p.path.as_str();
    let anchors = ["R1=build".to_string(), "R2=check".to_string()];
    let (ocode, oout, oerr) = graduate_oracle(root, "widget", &anchors);
    assert_eq!(
        ocode,
        0,
        "oracle graduate must exit 0; stderr: {}",
        String::from_utf8_lossy(&oerr)
    );
    let got = graduate_unified(root, "widget", &["R1=build", "R2=check"]);
    assert_eq!(got.status.code(), Some(0), "unified graduate must exit 0");
    assert_eq!(
        got.stdout,
        oout,
        "graduate canonical text must be byte-identical to the oracle\n\
         --- oracle ---\n{}\n--- unified ---\n{}",
        String::from_utf8_lossy(&oout),
        String::from_utf8_lossy(&got.stdout)
    );
    // Sanity: the canonical text actually graduated the chips + spec status.
    let text = String::from_utf8_lossy(&got.stdout);
    assert!(
        text.contains("status: active"),
        "spec status flips to active:\n{text}"
    );
    assert!(
        text.contains("[active $build]"),
        "R1 chip flips to active:\n{text}"
    );
}

#[test]
fn describe_graduate_missing_anchors_error_parity() {
    let p = graduate_project();
    let root = p.path.as_str();
    // No anchors at all → MissingAnchors error, exit 1.
    let (ocode, oout, oerr) = graduate_oracle(root, "widget", &[]);
    assert_eq!(ocode, 1, "oracle must exit 1 on missing anchors");
    let got = graduate_unified(root, "widget", &[]);
    assert_eq!(
        got.status.code(),
        Some(1),
        "unified must exit 1 on missing anchors"
    );
    assert_eq!(got.stdout, oout, "missing-anchors stdout must match oracle");
    assert_eq!(got.stderr, oerr, "missing-anchors stderr must match oracle");
    assert!(
        String::from_utf8_lossy(&got.stderr).contains("graduate: no anchors provided"),
        "stderr carries the MissingAnchors wording"
    );
}

#[test]
fn describe_graduate_unknown_spec_error_parity() {
    let p = graduate_project();
    let root = p.path.as_str();
    let (ocode, oout, oerr) = graduate_oracle(root, "no-such-spec", &[]);
    assert_eq!(ocode, 1, "oracle must exit 1 on unknown spec");
    let got = graduate_unified(root, "no-such-spec", &[]);
    assert_eq!(
        got.status.code(),
        Some(1),
        "unified must exit 1 on unknown spec"
    );
    assert_eq!(got.stdout, oout, "unknown-spec stdout must match oracle");
    assert_eq!(got.stderr, oerr, "unknown-spec stderr must match oracle");
    assert!(
        String::from_utf8_lossy(&got.stderr).contains("unknown spec"),
        "stderr carries the unknown-spec wording"
    );
}

#[test]
fn describe_graduate_not_mspec_error_parity() {
    let p = graduate_project();
    let root = p.path.as_str();
    // `shop` is a `.march` domain, not an `.mspec` → the not-an-.mspec error.
    let (ocode, oout, oerr) = graduate_oracle(root, "shop", &[]);
    assert_eq!(ocode, 1, "oracle must exit 1 on a .march id");
    let got = graduate_unified(root, "shop", &[]);
    assert_eq!(
        got.status.code(),
        Some(1),
        "unified must exit 1 on a .march id"
    );
    assert_eq!(got.stdout, oout, "not-mspec stdout must match oracle");
    assert_eq!(got.stderr, oerr, "not-mspec stderr must match oracle");
    assert!(
        String::from_utf8_lossy(&got.stderr).contains("is not an .mspec file"),
        "stderr carries the not-an-.mspec wording"
    );
}

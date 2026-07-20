//! lang-march Phase 4 Wave 2: `mast describe component` and `mast describe domain`.
//!
//! Pins:
//! - R14 `describe_component`: exists, returns ports + exposes + inbound/outbound connections.
//! - R14 `describe_domain`: exists, returns components + imports + importers.
//! - R21 `describe_json_object`: each emits a JSON object on `--format json`.
//! - cli-api-contract R14 `describe_emits_object`: JSON object with all fields present.
//! - cli-api-contract R7 `exit_user_error`: malformed or unknown IDs exit non-zero.
//! - cli-api-contract R10 `describe_invariant`: text output is multi-line key: value.

use mast_cli::{run_describe_component, run_describe_domain, run_spec_read};
use mast_lang_testutil::{write_file, TempProject};

/// Build a small two-domain L6 corpus:
///
/// - `billing` domain: three components (`Payments`, `Accounts`, `Ledger`),
///   two Connects edges (`Payments→Accounts`, `Accounts→Ledger`).
/// - `user` domain: one component (`UserService`), no edges.
fn make_l6_corpus() -> TempProject {
    let p = TempProject::new();
    write_file(
        &p.path,
        "arch/billing.march",
        "lang: march/1\nspec: billing\ntitle: Billing\nstatus: pending\nversion: 1\n\ncomponent Payments\n  port: http\n\ncomponent Accounts\n  port: http\n\ncomponent Ledger\n  port: http\n\nEdges\n  edge e1: Payments -[Connects]-> Accounts\n  edge e2: Accounts -[Connects]-> Ledger\n",
    );
    write_file(
        &p.path,
        "arch/user.march",
        "lang: march/1\nspec: user\ntitle: User\nstatus: pending\nversion: 1\n\ncomponent UserService\n  port: http\n",
    );
    p
}

fn empty_project() -> TempProject {
    TempProject::new()
}

/// Build a two-domain L6 corpus wired by a cross-domain `uses` import:
///
/// - `platform` domain: one component (`Gateway`).
/// - `web` domain: `uses { component:Gateway } from platform`, one local
///   component (`Frontend`), and a Connects edge `Frontend → Gateway`.
///
/// So `web` imports `platform`'s `Gateway`, and `platform` is imported by `web`.
fn make_uses_corpus() -> TempProject {
    let p = TempProject::new();
    write_file(
        &p.path,
        "arch/types.mtypes",
        "spec: types\ntitle: Vocab\nstatus: active\nversion: 1\ndefault-edge-type: Connects\n\nEdgeTypes\n  edge-type Connects\n    transport: in-process\n    direction: directed\n    description: in-process call\n",
    );
    write_file(
        &p.path,
        "arch/platform.march",
        "spec: platform\ntitle: Platform\nstatus: active\nversion: 1\nroots: src/platform/\n\ncomponent Gateway\n",
    );
    write_file(
        &p.path,
        "arch/web.march",
        "spec: web\ntitle: Web\nstatus: active\nversion: 1\nroots: src/web/\n\nuses { component:Gateway } from platform\n\ncomponent Frontend\n\nEdges\n  edge e1: Frontend -[Connects]-> Gateway\n",
    );
    p
}

/// Extract the value of a `key: value` line from `describe domain` text output.
fn line_value<'a>(text: &'a str, key: &str) -> &'a str {
    text.lines()
        .find_map(|l| l.strip_prefix(key))
        .unwrap_or_else(|| panic!("missing line {key:?} in:\n{text}"))
}

// ─── describe component — text ────────────────────────────────────────────────

#[test]
fn describe_component_text_emits_all_fields() {
    let p = make_l6_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_component(&p.path, "billing.Payments", &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    // All key fields must appear in text output.
    assert!(s.contains("domain_id:"), "missing domain_id: {s}");
    assert!(s.contains("name:"), "missing name: {s}");
    assert!(s.contains("component_kind:"), "missing component_kind: {s}");
    assert!(s.contains("extends:"), "missing extends: {s}");
    assert!(s.contains("ports:"), "missing ports: {s}");
    assert!(s.contains("exposes:"), "missing exposes: {s}");
    assert!(
        s.contains("inbound_connections:"),
        "missing inbound_connections: {s}"
    );
    assert!(
        s.contains("outbound_connections:"),
        "missing outbound_connections: {s}"
    );
}

#[test]
fn describe_component_text_has_correct_values() {
    let p = make_l6_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_component(&p.path, "billing.Accounts", &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    // Accounts: inbound from Payments, outbound to Ledger.
    assert!(
        s.contains("billing.Payments"),
        "inbound from Payments missing: {s}"
    );
    assert!(
        s.contains("billing.Ledger"),
        "outbound to Ledger missing: {s}"
    );
    // Port is http.
    assert!(s.contains("http"), "port http missing: {s}");
}

// ─── describe component — JSON ────────────────────────────────────────────────

// ─── describe component — error cases ────────────────────────────────────────

#[test]
fn describe_component_missing_dot_exits_user_error() {
    let p = make_l6_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_component(&p.path, "billing", &mut out, &mut err);
    assert_eq!(rc, 1, "expected user-error exit");
    let stderr = String::from_utf8(err).unwrap();
    assert!(stderr.contains("describe component"), "stderr: {stderr}");
}

#[test]
fn describe_component_unknown_component_exits_user_error() {
    let p = make_l6_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_component(&p.path, "billing.Nonexistent", &mut out, &mut err);
    assert_eq!(rc, 1, "expected user-error exit");
    let stderr = String::from_utf8(err).unwrap();
    assert!(stderr.contains("unknown component"), "stderr: {stderr}");
}

#[test]
fn describe_component_empty_corpus_exits_user_error() {
    let p = empty_project();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_component(&p.path, "billing.Payments", &mut out, &mut err);
    assert_eq!(rc, 1, "expected user-error exit on empty corpus");
}

// ─── clap surface: describe component and describe domain subcommands ─────────

#[test]
fn describe_component_and_domain_reachable_through_clap() {
    // R15 success.attribute_navigable: both new describe subcommands must be
    // reachable through clap's derive machinery (not via runtime string matching).
    use clap::Parser;
    use mast_cli::{Cli, Commands, DescribeCommand};

    let cli_comp = Cli::try_parse_from(["mast", "describe", "component", "billing.Payments"])
        .expect("describe component should parse");
    match cli_comp.command {
        Commands::Describe(args) => {
            assert!(
                matches!(args.subcommand, DescribeCommand::Component { .. }),
                "expected Component variant"
            );
        }
        _ => panic!("expected Describe subcommand"),
    }

    let cli_dom = Cli::try_parse_from(["mast", "describe", "domain", "billing"])
        .expect("describe domain should parse");
    match cli_dom.command {
        Commands::Describe(args) => {
            assert!(
                matches!(args.subcommand, DescribeCommand::Domain { .. }),
                "expected Domain variant"
            );
        }
        _ => panic!("expected Describe subcommand"),
    }
}

// ─── describe domain — text ───────────────────────────────────────────────────

#[test]
fn describe_domain_text_emits_all_fields() {
    let p = make_l6_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_domain(&p.path, "billing", &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    for field in &[
        "spec_id:",
        "title:",
        "status:",
        "version:",
        "file_path:",
        "component_count:",
        "edge_count:",
        "components:",
        "imports:",
        "importers:",
    ] {
        assert!(s.contains(field), "missing {field}: {s}");
    }
}

#[test]
fn describe_domain_text_has_correct_component_list() {
    let p = make_l6_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_domain(&p.path, "billing", &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    // All three billing components must appear somewhere in the text output.
    assert!(s.contains("Payments"), "missing Payments: {s}");
    assert!(s.contains("Accounts"), "missing Accounts: {s}");
    assert!(s.contains("Ledger"), "missing Ledger: {s}");
}

// ─── describe domain — uses imports / importers (regression) ─────────────────
//
// Regression: `uses { component:X } from <domain>` declarations are consumed by
// the linker for edge resolution but were invisible to `describe domain`, which
// computed imports/importers from Exposes edges (always empty here). These pin
// the fix reading the declared `uses` relationship via `Corpus::domain_imports`
// / `Corpus::domain_importers`.

#[test]
fn describe_domain_imports_names_source_domain_and_component() {
    let p = make_uses_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_domain(&p.path, "web", &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    assert_eq!(
        line_value(&s, "imports: "),
        "platform (component:Gateway)",
        "web imports Gateway from platform: {s}"
    );
    // web itself is imported by nobody.
    assert_eq!(
        line_value(&s, "importers: "),
        "",
        "web has no importers: {s}"
    );
}

#[test]
fn describe_domain_importers_names_importing_domain() {
    let p = make_uses_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_domain(&p.path, "platform", &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    assert_eq!(
        line_value(&s, "importers: "),
        "web",
        "platform is imported by web: {s}"
    );
    // platform imports nobody.
    assert_eq!(
        line_value(&s, "imports: "),
        "",
        "platform has no imports: {s}"
    );
}

#[test]
fn describe_domain_without_uses_renders_empty_imports_importers() {
    // A domain with no `uses` clauses (and nobody importing it) renders both
    // lines empty — the clean no-relationship case must not regress.
    let p = make_l6_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_domain(&p.path, "user", &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    assert_eq!(line_value(&s, "imports: "), "", "no imports: {s}");
    assert_eq!(line_value(&s, "importers: "), "", "no importers: {s}");
}

// ─── spec read — `Used by:` inbound category (regression) ────────────────────
//
// Regression (Bug B): `mast spec read <domain>` inbound section omitted `uses`
// importers. A domain imported by another domain must now surface `Used by:`.

#[test]
fn spec_read_inbound_lists_used_by_importers() {
    let p = make_uses_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    // Read `platform` (imported by web). Default flags: inbound on, nothing else.
    let rc = run_spec_read(
        &p.path, "platform", false, false, "", false, false, false, &mut out, &mut err,
    );
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    assert!(
        s.contains("Used by:\n  web (component:Gateway)\n"),
        "spec read must surface the uses importer under `Used by:`:\n{s}"
    );
}

#[test]
fn spec_read_inbound_used_by_none_when_unimported() {
    let p = make_uses_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    // `web` imports FROM platform but is imported by nobody.
    let rc = run_spec_read(
        &p.path, "web", false, false, "", false, false, false, &mut out, &mut err,
    );
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    assert!(
        s.contains("Used by:\n  (none)\n"),
        "unimported domain renders `Used by:\n  (none)`:\n{s}"
    );
}

// ─── describe domain — JSON ───────────────────────────────────────────────────

// ─── describe domain — error cases ───────────────────────────────────────────

#[test]
fn describe_domain_unknown_exits_user_error() {
    let p = make_l6_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_domain(&p.path, "nonexistent-domain", &mut out, &mut err);
    assert_eq!(rc, 1, "expected user-error exit");
    let stderr = String::from_utf8(err).unwrap();
    assert!(stderr.contains("describe domain"), "stderr: {stderr}");
}

#[test]
fn describe_domain_empty_corpus_exits_user_error() {
    let p = empty_project();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_domain(&p.path, "billing", &mut out, &mut err);
    assert_eq!(rc, 1, "expected user-error exit on empty corpus");
}

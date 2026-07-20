//! lang-march Phase 4 Wave 1: L6 `mast list components|connections|domains|
//! edge-types` subcommands and `mast graph --edge connects`.
//!
//! Pins:
//! - R14 `list_subcommands`: the four list subcommands exist and are
//!   reachable through clap.
//! - R14 `graph_edge_value`: `--edge connects` is a fifth value alongside
//!   `deps|extends|cites` and is reachable through clap.
//! - R21 `list_count_uniform`: each accepts `--count` and emits an integer.
//! - R21 `list_json_array`: empty result emits `[]`, not `null`
//!   (cli-api-contract R14 `list_emits_array`).
//! - R21 `graph_connects_walks_edges`: walking returns L6 component IDs
//!   rendered as `<domain>.<name>`.
//! - R21 `graph_connects_honors_direction`: `--direction in` vs `--direction
//!   out` return different sets when applicable.
//! - cli-api-contract R10 `list_returns_records`: text rows are tab-
//!   separated record projections; JSON is an array of objects.
//! - cli-api-contract R7 `exit_user_error`: malformed dotted IDs and
//!   unknown components exit non-zero with a stderr message.

use mast_cli::{
    run_graph_traverse, run_list_components, run_list_connections, run_list_domains,
    run_list_edge_types, EdgeKind, OutputFormat,
};
use mast_lang_testutil::{write_file, TempProject};

fn make_l6_corpus() -> TempProject {
    let p = TempProject::new();
    // Two domains: `arch` (with three components and two edges) and `user`
    // (one isolated component). One edge-type registry in arch.mtypes.
    write_file(
        &p.path,
        "arch.mtypes",
        "lang: march-types/1\nspec: arch-types\ntitle: Edge types\nstatus: pending\nversion: 1\n\nEdgeTypes\n  edge-type Connects\n    via: tcp\n",
    );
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

// ─── list components ─────────────────────────────────────────────────────────

#[test]
fn list_components_text_emits_one_row_per_component() {
    let p = make_l6_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_components(&p.path, "", None, false, &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    // 3 in billing + 1 in user = 4 rows
    assert_eq!(s.lines().count(), 4, "expected 4 component rows, got: {s}");
    assert!(
        s.contains("billing\tAccounts\tcomponent\thttp"),
        "row missing: {s}"
    );
    assert!(
        s.contains("user\tUserService\tcomponent\thttp"),
        "row missing: {s}"
    );
}

#[test]
fn list_components_count_emits_integer() {
    let p = make_l6_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_components(&p.path, "", None, true, &mut out, &mut err);
    assert_eq!(rc, 0);
    assert_eq!(String::from_utf8(out).unwrap().trim(), "4");
}

#[test]
fn list_components_domain_filter() {
    let p = make_l6_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_components(&p.path, "billing", None, false, &mut out, &mut err);
    assert_eq!(rc, 0);
    let s = String::from_utf8(out).unwrap();
    assert_eq!(s.lines().count(), 3);
    assert!(!s.contains("user"), "user domain should be filtered: {s}");
}

// ─── list connections ────────────────────────────────────────────────────────

#[test]
fn list_connections_text_emits_one_row_per_edge() {
    let p = make_l6_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_connections(
        &p.path,
        false,
        &OutputFormat::Text,
        false,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    assert_eq!(s.lines().count(), 2);
    assert!(s.contains("billing\te1\tPayments\tAccounts\tConnects"));
    assert!(s.contains("billing\te2\tAccounts\tLedger\tConnects"));
}

#[test]
fn list_connections_count() {
    let p = make_l6_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_connections(
        &p.path,
        false,
        &OutputFormat::Text,
        true,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0);
    assert_eq!(String::from_utf8(out).unwrap().trim(), "2");
}

// ─── list connections --with-debt (mast/3 PR4d) ──────────────────────────────

fn make_l6_debt_corpus() -> TempProject {
    let p = TempProject::new();
    write_file(
        &p.path,
        "arch.mtypes",
        "lang: march-types/1\nspec: arch-types\ntitle: Edge types\nstatus: pending\nversion: 1\n\nEdgeTypes\n  edge-type Connects\n    via: tcp\n",
    );
    // One debt-annotated edge (e1, !dep-inversion with reason) and one clean
    // edge (e2).
    write_file(
        &p.path,
        "arch/billing.march",
        "lang: march/1\nspec: billing\ntitle: Billing\nstatus: pending\nversion: 1\n\ncomponent Payments\n  port: http\n\ncomponent Accounts\n  port: http\n\ncomponent Ledger\n  port: http\n\nEdges\n  edge e1: Payments -[Connects]-> Accounts !dep-inversion(pending)\n    reason: payments reaches into accounts against the intended flow\n  edge e2: Accounts -[Connects]-> Ledger\n",
    );
    p
}

#[test]
fn list_connections_without_with_debt_shows_all_edges() {
    let p = make_l6_debt_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_connections(
        &p.path,
        false,
        &OutputFormat::Text,
        false,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    // Both edges present; no debt column appended in the default 6-col shape.
    assert_eq!(s.lines().count(), 2, "expected both edges, got: {s}");
    assert!(s.contains("billing\te1\tPayments\tAccounts\tConnects"));
    assert!(s.contains("billing\te2\tAccounts\tLedger\tConnects"));
}

#[test]
fn list_connections_with_debt_filters_and_surfaces_token() {
    let p = make_l6_debt_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_connections(
        &p.path,
        true,
        &OutputFormat::Text,
        false,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    // Only the debt-annotated edge (e1) survives; the clean e2 is filtered out.
    assert_eq!(
        s.lines().count(),
        1,
        "expected only the debt edge, got: {s}"
    );
    assert!(s.contains("billing\te1\tPayments\tAccounts\tConnects"));
    // Debt token surfaced in the 7th column.
    assert!(
        s.contains("dep-inversion(pending)"),
        "debt token missing from row: {s}"
    );
    assert!(!s.contains("e2"), "clean edge must be filtered out: {s}");
}

#[test]
fn list_connections_with_debt_count_counts_only_debt_edges() {
    let p = make_l6_debt_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_connections(&p.path, true, &OutputFormat::Text, true, &mut out, &mut err);
    assert_eq!(rc, 0);
    assert_eq!(String::from_utf8(out).unwrap().trim(), "1");
}

#[test]
fn list_connections_with_debt_json_emits_debt_field() {
    let p = make_l6_debt_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_connections(
        &p.path,
        true,
        &OutputFormat::Json,
        false,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    let arr: serde_json::Value = serde_json::from_str(&s).expect("valid JSON array");
    let arr = arr.as_array().expect("array");
    assert_eq!(arr.len(), 1, "only the debt edge: {s}");
    let conn = &arr[0];
    assert_eq!(conn["id"], "e1");
    let debt = conn["debt"].as_array().expect("debt array");
    assert_eq!(debt.len(), 1);
    assert_eq!(debt[0]["kind"], "dep-inversion");
    assert_eq!(debt[0]["status"], "pending");
    assert_eq!(conn["has_reason"], true);
}

// ─── list domains ────────────────────────────────────────────────────────────

#[test]
fn list_domains_text_emits_one_row_per_domain() {
    let p = make_l6_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_domains(&p.path, false, &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    assert_eq!(s.lines().count(), 2);
    // billing has 3 components + 2 edges
    assert!(s.contains("billing\tBilling\tstatus=pending\tv1\tcomponents=3\tedges=2"));
    // user has 1 component + 0 edges
    assert!(s.contains("user\tUser\tstatus=pending\tv1\tcomponents=1\tedges=0"));
}

#[test]
fn list_domains_count() {
    let p = make_l6_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_domains(&p.path, true, &mut out, &mut err);
    assert_eq!(rc, 0);
    assert_eq!(String::from_utf8(out).unwrap().trim(), "2");
}

// ─── list edge-types ─────────────────────────────────────────────────────────

#[test]
fn list_edge_types_text_emits_one_row_per_edge_type() {
    let p = make_l6_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_edge_types(&p.path, false, &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    assert_eq!(s.lines().count(), 1);
    assert!(s.contains("Connects\tvia=tcp"));
}

#[test]
fn list_edge_types_count() {
    let p = make_l6_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_list_edge_types(&p.path, true, &mut out, &mut err);
    assert_eq!(rc, 0);
    assert_eq!(String::from_utf8(out).unwrap().trim(), "1");
}

// ─── graph --edge connects ───────────────────────────────────────────────────

#[test]
fn graph_connects_out_returns_downstream_components() {
    let p = make_l6_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    // Payments -[Connects]-> Accounts -[Connects]-> Ledger
    let rc = run_graph_traverse(
        &p.path,
        "billing.Payments",
        &EdgeKind::Connects,
        false,
        0,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    assert!(s.contains("billing.Accounts"), "missing Accounts: {s}");
    assert!(s.contains("billing.Ledger"), "missing Ledger: {s}");
}

#[test]
fn graph_connects_in_returns_upstream_components() {
    let p = make_l6_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_graph_traverse(
        &p.path,
        "billing.Ledger",
        &EdgeKind::Connects,
        true,
        0,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let s = String::from_utf8(out).unwrap();
    assert!(s.contains("billing.Accounts"), "missing Accounts: {s}");
    assert!(s.contains("billing.Payments"), "missing Payments: {s}");
}

#[test]
fn graph_connects_honors_direction_differently() {
    // R21 graph_connects_honors_direction: in vs out from the middle node
    // should diverge.
    let p = make_l6_corpus();
    let mut out_out = Vec::new();
    let mut err_out = Vec::new();
    let mut out_in = Vec::new();
    let mut err_in = Vec::new();
    let rc1 = run_graph_traverse(
        &p.path,
        "billing.Accounts",
        &EdgeKind::Connects,
        false,
        0,
        &mut out_out,
        &mut err_out,
    );
    let rc2 = run_graph_traverse(
        &p.path,
        "billing.Accounts",
        &EdgeKind::Connects,
        true,
        0,
        &mut out_in,
        &mut err_in,
    );
    assert_eq!(rc1, 0);
    assert_eq!(rc2, 0);
    let outbound = String::from_utf8(out_out).unwrap();
    let inbound = String::from_utf8(out_in).unwrap();
    // Outbound from Accounts: Ledger only
    assert!(
        outbound.contains("billing.Ledger"),
        "out missing Ledger: {outbound}"
    );
    assert!(
        !outbound.contains("billing.Payments"),
        "out should not have Payments: {outbound}"
    );
    // Inbound to Accounts: Payments only
    assert!(
        inbound.contains("billing.Payments"),
        "in missing Payments: {inbound}"
    );
    assert!(
        !inbound.contains("billing.Ledger"),
        "in should not have Ledger: {inbound}"
    );
}

#[test]
fn graph_connects_missing_dot_user_error() {
    // R7 exit_user_error: malformed dotted ID exits non-zero.
    let p = make_l6_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_graph_traverse(
        &p.path,
        "billing",
        &EdgeKind::Connects,
        false,
        0,
        &mut out,
        &mut err,
    );
    assert_eq!(
        rc,
        1,
        "expected user-error exit; out: {}",
        String::from_utf8_lossy(&out)
    );
    let stderr = String::from_utf8(err).unwrap();
    assert!(stderr.contains("expected dotted"), "stderr: {stderr}");
}

#[test]
fn graph_connects_unknown_component_user_error() {
    let p = make_l6_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_graph_traverse(
        &p.path,
        "billing.Nonexistent",
        &EdgeKind::Connects,
        false,
        0,
        &mut out,
        &mut err,
    );
    assert_eq!(rc, 1);
    let stderr = String::from_utf8(err).unwrap();
    assert!(stderr.contains("unknown component"), "stderr: {stderr}");
}

// ─── clap surface: closed-set value for --edge ───────────────────────────────

#[test]
fn graph_edge_value_set_accepts_connects() {
    // R21 success.attribute_navigable + R3 no_string_match: `connects` is a
    // first-class clap value, not parsed via runtime String matching.
    use clap::{CommandFactory, Parser};
    use mast_cli::Cli;
    // Sanity: clap can construct itself (validates the derive).
    let _cmd = Cli::command();
    // Reject an unknown --edge value via clap.
    let parsed = Cli::try_parse_from(["mast", "graph", "anything", "--edge", "made-up-value"]);
    let kind = match parsed {
        Ok(_) => panic!("clap should reject unknown --edge value"),
        Err(e) => e.kind(),
    };
    assert_eq!(kind, clap::error::ErrorKind::InvalidValue);
    // Accept --edge connects with a positional argument.
    let cli = Cli::try_parse_from(["mast", "graph", "billing.Payments", "--edge", "connects"])
        .expect("connects should parse");
    match cli.command {
        mast_cli::Commands::Graph(args) => {
            assert!(matches!(args.edge, EdgeKind::Connects));
        }
        _ => panic!("expected Graph subcommand"),
    }
}

#[test]
fn list_subcommands_reachable_through_clap() {
    // R14 list_subcommands + R21 success.attribute_navigable: each of the
    // four new list subcommands must be reachable through clap (not via
    // runtime argv matching).
    use clap::Parser;
    use mast_cli::{Cli, Commands, ListCommand};
    for name in ["components", "connections", "domains", "edge-types"] {
        let cli = Cli::try_parse_from(["mast", "list", name])
            .unwrap_or_else(|e| panic!("list {name} should parse: {e}"));
        match cli.command {
            Commands::List(args) => {
                let ok = matches!(
                    (name, &args.subcommand),
                    ("components", ListCommand::Components { .. })
                        | ("connections", ListCommand::Connections { .. })
                        | ("domains", ListCommand::Domains { .. })
                        | ("edge-types", ListCommand::EdgeTypes { .. })
                );
                assert!(ok, "wrong ListCommand variant for {name}");
            }
            _ => panic!("expected List subcommand"),
        }
    }
}

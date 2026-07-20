//! mast/3 PR13 — edge-debt annotation lint tests.
//!
//! Exercises `check_march_edge_debt` directly over `EdgeDecl` slices (unit)
//! and end-to-end through `check()` on staged `.march` files (integration).
//! Two error conditions per the migration plan ([F12]):
//!   - debt token outside the closed five → `edge-debt/unknown-type`.
//!   - `!debt` without a `reason:` → `edge-debt/needs-reason`.

use mast_lang_ast::{DebtStatus, DebtType, EdgeDebt, EdgeDecl, Pos};
use mast_lang_testutil::{write_file, TempProject};
use mast_lint::{check, check_march_edge_debt, FindingCode, Severity};

fn edge(id: &str, debt: Vec<EdgeDebt>, reason: Option<&str>) -> EdgeDecl {
    EdgeDecl {
        id: id.to_string(),
        from: "A".to_string(),
        to: "B".to_string(),
        edge_type: Some("T".to_string()),
        proof: None,
        debt,
        reason: reason.map(str::to_string),
        pos: Pos::default(),
    }
}

// ── unit: happy path ───────────────────────────────────────────────────────

#[test]
fn valid_bypass_no_error() {
    let edges = vec![edge(
        "e1",
        vec![EdgeDebt {
            kind: DebtType::Bypass,
            status: DebtStatus::Ack,
        }],
        None,
    )];
    let results = check_march_edge_debt(&edges);
    assert!(results.is_empty(), "unexpected findings: {results:?}");
}

#[test]
fn debt_with_reason_no_error() {
    let edges = vec![edge(
        "e1",
        vec![EdgeDebt {
            kind: DebtType::Debt,
            status: DebtStatus::Ack,
        }],
        Some("reads config directly during bootstrap"),
    )];
    let results = check_march_edge_debt(&edges);
    assert!(results.is_empty(), "unexpected findings: {results:?}");
}

#[test]
fn specific_type_without_reason_is_fine() {
    // The four specific types may omit a reason.
    let edges = vec![edge(
        "e1",
        vec![EdgeDebt {
            kind: DebtType::DepInversion,
            status: DebtStatus::Pending,
        }],
        None,
    )];
    let results = check_march_edge_debt(&edges);
    assert!(results.is_empty(), "unexpected findings: {results:?}");
}

// ── unit: unhappy path ─────────────────────────────────────────────────────

#[test]
fn debt_without_reason_emits_needs_reason() {
    let edges = vec![edge(
        "e1",
        vec![EdgeDebt {
            kind: DebtType::Debt,
            status: DebtStatus::Ack,
        }],
        None,
    )];
    let results = check_march_edge_debt(&edges);
    assert_eq!(results.len(), 1, "results: {results:?}");
    assert_eq!(results[0].code, FindingCode::EdgeDebtNeedsReason);
    assert_eq!(results[0].severity, Severity::Error);
}

#[test]
fn unknown_debt_type_emits_unknown_type() {
    let edges = vec![edge(
        "e1",
        vec![EdgeDebt {
            kind: DebtType::Unknown("frobnicate".to_string()),
            status: DebtStatus::Ack,
        }],
        None,
    )];
    let results = check_march_edge_debt(&edges);
    assert_eq!(results.len(), 1, "results: {results:?}");
    assert_eq!(results[0].code, FindingCode::EdgeDebtUnknownType);
    assert_eq!(results[0].severity, Severity::Error);
}

#[test]
fn unknown_debt_status_emits_unknown_type() {
    let edges = vec![edge(
        "e1",
        vec![EdgeDebt {
            kind: DebtType::Bypass,
            status: DebtStatus::Unknown("blocked".to_string()),
        }],
        None,
    )];
    let results = check_march_edge_debt(&edges);
    assert_eq!(results.len(), 1, "results: {results:?}");
    assert_eq!(results[0].code, FindingCode::EdgeDebtUnknownType);
}

// ── integration: via check() on staged .march files ────────────────────────

#[test]
fn integration_valid_debt_no_finding() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "dom.march",
        "lang: march/1\nspec: dom\ntitle: D\nstatus: pending\nversion: 1\nroots: src/\n\ncomponent A\n\ncomponent B\n\nEdges\n  edge e5: A -[Imports]-> B !dep-inversion(pending)\n    reason: A imports B against the intended flow\n",
    );
    let results = check(&proj.path, None);
    let debt_findings: Vec<_> = results
        .iter()
        .filter(|r| {
            r.code == FindingCode::EdgeDebtUnknownType || r.code == FindingCode::EdgeDebtNeedsReason
        })
        .collect();
    assert!(
        debt_findings.is_empty(),
        "valid debt should not emit findings; got: {debt_findings:?}"
    );
}

#[test]
fn integration_debt_without_reason_and_bogus_type_fire() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "dom.march",
        "lang: march/1\nspec: dom\ntitle: D\nstatus: pending\nversion: 1\nroots: src/\n\ncomponent A\n\ncomponent B\n\nEdges\n  edge e1: A -[T]-> B !debt\n  edge e2: A -[T]-> B !bogus\n",
    );
    let results = check(&proj.path, None);

    let needs_reason = results
        .iter()
        .filter(|r| r.code == FindingCode::EdgeDebtNeedsReason)
        .count();
    let unknown_type = results
        .iter()
        .filter(|r| r.code == FindingCode::EdgeDebtUnknownType)
        .count();
    assert_eq!(
        needs_reason, 1,
        "expected one edge-debt/needs-reason; full: {results:?}"
    );
    assert_eq!(
        unknown_type, 1,
        "expected one edge-debt/unknown-type; full: {results:?}"
    );
}

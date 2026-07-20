//! Grammar-coverage regression guard for the example corpora.
//!
//! `examples/ledger` is the canonical "mined from the code as it actually is"
//! corpus the mast skills point at. This test asserts it keeps exercising the
//! load-bearing *live* mast/3 grammar productions, so a future edit that drops
//! a construct — or a new production that never gets exemplified — fails loudly
//! instead of silently eroding the example's value as a teaching fixture.
//!
//! `examples/grammar-tour` is the explicitly synthetic companion corpus. It
//! hosts the remaining live productions that do not belong in `ledger` because
//! they would invent architecture or lifecycle history the real code does not
//! have: component `extends`, and a fully retired spec.
//!
//! Deliberately NOT asserted:
//!   * the legacy mast/2 `Invariants` **preamble** block — retired; the parser
//!     rejects it (`lang/parser/src/lib.rs` calls it "legacy mast/2"), and
//!     mast/3 uses `Invariant I<n>` in the rules section, which IS asserted.
//!     The production lingers in `grammar/spec.ebnf` only as documentation of
//!     the retired form.
//!
//! The corpus is read at runtime. Under `cargo test` the path resolves from the
//! crate manifest dir. Under a bazel sandbox the `examples/` tree is not in the
//! runfiles (it is `.mastignore`d and a separate project), so the test skips
//! rather than fail — `cargo test --workspace` is the gate that enforces it.

use std::fs;
use std::path::PathBuf;

fn example_specs_dir(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../examples/{name}/specs"))
}

/// Concatenate every `.mspec` / `.march` / `.mtypes` file in an example corpus,
/// sorted for determinism, separated by newlines.
fn read_corpus(dir: &PathBuf) -> String {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("read {:?}: {}", dir, e))
        .map(|e| e.expect("dir entry").path())
        .filter(|p| {
            matches!(
                p.extension().and_then(|s| s.to_str()),
                Some("mspec") | Some("march") | Some("mtypes")
            )
        })
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "no spec files under {:?}", dir);

    let mut all = String::new();
    for p in &paths {
        all.push_str(&fs::read_to_string(p).unwrap_or_else(|e| panic!("read {:?}: {}", p, e)));
        all.push('\n');
    }
    all
}

/// A `@file=` token whose anchor segment (after `@file=`) contains `needle` —
/// `#` for the symbol-anchor form, `:` for the method-anchor form.
fn has_file_anchor_with(c: &str, needle: char) -> bool {
    c.split_whitespace()
        .filter_map(|t| t.strip_prefix("@file="))
        .any(|rest| rest.contains(needle))
}

/// A dotted `{a.b}` placeholder: a brace pair whose interior has a `.` and no
/// whitespace. Covers both `{domain.Component}` and cross-spec `{spec.term}`.
fn has_dotted_placeholder(c: &str) -> bool {
    let mut rest = c;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        if let Some(close) = after.find('}') {
            let inner = &after[..close];
            if inner.contains('.') && !inner.contains(char::is_whitespace) {
                return true;
            }
            rest = &after[close + 1..];
        } else {
            break;
        }
    }
    false
}

/// `-[<type>]->` with a non-empty type slot (the char after `-[` is not `]`).
fn has_typed_arrow(c: &str) -> bool {
    c.match_indices("-[")
        .any(|(i, _)| c.as_bytes().get(i + 2) != Some(&b']'))
}

fn has_component_extends(c: &str) -> bool {
    c.lines()
        .map(str::trim_start)
        .any(|line| line.starts_with("component ") && line.contains(" extends "))
}

/// Two consecutive lines whose trimmed form starts with `| ` — a genuinely
/// multi-line pipe block, not just the single-line `| …` escape.
fn has_multiline_pipe_block(c: &str) -> bool {
    let mut prev_was_pipe = false;
    for line in c.lines() {
        let is_pipe = line.trim_start().starts_with("| ");
        if is_pipe && prev_was_pipe {
            return true;
        }
        prev_was_pipe = is_pipe;
    }
    false
}

/// A `Cites` clause targeting a named invariant (`<spec>.I2.<name>` — the
/// ledger corpus cites `transfer-funds.I2.double-entry-sums-to-zero`).
fn has_invariant_cite(c: &str) -> bool {
    c.lines()
        .map(str::trim_start)
        .any(|line| line.starts_with("Cites ") && line.contains(".I2."))
}

#[test]
fn example_corpora_exercise_live_grammar_productions() {
    let ledger = example_specs_dir("ledger");
    let grammar_tour = example_specs_dir("grammar-tour");
    if !ledger.exists() || !grammar_tour.exists() {
        eprintln!(
            "skipping example grammar-coverage check: {:?} or {:?} not present (bazel sandbox / runfiles)",
            ledger, grammar_tour
        );
        return;
    }
    let c = format!("{}\n{}", read_corpus(&ledger), read_corpus(&grammar_tour));

    // (label, is-present). Each label names a live mast/3 grammar production
    // the example corpora must keep demonstrating in aggregate.
    let checks: Vec<(&str, bool)> = vec![
        // --- cross-layer wiring & preamble blocks ---
        ("uses_statement", c.contains("uses {")),
        ("uses define: import", c.contains("uses { define:")),
        ("References block", c.contains("\nReferences\n")),
        ("Targets block", c.contains("\nTargets\n")),
        ("Depends on block", c.contains("\nDepends on\n")),
        ("version_constraint (>=)", c.contains(">= ")),
        ("extends header", c.contains("\nextends:")),
        ("design: header", c.contains("\ndesign: docs/")),
        ("plan: header", c.contains("\nplan: docs/")),
        ("Exports block", c.contains("\nExports\n")),
        ("Define block", c.contains("\nDefine\n")),
        ("Boundary block", c.contains("\nBoundary\n")),
        ("Tiers block (constitution)", c.contains("\nTiers\n")),
        ("Compliance block", c.contains("\nCompliance ")),
        (
            // ledger: transfer-funds + ledger.march + accounts.march;
            // grammar-tour: two blocks on ui-kit.march (certified + pending
            // against distinct constitutions).
            "multiple Compliance blocks (>= 5)",
            c.matches("\nCompliance ").count() >= 5,
        ),
        ("Tiers wildcard tier (R*)", c.contains(": R*")),
        // --- rules section ---
        ("Invariant I<n> entry", c.contains("\nInvariant I")),
        (
            "bare invariant id (no dotted name)",
            c.contains("\nInvariant I4 ["),
        ),
        ("Rule R<n>", c.contains("\nRule R")),
        ("When clause", c.contains("\n  When ")),
        ("Cites clause", c.contains("\n  Cites ")),
        (
            "Cites of a named invariant (.I<n>.<name>)",
            has_invariant_cite(&c),
        ),
        ("status chip [active]", c.contains("[active")),
        ("status chip [pending]", c.contains("[pending")),
        ("status chip [amended]", c.contains("[amended")),
        ("status chip [retired]", c.contains("[retired]")),
        (
            "tagged status chip ([... $anchor])",
            c.contains("[active $"),
        ),
        (
            // get-balance R1 binds anchor + dotted component_ref in one chip.
            "tagged chip component_ref binding",
            c.contains("[active $balance accounts.AccountService.balanceOf]"),
        ),
        // --- normative prefixes (all five) ---
        ("normative MUST", c.contains(" MUST ")),
        // Prefix form only: a constraint whose key is preceded by the
        // normative marker, not body prose that merely says "MUST NOT".
        (
            "normative MUST NOT (prefix form)",
            c.contains("\n    MUST NOT "),
        ),
        ("normative SHOULD", c.contains(" SHOULD ")),
        ("normative SHOULD NOT", c.contains("SHOULD NOT")),
        ("normative MAY", c.contains(" MAY ")),
        // --- reserved dotted keys, markers, multi-line, spans ---
        ("reserved key success.<name>", c.contains("success.")),
        ("reserved key invariant.<name>", c.contains("invariant.")),
        ("open: marker", c.contains("\n    open:")),
        ("pipe_block (| body)", c.contains("\n      | ")),
        (
            "multi-line pipe_block (2+ | lines)",
            has_multiline_pipe_block(&c),
        ),
        ("placeholder {x} (dotted)", has_dotted_placeholder(&c)),
        ("code_span (backtick)", c.contains('`')),
        // --- file refs / anchors ---
        ("file_ref @file=", c.contains("@file=")),
        ("anchor #symbol form", has_file_anchor_with(&c, '#')),
        ("anchor :method form", has_file_anchor_with(&c, ':')),
        // --- L6 (.march) ---
        ("Edges block", c.contains("\nEdges\n")),
        ("typed arrow -[type]->", has_typed_arrow(&c)),
        ("empty arrow -[]->", c.contains("-[]->")),
        ("edge_proof note:", c.contains(" note:")),
        ("edge debt annotation (!)", c.contains("!overreach")),
        (
            "edge debt state annotation (!name(state))",
            c.contains("!overreach(pending)"),
        ),
        (
            "edge debt reason: continuation",
            c.contains("\n    reason: "),
        ),
        // grammar-tour ui-kit e1 composes a note: proof with a !debt marker.
        ("edge debt annotation (!debt)", c.contains("!debt")),
        ("component port:", c.contains("\n  port:")),
        ("component expose:", c.contains("\n  expose:")),
        ("component composes:", c.contains("\n  composes:")),
        ("component extends", has_component_extends(&c)),
        // --- L5 (.mtypes) ---
        ("EdgeTypes block", c.contains("\nEdgeTypes\n")),
        ("edge-type decl", c.contains("  edge-type ")),
        ("ComponentTypes block", c.contains("\nComponentTypes\n")),
        ("component-type decl", c.contains("  component-type ")),
        ("default-edge-type header", c.contains("default-edge-type:")),
        // --- spec-level lifecycle ---
        ("spec status: active", c.contains("status: active")),
        ("spec status: pending", c.contains("status: pending")),
        ("spec status: draft", c.contains("status: draft")),
        ("spec status: retired", c.contains("status: retired")),
        ("spec status: queued", c.contains("status: queued")),
        ("spec status: amended", c.contains("status: amended")),
    ];

    let missing: Vec<&str> = checks
        .iter()
        .filter(|(_, present)| !present)
        .map(|(label, _)| *label)
        .collect();

    assert!(
        missing.is_empty(),
        "examples/ledger + examples/grammar-tour no longer exercise {} live grammar production(s): {:?}\n\
         Re-add the construct to one of the example corpora, or — if the production was \
         intentionally retired — drop its check here with a comment.",
        missing.len(),
        missing
    );
}

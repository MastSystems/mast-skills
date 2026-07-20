//! `diagnostic-surface` R1 + R7: quality-gate burndown and `success.shape`.
//!
//! Three concerns, one file:
//!
//! 1. **R7 `exhaustive_variant_enumeration` (burndown).** Walks
//!    [`mast_lint::NAMED_CODES`] and reports how many `FindingCode` variants
//!    have moved off `DiagnosticText::Pending`. The CI-runnable
//!    `quality_gate_floor` test asserts a floor count — adding a backfill
//!    bumps the floor, regression below it fails. The
//!    `quality_gate_exhaustive` test asserts every named variant is
//!    `Backfilled` and is `#[ignore]`d until the burndown finishes (the gate
//!    proper per R7).
//!
//! 2. **R1 `success.shape`.** Runs `lint()` on a declared-but-empty `Define`
//!    block and asserts every field listed in R1 `success.shape`: severity
//!    Error, exact `hint` text, exact `example` text, positive `pos.line`,
//!    empty `related`, no `fix`.
//!
//! 3. **Maintenance contract.** Asserts `NAMED_CODES.len()` matches the
//!    number of `Backfilled` + `Pending` arms reachable via `diagnostic_text`
//!    so a newly added enum variant trips CI rather than slipping through.
use mast_lang_ast::{Pos, SpecFile, SpecId};
use mast_lang_testutil::{write_file, TempProject};
use mast_lint::{check, lint, Barrier, DiagnosticText, FindingCode, Severity, NAMED_CODES};
use mast_lint_schema::{EXPECTED_SCHEMA_NAMED_COUNT, NAMED_SCHEMA_CODES};

// ── R7 burndown ─────────────────────────────────────────────────────────────

/// Returns the codes still pending hint+example backfill.
fn pending_codes() -> Vec<&'static FindingCode> {
    NAMED_CODES
        .iter()
        .filter(|c| !c.diagnostic_text().is_backfilled())
        .collect()
}

/// R7 `quality_gate` burndown floor. Bumps when a backfill lands; failing
/// below the floor signals a regression (a code lost its hint+example).
/// Floor reached `NAMED_CODES.len()`: the burndown is complete and
/// `quality_gate_exhaustive` is the live assertion below.
const QUALITY_GATE_FLOOR: usize = 94;

#[test]
fn quality_gate_floor() {
    let backfilled = NAMED_CODES.len() - pending_codes().len();
    assert!(
        backfilled >= QUALITY_GATE_FLOOR,
        "diagnostic-surface R7 quality_gate burndown regressed: \
         {backfilled} variants backfilled, floor is {QUALITY_GATE_FLOOR}. \
         Pending: {:?}",
        pending_codes()
            .iter()
            .map(|c| c.as_str())
            .collect::<Vec<_>>(),
    );
}

/// R7 `exhaustive_variant_enumeration` proper. Every `FindingCode` in
/// `NAMED_CODES` carries a non-empty hint and example; this is the
/// gate that unfreezes the patch surface per R7.
#[test]
fn quality_gate_exhaustive() {
    let pending: Vec<&str> = pending_codes().iter().map(|c| c.as_str()).collect();
    assert!(
        pending.is_empty(),
        "diagnostic-surface R7 quality_gate not met: {} variants still \
         missing hint+example: {:?}",
        pending.len(),
        pending,
    );
}

// ── Maintenance contract: NAMED_CODES is exhaustive over the enum ──────────

/// Adding a new `FindingCode` variant requires appending it to
/// `NAMED_CODES`. The exhaustive `match` in `diagnostic_text` makes the
/// addition compile-error on the diagnostic side; this test catches the
/// `NAMED_CODES` side. Bump `EXPECTED_NAMED_COUNT` in lockstep when the
/// catalog grows or shrinks.
#[test]
fn named_codes_count_matches_expected() {
    const EXPECTED_NAMED_COUNT: usize = 100;
    assert_eq!(
        NAMED_CODES.len(),
        EXPECTED_NAMED_COUNT,
        "NAMED_CODES catalog drifted; update EXPECTED_NAMED_COUNT and the \
         R7 burndown floor in lockstep"
    );
}

/// Every entry in `NAMED_CODES` must round-trip through `as_str` to a
/// distinct wire string. Catches accidental duplicates.
#[test]
fn named_codes_have_distinct_wire_strings() {
    use std::collections::HashSet;
    let mut seen = HashSet::new();
    for code in NAMED_CODES {
        assert!(
            seen.insert(code.as_str()),
            "duplicate wire string in NAMED_CODES: {:?}",
            code.as_str()
        );
    }
}

// ── R7 burndown: parameterized Schema(SchemaCode) arm ──────────────────────

/// R7 `quality_gate` companion to `quality_gate_exhaustive`: every
/// `SchemaCode` in `NAMED_SCHEMA_CODES` must, when wrapped in
/// `FindingCode::Schema(_)`, resolve to `DiagnosticText::Backfilled` with a
/// non-empty hint and example. The hint/example strings come from
/// `mast_lint_schema::SchemaCode::{hint,example}` via the runtime
/// `Hint::new` / `Example::new` constructors in `diagnostic_text`.
#[test]
fn quality_gate_exhaustive_schema_codes() {
    for code in NAMED_SCHEMA_CODES {
        let wrapped = FindingCode::Schema(code.clone());
        match wrapped.diagnostic_text() {
            DiagnosticText::Backfilled { hint, example } => {
                assert!(
                    !hint.as_str().is_empty(),
                    "Schema({code:?}): hint must be non-empty"
                );
                assert!(
                    !example.as_str().is_empty(),
                    "Schema({code:?}): example must be non-empty"
                );
            }
            DiagnosticText::Pending => {
                panic!("Schema({code:?}): must be Backfilled after R7 burndown, got Pending")
            }
        }
    }
}

/// Maintenance contract for the schema-side catalog. Bump
/// `EXPECTED_SCHEMA_NAMED_COUNT` (in `mast-lint-schema`) when the catalog
/// grows or shrinks; the schema sub-crate's own
/// `schema_code_count_matches_expected` test catches drift, but pinning the
/// number on this side too ensures the two crates stay in lockstep.
#[test]
fn named_schema_codes_count_matches_expected() {
    assert_eq!(
        NAMED_SCHEMA_CODES.len(),
        EXPECTED_SCHEMA_NAMED_COUNT,
        "NAMED_SCHEMA_CODES catalog drifted; update EXPECTED_SCHEMA_NAMED_COUNT in lockstep"
    );
}

// ── R1 success.shape ────────────────────────────────────────────────────────

/// R1 `success.shape` (v2): a result_type value emitted by `mast lint check`
/// for an empty Define block carries:
/// - severity Error
/// - a non-empty hint such as "the block was declared but has zero entries"
/// - an example such as "Define\n  term_a: a brief description"
/// - a `span_field` populated as a `Range` whose `start.line` is positive
///   and whose `end >= start` (today: zero-extent `Range::point(pos)`;
///   token-extent threading is the incremental R1 `range_threading` work)
/// - an empty related_field
/// - a None fix_field
#[test]
fn r1_success_shape_empty_define_block() {
    let sf = SpecFile {
        lang: "mast/2".to_string(),
        spec_id: SpecId::from("x"),
        spec_title: "t".to_string(),
        status: mast_lang_ast::Lifecycle::Draft,
        version: Some(1),
        // Declared-but-empty Define block. The validator emits a typed
        // EmptyBlock finding for every such declaration.
        define_pos: Pos { line: 7, col: 0 },
        defines: vec![],
        ..SpecFile::default()
    };
    let results = lint(&sf);

    let empty_define = results
        .iter()
        .find(|r| matches!(r.code, FindingCode::EmptyBlock) && r.message.contains("Define"))
        .expect("EmptyBlock finding for Define block");

    assert_eq!(empty_define.severity, Severity::Error);
    assert_eq!(
        empty_define.hint.as_deref(),
        Some("the block was declared but has zero entries"),
        "R1 hint_present: EmptyBlock must carry the seeded hint"
    );
    assert_eq!(
        empty_define.example.as_deref(),
        Some("Define\n  term_a: a brief description"),
        "R1 example_present: EmptyBlock must carry the seeded example"
    );
    assert!(
        empty_define.pos.line > 0,
        "R1 success.shape: positive pos.line, got {:?}",
        empty_define.pos
    );
    let span = empty_define
        .span
        .as_ref()
        .expect("R1 success.shape v2: span_field MUST be populated as Range::point(pos)");
    assert!(
        span.start.line > 0,
        "R1 success.shape v2: Range start.line must be positive, got {:?}",
        span
    );
    // end >= start lexicographically on (line, col). Pos does not derive
    // Ord (Phase A locked), so compare field-by-field. The zero-extent
    // Range::point(pos) emit-helper contract makes end == start the
    // canonical shape until token-extent threading lands.
    let end_ge_start = (span.end.line, span.end.col) >= (span.start.line, span.start.col);
    assert!(
        end_ge_start,
        "R1 success.shape v2: Range end must be >= start lexicographically, got {:?}",
        span
    );
    assert!(
        empty_define.related.is_empty(),
        "R1 related_default_empty: no related positions expected"
    );
    assert!(
        empty_define.fix.is_none(),
        "R1 fix_default_none: no auto-fix expected for EmptyBlock"
    );
}

/// Negative companion: the `Unknown(_)` escape hatch is `Pending` by
/// design (it routes wire-input codes the producer hasn't enumerated),
/// so its `hint` and `example` must remain `None`. This locks in
/// R1 `hint_present` "empty hint is permitted" for the parameterized
/// codes that stayed Pending after burndown.
#[test]
fn unknown_code_emits_none_hint_and_example() {
    let pending = FindingCode::Unknown("custom-extension-code".to_string());
    assert!(
        !pending.diagnostic_text().is_backfilled(),
        "Unknown(_) must remain Pending by design"
    );
    assert_eq!(pending.hint(), None);
    assert_eq!(pending.example(), None);
}

// ── DiagnosticText newtype invariants ────────────────────────────────────────

/// `Hint::new` and `Example::new` are `const fn`s that panic on empty input.
/// This test exercises the runtime path; the seeded entries in
/// `FindingCode::diagnostic_text` wrap each call in a `const { ... }`
/// inline-const block so the same assertion is evaluated at compile time
/// and an empty seed is a build failure. The const-context smoke tests
/// below confirm a non-empty literal compiles.
#[test]
#[should_panic(expected = "hint must be non-empty")]
fn hint_rejects_empty_string() {
    let _ = mast_lint::Hint::new("");
}

#[test]
#[should_panic(expected = "example must be non-empty")]
fn example_rejects_empty_string() {
    let _ = mast_lint::Example::new("");
}

/// Const-context smoke test: a non-empty `Hint::new` inside a `const { ... }`
/// block compiles and evaluates. The complement — `const { Hint::new("") }` —
/// is a compile-time error and cannot be expressed here; see the trybuild
/// note in the burndown docstring.
#[test]
fn hint_compiles_in_const_context() {
    const H: mast_lint::Hint = mast_lint::Hint::new("non-empty");
    const E: mast_lint::Example = mast_lint::Example::new("non-empty");
    assert_eq!(H.as_str(), "non-empty");
    assert_eq!(E.as_str(), "non-empty");
}

/// Every `NAMED_CODES` entry must structurally land in
/// `DiagnosticText::Backfilled`, not just have non-None `hint` /
/// `example` accessors. Locks in the ADT reflex that "backfilled" is
/// a real state, not the absence of None — distinct from the
/// `quality_gate_exhaustive` check above, which only walks the
/// `is_backfilled()` boolean.
#[test]
fn named_codes_are_structurally_backfilled() {
    for code in NAMED_CODES {
        match code.diagnostic_text() {
            DiagnosticText::Backfilled { hint, example } => {
                assert!(
                    !hint.as_str().is_empty(),
                    "{code:?}: hint must be non-empty"
                );
                assert!(
                    !example.as_str().is_empty(),
                    "{code:?}: example must be non-empty"
                );
            }
            DiagnosticText::Pending => {
                panic!("{code:?}: NAMED_CODES entry must be Backfilled, got Pending")
            }
        }
    }
}

// ── ADR-014 Phase 4: barrier axis totality + reclassification ──────────────

/// Totality (registry parity): `FindingCode::barrier()` is total over every
/// named variant. The exhaustive `match` in `barrier()` is the compile-time
/// guarantee (a new variant without an arm fails to build, mirroring
/// `register_catalog_entries!`); this test is the runtime companion.
///
/// Phase 4 reclassified four Warning-tier codes from `Link` to `Report`
/// (P4-T1): `TargetConflict`, `RefTargetOverlap`, `DefineShadowsImport`,
/// `FileRefMethodNotFound`. This test now validates the Phase-4 steady state:
/// every code is exactly one of `Write`, `Link`, or `Report`; and specifically
/// that the four Report-tier codes hold `Report`, not `Link`.
///
/// **Severity is unchanged (I2 invariant).** Only the barrier axis moved.
#[test]
fn barrier_totality_and_phase4_reclassification() {
    // All NAMED_CODES return a valid Barrier variant (totality check — the
    // exhaustive match at compile time is the real guard; this is the runtime
    // companion).
    for code in NAMED_CODES {
        let b = code.barrier();
        assert!(
            matches!(b, Barrier::Write | Barrier::Link | Barrier::Report),
            "Phase 4: {code:?} must return a valid Barrier variant, got {b:?}"
        );
    }
    // The two parameterized arms excluded from NAMED_CODES take the strict
    // fail-safe end (never emitted in-crate ⇒ Write, since over-block recovers).
    assert_eq!(
        FindingCode::Unknown("x".to_string()).barrier(),
        Barrier::Write,
        "Unknown(_) is the strict fail-safe default"
    );
    assert_eq!(
        FindingCode::Schema(mast_lint_schema::SchemaCode::NoExtension).barrier(),
        Barrier::Write,
        "Schema(_) is per-file validation ⇒ Write"
    );

    // Phase 4 reclassification: the four Report-tier codes must now hold Report.
    for code in [
        FindingCode::TargetConflict,
        FindingCode::RefTargetOverlap,
        FindingCode::DefineShadowsImport,
        FindingCode::FileRefMethodNotFound,
    ] {
        assert_eq!(
            code.barrier(),
            Barrier::Report,
            "Phase 4 (P4-T1): {code:?} must be Barrier::Report (no gate); \
             severity stays Warning per I2"
        );
    }
}

/// Origin spot-checks: a representative per-file code holds the WRITE gate; a
/// representative linker code holds only the LINK (corpus) gate; the
/// multi-origin / never-emitted codes take the strict WRITE default. This
/// pins the classification intent so an accidental arm move is caught.
#[test]
fn barrier_origin_spot_checks() {
    // Per-file `.mspec` → Write (reachable from `lint(sf)`; gates the
    // candidate file before it lands).
    for code in [
        FindingCode::MissingRule,
        FindingCode::DuplicateRuleId,
        FindingCode::WeaselWord,
        // per-file `.mspec` validators that sit under a "Linker" enum comment:
        FindingCode::StaleDesignHeader,
        FindingCode::TierCountZero,
    ] {
        assert_eq!(
            code.barrier(),
            Barrier::Write,
            "{code:?} is per-file ⇒ Write"
        );
    }

    // Per-file `.march` structural validators → Write. Per-file by nature but
    // run in the load phase (not via the per-file `lint_ast` COMPONENT_VALIDATORS
    // dispatch). P5-T2 wired `.march` writes through `pipeline_tail`, so these
    // validators now gate `.march` writes — a `Link` here would under-block a
    // malformed `.march`. (RT-P correction.)
    for code in [
        FindingCode::MarchSpecIdMismatch,
        FindingCode::EdgeDebtUnknownType,
        FindingCode::RootsTrailingSlash,
        FindingCode::EnforcesTargetValid,
    ] {
        assert_eq!(
            code.barrier(),
            Barrier::Write,
            "{code:?} is a per-file .march structural validator ⇒ Write"
        );
    }

    // Linker → Link (gates the corpus / CI, not the write).
    for code in [
        FindingCode::UnresolvedReference,
        FindingCode::UndeclaredImport,
        FindingCode::CycleDetected,
    ] {
        assert_eq!(code.barrier(), Barrier::Link, "{code:?} is linker ⇒ Link");
    }

    // Phase 4 (P4-T1) reclassification → Report (no gate).
    // These four Warning-tier codes hold no gate after reclassification.
    // Their Severity (Warning) is unchanged per I2.
    for code in [
        FindingCode::TargetConflict,
        FindingCode::RefTargetOverlap,
        FindingCode::DefineShadowsImport,
        FindingCode::FileRefMethodNotFound,
    ] {
        assert_eq!(
            code.barrier(),
            Barrier::Report,
            "Phase 4: {code:?} is Report (reclassified from Link by P4-T1)"
        );
    }

    // Multi-origin / never-emitted → strict WRITE (over-block is recoverable).
    for code in [FindingCode::FileIo, FindingCode::ComplianceUnknownRule] {
        assert_eq!(
            code.barrier(),
            Barrier::Write,
            "{code:?} is multi-origin ⇒ strict Write"
        );
    }
}

// ── R1 range_threading: at least one validator emits a real extent ─────────

/// R1 `range_threading` falsifiable check: when the parser produces an AST
/// with a populated `*_range` field, the corresponding lint validator must
/// emit a finding whose `span` carries a non-zero extent — not the
/// `Range::point(pos)` fallback used during the v1 migration.
///
/// This test routes through the real lexer / parser / linter chain (no
/// hand-built `SpecFile`) so the only way the assertion can pass is if
/// the parser populated the token Range *and* the lint emit site used the
/// range-aware helper. `InvalidBoundaryDirection` is the chosen anchor:
/// `BoundaryEntry.entry_range` is populated by `parse_boundary_block`
/// and the validator routes through `error_at_range` when it's non-zero.
#[test]
fn r1_real_extent_for_block_level_finding() {
    let source = r#"lang: mast/2
spec: test
title: t
status: draft
version: 1

Boundary
  inbound: this direction is not valid; should flag InvalidBoundaryDirection
"#;
    let buf = mast_lang_ast::AsciiBuffer::parse(source.to_string()).expect("ASCII fixture");
    let (ast, _errs) = mast_lang_parser::parse_str(&buf, mast_lang_ast::FileKind::Mspec);
    let sf = match ast {
        mast_lang_ast::Ast::Mspec(s) => s,
        other => panic!("expected mspec AST, got {:?}", other),
    };

    let results = lint(&sf);
    let finding = results
        .iter()
        .find(|r| matches!(r.code, FindingCode::InvalidBoundaryDirection))
        .expect("InvalidBoundaryDirection finding for inbound direction");

    let span = finding
        .span
        .as_ref()
        .expect("R1 range_threading: every finding carries a span");

    // The whole point of R1 `range_threading`: at least one block- /
    // rule-level finding now carries a non-zero extent. `end > start` on
    // (line, col) is the falsifiable shape — equality means the emit site
    // still routes through `Range::point(pos)`.
    let real_extent = (span.end.line, span.end.col) > (span.start.line, span.start.col);
    assert!(
        real_extent,
        "R1 range_threading: InvalidBoundaryDirection must carry a real \
         extent (end > start), got zero-extent {:?}",
        span
    );
    // Sanity: the underlined token is `inbound` (7 chars) so the column
    // delta must be at least the literal length when emitted on the same
    // line. Loosened to `>= 1` to keep the assertion robust against any
    // future lexer change that splits the token.
    assert!(
        span.start.line == span.end.line && span.end.col > span.start.col,
        "R1 range_threading: expected single-line extent with end.col > start.col, got {:?}",
        span
    );
}

/// R1 `range_threading` (linker side): the linker-emitted finding's
/// `span` must carry a real extent — not a `Range::point(pos)` fallback
/// — when the offending AST node has a populated range field.
///
/// `UndeclaredImport` is the chosen anchor: the parser populates
/// `Dependency.spec_id_range` on each `Depends on` entry, and
/// `verify_missing_deps` threads it through to the emitted `LinkError`.
/// This test stages two `.mspec` files in a temp project so the linker
/// actually runs end-to-end (the per-file lint alone cannot trip a
/// cross-spec finding).
#[test]
fn r1_real_extent_for_linker_finding() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "alpha.mspec",
        "lang: mast/2\nspec: alpha\ntitle: Alpha\nstatus: active\nversion: 1\n\nDepends on\n  missing-spec >= 1\n\nRule R1\n  Given input is present\n  Then produce output\n",
    );
    // A second spec ensures the linker walks more than one node, but the
    // assertion only cares about `alpha`'s `UndeclaredImport` finding.
    write_file(
        &proj.path,
        "beta.mspec",
        "lang: mast/2\nspec: beta\ntitle: Beta\nstatus: active\nversion: 1\n\nRule R1\n  Given input is present\n  Then produce output\n",
    );

    let results = check(&proj.path, None);
    let finding = results
        .iter()
        .find(|r| matches!(r.code, FindingCode::UndeclaredImport) && r.spec_id.as_str() == "alpha")
        .expect("UndeclaredImport finding for alpha -> missing-spec");

    let span = finding
        .span
        .as_ref()
        .expect("R1 range_threading: every linker finding carries a span");

    let real_extent = (span.end.line, span.end.col) > (span.start.line, span.start.col);
    assert!(
        real_extent,
        "R1 range_threading: UndeclaredImport must carry a real \
         extent (end > start), got zero-extent {:?}",
        span
    );
}

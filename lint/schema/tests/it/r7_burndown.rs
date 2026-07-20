//! `diagnostic-surface` R1 + R7 burndown for the parameterized
//! `FindingCode::Schema(SchemaCode)` arm.
//!
//! Mirrors the top-level `lint/tests/it/quality_gate_test.rs` gate, but
//! pinned to the sub-crate so the schema vocabulary is the source of truth.
//! Every `SchemaCode` listed in [`NAMED_SCHEMA_CODES`] must return a
//! non-empty `hint()` and `example()`; the count must match
//! [`EXPECTED_SCHEMA_NAMED_COUNT`] so a newly added variant trips CI rather
//! than slipping through.
use mast_lint_schema::{SchemaCode, EXPECTED_SCHEMA_NAMED_COUNT, NAMED_SCHEMA_CODES};

/// R7 `exhaustive_variant_enumeration` for `SchemaCode`. Every entry in
/// `NAMED_SCHEMA_CODES` carries a non-empty hint and example, mirroring the
/// top-level `quality_gate_exhaustive` check for `FindingCode`.
#[test]
fn r7_schema_burndown() {
    for code in NAMED_SCHEMA_CODES {
        assert!(
            !code.hint().is_empty(),
            "diagnostic-surface R7 quality_gate: SchemaCode::{:?} returned empty hint()",
            code,
        );
        assert!(
            !code.example().is_empty(),
            "diagnostic-surface R7 quality_gate: SchemaCode::{:?} returned empty example()",
            code,
        );
    }
}

/// Adding a new `SchemaCode` variant requires appending it to
/// `NAMED_SCHEMA_CODES`. The exhaustive `match` arms in `as_str` / `hint` /
/// `example` make the addition compile-error on the diagnostic side; this
/// test catches the `NAMED_SCHEMA_CODES` side. Bump
/// `EXPECTED_SCHEMA_NAMED_COUNT` in lockstep when the catalog grows or shrinks.
#[test]
fn schema_code_count_matches_expected() {
    assert_eq!(
        NAMED_SCHEMA_CODES.len(),
        EXPECTED_SCHEMA_NAMED_COUNT,
        "NAMED_SCHEMA_CODES catalog drifted; update EXPECTED_SCHEMA_NAMED_COUNT in lockstep"
    );
}

/// Every entry in `NAMED_SCHEMA_CODES` must round-trip through `as_str` to a
/// distinct wire string. Catches accidental duplicates in the catalog.
#[test]
fn schema_codes_have_distinct_wire_strings() {
    use std::collections::HashSet;
    let mut seen: HashSet<&'static str> = HashSet::new();
    for code in NAMED_SCHEMA_CODES {
        assert!(
            seen.insert(code.as_str()),
            "duplicate wire string in NAMED_SCHEMA_CODES: {:?}",
            code.as_str()
        );
    }
}

/// Locks in the round-trip: every wire string emitted by a `SchemaCode`
/// parses back to the same variant via `FromStr`. Catches accidental
/// drift between the `as_str` table and the `FromStr` table.
#[test]
fn schema_codes_round_trip_through_from_str() {
    use std::str::FromStr;
    for code in NAMED_SCHEMA_CODES {
        let s = code.as_str();
        let parsed = SchemaCode::from_str(s)
            .unwrap_or_else(|_| panic!("SchemaCode::from_str({s:?}) failed for {code:?}"));
        assert_eq!(&parsed, code, "round-trip mismatch for {s:?}");
    }
}

//! M13 / synthesis-notes.md §6.1 Move 10 + §6.4 — `BlockKind` enum + the
//! three ORDER constants. The closed 7-element vocabulary
//! `{References, Targets, Depends, Exports, Defines, Boundary, Tiers}`
//! is the single source of truth for the parser, formatter, and lint
//! validator.
//!
//! These tests pin:
//!   * round-trip via `Display` / `FromStr`
//!   * canonical PascalCase grammar keyword for each variant
//!   * the three ORDER arrays each cover all 7 variants exactly once
//!     (no missing, no duplicates), and the legacy dispatch order at each
//!     site is preserved byte-for-byte.

use mast_lang_ast::{BlockKind, FORMAT_ORDER, PARSE_ORDER, VALIDATOR_ORDER};
use std::collections::HashSet;
use std::str::FromStr;

// ── BlockKind round-trip ──────────────────────────────────────────────────────

#[test]
fn block_kind_round_trips_via_display_fromstr() {
    for k in BlockKind::ALL {
        let s = k.to_string();
        let parsed = BlockKind::from_str(&s).expect("Display output round-trips through FromStr");
        assert_eq!(parsed, k, "round-trip mismatch for {:?}", k);
    }
}

#[test]
fn block_kind_from_str_rejects_unknown() {
    let err = BlockKind::from_str("bogus").expect_err("unknown literal must error");
    assert_eq!(err.0, "bogus");
    // Display on the error includes the literal for diagnostics.
    let msg = err.to_string();
    assert!(
        msg.contains("bogus"),
        "expected error message to include literal, got {:?}",
        msg
    );
}

#[test]
fn block_kind_display_emits_lowercased_name() {
    assert_eq!(BlockKind::References.to_string(), "references");
    assert_eq!(BlockKind::Targets.to_string(), "targets");
    assert_eq!(BlockKind::Depends.to_string(), "depends");
    assert_eq!(BlockKind::Exports.to_string(), "exports");
    assert_eq!(BlockKind::Defines.to_string(), "defines");
    assert_eq!(BlockKind::Boundary.to_string(), "boundary");
    assert_eq!(BlockKind::Tiers.to_string(), "tiers");
}

// ── BlockKind keyword (grammar wire string) ───────────────────────────────────

#[test]
fn block_kind_keyword_returns_canonical() {
    // PascalCase grammar keywords matching Go's `KW_*` constants in
    // `lang/parser` and the formatter's block-header strings.
    assert_eq!(BlockKind::References.keyword(), "References");
    assert_eq!(BlockKind::Targets.keyword(), "Targets");
    assert_eq!(BlockKind::Depends.keyword(), "Depends");
    assert_eq!(BlockKind::Exports.keyword(), "Exports");
    // Defines variant maps to the singular `"Define"` grammar keyword.
    assert_eq!(BlockKind::Defines.keyword(), "Define");
    assert_eq!(BlockKind::Boundary.keyword(), "Boundary");
    assert_eq!(BlockKind::Tiers.keyword(), "Tiers");
}

// ── ORDER arrays: completeness + uniqueness ───────────────────────────────────

fn assert_covers_all_seven(order: &[BlockKind; 7], label: &str) {
    let set: HashSet<BlockKind> = order.iter().copied().collect();
    assert_eq!(
        set.len(),
        7,
        "{label}: expected 7 unique variants, got {} (duplicates or missing)",
        set.len()
    );
    for k in BlockKind::ALL {
        assert!(set.contains(&k), "{label}: missing variant {:?}", k);
    }
}

#[test]
fn parse_format_validator_orders_are_internally_consistent() {
    assert_covers_all_seven(&PARSE_ORDER, "PARSE_ORDER");
    assert_covers_all_seven(&FORMAT_ORDER, "FORMAT_ORDER");
    assert_covers_all_seven(&VALIDATOR_ORDER, "VALIDATOR_ORDER");
}

#[test]
fn parse_order_matches_legacy_phase_array() {
    // Locked to the `block_order` tuple array at `lang/parser/src/lib.rs`.
    // Phase number = 1-based index. `gov-constitution` R7: `Tiers` is the
    // final preamble phase, after `Boundary`.
    assert_eq!(
        PARSE_ORDER,
        [
            BlockKind::References,
            BlockKind::Targets,
            BlockKind::Depends,
            BlockKind::Exports,
            BlockKind::Defines,
            BlockKind::Boundary,
            BlockKind::Tiers,
        ]
    );
}

#[test]
fn format_order_equals_parse_order() {
    // Today the formatter's emit order matches the parser's accept order.
    // The two arrays are kept distinct (not reused via a single constant)
    // because divergence here would be an invariant violation, not a
    // refactor — and we want it to be a discoverable, explicit edit.
    assert_eq!(FORMAT_ORDER, PARSE_ORDER);
}

#[test]
fn validator_order_diverges_from_parse_order() {
    // **Load-bearing divergence:** the lint `check_non_empty_blocks`
    // validator emits findings with `Exports` *after* `Defines`+`Boundary`+`Tiers`,
    // not before. Go's `lint.go` does the same. Byte-parity against the Go
    // oracle depends on preserving this. The test below pins it.
    // `gov-constitution` R13: `Tiers` follows `Boundary` and precedes `Exports`.
    assert_eq!(
        VALIDATOR_ORDER,
        [
            BlockKind::References,
            BlockKind::Targets,
            BlockKind::Depends,
            BlockKind::Defines,
            BlockKind::Boundary,
            BlockKind::Tiers,
            BlockKind::Exports,
        ]
    );
    // Sanity: validator order != parse order (different position of Exports).
    assert_ne!(VALIDATOR_ORDER, PARSE_ORDER);
}

// ── BlockKind::ALL exhaustiveness ─────────────────────────────────────────────

#[test]
fn block_kind_all_covers_every_variant_once() {
    let set: HashSet<BlockKind> = BlockKind::ALL.iter().copied().collect();
    assert_eq!(set.len(), 7);
    // ALL must equal canonical declaration order (used as the iteration
    // basis for exhaustiveness in callers). `gov-constitution` R7 adds `Tiers`
    // after `Boundary` as the final preamble block.
    assert_eq!(
        BlockKind::ALL,
        [
            BlockKind::References,
            BlockKind::Targets,
            BlockKind::Depends,
            BlockKind::Exports,
            BlockKind::Defines,
            BlockKind::Boundary,
            BlockKind::Tiers,
        ]
    );
}

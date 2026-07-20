//! P4-T1 barrier reclassification tests.
//!
//! Phase 4 reclassifies four Warning-tier linker codes from `Barrier::Link`
//! to `Barrier::Report` (they hold no gate — neither the write-gate nor the
//! corpus CI gate must fail because of these). The four codes are:
//!
//! - `TargetConflict` — a file targeted by ≥2 specs
//! - `RefTargetOverlap` — a file referenced by one spec and targeted by another
//! - `DefineShadowsImport` — local Define name equals an imported spec ID
//! - `FileRefMethodNotFound` — the symbol-not-found family
//!
//! **Severity is NOT changed (I2 invariant).** These codes remain `Warning`.
//! Only the barrier axis moves.
//!
//! See `docs/unified-write-dispatch-plan.md` Phase 4 table and
//! `docs/phase3-7-task-cards.md` P4-T1 for the normative specification.

use mast_lint_export::{Barrier, FindingCode};

/// The four Report-tier codes (per the Phase 4 table) must return
/// `Barrier::Report` after reclassification.
#[test]
fn report_tier_codes_return_barrier_report() {
    let report_codes = [
        FindingCode::TargetConflict,
        FindingCode::RefTargetOverlap,
        FindingCode::DefineShadowsImport,
        FindingCode::FileRefMethodNotFound,
    ];
    for code in report_codes {
        assert_eq!(
            code.barrier(),
            Barrier::Report,
            "P4-T1: {code:?} must be Barrier::Report (no gate — neither write \
             nor CI gate should fail on it); severity unchanged at Warning"
        );
    }
}

/// Spot-check that LINK codes that are NOT in the Report tier stay Link.
/// This guards against over-moving codes and breaking the CI gate.
#[test]
fn link_tier_codes_remain_barrier_link() {
    let link_codes = [
        FindingCode::UnresolvedReference,
        FindingCode::UndeclaredImport,
        FindingCode::ExtendsUnknownSpec,
        FindingCode::CycleDetected,
        FindingCode::UnresolvedSpecRef,
        FindingCode::UnresolvedSpecConstraint,
        FindingCode::SpecConstraintVersionMismatch,
        FindingCode::FileRefPathMissing,
    ];
    for code in link_codes {
        assert_eq!(
            code.barrier(),
            Barrier::Link,
            "P4-T1: {code:?} must remain Barrier::Link (gates the corpus/CI); \
             only the four Report-tier codes may move"
        );
    }
}

/// Write-barrier codes must not be accidentally moved.
/// Spot-check a representative set of per-file validator codes.
#[test]
fn write_tier_codes_remain_barrier_write() {
    let write_codes = [
        FindingCode::MissingRule,
        FindingCode::DuplicateRuleId,
        FindingCode::WeaselWord,
        FindingCode::ProseLineTooWide,
        FindingCode::DuplicateDefine,
        FindingCode::MissingRequiredField,
    ];
    for code in write_codes {
        assert_eq!(
            code.barrier(),
            Barrier::Write,
            "P4-T1: {code:?} must remain Barrier::Write (per-file validator — \
             must gate the write)"
        );
    }
}

//! TDD test for the `maskable_field!` macro `impl MaskApply` emitter (P3-T2).
//!
//! # What is tested
//!
//! 1. **Order probe** — a test registry with `title` (scalar) + `rules` (keyed_leaf)
//!    emits `apply_all` that fires resolvers in the §4 fixed order:
//!    scalars first, then collections, then the §4.3 auto-flip.
//!
//! 2. The order is asserted as `["scalar", "collection", "flip"]` where:
//!    - `"scalar"` is pushed to `TRACE` by `FakeScalar::apply`
//!    - `"collection"` is pushed to `TRACE` by `FakeCollection::apply`
//!    - `"flip"` is pushed manually in the test after verifying `sf.status`
//!      changed from `Pending` → `Active` (the flip fired at end)
//!
//! 3. **Snapshot-before-apply** — the auto-flip fires only when `status` was
//!    `Unchanged` in the original mask (not when `status` is explicitly `Set`).
//!
//! # TDD-red
//!
//! Before P3-T2 is implemented, this test fails with `cannot find item MaskApply
//! for StubPatchInput` (the macro only emits the struct, not the impl).

use std::cell::RefCell;

use async_graphql::InputObject;
use mast_internal_catalog_macros::maskable_field;
use mast_manager_core::patch::{PatchLifecycle, SpecFile};
use mast_schema_write::mask::{
    apply::MaskApply,
    field::{GateError, MaskField},
    wire::{FieldUpdateString, Tri},
};

// ─── Thread-local trace ───────────────────────────────────────────────────────

thread_local! {
    static TRACE: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn clear_trace() {
    TRACE.with(|t| t.borrow_mut().clear());
}

fn get_trace() -> Vec<String> {
    TRACE.with(|t| t.borrow().clone())
}

// ─── Fake resolver structs ────────────────────────────────────────────────────

/// Fake scalar resolver — pushes "scalar" to TRACE, then no-ops on the parent.
struct FakeScalar;

impl MaskField<SpecFile> for FakeScalar {
    type Wire = Tri<String>;

    fn apply(&self, _sf: &mut SpecFile, _update: Tri<String>) -> Result<(), GateError> {
        TRACE.with(|t| t.borrow_mut().push("scalar".to_string()));
        Ok(())
    }
}

/// Fake collection resolver — pushes "collection" to TRACE.
///
/// Wire type is `Vec<FakeRuleEntry>` — the macro passes `self.rules` (the Vec)
/// directly (no `.decode()` call).
struct FakeCollection;

impl MaskField<SpecFile> for FakeCollection {
    type Wire = Vec<FakeRuleEntry>;

    fn apply(&self, _sf: &mut SpecFile, _update: Vec<FakeRuleEntry>) -> Result<(), GateError> {
        TRACE.with(|t| t.borrow_mut().push("collection".to_string()));
        Ok(())
    }
}

// ─── Stub wire entry ──────────────────────────────────────────────────────────

/// Minimal stub for the `RuleEntryInput`-shaped wire entry used in the `rules`
/// field. Needs `Default` for the macro's empty-mask guard.
/// Needs `InputObject` so that `Vec<FakeRuleEntry>` satisfies the `#[graphql(default)]`
/// bound on the emitted `TestApplyInput` struct.
#[derive(InputObject, Default, Clone)]
pub struct FakeRuleEntry {
    /// Dummy field — `InputObject` requires at least one field.
    #[graphql(default)]
    pub id: u32,
}

// ─── Fake status resolver ─────────────────────────────────────────────────────

/// Fake status resolver — no-op (we only care that status snapshot fires).
struct FakeStatus;

impl MaskField<SpecFile> for FakeStatus {
    type Wire = Tri<String>;

    fn apply(&self, _sf: &mut SpecFile, _update: Tri<String>) -> Result<(), GateError> {
        Ok(())
    }
}

// ─── Registry under test ──────────────────────────────────────────────────────

// This registry uses `parent SpecFile` so the §4.3 auto-flip is emitted.
// It has a `status` field (required by the auto-flip guard).
// It uses `via` for both the scalar and collection fields so the order probe works.
//
// Declaration order is intentionally REVERSED (rules before title) to verify
// the macro sorts into buckets — declaration order MUST NOT determine emit order.
maskable_field! {
    parent SpecFile, input TestApplyInput {
        rules  => keyed_leaf_parse(fake_parse_fn) : Vec<FakeRuleEntry> -> rules       via FakeCollection,
        title  => scalar(required)                : FieldUpdateString  -> spec_title   via FakeScalar,
        status => scalar(required)                : FieldUpdateString  -> status       via FakeStatus,
    }
}

// ─── Helper ───────────────────────────────────────────────────────────────────

/// Build a minimal `SpecFile` with `status = Pending` and no pending rules
/// (so `maybe_flip_spec_status` will flip it to `Active`).
fn pending_spec() -> SpecFile {
    SpecFile {
        status: PatchLifecycle::Pending,
        spec_title: String::new(),
        ..SpecFile::default()
    }
}

// ─── Tests ────────────────────────────────────────────────────────────────────

/// The core order probe: scalars before collections, flip last.
///
/// Asserts `["scalar", "collection", "flip"]`.
#[test]
fn apply_all_fires_in_section_4_order() {
    clear_trace();

    let mut sf = pending_spec();

    // title = Set("x") → scalar step fires
    // rules = empty    → collection step fires (no-op but resolver called)
    // status = Unchanged → snapshot == Unchanged → auto-flip fires
    let input = TestApplyInput {
        title: FieldUpdateString {
            clear: false,
            set: Some("x".to_string()),
        },
        rules: vec![],
        status: FieldUpdateString::default(), // Unchanged
    };

    input.apply_all(&mut sf).expect("apply_all must succeed");

    let mut trace = get_trace();

    // §4.3: if auto-flip fired, sf.status changed Pending → Active.
    // We record "flip" here to complete the trace.
    if sf.status == PatchLifecycle::Active {
        trace.push("flip".to_string());
    }

    assert_eq!(trace, vec!["scalar", "collection", "flip"]);
}

/// If status is explicitly Set (not Unchanged), the auto-flip MUST be suppressed.
#[test]
fn apply_all_suppresses_flip_when_status_is_set() {
    clear_trace();

    let mut sf = pending_spec();

    let input = TestApplyInput {
        title: FieldUpdateString {
            clear: false,
            set: Some("x".to_string()),
        },
        rules: vec![],
        status: FieldUpdateString {
            clear: false,
            set: Some("active".to_string()),
        },
    };

    input.apply_all(&mut sf).expect("apply_all must succeed");

    // Auto-flip suppressed: status must NOT have been flipped by maybe_flip_spec_status.
    // (FakeStatus no-ops on apply, so sf.status remains Pending — the status field was
    // explicitly set via FakeStatus but FakeStatus is a no-op, so status stays Pending.
    // The key assertion is that the flip guard did NOT call maybe_flip_spec_status.)
    //
    // Since FakeStatus does nothing, sf.status remains Pending regardless.
    // We verify the flip guard did NOT fire by checking status remains Pending.
    assert_eq!(sf.status, PatchLifecycle::Pending);
}

/// Empty mask is rejected with `GateError::EmptyMask`.
#[test]
fn apply_all_rejects_empty_mask() {
    let mut sf = pending_spec();
    let input = TestApplyInput::default();
    let err = input.apply_all(&mut sf).unwrap_err();
    assert!(matches!(err, GateError::EmptyMask));
}

/// Declaration order is irrelevant: the macro sorts into buckets.
/// `rules` was listed BEFORE `title` in the registry, but `title` (scalar, bucket 1)
/// must fire before `rules` (collection, bucket 2).
#[test]
fn apply_all_sorts_by_bucket_not_declaration_order() {
    clear_trace();

    let mut sf = pending_spec();

    let input = TestApplyInput {
        title: FieldUpdateString {
            clear: false,
            set: Some("y".to_string()),
        },
        rules: vec![FakeRuleEntry { id: 1 }],
        status: FieldUpdateString::default(),
    };

    input.apply_all(&mut sf).expect("apply_all must succeed");

    let trace = get_trace();
    // "scalar" must appear before "collection" in the trace.
    let scalar_pos = trace
        .iter()
        .position(|s| s == "scalar")
        .expect("scalar not found");
    let collection_pos = trace
        .iter()
        .position(|s| s == "collection")
        .expect("collection not found");
    assert!(
        scalar_pos < collection_pos,
        "scalar must fire before collection; trace = {trace:?}"
    );
}

// Stub parse function referenced in `keyed_leaf_parse(fake_parse_fn)`.
// The macro stores this as a `MaskKind::KeyedLeafParse { parse_fn }` but
// the P3-T2 emitter delegates to the `via FakeCollection` resolver and
// does NOT call the parse fn directly — it is only stored for T3's
// inline-construction path.
#[allow(dead_code)]
fn fake_parse_fn(_s: &str) -> Result<FakeRuleEntry, ()> {
    Ok(FakeRuleEntry { id: 0 })
}

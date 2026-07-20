//! TDD-red test for the `maskable_field!` macro parser + emitter skeleton (P3-T1).
//!
//! This test exercises the parsing of the `maskable_field!` grammar and the
//! emission of the `#[derive(InputObject, Default)] pub struct <input_name> { ... }`
//! output.  Per the card, this is the TDD-red test: before the macro is added to
//! `catalog-macros/src/lib.rs`, this file fails with `cannot find macro maskable_field`.
//!
//! # What is tested
//!
//! 1. The macro compiles and emits a `StubPatchInput` struct.
//! 2. The emitted struct is `Default` (required by `#[graphql(default)]` in the real macro output).
//! 3. The emitted struct has a `title` field of type `StubFieldUpdateString` (the local stub
//!    standing in for `FieldUpdateString` — wire types need not be the real crate here).
//!
//! # Deliberate-break check (documented per card)
//!
//! The "break" check is manual: changing `StubFieldUpdateString` to a non-existent type
//! in the `maskable_field!` invocation below must produce `E0412` at the macro line.
//! This is NOT a trybuild snapshot (maintenance burden), matching the project's
//! deliberate-break protocol from `docs/CATALOG_MACRO_FAILURE_MODES.md`.

use async_graphql::InputObject;
use mast_internal_catalog_macros::maskable_field;
use mast_schema_write::mask::{
    field::{GateError, MaskField},
    wire::Tri,
};

// ─── Stub types ────────────────────────────────────────────────────────────────

/// Stub parent struct (the macro grammar requires naming one).
/// P3-T2 emits `impl MaskApply for StubPatchInput` which calls
/// `ScalarTitle::apply(parent, ...)`, so `StubParent` must support that call.
#[allow(dead_code)]
struct StubParent;

/// Stub resolver — unit struct that satisfies the `MaskField<StubParent>` bound
/// emitted by the P3-T2 macro expansion.
#[allow(dead_code)]
struct ScalarTitle;

impl MaskField<StubParent> for ScalarTitle {
    type Wire = Tri<String>;

    fn apply(&self, _parent: &mut StubParent, _update: Tri<String>) -> Result<(), GateError> {
        Ok(())
    }
}

/// Stub wire type standing in for `FieldUpdateString`.
///
/// Must implement `async_graphql::InputType` (via `#[derive(InputObject)]`) so the
/// emitted `StubPatchInput` can itself derive `InputObject`.  Also derives `Default`
/// so `StubPatchInput::default()` compiles.
///
/// Provides `decode()` returning `Tri<String>` so the P3-T2-emitted `apply_all`
/// can call `self.title.decode()`.
#[derive(InputObject, Default, Clone, Debug)]
pub struct StubFieldUpdateString {
    /// Tri-state clear flag.
    #[graphql(default)]
    pub clear: bool,
    /// New value to set.
    pub set: Option<String>,
}

impl StubFieldUpdateString {
    /// Decode to the canonical tri-state (mirrors `FieldUpdateString::decode`).
    pub fn decode(self) -> Tri<String> {
        match (self.clear, self.set) {
            (false, None) => Tri::Unchanged,
            (true, None) => Tri::Clear,
            (false, Some(v)) => Tri::Set(v),
            (true, Some(_)) => Tri::Conflict,
        }
    }
}

// ─── Macro invocation ──────────────────────────────────────────────────────────

// This is the verbatim invocation from the P3-T1 task card.
maskable_field! {
    parent StubParent, input StubPatchInput {
        title => scalar(required) : StubFieldUpdateString -> spec_title via ScalarTitle,
    }
}

// ─── Tests ────────────────────────────────────────────────────────────────────

#[test]
fn input_struct_exists() {
    // The macro must emit `pub struct StubPatchInput { ... }` with at least a
    // `title: StubFieldUpdateString` field.  `Default` must be derived so this
    // compiles.
    let input = StubPatchInput::default();
    // Access the emitted field — the compile check is the real assertion.
    let _ = input.title;
}

#[test]
fn emitted_struct_has_title_field() {
    // Construct with a non-default value to confirm the field exists and is
    // publicly accessible.
    let input = StubPatchInput {
        title: StubFieldUpdateString {
            clear: false,
            set: Some("hello".to_string()),
        },
    };
    assert!(input.title.set.as_deref() == Some("hello"));
}

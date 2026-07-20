//! Monomorphized `FieldUpdate*` wire types + `Tri` tri-state decode.
//!
//! # Design constraint (P2-T0 spike — DO NOT revert)
//!
//! `async-graphql`'s `#[derive(InputObject)]` does NOT work on a generic `FieldUpdate<T>` —
//! the proc-macro cannot derive `InputObject` for a concrete monomorphization at the use site.
//! Solution (ADR-015 / Part D): one concrete struct per carrier:
//!   `FieldUpdateString`     — `set: Option<String>`
//!   `FieldUpdateU32`        — `set: Option<u32>`
//!   `FieldUpdateStringList` — `set: Option<Vec<String>>`
//!
//! # Wire encoding
//!
//! Each struct is `{ clear: bool (default false), set: Option<T> }`.
//! Decode table:
//!   `(false, None)`    ⇒ `Tri::Unchanged`  (field absent from mutation input)
//!   `(true,  None)`    ⇒ `Tri::Clear`       (explicit clear, no replacement)
//!   `(false, Some(v))` ⇒ `Tri::Set(v)`      (explicit set; `Set("")` ≠ `Clear`)
//!   `(true,  Some(_))` ⇒ `Tri::Conflict`    (illegal — gate error at MaskField boundary)
//!
//! `Conflict` is surfaced (never silently resolved) — P2-T11 maps it to `GateError::ClearAndSet`.

use async_graphql::InputObject;

use crate::mask::input::BoundaryEntryInput;

// ---------------------------------------------------------------------------
// Tri — the decoded tri-state
// ---------------------------------------------------------------------------

/// Decoded state of a `FieldUpdate*` wire value.
///
/// `T` is the inner Rust type (`String`, `u32`, `Vec<String>`).
/// `Conflict` is the illegal `{clear:true, set:…}` combination — always rejected at the gate.
#[derive(Debug, Clone, PartialEq)]
pub enum Tri<T> {
    /// Field was absent from the mutation input — leave it unchanged.
    Unchanged,
    /// Field was explicitly cleared — remove or reset to default.
    Clear,
    /// Field was explicitly set to `v`. Note: `Set("")` is distinct from `Clear`.
    Set(T),
    /// Illegal: both `clear:true` and `set:…` were supplied simultaneously.
    Conflict,
}

// ---------------------------------------------------------------------------
// Monomorphized InputObject structs
// ---------------------------------------------------------------------------

/// Wire encoding for an optional/required `String` field.
///
/// GraphQL shape: `input FieldUpdateString { clear: Boolean! = false, set: String }`.
#[derive(InputObject, Default, Clone, Debug)]
pub struct FieldUpdateString {
    /// If `true`, the field should be cleared (set to absent/default).
    #[graphql(default)]
    pub clear: bool,
    /// The new value to set. Mutually exclusive with `clear: true`.
    pub set: Option<String>,
}

impl FieldUpdateString {
    /// Decode the wire value into the canonical tri-state.
    ///
    /// See module-level doc for the full decode table.
    pub fn decode(self) -> Tri<String> {
        match (self.clear, self.set) {
            (false, None) => Tri::Unchanged,
            (true, None) => Tri::Clear,
            (false, Some(v)) => Tri::Set(v),
            (true, Some(_)) => Tri::Conflict,
        }
    }
}

/// Wire encoding for an optional/required `u32` field (e.g. `version`).
///
/// GraphQL shape: `input FieldUpdateU32 { clear: Boolean! = false, set: Int }`.
#[derive(InputObject, Default, Clone, Debug)]
pub struct FieldUpdateU32 {
    /// If `true`, the field should be cleared.
    #[graphql(default)]
    pub clear: bool,
    /// The new value to set. Mutually exclusive with `clear: true`.
    pub set: Option<u32>,
}

impl FieldUpdateU32 {
    /// Decode the wire value into the canonical tri-state.
    pub fn decode(self) -> Tri<u32> {
        match (self.clear, self.set) {
            (false, None) => Tri::Unchanged,
            (true, None) => Tri::Clear,
            (false, Some(v)) => Tri::Set(v),
            (true, Some(_)) => Tri::Conflict,
        }
    }
}

/// Wire encoding for an optional `Vec<String>` field (e.g. `dependsOn`, `boundaryIn`).
///
/// GraphQL shape: `input FieldUpdateStringList { clear: Boolean! = false, set: [String!] }`.
#[derive(InputObject, Default, Clone, Debug)]
pub struct FieldUpdateStringList {
    /// If `true`, the list should be cleared.
    #[graphql(default)]
    pub clear: bool,
    /// The new list to set. Mutually exclusive with `clear: true`.
    pub set: Option<Vec<String>>,
}

impl FieldUpdateStringList {
    /// Decode the wire value into the canonical tri-state.
    pub fn decode(self) -> Tri<Vec<String>> {
        match (self.clear, self.set) {
            (false, None) => Tri::Unchanged,
            (true, None) => Tri::Clear,
            (false, Some(v)) => Tri::Set(v),
            (true, Some(_)) => Tri::Conflict,
        }
    }
}

/// Wire encoding for a multiline-preserving boundary direction-replace
/// (`boundaryIn` / `boundaryOut`).
///
/// Unlike [`FieldUpdateStringList`] (which carries bare `[String!]` and loses
/// `BoundaryEntry.multiline` on a list-replace), this wire carries a list of
/// structured [`BoundaryEntryInput`] elements so pipe-block (`| body`) entries
/// round-trip byte-identically on a whole-list replace.
///
/// GraphQL shape:
/// `input FieldUpdateBoundaryList { clear: Boolean! = false, set: [BoundaryEntryInput!] }`.
#[derive(InputObject, Default, Clone, Debug)]
pub struct FieldUpdateBoundaryList {
    /// If `true`, the direction's entries should be cleared.
    #[graphql(default)]
    pub clear: bool,
    /// The new structured entry list to set. Mutually exclusive with `clear: true`.
    pub set: Option<Vec<BoundaryEntryInput>>,
}

impl FieldUpdateBoundaryList {
    /// Decode the wire value into the canonical tri-state.
    pub fn decode(self) -> Tri<Vec<BoundaryEntryInput>> {
        match (self.clear, self.set) {
            (false, None) => Tri::Unchanged,
            (true, None) => Tri::Clear,
            (false, Some(v)) => Tri::Set(v),
            (true, Some(_)) => Tri::Conflict,
        }
    }
}

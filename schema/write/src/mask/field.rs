//! `MaskField<Parent>` trait and `GateError` — the resolver boundary (P2-T7).
//!
//! # Design contract (S2/S5 from swarm-execution-guide §3)
//!
//! `MaskField<Parent>` is the single resolver abstraction: a struct that knows HOW to
//! apply one field's merge strategy against a concrete parent AST node.  The `Parent` type
//! owns the set (e.g. `SpecFile` owns `rules: Vec<Rule>`); `Wire` is the decoded tri-state
//! payload the GraphQL wire produces.  The body-internal focus type (`To`) is NEVER a free
//! type parameter on the trait — it is an implementation detail of each resolver.
//!
//! `GateError` is the boundary-level error that resolver `apply` methods return.  It projects
//! into a typed `Finding` at the `MutationRoot` boundary (P2-T12).
//!
//! **Note:** This module is proven against FAKE parent structs in the crate's integration
//! tests (`schema/write/tests/it.rs`). The parametricity guarantee ("theorems for free")
//! means a green test against `FakeParent` is strong evidence for the real `SpecFile` carrier.

use mast_manager_core::patch::{PatchError, PatchParseError};
use thiserror::Error;

// ─── EntryFault ──────────────────────────────────────────────────────────────

/// Distinguishes the two illegal entry shapes for keyed-leaf collections.
///
/// - `KeyOnly` — the entry has an id but neither a body nor a `delete:true` flag.
/// - `DeleteWithBody` — the entry simultaneously supplies a body AND sets `delete:true`.
///
/// Both are wire-level gate errors, not parse errors: the wire reached us in a structurally
/// legal form that violates the collection's update contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryFault {
    /// The entry supplied only a key (id) with no body text and `delete: false`.
    KeyOnly,
    /// The entry supplied body text AND `delete: true` — mutually exclusive.
    DeleteWithBody,
}

impl std::fmt::Display for EntryFault {
    /// Human-readable prose for each fault. `GateError::Entry`'s `#[error(...)]`
    /// renders this via `{kind}` (not `{kind:?}`) so the user-facing message
    /// explains the violation instead of leaking the raw Debug variant name
    /// (`DeleteWithBody` / `KeyOnly`) into stderr (ASCIIGATE / POLISH-3 debris class).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EntryFault::KeyOnly => {
                f.write_str("entry supplies only a key (id) with no body text and delete:false")
            }
            EntryFault::DeleteWithBody => {
                f.write_str("entry supplies both body text and delete:true")
            }
        }
    }
}

// ─── GateError ───────────────────────────────────────────────────────────────

/// Errors that a `MaskField::apply` call can return.
///
/// Lives in `mast-schema-write`; projects into the typed `Finding` at the
/// `MutationRoot` boundary (P2-T12, seam S5).
///
/// All variants derive `thiserror::Error` (repo convention: M29 migration).
#[derive(Debug, Error)]
pub enum GateError {
    /// A required field (e.g. `title`, `version`) received a `Clear` update.
    /// Required fields cannot be cleared; use `Set` with a new value instead.
    #[error("field {field:?} is required and cannot be cleared")]
    ClearRequired { field: &'static str },

    /// A required scalar field received `Set("")` or `Set("  ")` (empty/whitespace).
    /// An empty or whitespace-only value is structurally equivalent to clearing the field
    /// (the formatter will omit the line), which would corrupt the spec on disk.
    /// Use a non-empty, non-whitespace value instead.
    #[error(
        "field {field:?} is required and must not be empty or whitespace-only; \
         supply a non-empty value"
    )]
    EmptyRequired { field: &'static str },

    /// A keyed-leaf collection entry violated the update contract (see `EntryFault`).
    #[error("collection {coll:?} entry fault: {kind}")]
    Entry {
        coll: &'static str,
        kind: EntryFault,
    },

    /// A field received both `clear: true` AND a `set` value simultaneously.
    /// These are mutually exclusive on the wire (`FieldUpdate*` struct).
    #[error("field {field:?}: clear and set are mutually exclusive")]
    ClearAndSet { field: &'static str },

    /// The compliance resolver rejected the update (e.g. attempted to roll back
    /// a compliance ratchet to a lower state).
    #[error("compliance: {0}")]
    Compliance(String),

    /// A parse error while parsing rule/invariant/define/boundary text from the wire.
    /// Propagated from `mast_manager_core::patch::PatchParseError`.
    #[error("parse: {0}")]
    Parse(#[from] PatchParseError),

    /// A patch application error from the manager-core apply layer.
    /// Propagated from `mast_manager_core::patch::PatchError`.
    #[error("apply: {0}")]
    Apply(#[from] PatchError),

    /// The entire mask was empty (every field was `Unchanged`).
    /// At least one field must carry a `Clear` or `Set` update.
    #[error("mask is empty -- supply at least one field to patch")]
    EmptyMask,
}

// ─── GateError projections ───────────────────────────────────────────────────

impl GateError {
    /// Stable machine-readable code for this error variant.
    ///
    /// The `match` is exhaustive with no wildcard: adding a new variant
    /// requires a code here too (totality check at compile time).
    pub fn code(&self) -> &'static str {
        match self {
            GateError::ClearRequired { .. } => "gate/clear-required",
            GateError::EmptyRequired { .. } => "gate/empty-required",
            GateError::Entry { .. } => "gate/entry-key-only",
            GateError::ClearAndSet { .. } => "gate/clear-and-set",
            GateError::Compliance(_) => "gate/compliance",
            GateError::Parse(_) => "gate/parse",
            GateError::Apply(_) => "gate/apply",
            GateError::EmptyMask => "gate/empty-mask",
        }
    }

    /// Entry-level context for variants that carry collection or field context.
    ///
    /// - `ClearRequired { field }` → `Some(field)`
    /// - `Entry { coll, .. }` → `Some(coll)`
    /// - `ClearAndSet { field }` → `Some(field)`
    /// - All others → `None`
    pub fn entry_context(&self) -> Option<&'static str> {
        match self {
            GateError::ClearRequired { field } => Some(field),
            GateError::EmptyRequired { field } => Some(field),
            GateError::Entry { coll, .. } => Some(coll),
            GateError::ClearAndSet { field } => Some(field),
            GateError::Compliance(_)
            | GateError::Parse(_)
            | GateError::Apply(_)
            | GateError::EmptyMask => None,
        }
    }
}

// ─── MaskField<Parent> trait ─────────────────────────────────────────────────

/// One field's merge strategy against a concrete parent AST node.
///
/// # Contract (seam S2, swarm-execution-guide §3)
///
/// ```text
/// pub trait MaskField<Parent> {
///     type Wire;
///     fn apply(&self, parent: &mut Parent, update: Self::Wire) -> Result<(), GateError>;
/// }
/// ```
///
/// - `Parent` is the AST root that **owns the set** (`SpecFile`, `MarchFile`, `MtypesFile`).
///   Using `&mut Parent` is load-bearing: upsert-into a keyed collection and tombstone both
///   need parent ownership.
/// - `Wire` is the decoded tri-state payload: an enum such as `Tri<String>` produced by the
///   wire decode step (P2-T6 `mask::wire`).
/// - The body-internal focus type (`To`) is NEVER a free type param on this trait.  It is an
///   implementation detail of each resolver struct.  (A free `<From, To>` lens would require
///   GATs/HKT; the four concrete resolver kinds don't need it.)
///
/// # Implementors (will be added in P2-T8/T9/T10)
///
/// - `ScalarField` / `VersionField` — required scalars (`title`, `version`); `Clear` ⇒ gate.
/// - `OptionalHeaderField` — optional extension headers; delegates to `Patch::HeaderSet`.
/// - `KeyedLeafCollection<P, K, To>` — rules/invariants/defines/components/edges (P2-T9).
/// - `BoundaryDirectionReplace` — `boundaryIn`/`boundaryOut` replace-lists (P2-T9).
/// - `ComplianceField` — structured compliance ratchet (P2-T10).
pub trait MaskField<Parent> {
    /// The decoded tri-state wire payload for this field.
    ///
    /// Typically one of the `Tri<T>` variants produced by `mask::wire::FieldUpdate*::decode`.
    type Wire;

    /// Apply the wire update to the parent in-place.
    ///
    /// Returns `Ok(())` on success (including `Unchanged`, which is a no-op).
    /// Returns `Err(GateError)` if the update violates the field's merge contract.
    fn apply(&self, parent: &mut Parent, update: Self::Wire) -> Result<(), GateError>;
}

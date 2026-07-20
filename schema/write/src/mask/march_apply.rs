#![forbid(unsafe_code)]
//! `apply_all` implementations for `MarchPatchInput` and `MtypesPatchInput`.
//!
//! The `maskable_field!` macro's `impl MaskApply` emission is gated to
//! `parent == SpecFile` (the §4.3 auto-flip is SpecFile-only).  For
//! `.march`/`.mtypes` parents we write the merge orchestrator by hand: the
//! shape is simpler (just keyed-leaf collections, no scalars, no auto-flip).
//!
//! P5-T3 seam contract:
//! - `MarchPatchInput::apply_all(self, mf: &mut MarchFile) -> Result<(), GateError>`
//! - `MtypesPatchInput::apply_all(self, mf: &mut MtypesFile) -> Result<(), GateError>`
//!
//! Both methods:
//! 1. Reject an all-empty mask with `GateError::EmptyMask`.
//! 2. Apply keyed-leaf collections in declaration order (components → edges;
//!    edge_types → component_types).
//! 3. Short-circuit on the first gate error (`?` propagation).

use mast_manager_core::patch::{MarchFile, MtypesFile};

use crate::mask::field::{GateError, MaskField};
use crate::mask::registry::{
    ComponentTypesCollection, ComponentsCollection, EdgeTypesCollection, EdgesCollection,
    MarchPatchInput, MtypesPatchInput,
};
use crate::mask::resolvers::headers::HeadersCollection;

// ─── MarchPatchInput::apply_all ───────────────────────────────────────────────

impl MarchPatchInput {
    /// Apply the march mask to `mf` — headers, then keyed-leaf collections in
    /// declaration order.
    ///
    /// Rejects an all-empty mask with `GateError::EmptyMask`.
    /// Short-circuits on the first gate error (no internal rollback — caller
    /// holds the transient).
    pub fn apply_all(self, mf: &mut MarchFile) -> Result<(), GateError> {
        // Empty-mask guard: every Vec field must be empty for the mask to carry
        // no intent.
        if self.components.is_empty() && self.edges.is_empty() && self.headers.is_empty() {
            return Err(GateError::EmptyMask);
        }

        // Apply generic extension headers first (header phase — Card 2.2-pre).
        if !self.headers.is_empty() {
            HeadersCollection.apply(mf, self.headers)?;
        }

        // Apply components next (keyed-leaf parse).
        if !self.components.is_empty() {
            ComponentsCollection.apply(mf, self.components)?;
        }

        // Apply edges next.
        if !self.edges.is_empty() {
            EdgesCollection.apply(mf, self.edges)?;
        }

        Ok(())
    }
}

// ─── MtypesPatchInput::apply_all ──────────────────────────────────────────────

impl MtypesPatchInput {
    /// Apply the mtypes mask to `mf` — headers, then keyed-leaf collections in
    /// declaration order.
    ///
    /// Rejects an all-empty mask with `GateError::EmptyMask`.
    pub fn apply_all(self, mf: &mut MtypesFile) -> Result<(), GateError> {
        // Empty-mask guard.
        if self.edge_types.is_empty() && self.component_types.is_empty() && self.headers.is_empty()
        {
            return Err(GateError::EmptyMask);
        }

        // Apply generic extension headers first (header phase — Card 2.2-pre).
        if !self.headers.is_empty() {
            HeadersCollection.apply(mf, self.headers)?;
        }

        // Apply edge_types next.
        if !self.edge_types.is_empty() {
            EdgeTypesCollection.apply(mf, self.edge_types)?;
        }

        // Apply component_types next.
        if !self.component_types.is_empty() {
            ComponentTypesCollection.apply(mf, self.component_types)?;
        }

        Ok(())
    }
}

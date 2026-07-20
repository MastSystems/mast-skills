//! Scalar and optional-header `MaskField` resolvers (P2-T8).
//!
//! # Owned types
//! - `ScalarField` — required string scalar (e.g. `title`). `Clear` is a gate error.
//! - `VersionField` — required u32 scalar (`version`). `Clear` is a gate error.
//! - `OptionalHeaderField` — optional extension header (e.g. `design`, `plan`, `owner`).
//!   Delegates to the already-tested `Patch::HeaderSet::apply` (R27 key/value validation
//!   lives there — do NOT re-implement it here).
//!
//! # Build-topology note
//! `SpecFile` and `HeaderField` are reached via `mast_manager_core::patch::{SpecFile, HeaderField}`
//! re-exports — NOT via a direct `mast-lang-ast` edge (build-topology: schema-write only
//! depends on `mast-manager-core` for AST types, per the re-export contract in patch.rs).

use mast_manager_core::patch::{Patch, SpecFile};

use crate::mask::field::{GateError, MaskField};
use crate::mask::wire::Tri;

// ─── ScalarField ─────────────────────────────────────────────────────────────

/// Required string scalar field (e.g. `title`, `status`).
///
/// `Clear` is a gate error — required fields cannot be cleared.
/// `Set(v)` calls the provided setter closure.
/// `Unchanged` is a no-op.
/// `Conflict` (clear+set) is a gate error.
pub struct ScalarField {
    /// Human-readable field name, used in `GateError` messages.
    pub field: &'static str,
    /// Setter closure that writes the new value into the parent.
    pub set: fn(&mut SpecFile, String),
}

impl MaskField<SpecFile> for ScalarField {
    type Wire = Tri<String>;

    fn apply(&self, sf: &mut SpecFile, update: Tri<String>) -> Result<(), GateError> {
        match update {
            Tri::Unchanged => Ok(()),
            Tri::Set(v) => {
                // Required scalars must not be set to an empty or whitespace-only value.
                // An empty value causes the formatter to omit the line entirely, which
                // corrupts the spec on disk (the write gate does NOT catch this because
                // empty title/status is valid AST — only invalid at lint time).
                // Mirror the `apply_header_set` guard in manager-core/src/patch.rs.
                if v.trim().is_empty() {
                    return Err(GateError::EmptyRequired { field: self.field });
                }
                (self.set)(sf, v);
                Ok(())
            }
            Tri::Clear => Err(GateError::ClearRequired { field: self.field }),
            Tri::Conflict => Err(GateError::ClearAndSet { field: self.field }),
        }
    }
}

// ─── VersionField ─────────────────────────────────────────────────────────────

/// Required u32 scalar field (`version`).
///
/// `Clear` is a gate error — `version` is a required field.
/// `Set(v)` sets `sf.version = Some(v)`.
/// `Unchanged` is a no-op.
/// `Conflict` (clear+set) is a gate error.
pub struct VersionField;

impl MaskField<SpecFile> for VersionField {
    type Wire = Tri<u32>;

    fn apply(&self, sf: &mut SpecFile, update: Tri<u32>) -> Result<(), GateError> {
        match update {
            Tri::Unchanged => Ok(()),
            Tri::Set(v) => {
                sf.version = Some(v);
                Ok(())
            }
            Tri::Clear => Err(GateError::ClearRequired { field: "version" }),
            Tri::Conflict => Err(GateError::ClearAndSet { field: "version" }),
        }
    }
}

// ─── OptionalHeaderField ─────────────────────────────────────────────────────

/// Optional extension header field (e.g. `design`, `plan`, `owner`).
///
/// Delegates to `Patch::HeaderSet::apply` for all mutations — the R27 key/value
/// validation (core-key reject, charset check, no-newline check) lives there and
/// must NOT be re-implemented here.
///
/// - `Unchanged` → no-op.
/// - `Set(v)` → upsert the header (create or replace in place).
/// - `Clear` → remove the header (idempotent if absent).
/// - `Conflict` → gate error (`ClearAndSet`).
pub struct OptionalHeaderField {
    /// The extension header key (e.g. `"design"`, `"plan"`, `"owner"`).
    pub key: &'static str,
}

impl MaskField<SpecFile> for OptionalHeaderField {
    type Wire = Tri<String>;

    fn apply(&self, sf: &mut SpecFile, update: Tri<String>) -> Result<(), GateError> {
        let value: Option<String> = match update {
            Tri::Unchanged => return Ok(()),
            Tri::Set(v) => Some(v),
            Tri::Clear => None,
            Tri::Conflict => return Err(GateError::ClearAndSet { field: self.key }),
        };
        // Delegate to the already-tested Patch::HeaderSet arm — R27 validation lives here.
        Patch::HeaderSet {
            key: self.key.to_string(),
            value,
        }
        .apply(sf)
        .map_err(GateError::Apply)
    }
}

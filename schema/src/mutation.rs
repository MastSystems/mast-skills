//! GraphQL mutation input and output types for the spec mutation surface.
//!
//! Per `presentation-layer` R4 `mutation_handler` and R7 `schema_no_manager`:
//! the input types now live in `mast-schema-write` alongside `MutationRoot`
//! (HARD-1).  This module re-exports them so any remaining
//! `mast_schema::mutation::*` import paths continue to resolve.

// The output envelope lives in mast-schema-export to break the
// schema-read / schema-write circular dep. Re-export it here so existing
// `mast_schema::mutation::MutationResult` imports in serve/ still resolve.
pub use mast_schema_export::MutationResult;

// Full-content write input types — now defined in mast-schema-write alongside
// the resolvers that consume them (HARD-1 / ADR-016 one-schema-surface).
pub use mast_schema_write::{CreateSpecInput, DeleteSpecInput, WriteSpecInput};

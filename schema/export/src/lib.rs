#![forbid(unsafe_code)]

//! Consumer-facing re-exports from the mast-schema crate split.
//!
//! `mast-schema-export` holds the leaf types shared across the read and write
//! sub-crates: scalar enums (`Lifecycle`, `Direction`, `EdgeKind`, `SourcePos`,
//! `FacetFilter`) and the mutation output envelope (`MutationResult`).
//!
//! Downstream crates (`mast-schema-read`, `mast-schema-write`, `mast-schema`)
//! depend on this crate; the facade re-exports everything wholesale so existing
//! `mast_schema::Direction` / `mast_schema::MutationResult` imports continue
//! to resolve unchanged.
//!
//! Per `build-topology` v13 R15: NO manager, NO catalog, NO inspect edge.

mod mutation_result;
mod scalars;

pub use mutation_result::{BaselineMismatch, Finding, MutationResult, Severity};
pub use scalars::{Direction, EdgeKind, FacetFilter, Lifecycle, SourcePos};

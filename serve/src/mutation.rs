//! Mutation resolver module — DELETED (HARD-1 / ADR-016).
//!
//! The serve daemon's local `MutationRoot` has been migrated to the facade
//! `mast_schema_write::MutationRoot`.  All write verbs (`patchSpec`,
//! `writeSpec`, `createSpec`, `deleteSpec`) now live there, and serve uses
//! `mast_schema::CorpusSchema` (= `Schema<QueryRoot, MutationRoot, EmptySubscription>`)
//! via `build_serve_schema()` which delegates to `mast_schema::build_schema()`.
//!
//! This file is kept as a tombstone to aid history readers.
//! It contains no public symbols.

#![forbid(unsafe_code)]

//! Manager-core: the pure write/patch/pipeline modules of the manager layer.
//!
//! This crate carries the persistence-free portion of `mast-manager`: the
//! `Patch` ADT (`patch`), the validate→format→write→link pipeline
//! (`pipeline`), and the file-creating entry points (`write`). None of these
//! modules touch redb, tokio, or the in-process Mutex write path — that
//! coupling stays in `mast-manager` (`apply`, `dispatch`, the `Repository`
//! envelope).
//!
//! Splitting these out lets `mast-cli` (and the serve resolver) call the pure
//! spec-write surface without dragging the async/transact closure machinery
//! into the client's dependency closure (ADR-009, `build-topology`).

pub mod patch;
pub mod pipeline;
pub mod write;

#![forbid(unsafe_code)]

//! Core types for content-addressed aggregate-root persistence.
//!
//! Each aggregate root implements `Entity` to expose its identity and a
//! deterministic `ContentHash`. The DAOs in `mast-persist` use these to
//! populate the `spec_objects` and `snapshot_entries` tables without needing
//! to know anything about the concrete payload shape.

use std::fmt;
use std::hash::Hash;

// `KeyedEnum` trait is implemented on `EntityKind` by the `str_enum!` macro.

// ── ContentHash ───────────────────────────────────────────────────────────────

/// Opaque content fingerprint over an entity and all its children.
///
/// Equal hashes mean equal content. Used to skip redundant object writes —
/// if the hash already exists in `spec_objects`, the `INSERT OR IGNORE` is
/// a no-op and the row is shared across snapshots.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct ContentHash(pub u64);

// ── EntityKind ────────────────────────────────────────────────────────────────

/// Discriminant for the `entity_kind` column in SQL tables.
///
/// One variant per aggregate root. Child entity kinds (Rule, Ref, …) are
/// owned by their root and are never persisted independently.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum EntityKind {
    /// A `.mspec` file and all its children (rules, refs, targets, …).
    Spec,
    /// A `.march` domain file and its components and connections.
    Domain,
    /// A `.mtypes` edge-type vocabulary entry (leaf — no children).
    EdgeType,
    /// A `.mtypes` component-type vocabulary entry (leaf — no children).
    ComponentType,
}

mast_internal_convert::str_enum! {
    impl EntityKind {
        Spec => "spec",
        Domain => "domain",
        EdgeType => "edge_type",
        ComponentType => "component_type",
    }
    strict(());
}

// ── Entity ────────────────────────────────────────────────────────────────────

/// A type that can be persisted as a content-addressed aggregate root.
///
/// Implementing types are the sole persistence unit for their aggregate:
/// they own their children, hash them, and hand the whole thing to a DAO.
pub trait Entity: Clone + 'static {
    /// Logical identity — stable across commits, unique within the entity kind.
    type Id: Clone + Eq + Hash + fmt::Debug + fmt::Display + 'static;

    /// Discriminant used for SQL routing.
    const KIND: EntityKind;

    fn entity_id(&self) -> Self::Id;

    /// Deterministic hash over this entity and all its children.
    fn content_hash(&self) -> ContentHash;
}

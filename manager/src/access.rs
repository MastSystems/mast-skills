//! Sealed access-control markers for [`Repository`].
//!
//! The sealed trait `Access` cannot be implemented outside this crate because
//! `mod sealed` is private. This prevents callers from forging new access
//! levels.
//!
//! Implements manager-layer R1 (sealed trait + markers),
//! R2 (PhantomData-gated Repository), R4 (pub(crate) persist on ReadWrite),
//! and R5 (one-way downgrade, no upcast).

/// Private module that seals the `Access` trait.
///
/// `Access` has no methods; it exists solely as a type-level marker.
/// Because `mod sealed` is private, no code outside this crate can
/// implement `Access` — satisfying manager-layer R1 `sealed_module`.
pub(crate) mod sealed {
    /// Compile-time marker for repository access levels.
    ///
    /// Implementors: [`super::ReadOnly`] and [`super::ReadWrite`].
    /// No methods — this is a pure phantom bound (R1 `no_methods`).
    pub trait Access: Send + Sync + 'static {}
}

/// Marker that restricts a [`Repository`] to read-only methods.
///
/// `Repository<ReadOnly>` does not expose `persist` or any write surface.
/// Satisfies manager-layer R1 `read_only_marker`.
pub struct ReadOnly;

/// Marker that grants a [`Repository`] both read and write access.
///
/// `Repository<ReadWrite>` exposes `persist` (pub(crate)) and the
/// `reader()` downgrade method. Satisfies R1 `read_write_marker`.
pub struct ReadWrite;

impl sealed::Access for ReadOnly {}
impl sealed::Access for ReadWrite {}

//! Concrete `MaskField` resolvers — one struct per field-merge strategy.
//!
//! Module ownership per swarm card (integrator merges the overlapping mod-decls):
//!   P2-T8  → `scalar`     (ScalarField / VersionField / OptionalHeaderField)
//!   P2-T9  → `keyed`      (KeyedLeafCollection<P,K,To> + LeafEntry<K>)
//!   P2-T9  → `boundary`   (BoundaryDirectionReplace[Structured])
//!   P2-T10 → `compliance` (ComplianceField + the ratchet gate)
//!   2.2-pre → `headers`   (HeadersCollection — generic ext-header keyed-leaf, all 3 kinds)

pub mod boundary;
pub mod compliance;
pub mod headers;
pub mod keyed;
pub mod scalar;

pub use boundary::{BoundaryDirectionReplace, BoundaryDirectionReplaceStructured};
pub use compliance::{CertAction, CertActionKind, ComplianceField, ComplianceWire};
pub use headers::{apply_header_entries, HeadersCollection};
pub use keyed::{KeyedLeafCollection, LeafBody, LeafEntry, LeafSource};
pub use scalar::{OptionalHeaderField, ScalarField, VersionField};

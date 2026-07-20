//! OrgPolicy trait and policy injection mechanism.
//!
//! Implements manager-layer R11 (OrgPolicy trait), R12 (Vec<Box<dyn OrgPolicy>>
//! injection), and R13 (config-loaded policies).

use crate::Mutation;
use mast_lint_export::Result as Finding;
use mast_store::{Corpus, Indexed};

/// Cross-cutting validation policy that applies to every mutation.
///
/// Implementors provide per-organisation business rules that must hold
/// for any spec mutation. Policies are injected at construction time
/// as a `Vec<Box<dyn OrgPolicy>>` (R12 `vec_of_boxed`).
///
/// Satisfies manager-layer R11 (`send_sync`, `name_method`, `check_method`,
/// `cross_cutting`).
pub trait OrgPolicy: Send + Sync {
    /// A stable identifier for this policy, used in diagnostic messages.
    ///
    /// Satisfies R11 `name_method`.
    fn name(&self) -> &str;

    /// Validate a mutation against the current corpus state.
    ///
    /// Returns zero or more findings at any severity level. An empty
    /// `Vec` means the policy passes.
    ///
    /// Satisfies R11 `check_method`. The method is generic over the entity
    /// type via the erased `Mutation` wrapper (R11 `cross_cutting`).
    fn check(&self, mutation: &Mutation, corpus: &Corpus<Indexed>) -> Vec<Finding>;
}

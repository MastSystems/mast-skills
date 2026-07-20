#![forbid(unsafe_code)]

//! GraphQL read/query side of the mast schema split.
//!
//! `mast-schema-read` owns `QueryRoot` and all read resolvers. It depends on
//! `mast-schema-export` (scalar types + `MutationResult`), `mast-store`, and
//! `mast-inspect` for the corpus/projection layer.
//!
//! Per `build-topology` v13 R15: this crate MUST NOT depend on
//! `mast-manager-core` or `mast-manager`. The CQRS boundary is enforced by the
//! RT-2a archtest (`schema_read_no_manager_edge`).

use std::sync::Arc;

pub mod gov;
pub mod ids;
pub mod l6;
pub mod l7;
pub mod lintfmt;
pub mod patterns;
pub mod query;
pub mod stats;

pub use gov::{Constitution, ConstitutionTier, DomainGovernance};
pub use ids::{ComponentId, DomainId, RuleRef, SpecIdGql};
pub use l6::{Component, Connection, Domain, EdgeDebt, EdgeType, EdgeTypeAttr};
pub use l7::{Define, Inbound, Invariant, Rule, Spec};
pub use lintfmt::{LintCheckResult, LintFinding, LintSeverity};
pub use patterns::PatternMatch;
pub use query::QueryRoot;
pub use stats::Stats;

/// The linked-spec AST map injected into the GraphQL context so the
/// `Query.graduate` resolver can reach the live `Spec<Linked>` it needs.
///
/// Defined here in `mast-schema-read` because `QueryRootGraduate` (in
/// `query.rs`) must be able to pull it from the request context. The facade
/// (`mast-schema`) re-exports it so existing `mast_schema::GraduateContext`
/// imports continue to resolve unchanged.
///
/// See `mast_schema::GraduateContext` docs for the full rationale.
#[derive(Clone)]
pub struct GraduateContext(pub Arc<mast_inspect::GraduateInputs>);

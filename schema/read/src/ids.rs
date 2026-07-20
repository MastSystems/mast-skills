#![forbid(unsafe_code)]

//! Typed identifier scalars used as field arguments.
//!
//! Per `projection-schema` R4 / `no_field_args_other_than_id_and_cursor`,
//! field arguments are restricted to these identifier types plus the
//! relay-style pagination cursor primitives. The schema lint test
//! (`schema/tests/no_generic_args.rs`) enumerates this closed set when
//! verifying that no field accepts a filter / where / predicate-shaped
//! argument.

use async_graphql::scalar;
use mast_store::SpecId;
use serde::{Deserialize, Serialize};

/// Identifier for an L7 spec — wraps the spec stem (filename without `.mspec`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SpecIdGql(pub String);

scalar!(SpecIdGql);

impl From<&str> for SpecIdGql {
    fn from(s: &str) -> Self {
        SpecIdGql(s.to_string())
    }
}

impl From<String> for SpecIdGql {
    fn from(s: String) -> Self {
        SpecIdGql(s)
    }
}

/// Project a GraphQL-side `SpecIdGql` scalar into the data-plane `SpecId`.
/// Mirrors the `From<String> for SpecId` impl on the AST side; the
/// `register_catalog_entries!` macro relies on this `Into` chain when
/// emitting the `From<*Input> for *Args` body for typed-args catalog entries
/// whose `Args` field is `Option<SpecId>` (e.g. `SpecsArgs::spec`).
impl From<SpecIdGql> for SpecId {
    fn from(v: SpecIdGql) -> Self {
        SpecId::from(v.0)
    }
}

/// Identifier for an L7 rule pinned to its spec — encoded as `"spec.R<n>"`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RuleRef(pub String);

scalar!(RuleRef);

impl RuleRef {
    pub fn parse(&self) -> Option<(String, u32)> {
        let dot_r = self.0.rfind(".R")?;
        let spec = self.0[..dot_r].to_string();
        let n: u32 = self.0[dot_r + 2..].parse().ok()?;
        Some((spec, n))
    }
}

/// Identifier for an L6 component — encoded as `"domain/name"`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ComponentId(pub String);

scalar!(ComponentId);

impl ComponentId {
    pub fn parse(&self) -> Option<(String, String)> {
        let (d, n) = self.0.split_once('/')?;
        Some((d.to_string(), n.to_string()))
    }
}

/// Project a `"domain/name"` string into a `ComponentId` scalar. The
/// `register_catalog_entries!` macro's collect helper uses this `Into`
/// chain when projecting `mast_store::catalog::Connected`'s
/// `Vec<String>` output (each element a `"domain/name"` form) into the
/// GraphQL `Vec<ComponentId>` wire shape.
impl From<String> for ComponentId {
    fn from(s: String) -> Self {
        ComponentId(s)
    }
}

/// Identifier for an L6 domain — wraps the `.march` file's `spec:` value.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DomainId(pub String);

scalar!(DomainId);

/// Project a GraphQL-side `DomainId` scalar into the data-plane `SpecId`.
/// A `DomainId` wraps the `spec:` value of a `.march` file, which is itself
/// a `SpecId` value. The `register_catalog_entries!` macro relies on this
/// `Into` chain when emitting the `From<DomainInput> for DomainArgs` body
/// (whose `id` field is typed as `SpecId`).
impl From<DomainId> for SpecId {
    fn from(v: DomainId) -> Self {
        SpecId::from(v.0)
    }
}

/// Build a `DomainId` directly from a raw spec-id string. Mirrors
/// `From<String> for ComponentId`: the `register_catalog_entries!` collect
/// helper relies on this `Into` chain when projecting the
/// `mast_store::catalog::DomainImports` / `DomainImporters` `Vec<String>`
/// outputs (each element a bare domain spec id) into the GraphQL
/// `Vec<DomainId>` wire shape.
impl From<String> for DomainId {
    fn from(s: String) -> Self {
        DomainId(s)
    }
}

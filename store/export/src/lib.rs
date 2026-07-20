#![forbid(unsafe_code)]

use mast_internal_graph_core::{
    CiteData, DefineData, DepData, ExtData, InvariantData, RefData, RuleData, SpecData, TargetData,
};
use serde::Serialize;
use std::collections::HashMap;
use std::fmt;

pub use mast_internal_catalog_core::CatalogEntry;
pub use mast_internal_graph_core::{
    ChildNodeId, CiteTargetKind, ComponentData, ComponentTypeData, ComposesData, ConnectionData,
    ConnectionDebt, CrossLayerLink, Direction, DomainData, EdgeTypeData, FileLinkData, FileRefPath,
    NodeId, RootNodeId,
};
pub use mast_lang_ast::{Lifecycle, SpecId};
pub use mast_lint_export::Result as LoadIssue;

pub type SpecRecord = SpecData;
pub type RuleRecord = RuleData;
pub type RefRecord = RefData;
pub type TargetRecord = TargetData;
pub type DepRecord = DepData;
pub type DefRecord = DefineData;
pub type InvRecord = InvariantData;
pub type ExtRecord = ExtData;
pub type CiteRecord = CiteData;

/// A single `uses { component:X } from <domain>` import declared by a `.march`
/// domain. Carries the domain the component is imported *from* and the imported
/// component name. Produced by [`Corpus::domain_imports`] and lives here (rather
/// than being reconstructed from cross-domain edges) so every projection reads
/// the declared `uses` relationship directly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DomainImport {
    /// The domain the component is imported from (`uses { ... } from <domain>`).
    pub source_domain: SpecId,
    /// The imported component name (the `component:X` entry).
    pub component: String,
}

/// The reverse view of [`DomainImport`]: a domain that imports one of *this*
/// domain's components via a `uses { component:X } from <this-domain>` clause.
/// Produced by [`Corpus::domain_importers`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DomainImporter {
    /// The domain declaring the `uses` clause.
    pub importer_domain: SpecId,
    /// Which of this domain's components the importer pulls in.
    pub component: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FacetSel {
    All,
    BySpec(SpecId),
    ByStatus(Lifecycle),
    ByFile(String),
    ByFilePrefix(String),
    ByName(String),
    Search(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilterError {
    MutuallyExclusive {
        subcommand: &'static str,
        flags: Vec<&'static str>,
    },
}

impl fmt::Display for FilterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FilterError::MutuallyExclusive { subcommand, flags } => write!(
                f,
                "{}: {} are mutually exclusive",
                subcommand,
                join_oxford(flags)
            ),
        }
    }
}

fn join_oxford(flags: &[&'static str]) -> String {
    match flags.len() {
        0 => String::new(),
        1 => flags[0].to_string(),
        2 => format!("{} and {}", flags[0], flags[1]),
        n => {
            let mut s = String::new();
            for (i, f) in flags.iter().take(n - 1).enumerate() {
                if i > 0 {
                    s.push_str(", ");
                }
                s.push_str(f);
            }
            s.push_str(", and ");
            s.push_str(flags[n - 1]);
            s
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CorpusStats {
    pub spec_count: usize,
    #[serde(serialize_with = "serialize_lifecycle_map")]
    pub specs_by_status: HashMap<Lifecycle, usize>,
    pub rule_count: usize,
    #[serde(serialize_with = "serialize_lifecycle_map")]
    pub rules_by_status: HashMap<Lifecycle, usize>,
    pub ref_count: usize,
    pub target_count: usize,
    pub dep_count: usize,
    pub def_count: usize,
    pub inv_count: usize,
}

fn serialize_lifecycle_map<S: serde::Serializer>(
    m: &HashMap<Lifecycle, usize>,
    s: S,
) -> std::result::Result<S::Ok, S::Error> {
    mast_internal_utils::serde_ext::serialize_map_sorted_by_str(m, |k| k.as_str(), s)
}

pub struct Empty;
pub struct Loaded;
pub struct Indexed;

#![forbid(unsafe_code)]

use mast_lang_ast::{RuleId, SpecId};
use serde::Serialize;
use std::collections::HashMap;

pub use mast_internal_catalog_core::CatalogEntry;
pub use mast_lang_ast::Lifecycle;

// ── Pattern detection types ─────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PatternKind {
    ThreePhasePipeline,
    ParentCatalog,
    ExtensionChain,
    FanOutHub,
    SpecTrio,
    SharedTargetConflict,
    CoCitationCluster,
    L6ReciprocalPair,
    SkillAndHookFootprint,
    CircularDependency,
    BoundaryBreach,
    ArticulationPoint,
    TargetCoverageGap,
    ComponentTypeGravity,
    CrossDomainFanIn,
    EdgeTypeMonotony,
    L6SinkCluster,
}

impl PatternKind {
    pub fn is_anti_pattern(self) -> bool {
        matches!(self, Self::CircularDependency | Self::BoundaryBreach)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "shape")]
pub enum Participants {
    Chain {
        domain: SpecId,
        components: Vec<String>,
    },
    Hub {
        hub: SpecId,
        dependents: Vec<SpecId>,
    },
    Parent {
        parent: SpecId,
        children: Vec<SpecId>,
    },
    Lineage {
        chain: Vec<SpecId>,
    },
    Trio {
        specs: [SpecId; 3],
        edge_count: usize,
    },
    SharedFile {
        file_path: String,
        specs: Vec<SpecId>,
    },
    CitedRule {
        target_spec: SpecId,
        target_rule: RuleId,
        citers: Vec<(SpecId, RuleId)>,
    },
    ReciprocalPair {
        domain: SpecId,
        a: String,
        b: String,
        a_to_b_edge_type: String,
        b_to_a_edge_type: String,
    },
    Footprint {
        specs: Vec<SpecId>,
    },
    Cycle {
        path: Vec<SpecId>,
    },
    Breach {
        from_spec: SpecId,
        to_spec: SpecId,
        from_domain: String,
        to_domain: String,
    },
    Bridge {
        spec: SpecId,
        components_if_removed: usize,
    },
    Ungoverned {
        files: Vec<String>,
    },
    DominantType {
        domain: SpecId,
        dominant_type: String,
        count: usize,
        total: usize,
    },
    FanInComponent {
        domain: SpecId,
        component: String,
        importing_domains: Vec<SpecId>,
    },
    MonotonousEdges {
        domain: SpecId,
        edge_type: String,
        connection_count: usize,
    },
    Sinks {
        domain: SpecId,
        components: Vec<String>,
    },
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Confidence(f64);

impl Confidence {
    pub fn structural() -> Self {
        Self(1.0)
    }

    pub fn heuristic(v: f64) -> Self {
        debug_assert!((0.0..=1.0).contains(&v), "confidence must be in [0.0, 1.0]");
        Self(v.clamp(0.0, 1.0))
    }

    pub fn value(self) -> f64 {
        self.0
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PatternMatch {
    pub kind: PatternKind,
    pub participants: Participants,
    pub summary: String,
    pub confidence: Confidence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    SpecTouched,
    TargetTouched,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScopeEntry {
    SpecTouched {
        spec_id: SpecId,
        path: String,
    },
    TargetTouched {
        spec_id: SpecId,
        spec_path: String,
        target_path: String,
    },
}

impl ScopeEntry {
    pub fn spec_id(&self) -> &SpecId {
        match self {
            ScopeEntry::SpecTouched { spec_id, .. } | ScopeEntry::TargetTouched { spec_id, .. } => {
                spec_id
            }
        }
    }

    pub fn path(&self) -> &str {
        match self {
            ScopeEntry::SpecTouched { path, .. } => path,
            ScopeEntry::TargetTouched { spec_path, .. } => spec_path,
        }
    }

    pub fn reason(&self) -> Reason {
        match self {
            ScopeEntry::SpecTouched { .. } => Reason::SpecTouched,
            ScopeEntry::TargetTouched { .. } => Reason::TargetTouched,
        }
    }

    pub fn target_path(&self) -> Option<&str> {
        match self {
            ScopeEntry::SpecTouched { .. } => None,
            ScopeEntry::TargetTouched { target_path, .. } => Some(target_path),
        }
    }
}

impl serde::Serialize for ScopeEntry {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeStruct;
        let mut state = serializer.serialize_struct("ScopeEntry", 3)?;
        match self {
            ScopeEntry::SpecTouched { spec_id, path } => {
                state.serialize_field("spec_id", spec_id)?;
                state.serialize_field("path", path)?;
                state.serialize_field("reason", &Reason::SpecTouched)?;
            }
            ScopeEntry::TargetTouched {
                spec_id,
                spec_path,
                target_path: _,
            } => {
                state.serialize_field("spec_id", spec_id)?;
                state.serialize_field("path", spec_path)?;
                state.serialize_field("reason", &Reason::TargetTouched)?;
            }
        }
        state.end()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PendingRule {
    pub spec_id: SpecId,
    pub rule_id: RuleId,
}

/// A rules-section `Invariant I<n>[.name]` carrying a `[pending]` status chip.
///
/// The invariant analogue of [`PendingRule`]: a `[pending]` invariant is
/// spec-wide work that has not yet been implemented, so status/graduation
/// tooling must surface it exactly like a `[pending]` rule. Unlike a rule
/// (addressed by a bare numeric id) an invariant is addressed by `I<n>` with
/// an optional `.name` suffix — [`PendingInvariant::label`] renders that
/// canonical `I<n>[.name]` form used in the `pending=[…]` status list and the
/// `{spec}#I<n>[.name]` `list pending` row.
#[derive(Debug, Clone, Serialize)]
pub struct PendingInvariant {
    pub spec_id: SpecId,
    pub inv_id: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl PendingInvariant {
    /// Canonical `I<n>[.name]` label (`I1` for the bare form, `I1.single-source`
    /// when the invariant carries a `.name` suffix). Distinguishable from a
    /// rule's bare-numeric id so a mixed `pending=[…]` list is unambiguous.
    pub fn label(&self) -> String {
        match &self.name {
            Some(n) => format!("I{}.{}", self.inv_id, n),
            None => format!("I{}", self.inv_id),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct InboundData {
    pub depended_on_by: Vec<String>,
    pub extended_by: Vec<String>,
    pub shared_targets: HashMap<String, Vec<String>>,
    pub referenced_by: HashMap<String, Vec<String>>,
    pub cited_by: Vec<mast_store_export::CiteRecord>,
    /// `.march` domains that import one of this spec's components via a
    /// `uses { component:X } from <this>` clause. Non-empty only when this spec
    /// is an L6 domain that other domains import from; always empty for `.mspec`
    /// specs. Surfaced by `mast spec read`'s `Used by:` inbound category.
    pub used_by: Vec<mast_store_export::DomainImporter>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SpecStatus {
    pub spec_id: SpecId,
    pub status: Lifecycle,
    pub pending_rule_ids: Vec<RuleId>,
    /// Canonical `I<n>[.name]` labels for every rules-section invariant carrying
    /// a `[pending]` chip, sorted by invariant number ascending. Additive field
    /// (defaults to empty) — a `[pending]` invariant blocks `fully_implemented`
    /// and therefore `graduation_eligible` exactly like a `[pending]` rule.
    #[serde(default)]
    pub pending_invariant_ids: Vec<String>,
    pub fully_implemented: bool,
    pub graduation_eligible: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct GraduationResult {
    pub canonical_text: String,
    pub spec_id: SpecId,
    pub graduated_ids: Vec<RuleId>,
}

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum GraduateError {
    #[error("graduate: no anchors provided for [{ids}]")]
    MissingAnchors { ids: String },
    #[error("graduate: anchors not declared in References/Targets: {undeclared:?}")]
    UndeclaredAnchors { undeclared: Vec<String> },
    #[error("graduate: design doc anchors must be graduated to code anchors: {anchors:?}")]
    DesignDocAnchors { anchors: Vec<String> },
}

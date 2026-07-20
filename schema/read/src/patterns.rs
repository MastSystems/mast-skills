#![forbid(unsafe_code)]

//! Pattern detection GraphQL types.
//!
//! Wraps Rust types from `mast_inspect_export` (the pattern detection library)
//! into async_graphql types suitable for projection over the schema.
//!
//! The schema exposes pattern detections via `Query.patterns` which routes
//! through `mast_inspect::patterns::detect_all(corpus)` per `blueprint-patterns`
//! R1 `pattern_detection_entry`.

use async_graphql::{Enum, SimpleObject};
use mast_inspect::Participants;
use mast_inspect::{PatternKind as InspectPatternKind, PatternMatch as InspectPatternMatch};

// ─── PatternKind ──────────────────────────────────────────────────────────

/// Enumeration of recognized code patterns in the corpus.
///
/// Each variant corresponds to a structural or heuristic pattern detected
/// in the spec dependency graph, cross-layer references, or naming conventions.
#[derive(Enum, Copy, Clone, Eq, PartialEq, Debug)]
#[graphql(rename_items = "SCREAMING_SNAKE_CASE")]
pub enum PatternKindGql {
    /// Three-phase pipeline: Prepare → Process → Output specs in sequence.
    ThreePhasePipeline,
    /// Parent catalog: One parent spec with multiple child specs extending it.
    ParentCatalog,
    /// Extension chain: Linear sequence of specs extending each other.
    ExtensionChain,
    /// Fan-out hub: One spec with many dependent specs.
    FanOutHub,
    /// Spec trio: Three specs forming a densely connected subgraph.
    SpecTrio,
    /// Shared target conflict: Multiple specs targeting the same file.
    SharedTargetConflict,
    /// Co-citation cluster: Multiple specs citing the same rules.
    CoCitationCluster,
    /// L6 reciprocal pair: Two components with edges in both directions.
    L6ReciprocalPair,
    /// Skill and hook footprint: Specs defining plugin/hook surface.
    SkillAndHookFootprint,
    /// Circular dependency: Specs with cyclic dependencies.
    CircularDependency,
    /// Boundary breach: Cross-layer reference violating layer boundaries.
    BoundaryBreach,
    /// Articulation point: Spec whose removal disconnects the dependency graph.
    ArticulationPoint,
    /// Target coverage gap: Specs with no file targets or references.
    TargetCoverageGap,
    /// Component type gravity: Domain dominated by a single component type.
    ComponentTypeGravity,
    /// Cross-domain fan-in: Component imported by 3+ other domains.
    CrossDomainFanIn,
    /// Edge type monotony: Domain using only one edge type for all connections.
    EdgeTypeMonotony,
    /// L6 sink cluster: Domain with multiple leaf consumer components.
    L6SinkCluster,
}

impl From<InspectPatternKind> for PatternKindGql {
    fn from(k: InspectPatternKind) -> Self {
        match k {
            InspectPatternKind::ThreePhasePipeline => Self::ThreePhasePipeline,
            InspectPatternKind::ParentCatalog => Self::ParentCatalog,
            InspectPatternKind::ExtensionChain => Self::ExtensionChain,
            InspectPatternKind::FanOutHub => Self::FanOutHub,
            InspectPatternKind::SpecTrio => Self::SpecTrio,
            InspectPatternKind::SharedTargetConflict => Self::SharedTargetConflict,
            InspectPatternKind::CoCitationCluster => Self::CoCitationCluster,
            InspectPatternKind::L6ReciprocalPair => Self::L6ReciprocalPair,
            InspectPatternKind::SkillAndHookFootprint => Self::SkillAndHookFootprint,
            InspectPatternKind::CircularDependency => Self::CircularDependency,
            InspectPatternKind::BoundaryBreach => Self::BoundaryBreach,
            InspectPatternKind::ArticulationPoint => Self::ArticulationPoint,
            InspectPatternKind::TargetCoverageGap => Self::TargetCoverageGap,
            InspectPatternKind::ComponentTypeGravity => Self::ComponentTypeGravity,
            InspectPatternKind::CrossDomainFanIn => Self::CrossDomainFanIn,
            InspectPatternKind::EdgeTypeMonotony => Self::EdgeTypeMonotony,
            InspectPatternKind::L6SinkCluster => Self::L6SinkCluster,
        }
    }
}

// ─── Participants (flattened to Vec<String> for GraphQL) ─────────────────

/// Helper to flatten pattern participants to a list of spec/component IDs
/// for GraphQL consumption. The underlying `Participants` enum in `mast_inspect`
/// is heterogeneous; we flatten to strings for simplicity.
fn flatten_participants(p: &Participants) -> Vec<String> {
    match p {
        Participants::Chain { domain, components } => {
            let mut out = vec![domain.to_string()];
            out.extend(components.clone());
            out
        }
        Participants::Hub { hub, dependents } => {
            let mut out = vec![hub.to_string()];
            out.extend(dependents.iter().map(|s| s.to_string()));
            out
        }
        Participants::Parent { parent, children } => {
            let mut out = vec![parent.to_string()];
            out.extend(children.iter().map(|s| s.to_string()));
            out
        }
        Participants::Lineage { chain } => chain.iter().map(|s| s.to_string()).collect(),
        Participants::Trio {
            specs,
            edge_count: _,
        } => specs.iter().map(|s| s.to_string()).collect(),
        Participants::SharedFile {
            file_path: _,
            specs,
        } => specs.iter().map(|s| s.to_string()).collect(),
        Participants::CitedRule {
            target_spec,
            target_rule: _,
            citers,
        } => {
            let mut out = vec![target_spec.to_string()];
            out.extend(citers.iter().map(|(s, _)| s.to_string()));
            out
        }
        Participants::ReciprocalPair {
            domain,
            a,
            b,
            a_to_b_edge_type: _,
            b_to_a_edge_type: _,
        } => {
            vec![domain.to_string(), a.clone(), b.clone()]
        }
        Participants::Footprint { specs } => specs.iter().map(|s| s.to_string()).collect(),
        Participants::Cycle { path } => path.iter().map(|s| s.to_string()).collect(),
        Participants::Breach {
            from_spec,
            to_spec,
            from_domain: _,
            to_domain: _,
        } => {
            vec![from_spec.to_string(), to_spec.to_string()]
        }
        Participants::Bridge { spec, .. } => {
            vec![spec.to_string()]
        }
        Participants::Ungoverned { files } => files.clone(),
        Participants::DominantType {
            domain,
            dominant_type,
            ..
        } => {
            vec![domain.to_string(), dominant_type.clone()]
        }
        Participants::FanInComponent {
            domain,
            component,
            importing_domains,
        } => {
            let mut out = vec![format!("{}.{}", domain, component)];
            out.extend(importing_domains.iter().map(|d| d.to_string()));
            out
        }
        Participants::MonotonousEdges {
            domain, edge_type, ..
        } => {
            vec![domain.to_string(), edge_type.clone()]
        }
        Participants::Sinks { domain, components } => {
            let mut out = vec![domain.to_string()];
            out.extend(components.clone());
            out
        }
    }
}

// ─── PatternMatch ─────────────────────────────────────────────────────────

/// A detected pattern in the corpus.
///
/// Represents a structural or heuristic finding: the `kind` identifies the
/// pattern type, `participants` lists the involved spec/component IDs,
/// `summary` is a human-readable description, and `confidence` is a [0,1]
/// score. The anti-pattern classification is an internal `inspect`-crate
/// concern (`PatternKind::is_anti_pattern`) and is intentionally not projected
/// here -- callers derive severity from the canonical tables, not this surface.
#[derive(SimpleObject, Clone, Debug)]
pub struct PatternMatch {
    /// The type of pattern detected.
    pub kind: PatternKindGql,
    /// Flat list of participating spec and component IDs.
    pub participants: Vec<String>,
    /// Human-readable summary of the pattern.
    pub summary: String,
    /// Confidence score in [0, 1] (1.0 = structural certainty, <1.0 = heuristic).
    pub confidence: f64,
}

impl From<InspectPatternMatch> for PatternMatch {
    fn from(m: InspectPatternMatch) -> Self {
        PatternMatch {
            kind: m.kind.into(),
            participants: flatten_participants(&m.participants),
            summary: m.summary,
            confidence: m.confidence.value(),
        }
    }
}

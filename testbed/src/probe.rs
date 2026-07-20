//! The closed v1 probe catalog (spec Define `probe_catalog`).
//!
//! One variant per CLI invocation, drawn only from the public `mast --help`
//! surface — the testbed never invents invocations. A closed sum with no
//! escape variant, so every match over probes is compiler-exhaustive; adding
//! a probe forces every cell of the expectation matrix to be revisited at
//! compile time (R3 `invariant.total_matrix`).

use serde::{Deserialize, Serialize};

/// The two seed-derived spec ids the parameterized probes point at.
///
/// - `read_spec` — the scenario's first feature spec (staged at P4): the
///   subject of `mast spec read <id>`.
/// - `graph_spec` — the scenario's cross-linking spec (staged at P7, depends
///   on `read_spec`): the subject of `mast graph <id> --edge deps
///   --direction out`, so the walk yields `read_spec` once the corpus is
///   linked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subjects {
    pub read_spec: String,
    pub graph_spec: String,
}

/// The closed v1 set of probes (spec Define `probe_catalog`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Probe {
    /// `mast lint ci .`
    LintCi,
    /// `mast lint fmt --check .`
    LintFmtCheck,
    /// `mast list specs --count`
    ListSpecsCount,
    /// `mast list domains --count`
    ListDomainsCount,
    /// `mast list edge-types --count`
    ListEdgeTypesCount,
    /// `mast describe stats`
    DescribeStats,
    /// `mast spec read <read_spec>`
    SpecRead,
    /// `mast graph <graph_spec> --edge deps --direction out`
    GraphDeps,
    /// `mast spec init` — the idempotency re-run. At P0 this invocation IS
    /// the P0→P1 transition (R5 `cli_mediated_init`); the engine evaluates
    /// the `(Bare, SpecInitRerun)` cell against that transition run.
    SpecInitRerun,
}

impl Probe {
    /// Every probe, in sweep order. `Probe::ALL.len() == 9`.
    pub const ALL: [Probe; 9] = [
        Probe::LintCi,
        Probe::LintFmtCheck,
        Probe::ListSpecsCount,
        Probe::ListDomainsCount,
        Probe::ListEdgeTypesCount,
        Probe::DescribeStats,
        Probe::SpecRead,
        Probe::GraphDeps,
        Probe::SpecInitRerun,
    ];

    /// Stable snake_case code, used in finding messages and reports.
    pub fn code(self) -> &'static str {
        match self {
            Probe::LintCi => "lint_ci",
            Probe::LintFmtCheck => "lint_fmt_check",
            Probe::ListSpecsCount => "list_specs_count",
            Probe::ListDomainsCount => "list_domains_count",
            Probe::ListEdgeTypesCount => "list_edge_types_count",
            Probe::DescribeStats => "describe_stats",
            Probe::SpecRead => "spec_read",
            Probe::GraphDeps => "graph_deps",
            Probe::SpecInitRerun => "spec_init_rerun",
        }
    }

    /// The argv (after the binary path) this probe passes to `mast`,
    /// executed with the host-project root as the working directory.
    pub fn argv(self, subjects: &Subjects) -> Vec<String> {
        let owned = |parts: &[&str]| parts.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        match self {
            Probe::LintCi => owned(&["lint", "ci", "."]),
            Probe::LintFmtCheck => owned(&["lint", "fmt", "--check", "."]),
            Probe::ListSpecsCount => owned(&["list", "specs", "--count"]),
            Probe::ListDomainsCount => owned(&["list", "domains", "--count"]),
            Probe::ListEdgeTypesCount => owned(&["list", "edge-types", "--count"]),
            Probe::DescribeStats => owned(&["describe", "stats"]),
            Probe::SpecRead => vec!["spec".into(), "read".into(), subjects.read_spec.clone()],
            Probe::GraphDeps => vec![
                "graph".into(),
                subjects.graph_spec.clone(),
                "--edge".into(),
                "deps".into(),
                "--direction".into(),
                "out".into(),
            ],
            Probe::SpecInitRerun => owned(&["spec", "init"]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_nine_probes_with_distinct_codes() {
        assert_eq!(Probe::ALL.len(), 9);
        let mut codes: Vec<_> = Probe::ALL.iter().map(|p| p.code()).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), 9);
    }

    #[test]
    fn argv_embeds_the_scenario_subjects() {
        let subjects = Subjects {
            read_spec: "link-create".into(),
            graph_spec: "link-resolve".into(),
        };
        assert_eq!(
            Probe::SpecRead.argv(&subjects),
            vec!["spec", "read", "link-create"]
        );
        assert!(Probe::GraphDeps
            .argv(&subjects)
            .contains(&"link-resolve".to_string()));
    }
}

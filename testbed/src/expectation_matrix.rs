//! The total expectation matrix (R3 `expectation-matrix`, R4
//! `preinit-asymmetry`, R9 `doctor-groundwork`).
//!
//! `expect(phase, probe)` is the single source of truth: one exhaustive,
//! wildcard-free match per probe over every phase, so totality is
//! compiler-enforced (invariant I3 `total_matrix` — adding a phase or probe
//! fails compilation until every new cell is pinned). [`matrix_table`] is the
//! derived serializable projection a future `mast doctor` consumes (R9
//! `single_source`: the function is defined once, the table is iteration).
//!
//! Cell values are **frozen from observed transcripts** of the real binary
//! (plan item 3.4): a disagreement between a template's intent and the binary
//! is a finding, not a silent cell edit. Notable pinned asymmetries:
//!
//! - **P0 bare repo** (R4): the fmt phase of the CI pipeline falls back to a
//!   literal directory walk and stays quiet, but `mast lint ci .` exits **3**
//!   because the context-drift phase propagates the missing-config error —
//!   the original spec text's "exits 0" predates this binary; the measured
//!   behavior is pinned here (plan finding F1/amendment A1). Every read-path
//!   probe exits 1 carrying the exact `no mast.toml found starting from`
//!   diagnostic (R4 `read_path_fails` / `success.noconfig_diagnostic`).
//! - **No daemon anywhere**: the current CLI has no `--endpoint` flag and no
//!   client-side daemon dispatch, so the plan's daemon-pinning concerns
//!   (findings F2/F4, decision D3) are obsolete; the read path routes
//!   in-process and fails fast on a bare repo.

use serde::{Deserialize, Serialize};

use crate::probe::Probe;
use crate::Phase;

/// A symbolic count, resolved against the scenario at a given phase
/// (`Scenario::resolve_count`). Symbolic rather than literal so the matrix
/// holds for every generated seed (R10) while remaining exact per run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CountKind {
    Specs,
    Domains,
    EdgeTypes,
}

/// The expected shape of one output stream — exact matching, never a
/// substring (R3 `output_shape_exact`). Text templates may carry `%ROOT%`
/// (the absolute host root, normalized on the observation side) and scenario
/// identifier placeholders (`%SPEC1%`, `%SPEC2%`, ...), resolved by
/// `Scenario::expected_text`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputSpec {
    /// The stream is empty.
    Empty,
    /// The stream is exactly one integer line: the resolved count.
    Count(CountKind),
    /// The stream is exactly these lines.
    Lines(Vec<String>),
    /// `mast spec read` success: exactly the staged bytes of the subject spec
    /// at this phase plus its rendered `--- Inbound ---` section.
    StagedSpecBody,
    /// `mast describe stats` success: the exact stats block derived from the
    /// scenario's staged corpus at this phase.
    StatsBlock,
}

/// One expectation cell: exact exit code plus the output shape of both
/// streams (spec Define `expectation_cell`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cell {
    /// Exact expected exit code, drawn from the CLI exit-code contract
    /// (R3 `exit_code_exact`).
    pub exit: i32,
    pub stdout: OutputSpec,
    pub stderr: OutputSpec,
}

/// The exact bare-repo diagnostic (R4 `success.noconfig_diagnostic`).
const NOCONFIG_TAIL: &str =
    "no mast.toml found starting from %ROOT%; create one at your project root with specs_dir = \"specs\"";

fn cell(exit: i32, stdout: OutputSpec, stderr: OutputSpec) -> Cell {
    Cell {
        exit,
        stdout,
        stderr,
    }
}

fn lines(items: &[String]) -> OutputSpec {
    OutputSpec::Lines(items.to_vec())
}

/// Read-path bare-repo failure: exit 1, empty stdout, one exact stderr
/// diagnostic with the given prefix (R4 `read_path_fails`).
fn noconfig_stderr(prefix: &str) -> Cell {
    cell(
        1,
        OutputSpec::Empty,
        lines(&[format!("{prefix}{NOCONFIG_TAIL}")]),
    )
}

/// The cold-start AGENTS.md notice `mast lint ci` prints (exit-0
/// informational) on any corpus with no AGENTS.md — the context gate is a
/// drift check over existing sentinel zones and does not mandate the file
/// (`cli/src/context.rs`). Synthesized hosts stage no AGENTS.md, so every
/// phase carries the notice.
const NO_AGENTS_NOTICE: &str = "no AGENTS.md found under .; run `mast context onboard` (without --check) to create ./AGENTS.md";

fn lint_ci(phase: Phase) -> Cell {
    match phase {
        // R4: fmt/lint phases fall back on a bare repo, but the
        // context-drift phase propagates NoConfigFound as exit 3, with the
        // exact diagnostic on both streams (measured).
        Phase::Bare => cell(
            3,
            lines(&[
                format!(".:0: error: {NOCONFIG_TAIL}"),
                NO_AGENTS_NOTICE.to_string(),
            ]),
            lines(&[format!("context render: corpus load: {NOCONFIG_TAIL}")]),
        ),
        // Every transition stages canonically formatted, link-clean content,
        // so CI stays green from P1 through P7 (with the cold-start notice).
        Phase::Initialized
        | Phase::Architecture
        | Phase::Vocabulary
        | Phase::Specified
        | Phase::Attached
        | Phase::Governed
        | Phase::Linked => cell(0, lines(&[NO_AGENTS_NOTICE.to_string()]), OutputSpec::Empty),
    }
}

fn lint_fmt_check(phase: Phase) -> Cell {
    match phase {
        // The fmt walker tolerates a bare repo (literal walk over zero
        // files) and staged content is always canonical afterwards.
        Phase::Bare
        | Phase::Initialized
        | Phase::Architecture
        | Phase::Vocabulary
        | Phase::Specified
        | Phase::Attached
        | Phase::Governed
        | Phase::Linked => cell(0, OutputSpec::Empty, OutputSpec::Empty),
    }
}

fn count_probe(phase: Phase, kind: CountKind) -> Cell {
    match phase {
        Phase::Bare => noconfig_stderr("mast: "),
        Phase::Initialized
        | Phase::Architecture
        | Phase::Vocabulary
        | Phase::Specified
        | Phase::Attached
        | Phase::Governed
        | Phase::Linked => cell(0, OutputSpec::Count(kind), OutputSpec::Empty),
    }
}

fn describe_stats(phase: Phase) -> Cell {
    match phase {
        Phase::Bare => noconfig_stderr("mast: "),
        Phase::Initialized
        | Phase::Architecture
        | Phase::Vocabulary
        | Phase::Specified
        | Phase::Attached
        | Phase::Governed
        | Phase::Linked => cell(0, OutputSpec::StatsBlock, OutputSpec::Empty),
    }
}

fn spec_read(phase: Phase) -> Cell {
    match phase {
        Phase::Bare => noconfig_stderr("load: "),
        // Subject spec is staged at P4; before that the corpus loads but the
        // id does not resolve.
        Phase::Initialized | Phase::Architecture | Phase::Vocabulary => cell(
            1,
            OutputSpec::Empty,
            lines(&["spec read: unknown spec \"%SPEC1%\"".to_string()]),
        ),
        Phase::Specified | Phase::Attached | Phase::Governed | Phase::Linked => {
            cell(0, OutputSpec::StagedSpecBody, OutputSpec::Empty)
        }
    }
}

fn graph_deps(phase: Phase) -> Cell {
    match phase {
        Phase::Bare => noconfig_stderr("mast: "),
        // The graph subject is the cross-linking spec staged at P7.
        Phase::Initialized
        | Phase::Architecture
        | Phase::Vocabulary
        | Phase::Specified
        | Phase::Attached
        | Phase::Governed => cell(
            1,
            OutputSpec::Empty,
            lines(&["graph: unknown spec \"%SPEC2%\"".to_string()]),
        ),
        Phase::Linked => cell(0, lines(&["%SPEC1%".to_string()]), OutputSpec::Empty),
    }
}

fn spec_init_rerun(phase: Phase) -> Cell {
    match phase {
        // At P0 this invocation IS the P0→P1 transition (R5
        // `cli_mediated_init`): the cell pins the fresh-init transcript.
        Phase::Bare => cell(
            0,
            lines(&[
                "spec init: created ./mast.toml (specs_dir = \"specs\")".to_string(),
                "spec init: created ./.mastignore".to_string(),
                "spec init: created ./specs/".to_string(),
                "spec init: created ./specs/vocabulary.mtypes".to_string(),
            ]),
            OutputSpec::Empty,
        ),
        // From P1 on the re-run is the idempotency probe.
        Phase::Initialized
        | Phase::Architecture
        | Phase::Vocabulary
        | Phase::Specified
        | Phase::Attached
        | Phase::Governed
        | Phase::Linked => cell(
            0,
            lines(&["spec init: already initialized".to_string()]),
            OutputSpec::Empty,
        ),
    }
}

/// The total mapping from every `(phase, probe)` pair to its expectation
/// cell (spec Define `expectation_matrix`). No wildcard arm anywhere in this
/// module — totality is compiler-enforced (invariant I3).
pub fn expect(phase: Phase, probe: Probe) -> Cell {
    match probe {
        Probe::LintCi => lint_ci(phase),
        Probe::LintFmtCheck => lint_fmt_check(phase),
        Probe::ListSpecsCount => count_probe(phase, CountKind::Specs),
        Probe::ListDomainsCount => count_probe(phase, CountKind::Domains),
        Probe::ListEdgeTypesCount => count_probe(phase, CountKind::EdgeTypes),
        Probe::DescribeStats => describe_stats(phase),
        Probe::SpecRead => spec_read(phase),
        Probe::GraphDeps => graph_deps(phase),
        Probe::SpecInitRerun => spec_init_rerun(phase),
    }
}

/// One serializable row of the matrix (R9 `doctor-groundwork`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatrixRow {
    pub phase: Phase,
    pub probe: Probe,
    pub cell: Cell,
}

/// The matrix as serializable data, derived by iterating
/// `Phase::ALL × Probe::ALL` over [`expect`] — defined once, consumable by
/// both the testbed and a future `mast doctor` (R9 `single_source`).
pub fn matrix_table() -> Vec<MatrixRow> {
    let mut rows = Vec::with_capacity(Phase::ALL.len() * Probe::ALL.len());
    for phase in Phase::ALL {
        for probe in Probe::ALL {
            rows.push(MatrixRow {
                phase,
                probe,
                cell: expect(phase, probe),
            });
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Invariant I3 `total_matrix` + R6 `success.full_sweep` witness:
    /// `8 * 9 == 72` cells, every pair defined.
    #[test]
    fn matrix_totality() {
        assert_eq!(Phase::ALL.len() * Probe::ALL.len(), 72);
        let rows = matrix_table();
        assert_eq!(rows.len(), 72);
        for phase in Phase::ALL {
            for probe in Probe::ALL {
                // A defined cell for every pair — no implicit don't-care.
                let _ = expect(phase, probe);
            }
        }
    }

    /// R4 `preinit-asymmetry`: bare-repo cells pin the measured asymmetry.
    #[test]
    fn bare_repo_asymmetry() {
        assert_eq!(expect(Phase::Bare, Probe::LintCi).exit, 3);
        assert_eq!(expect(Phase::Bare, Probe::LintFmtCheck).exit, 0);
        for probe in [
            Probe::ListSpecsCount,
            Probe::ListDomainsCount,
            Probe::ListEdgeTypesCount,
            Probe::DescribeStats,
            Probe::SpecRead,
            Probe::GraphDeps,
        ] {
            let cell = expect(Phase::Bare, probe);
            assert_eq!(cell.exit, 1, "{probe:?} must fail on a bare repo");
            match cell.stderr {
                OutputSpec::Lines(ref lines) => assert!(
                    lines[0].contains("no mast.toml found starting from %ROOT%"),
                    "{probe:?} lacks the noconfig diagnostic"
                ),
                ref other => panic!("{probe:?} stderr should be Lines, got {other:?}"),
            }
        }
    }

    /// R9 `doctor-groundwork`: the table serializes and round-trips outside
    /// the harness.
    #[test]
    fn matrix_exports_as_json() {
        let json = serde_json::to_string(&matrix_table()).expect("serialize");
        let back: Vec<MatrixRow> = serde_json::from_str(&json).expect("parse back");
        assert_eq!(back.len(), 72);
        assert_eq!(back, matrix_table());
    }
}

//! Structured deviation records and the serializable run report (R8).
//!
//! A [`Finding`] carries a stable snake_case code, a human message naming the
//! phase and the probe, and a severity drawn from `error | warning | info`.
//! The shape aligns with the corpus-wide finding vocabulary (`doctor` R3
//! `finding_vocabulary` points at the serde-serializable `mast_lint::Result`
//! severity set) so a future `mast doctor` can consume testbed reports
//! unchanged — the alignment is by shape, not by dependency, to keep this
//! harness crate's closure flat.

use serde::{Deserialize, Serialize};

use crate::probe::Probe;
use crate::runner::Observation;
use crate::Phase;

/// Severity vocabulary for findings: `error | warning | info` (R8
/// `finding_shape`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

/// A structured deviation record (spec Define `finding`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    /// Stable snake_case code, e.g. `cell_mismatch`, `monotonic_regression`.
    pub code: String,
    /// Human message naming the phase and the probe.
    pub message: String,
    pub severity: Severity,
}

/// The fully rendered expectation for one `(phase, probe)` cell: exact exit
/// code plus exact stdout/stderr text. `%ROOT%` stands for the absolute
/// host-project root, so expectations (and normalized observations) are
/// identical across runs up to the temp-root prefix (invariant I2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Expected {
    pub exit: i32,
    pub stdout: String,
    pub stderr: String,
}

/// One probe evaluation: the expectation, the (root-normalized) observation,
/// and the verdict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evaluation {
    pub phase: Phase,
    pub probe: Probe,
    pub expected: Expected,
    pub observed: Observation,
    pub pass: bool,
}

impl Evaluation {
    /// Exact comparison: exit code plus stdout/stderr text (trailing newlines
    /// canonicalized away on both sides — never a substring match).
    pub fn judge(phase: Phase, probe: Probe, expected: Expected, observed: Observation) -> Self {
        let pass = observed.exit == expected.exit
            && observed.stdout.trim_end_matches('\n') == expected.stdout.trim_end_matches('\n')
            && observed.stderr.trim_end_matches('\n') == expected.stderr.trim_end_matches('\n');
        Evaluation {
            phase,
            probe,
            expected,
            observed,
            pass,
        }
    }
}

/// The full machine-readable result of one scenario run (R8
/// `machine_readable`): every evaluation in sweep order plus the derived
/// findings. Serializes via `serde_json` — no hand-rolled escaping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunReport {
    pub seed: u64,
    pub evaluations: Vec<Evaluation>,
    pub findings: Vec<Finding>,
}

impl RunReport {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("RunReport serializes")
    }

    pub fn to_json_pretty(&self) -> String {
        serde_json::to_string_pretty(self).expect("RunReport serializes")
    }
}

/// Derive the findings for a completed sweep (R8 plus the R6 monotonic
/// ratchet): every failed cell is a `cell_mismatch` at error severity, and a
/// cell whose probe was satisfied at an earlier phase and fails after a later
/// transition additionally emits a `monotonic_regression` at error severity.
pub fn derive_findings(evaluations: &[Evaluation]) -> Vec<Finding> {
    let mut findings = Vec::new();
    for eval in evaluations.iter().filter(|e| !e.pass) {
        findings.push(Finding {
            code: "cell_mismatch".to_string(),
            message: format!(
                "phase {} ({}): probe {} expected exit {} but observed exit {} (or output shape differed)",
                eval.phase.code(),
                eval.phase.name(),
                eval.probe.code(),
                eval.expected.exit,
                eval.observed.exit,
            ),
            severity: Severity::Error,
        });
        let regressed = evaluations.iter().any(|earlier| {
            earlier.probe == eval.probe && earlier.phase < eval.phase && earlier.pass
        });
        if regressed {
            findings.push(Finding {
                code: "monotonic_regression".to_string(),
                message: format!(
                    "phase {} ({}): probe {} was satisfied at an earlier phase and fails after a later transition",
                    eval.phase.code(),
                    eval.phase.name(),
                    eval.probe.code(),
                ),
                severity: Severity::Error,
            });
        }
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(phase: Phase, probe: Probe, pass: bool) -> Evaluation {
        Evaluation {
            phase,
            probe,
            expected: Expected {
                exit: 0,
                stdout: String::new(),
                stderr: String::new(),
            },
            observed: Observation {
                exit: if pass { 0 } else { 1 },
                stdout: String::new(),
                stderr: String::new(),
            },
            pass,
        }
    }

    #[test]
    fn failed_cell_is_a_finding_at_error_severity() {
        let evals = vec![eval(Phase::Bare, Probe::LintCi, false)];
        let findings = derive_findings(&evals);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].code, "cell_mismatch");
        assert_eq!(findings[0].severity, Severity::Error);
        assert!(findings[0].message.contains("P0"));
        assert!(findings[0].message.contains("lint_ci"));
    }

    /// R6 `regression_is_finding`.
    #[test]
    fn pass_then_fail_is_a_monotonic_regression() {
        let evals = vec![
            eval(Phase::Initialized, Probe::LintFmtCheck, true),
            eval(Phase::Governed, Probe::LintFmtCheck, false),
        ];
        let findings = derive_findings(&evals);
        let codes: Vec<_> = findings.iter().map(|f| f.code.as_str()).collect();
        assert_eq!(codes, vec!["cell_mismatch", "monotonic_regression"]);
        assert!(findings.iter().all(|f| f.severity == Severity::Error));
    }

    /// A cell that never passed earlier is a plain mismatch, not a regression.
    #[test]
    fn fail_without_earlier_pass_is_not_a_regression() {
        let evals = vec![
            eval(Phase::Bare, Probe::ListSpecsCount, false),
            eval(Phase::Initialized, Probe::ListSpecsCount, false),
        ];
        let findings = derive_findings(&evals);
        assert!(findings.iter().all(|f| f.code == "cell_mismatch"));
        assert_eq!(findings.len(), 2);
    }

    /// R8 `machine_readable`: the report round-trips through serde_json.
    #[test]
    fn report_serializes_and_round_trips() {
        let report = RunReport {
            seed: 42,
            evaluations: vec![eval(Phase::Bare, Probe::LintCi, true)],
            findings: vec![Finding {
                code: "cell_mismatch".into(),
                message: "quote \" and backslash \\ escape cleanly".into(),
                severity: Severity::Warning,
            }],
        };
        let json = report.to_json();
        let back: RunReport = serde_json::from_str(&json).expect("round trip");
        assert_eq!(back, report);
        assert!(json.contains("\"severity\":\"warning\""));
    }
}

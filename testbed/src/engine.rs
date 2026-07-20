//! The transition engine and the full-catalog sweep (R5 `transition-engine`,
//! R6 `monotonic-ratchet`).
//!
//! Transitions apply strictly in ladder order and never skip a phase; the
//! P0→P1 transition runs the **real `mast spec init`** through the runner
//! rather than hand-writing `mast.toml`, so init behavior is itself under
//! test (R5 `cli_mediated_init`) — that invocation doubles as the
//! `(Bare, SpecInitRerun)` cell evaluation, keeping the sweep at exactly
//! `8 * 9 == 72` probe evaluations per scenario (R6 `success.full_sweep`).
//! File staging goes through the shared testutil helpers (`TempProject`,
//! `write_file`) per R5 `shared_helpers` (Cites lang-testutil.R7).

use std::path::Path;

use mast_lang_testutil::{write_file, TempProject};

use crate::expectation_matrix::expect;
use crate::finding::{derive_findings, Evaluation, Expected, RunReport};
use crate::phase_ladder::next_phase;
use crate::probe::Probe;
use crate::runner::{Observation, ProbeCall, ProbeRunner};
use crate::scenario::Scenario;
use crate::{Phase, TestbedError};

fn stage(scenario: &Scenario, root: &Path, phase: Phase) {
    let dir = root.to_string_lossy();
    for file in scenario.files_introduced_at(phase) {
        write_file(&dir, &file.path, &file.content);
    }
}

/// Advance the host project from `from` to `to`, staging exactly the
/// artifacts `to` introduces. Returns the init observation for the
/// CLI-mediated P0→P1 transition, `None` for file-staging transitions.
///
/// Errors with [`TestbedError::PhaseSkip`] unless `to` is exactly the next
/// phase (R5 `ordered`). `runner` may be `None` only for staging-only use;
/// the P0→P1 transition requires it.
pub fn apply_transition(
    scenario: &Scenario,
    root: &Path,
    from: Phase,
    to: Phase,
    runner: Option<&dyn ProbeRunner>,
) -> Result<Option<Observation>, TestbedError> {
    if next_phase(from) != Some(to) {
        return Err(TestbedError::PhaseSkip { from, to });
    }
    if to == Phase::Initialized {
        let runner = runner.ok_or_else(|| {
            TestbedError::BinaryMissing(
                "a probe runner is required to advance beyond P0 (the P0->P1 transition runs the real `mast spec init`)"
                    .to_string(),
            )
        })?;
        let call = ProbeCall {
            root,
            argv: Probe::SpecInitRerun.argv(&scenario.subjects()),
            phase: Phase::Bare,
            probe: Probe::SpecInitRerun,
        };
        return runner.run(&call).map(Some);
    }
    stage(scenario, root, to);
    Ok(None)
}

/// Stage a host project at `root` and walk it up to `target` (inclusive),
/// without probing. Used by the `mast-testbed synth` CLI and by tests that
/// need a staged repo for out-of-catalog flows (e.g. `mast doctor`).
pub fn synthesize_into(
    scenario: &Scenario,
    root: &Path,
    target: Phase,
    runner: Option<&dyn ProbeRunner>,
) -> Result<(), TestbedError> {
    stage(scenario, root, Phase::Bare);
    let mut current = Phase::Bare;
    while current < target {
        let to = next_phase(current).expect("target is within the ladder");
        apply_transition(scenario, root, current, to, runner)?;
        current = to;
    }
    Ok(())
}

fn normalize(text: &str, root_str: &str) -> String {
    text.replace(root_str, "%ROOT%")
}

fn evaluate(
    scenario: &Scenario,
    phase: Phase,
    probe: Probe,
    observed: Observation,
    root_str: &str,
) -> Evaluation {
    let cell = expect(phase, probe);
    let expected = Expected {
        exit: cell.exit,
        stdout: scenario.expected_text(phase, &cell.stdout),
        stderr: scenario.expected_text(phase, &cell.stderr),
    };
    let observed = Observation {
        exit: observed.exit,
        stdout: normalize(&observed.stdout, root_str),
        stderr: normalize(&observed.stderr, root_str),
    };
    Evaluation::judge(phase, probe, expected, observed)
}

/// One full scenario run (spec design: `run(scenario)`):
///
/// 1. synthesize the host at P0 under a fresh temporary root;
/// 2. sweep the **full** probe catalog at every phase — not only the cells
///    the phase introduces (R6);
/// 3. transition strictly in ladder order, P0→P1 via the real init;
/// 4. diff observations against the expectation matrix into findings.
///
/// The report is normalized to `%ROOT%`, so two runs with the same seed are
/// identical (invariant I2).
pub fn run_scenario(seed: u64, runner: &dyn ProbeRunner) -> Result<RunReport, TestbedError> {
    let scenario = Scenario::from_seed(seed);
    let host = TempProject::new();
    let root = Path::new(&host.path).to_path_buf();
    // TempProject seeds a minimal mast.toml as a mast-corpus convention; P0
    // `Bare` is defined by the absence of any mast artifact, so the seed file
    // is removed before staging (still inside the temp root — invariant I1).
    let _ = std::fs::remove_file(root.join("mast.toml"));
    let root_str = host.path.clone();

    stage(&scenario, &root, Phase::Bare);
    let subjects = scenario.subjects();
    let mut evaluations: Vec<Evaluation> = Vec::with_capacity(Phase::ALL.len() * Probe::ALL.len());

    let mut current = Phase::Bare;
    loop {
        for probe in Probe::ALL {
            if current == Phase::Bare && probe == Probe::SpecInitRerun {
                // Evaluated by the P0→P1 transition below (R5
                // `cli_mediated_init`), keeping the sweep total at 72.
                continue;
            }
            let call = ProbeCall {
                root: &root,
                argv: probe.argv(&subjects),
                phase: current,
                probe,
            };
            let observed = runner.run(&call)?;
            evaluations.push(evaluate(&scenario, current, probe, observed, &root_str));
        }
        let Some(to) = next_phase(current) else {
            break;
        };
        let init_obs = apply_transition(&scenario, &root, current, to, Some(runner))?;
        if let Some(obs) = init_obs {
            evaluations.push(evaluate(
                &scenario,
                Phase::Bare,
                Probe::SpecInitRerun,
                obs,
                &root_str,
            ));
        }
        current = to;
    }

    let findings = derive_findings(&evaluations);
    Ok(RunReport {
        seed,
        evaluations,
        findings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expectation_matrix::expect;

    /// Answers every probe with exactly what the matrix expects — a fake at
    /// the external boundary that lets the engine be exercised end-to-end
    /// offline (no binary, no subprocess).
    struct ConformingRunner {
        scenario: Scenario,
    }

    impl ProbeRunner for ConformingRunner {
        fn run(&self, call: &ProbeCall<'_>) -> Result<Observation, TestbedError> {
            let cell = expect(call.phase, call.probe);
            let root = call.root.to_string_lossy();
            Ok(Observation {
                exit: cell.exit,
                stdout: self
                    .scenario
                    .expected_text(call.phase, &cell.stdout)
                    .replace("%ROOT%", &root),
                stderr: self
                    .scenario
                    .expected_text(call.phase, &cell.stderr)
                    .replace("%ROOT%", &root),
            })
        }
    }

    /// Conforming until `Governed`, then breaks `lint fmt --check` — the
    /// canonical ratchet regression.
    struct RegressingRunner {
        inner: ConformingRunner,
    }

    impl ProbeRunner for RegressingRunner {
        fn run(&self, call: &ProbeCall<'_>) -> Result<Observation, TestbedError> {
            if call.phase >= Phase::Governed && call.probe == Probe::LintFmtCheck {
                return Ok(Observation {
                    exit: 2,
                    stdout: "specs/vocabulary.mtypes\n".to_string(),
                    stderr: String::new(),
                });
            }
            self.inner.run(call)
        }
    }

    /// R6 `success.full_sweep`: one scenario run executes `8 * 9 == 72`
    /// probe evaluations, and a conforming binary yields zero findings.
    #[test]
    fn full_sweep_is_total_and_clean() {
        let runner = ConformingRunner {
            scenario: Scenario::from_seed(11),
        };
        let report = run_scenario(11, &runner).expect("run");
        assert_eq!(report.evaluations.len(), 72);
        assert!(
            report.findings.is_empty(),
            "unexpected findings: {}",
            report.to_json_pretty()
        );
        // Every (phase, probe) pair appears exactly once.
        let mut pairs: Vec<(Phase, Probe)> = report
            .evaluations
            .iter()
            .map(|e| (e.phase, e.probe))
            .collect();
        pairs.sort();
        pairs.dedup();
        assert_eq!(pairs.len(), 72);
    }

    /// Invariant I2: same seed, identical (root-normalized) reports across
    /// two runs under different temp roots.
    #[test]
    fn same_seed_replays_identically() {
        let runner = ConformingRunner {
            scenario: Scenario::from_seed(23),
        };
        let a = run_scenario(23, &runner).expect("first run");
        let b = run_scenario(23, &runner).expect("second run");
        assert_eq!(a, b);
        assert_eq!(a.to_json(), b.to_json());
    }

    /// R6 `regression_is_finding`: a cell satisfied earlier that fails after
    /// a later transition is an error-severity regression finding.
    #[test]
    fn ratchet_flags_regressions() {
        let runner = RegressingRunner {
            inner: ConformingRunner {
                scenario: Scenario::from_seed(5),
            },
        };
        let report = run_scenario(5, &runner).expect("run");
        let codes: Vec<&str> = report.findings.iter().map(|f| f.code.as_str()).collect();
        assert!(codes.contains(&"cell_mismatch"));
        assert!(codes.contains(&"monotonic_regression"));
        assert!(report
            .findings
            .iter()
            .all(|f| f.severity == crate::Severity::Error));
        // Two broken phases (Governed, Linked) x two findings each.
        assert_eq!(report.findings.len(), 4);
    }

    /// R5 `ordered`: skipping a phase is rejected.
    #[test]
    fn transitions_never_skip_a_phase() {
        let scenario = Scenario::from_seed(0);
        let host = TempProject::new();
        let root = Path::new(&host.path);
        let err = apply_transition(&scenario, root, Phase::Bare, Phase::Architecture, None)
            .expect_err("skip must fail");
        assert!(matches!(
            err,
            TestbedError::PhaseSkip {
                from: Phase::Bare,
                to: Phase::Architecture
            }
        ));
        // Rewinding is equally rejected.
        assert!(apply_transition(
            &scenario,
            root,
            Phase::Vocabulary,
            Phase::Architecture,
            None
        )
        .is_err());
    }

    /// P0 staging leaves no mast artifact; later phases stage exactly their
    /// files under the root (invariant I1).
    #[test]
    fn bare_synthesis_has_no_mast_artifacts() {
        let scenario = Scenario::from_seed(3);
        let host = TempProject::new();
        let root = Path::new(&host.path);
        let _ = std::fs::remove_file(root.join("mast.toml"));
        synthesize_into(&scenario, root, Phase::Bare, None).expect("bare synth");
        assert!(root.join("README.md").exists());
        assert!(!root.join("mast.toml").exists());
        assert!(!root.join("specs").exists());
    }
}

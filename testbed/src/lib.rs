#![forbid(unsafe_code)]

//! `mast-testbed` — the onboarding testbed harness (spec: `onboarding-testbed`).
//!
//! Synthesizes a **foreign host repository** (never a copy of, or a path into,
//! the mast-spec repository), walks it up the eight-phase onboarding ladder
//! `P0 Bare .. P7 Linked`, and asserts a **total expectation matrix** — one
//! pinned `(phase, probe)` cell for every pair — against the real compiled
//! `mast` binary at every phase.
//!
//! Layout mirrors the spec's `Exports` block:
//!
//! - [`phase_ladder`] — the shared `Phase` ADT (re-exported from
//!   `mast-internal-onboarding-core`, the single home of the onboarding state
//!   machine per `doctor` R2 `shared_phase_type` / `onboarding-testbed` R9
//!   `single_source`) plus ladder-walking helpers.
//! - [`probe`] — the closed v1 probe catalog (nine CLI invocations).
//! - [`expectation_matrix`] — the total `(Phase, Probe) -> Cell` mapping,
//!   compiler-enforced exhaustive, exported as serializable data.
//! - [`finding`] — structured deviation records and the serializable run
//!   report (`serde_json`, no hand-rolled escaping).
//! - [`scenario`] — deterministic host synthesis: a pure function of the
//!   `scenario_seed`.
//! - [`runner`] — the `ProbeRunner` seam and the real-binary
//!   `SubprocessRunner`.
//! - [`engine`] — ordered transitions, the full-catalog monotonic-ratchet
//!   sweep, and `run_scenario`.

pub mod engine;
pub mod expectation_matrix;
pub mod finding;
pub mod phase_ladder;
pub mod probe;
pub mod runner;
pub mod scenario;

pub use engine::{apply_transition, run_scenario, synthesize_into};
pub use expectation_matrix::{expect, matrix_table, Cell, CountKind, MatrixRow, OutputSpec};
pub use finding::{Evaluation, Expected, Finding, RunReport, Severity};
pub use phase_ladder::{next_phase, Phase};
pub use probe::{Probe, Subjects};
pub use runner::{Observation, ProbeCall, ProbeRunner, SubprocessRunner};
pub use scenario::{Scenario, StagedFile};

use thiserror::Error;

/// Errors the harness can raise. Deviations between an observed probe outcome
/// and its expectation cell are **not** errors — they are [`Finding`]s in the
/// run report (R8). Errors here are operational failures of the harness
/// itself.
#[derive(Error, Debug)]
pub enum TestbedError {
    /// Transitions apply strictly in ladder order (R5 `ordered`); skipping or
    /// rewinding a phase is a caller bug surfaced as an error.
    #[error("transition must advance exactly one phase: {from:?} -> {to:?}")]
    PhaseSkip { from: Phase, to: Phase },

    /// Spawning or waiting on the `mast` subprocess failed.
    #[error("probe subprocess failed: {0}")]
    Spawn(#[from] std::io::Error),

    /// The compiled `mast` binary is absent. Test entry points convert this
    /// into the perf-floor `skip:` convention (R7 `graceful_skip`).
    #[error("mast binary not found at {0}")]
    BinaryMissing(String),

    /// A probe produced non-UTF-8 output; cells pin text, so this is
    /// unanswerable.
    #[error("probe output was not valid UTF-8 for `mast {0}`")]
    NonUtf8Output(String),
}

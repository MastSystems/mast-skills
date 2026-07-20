//! The probe-execution seam (R7 `real-binary`).
//!
//! [`ProbeRunner`] is the one boundary between the pure data plane and the
//! outside world; [`SubprocessRunner`] is the production implementation that
//! shells out to the actual compiled `mast` binary — located via the shared
//! testutil locator `mast_lang_testutil::mast_binary()` (R7 `binary_locator`;
//! under bazel the test target declares `data = ["//cmd/mast:mast"]`) — with
//! the host-project root as the working directory, so every probe exercises
//! the binary against a foreign repository exactly as a user invocation
//! would. Tests substitute fakes at this seam only.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::probe::Probe;
use crate::{Phase, TestbedError};

/// The observed outcome of one probe invocation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Observation {
    pub exit: i32,
    pub stdout: String,
    pub stderr: String,
}

/// One probe invocation in context. The `(phase, probe)` pair rides along so
/// deterministic fakes can answer from the matrix; the production runner
/// only reads `root` and `argv`.
#[derive(Debug, Clone)]
pub struct ProbeCall<'a> {
    pub root: &'a Path,
    pub argv: Vec<String>,
    pub phase: Phase,
    pub probe: Probe,
}

/// The execution seam. Implementations MUST NOT write outside the given
/// root (invariant I1).
pub trait ProbeRunner {
    fn run(&self, call: &ProbeCall<'_>) -> Result<Observation, TestbedError>;
}

/// Runs the real compiled `mast` binary as a subprocess (R7
/// `subprocess_truth` — there is no in-process substitute for this path).
pub struct SubprocessRunner {
    bin: PathBuf,
}

impl SubprocessRunner {
    /// Use an explicit binary path (e.g. from `$MAST_BIN`).
    pub fn new(bin: PathBuf) -> Self {
        SubprocessRunner { bin }
    }

    /// Locate the binary: `$MAST_BIN` override first, then the shared
    /// testutil locator. Returns `Err(BinaryMissing)` when nothing is built,
    /// which test entry points turn into the perf-floor `skip:` convention
    /// (R7 `graceful_skip`).
    pub fn locate() -> Result<Self, TestbedError> {
        if let Some(explicit) = std::env::var_os("MAST_BIN") {
            let p = PathBuf::from(explicit);
            if p.exists() {
                return Ok(SubprocessRunner::new(p));
            }
            return Err(TestbedError::BinaryMissing(p.display().to_string()));
        }
        let located = mast_lang_testutil::mast_binary();
        if located.exists() {
            Ok(SubprocessRunner::new(located))
        } else {
            Err(TestbedError::BinaryMissing(located.display().to_string()))
        }
    }

    pub fn binary(&self) -> &Path {
        &self.bin
    }
}

impl ProbeRunner for SubprocessRunner {
    fn run(&self, call: &ProbeCall<'_>) -> Result<Observation, TestbedError> {
        let output = Command::new(&self.bin)
            .args(&call.argv)
            .current_dir(call.root)
            .output()?;
        let describe = || call.argv.join(" ");
        let stdout = String::from_utf8(output.stdout)
            .map_err(|_| TestbedError::NonUtf8Output(describe()))?;
        let stderr = String::from_utf8(output.stderr)
            .map_err(|_| TestbedError::NonUtf8Output(describe()))?;
        Ok(Observation {
            exit: output.status.code().unwrap_or(-1),
            stdout,
            stderr,
        })
    }
}

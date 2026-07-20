#![forbid(unsafe_code)]
//! `CliOutcome` — typed return shape for CLI subcommand runners.
//!
//! ## Why this type exists (M8 / synthesis-notes.md §1.6 + §2 Move 5)
//!
//! Through M7 every CLI runner returned a bare `i32` exit code, with all
//! "what kind of failure was that?" information collapsed into the integer
//! at the call site. That collapsing made it impossible to distinguish:
//!
//!  - `0` — succeeded
//!  - `1` — found lint findings (legitimate analysis output)
//!  - `2` — could not even resolve the project (missing `mast.toml`,
//!    discovery failure, or hook block-mspec rejection)
//!
//! These three cases have very different downstream meanings. Go's
//! `cli.ExitCode` already separates them at the boundary (the
//! `*exitCodeError` sentinel carries a `code int`); Rust now does the same
//! shape with a typed enum.
//!
//! ## Mapping to R7 exit codes
//!
//! | Path                               | R7 exit | `CliOutcome` arm                |
//! | ---------------------------------- | ------- | ------------------------------- |
//! | Clean corpus / success             | 0       | `Success`                       |
//! | Findings with Error severity       | 2       | `Findings(vec![error...])`      |
//! | Findings with Warning only         | 0       | `Findings(vec![warning...])`    |
//! | Blocked worker subcommand          | 2       | `HookBlock(message)`            |
//! | IO / JSON serialization failure    | 3       | `ResolveError(io::Error)`       |
//!
//! Note: The Go reference implementation was retired in #52. R7 is now the
//! sole exit-code contract. `ResolveError` is repurposed as the internal-
//! failure arm (exit 3) for IO errors and JSON serialization failures.
//!
//! ## Why a closed enum instead of a free-form integer
//!
//! Per AGENTS.md "Algebraic Data Types: Making Illegal States
//! Unrepresentable", a closed sum type collapses the state space to exactly
//! the legal states. With `CliOutcome` the compiler enforces that every
//! runner has thought about which arm applies — there are no
//! "indiscriminate `return 2;`" sites for reviewers to chase. The arms
//! `Success | Findings | ResolveError | HookBlock` are the union of the
//! shapes Go's `*exitCodeError` carries, named.
//!
//! ## Scope (R7)
//!
//! The lint family uses `CliOutcome`; query / inspect / spec runners return
//! bare `i32`. All paths must conform to R7: {0, 1, 2, 3} — no other codes.

use mast_lint::Result as LintResult;
use std::io;

/// Outcome of a CLI subcommand. Maps to R7 exit codes via [`Self::exit_code`].
#[derive(Debug)]
pub enum CliOutcome {
    /// Exit 0 — runner succeeded with no findings to surface.
    Success,
    /// Exit 0 or 2 — runner produced findings. Error-severity findings → 2;
    /// warning-only corpus → 0.
    Findings(Vec<LintResult>),
    /// Exit 3 — IO error or JSON serialization failure that prevented
    /// analysis from completing. R7 `exit_internal` path.
    #[allow(dead_code)]
    ResolveError(io::Error),
    /// Exit 2 — hook block-mspec rejection (blocked worker subcommand).
    /// R7 `exit_finding` path.
    #[allow(dead_code)]
    HookBlock(String),
}

impl CliOutcome {
    /// Maps each arm to its R7 process exit code.
    pub fn exit_code(&self) -> i32 {
        match self {
            CliOutcome::Success => 0,
            CliOutcome::Findings(results) => {
                // R7 finding_path: any Error severity → exit 2;
                // warning-only corpus → exit 0. Empty findings → exit 0.
                if results
                    .iter()
                    .any(|r| r.severity == mast_lint::Severity::Error)
                {
                    2
                } else {
                    0
                }
            }
            CliOutcome::ResolveError(_) => 3,
            CliOutcome::HookBlock(_) => 2,
        }
    }

    /// R8: like [`exit_code`] but when `strict=true`, any non-empty findings
    /// (including warning-only) map to exit 2.
    pub fn exit_code_with_strict(&self, strict: bool) -> i32 {
        if strict {
            match self {
                CliOutcome::Findings(results) if !results.is_empty() => 2,
                _ => self.exit_code(),
            }
        } else {
            self.exit_code()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mast_lint::Severity;

    fn err_finding(message: &str) -> LintResult {
        LintResult {
            severity: Severity::Error,
            message: message.to_string(),
            ..LintResult::default()
        }
    }

    fn warn_finding(message: &str) -> LintResult {
        LintResult {
            severity: Severity::Warning,
            message: message.to_string(),
            ..LintResult::default()
        }
    }

    #[test]
    fn success_arm_exits_zero() {
        assert_eq!(CliOutcome::Success.exit_code(), 0);
    }

    #[test]
    fn findings_with_only_warnings_exits_zero() {
        let outcome = CliOutcome::Findings(vec![warn_finding("hint")]);
        assert_eq!(outcome.exit_code(), 0);
    }

    #[test]
    fn findings_with_any_error_exits_two() {
        let outcome = CliOutcome::Findings(vec![warn_finding("hint"), err_finding("bad")]);
        assert_eq!(outcome.exit_code(), 2);
    }

    #[test]
    fn resolve_error_exits_three() {
        let outcome =
            CliOutcome::ResolveError(io::Error::new(io::ErrorKind::NotFound, "no mast.toml"));
        assert_eq!(outcome.exit_code(), 3);
    }

    #[test]
    fn hook_block_exits_two() {
        let outcome = CliOutcome::HookBlock("blocked".to_string());
        assert_eq!(outcome.exit_code(), 2);
    }

    // ── R8 strict-mode tests ──────────────────────────────────────────────────

    #[test]
    fn strict_success_exits_zero() {
        assert_eq!(CliOutcome::Success.exit_code_with_strict(true), 0);
    }

    #[test]
    fn strict_empty_findings_exits_zero() {
        let outcome = CliOutcome::Findings(vec![]);
        assert_eq!(outcome.exit_code_with_strict(true), 0);
    }

    #[test]
    fn strict_warning_only_exits_two() {
        // R8: with strict=true, warning-only findings escalate to exit 2.
        let outcome = CliOutcome::Findings(vec![warn_finding("hint")]);
        assert_eq!(outcome.exit_code_with_strict(true), 2);
    }

    #[test]
    fn strict_error_findings_exits_two() {
        let outcome = CliOutcome::Findings(vec![err_finding("bad")]);
        assert_eq!(outcome.exit_code_with_strict(true), 2);
    }

    #[test]
    fn non_strict_warning_only_still_exits_zero() {
        // R8 no_op: without strict, warning-only findings still exit 0.
        let outcome = CliOutcome::Findings(vec![warn_finding("hint")]);
        assert_eq!(outcome.exit_code_with_strict(false), 0);
    }

    #[test]
    fn strict_resolve_error_exits_three() {
        let outcome =
            CliOutcome::ResolveError(io::Error::new(io::ErrorKind::NotFound, "no mast.toml"));
        assert_eq!(outcome.exit_code_with_strict(true), 3);
    }

    #[test]
    fn strict_hook_block_exits_two() {
        let outcome = CliOutcome::HookBlock("blocked".to_string());
        assert_eq!(outcome.exit_code_with_strict(true), 2);
    }
}

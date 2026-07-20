//! Output envelope for all mutation operations.

use async_graphql::{Enum, SimpleObject};

/// GraphQL enum for finding severity.
///
/// A schema-local ADT — intentionally NOT imported from `mast_lint_schema::Severity`
/// to avoid inverting the dep edge (lint consumes schema, not vice-versa).
/// Mapped at the projection boundary in `From<GateError> for Finding` and
/// in the per-finding pipeline projection.
#[derive(Enum, Copy, Clone, Eq, PartialEq, Debug)]
pub enum Severity {
    /// The finding blocks the mutation (write gate error).
    Error,
    /// The finding is advisory; the mutation may still succeed.
    Warning,
    /// Informational; no gating impact.
    Info,
}

/// A single validation or write-barrier finding projected at the
/// `MutationRoot` boundary.
///
/// `GateError` from the mask layer projects into `Finding` here; linker
/// findings from the post-write pipeline also flow through this type when
/// available.  S6 seam (swarm-execution-guide §S6).
#[derive(SimpleObject, Clone, Debug)]
pub struct Finding {
    /// Machine-readable finding code (e.g. `"mask/empty-mask"`,
    /// `"mask/clear-required"`, `"gate/baseline-mismatch"`).
    pub code: String,
    /// Finding severity.
    pub severity: Severity,
    /// Source line (1-based; 0 when not applicable).
    pub line: i32,
    /// Source column (1-based; 0 when not applicable).
    pub col: i32,
    /// Human-readable message.
    pub message: String,
    /// Optional entry-level context (e.g. the collection name for a
    /// keyed-leaf gate error, or the field name for a scalar gate error).
    pub entry: Option<String>,
}

impl Finding {
    /// Construct a write-barrier error finding with no source position.
    pub fn gate_error(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            severity: Severity::Error,
            line: 0,
            col: 0,
            message: message.into(),
            entry: None,
        }
    }

    /// Construct a write-barrier error finding with an entry label.
    pub fn gate_error_with_entry(
        code: impl Into<String>,
        message: impl Into<String>,
        entry: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            severity: Severity::Error,
            line: 0,
            col: 0,
            message: message.into(),
            entry: Some(entry.into()),
        }
    }
}

/// Mismatch detail returned when a CAS `base_fingerprint` does not match the
/// spec's current content hash.
#[derive(SimpleObject, Clone, Debug)]
pub struct BaselineMismatch {
    /// The fingerprint the caller expected (from their last `spec read`).
    pub expected: String,
    /// The fingerprint the server found (the current content).
    pub found: String,
}

/// Output for all mutation operations.
///
/// Per `presentation-layer` R4 `mutation_handler` + S6 seam
/// (swarm-execution-guide §S6): the stable wire shape now carries
/// typed `findings` (not a flat `[String]`), a `base_fingerprint` on
/// every committed write for CAS chaining, a `formatted_preview` for
/// dry-run mode, and a `baseline_mismatch` detail when a CAS check fails.
///
/// The legacy `warnings: [String!]!` field is retained during the
/// transition period so existing callers (serve resolvers for
/// `write_spec`/`create_spec`/`delete_spec`) continue to work until P2-T14
/// or a follow-up migration cleans them up.
#[derive(SimpleObject)]
pub struct MutationResult {
    /// Whether the mutation succeeded.
    pub success: bool,
    /// Human-readable message (error description on failure, confirmation on success).
    pub message: Option<String>,
    /// Typed findings from the validation and write-barrier pipeline.
    /// On success this may contain warnings; on failure it contains the
    /// blocking error(s).
    pub findings: Vec<Finding>,
    /// Canonical formatted preview of the post-mutation spec text.
    /// Populated on dry-run; `None` on committed writes.
    pub formatted_preview: Option<String>,
    /// Content fingerprint of the spec AFTER the mutation (committed writes)
    /// or of the current spec (dry-run / pre-mutation).
    ///
    /// Returned on EVERY committed write so the caller can chain CAS operations
    /// without a second `spec read` round-trip (ADR-015 agent affordance).
    pub base_fingerprint: Option<String>,
    /// Present when a CAS `base_fingerprint` check fails: carries the caller's
    /// expected fingerprint and the server's current fingerprint so the caller
    /// can decide whether to re-read and retry.
    pub baseline_mismatch: Option<BaselineMismatch>,
    /// Non-error findings as plain strings (legacy surface, kept during
    /// transition).  New callers should prefer `findings`.
    pub warnings: Vec<String>,
}

impl MutationResult {
    /// Construct a success result with no findings.
    pub fn ok(warnings: Vec<String>) -> Self {
        Self {
            success: true,
            message: None,
            findings: Vec::new(),
            formatted_preview: None,
            base_fingerprint: None,
            baseline_mismatch: None,
            warnings,
        }
    }

    /// Construct a failure result with an error message and no typed findings.
    pub fn err(message: impl Into<String>) -> Self {
        Self {
            success: false,
            message: Some(message.into()),
            findings: Vec::new(),
            formatted_preview: None,
            base_fingerprint: None,
            baseline_mismatch: None,
            warnings: Vec::new(),
        }
    }

    /// Construct a success result with typed findings + post-commit fingerprint.
    pub fn committed(findings: Vec<Finding>, base_fingerprint: String) -> Self {
        Self {
            success: true,
            message: None,
            findings,
            formatted_preview: None,
            base_fingerprint: Some(base_fingerprint),
            baseline_mismatch: None,
            warnings: Vec::new(),
        }
    }

    /// Construct a dry-run result with typed findings + preview.
    pub fn dry_run(
        findings: Vec<Finding>,
        formatted_preview: String,
        base_fingerprint: String,
    ) -> Self {
        Self {
            success: true,
            message: None,
            findings,
            formatted_preview: Some(formatted_preview),
            base_fingerprint: Some(base_fingerprint),
            baseline_mismatch: None,
            warnings: Vec::new(),
        }
    }

    /// Construct a failure result with typed findings.
    pub fn failed(findings: Vec<Finding>) -> Self {
        let msg = findings
            .iter()
            .find(|f| f.severity == Severity::Error)
            .map(|f| f.message.clone());
        Self {
            success: false,
            message: msg,
            findings,
            formatted_preview: None,
            base_fingerprint: None,
            baseline_mismatch: None,
            warnings: Vec::new(),
        }
    }

    /// Construct a CAS mismatch failure.
    pub fn mismatch(expected: String, found: String) -> Self {
        Self {
            success: false,
            message: Some(format!(
                "base fingerprint mismatch: expected {expected}, found {found}"
            )),
            findings: vec![Finding::gate_error(
                "gate/baseline-mismatch",
                format!("base fingerprint mismatch: expected {expected}, found {found}"),
            )],
            formatted_preview: None,
            base_fingerprint: Some(found.clone()),
            baseline_mismatch: Some(BaselineMismatch { expected, found }),
            warnings: Vec::new(),
        }
    }
}

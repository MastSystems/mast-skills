#![forbid(unsafe_code)]
//! redb-backed `WritePersist` implementation for the `mast serve` daemon.
//!
//! `RedbPersistBackend` is the `mast-serve` implementation of the
//! [`mast_schema::WritePersist`] seam (S7).  It performs the same
//! parse → mutate → pipeline_tail cycle as `FilePersistBackend`
//! in `cmd/mast`.
//!
//! ## Why split persist and reconcile?
//!
//! `pipeline_tail` writes canonical bytes to disk.  Reconciling the served
//! corpus (re-parse disk, write redb snapshot, swap `CorpusHandle`) requires
//! the `Repository` mutex and is done by the serve daemon's `ReconcileHook`
//! which is injected via context and called by the facade `MutationRoot`
//! after a successful write (HARD-1 / ADR-016).  The `WritePersist` trait
//! covers only the disk write so that the same `MutationRoot` can work in
//! both in-process (`cmd/mast`, no reconcile needed) and daemon (`mast serve`,
//! reconcile after persist via `ReconcileHook`).
//!
//! ## Atomicity (ATOMICITY DECISION — P2-T12)
//!
//! - `parse_spec_from_text` → move into local `sf` (fresh transient per write).
//! - `mutate(&mut sf)` returns `Err(GateError)` → transient dropped, nothing
//!   persisted (manager Write-barrier gate).
//! - `pipeline_tail`'s compare-and-swap + atomic write (manager-transact A3).

use std::sync::Arc;

use mast_lang_ast::Ast;
use mast_manager::patch::{MarchFile, MtypesFile, SpecFile};
use mast_manager::pipeline::{pipeline_tail, PipelineError};
use mast_manager::write::{
    create_spec as mc_create_spec, delete_spec as mc_delete_spec, parse_march_from_text,
    parse_mtypes_from_text, parse_spec_from_text, write_spec as mc_write_spec, SpecCreateKind,
};
use mast_schema::{
    BatchPersistOp, BatchPersistOutcome, Finding, GateError, MarchMutateFn, MaskApply,
    MtypesMutateFn, PersistError, PersistOutcome, Severity, WritePersist,
};

/// redb-backed `WritePersist` backend for the serve daemon.
///
/// Wraps `pipeline_tail` from `mast-manager-core` (re-exported via
/// `mast-manager`).
///
/// After a successful `persist`, `write_spec`, `create_spec`, or `delete_spec`
/// call, the facade `MutationRoot` calls the injected `ReconcileHook` (if
/// present) to refresh the served corpus.  The backend itself does NOT
/// reconcile the corpus — that is the hook's responsibility.
pub struct RedbPersistBackend {
    /// Workspace root.
    root: String,
}

impl RedbPersistBackend {
    pub fn new(root: impl Into<String>) -> Self {
        RedbPersistBackend { root: root.into() }
    }

    pub fn arc(root: impl Into<String>) -> Arc<dyn WritePersist> {
        Arc::new(RedbPersistBackend::new(root))
    }
}

/// Parse an optional kind string to [`SpecCreateKind`].
fn parse_kind(kind: Option<&str>) -> Option<SpecCreateKind> {
    match kind.unwrap_or("mspec") {
        "mspec" => Some(SpecCreateKind::Mspec),
        "march" => Some(SpecCreateKind::March),
        "mtypes" => Some(SpecCreateKind::Mtypes),
        _ => None,
    }
}

impl WritePersist for RedbPersistBackend {
    fn persist(
        &self,
        spec_id: &str,
        base_fingerprint: Option<&str>,
        dry_run: bool,
        mutate: &dyn Fn(&mut SpecFile) -> Result<(), GateError>,
    ) -> Result<PersistOutcome, PersistError> {
        // ── Load corpus + resolve spec text ──────────────────────────────────
        let (graph, _issues, root_str, specs_dir_str) =
            mast_lint::load_corpus_inputs(&self.root)
                .map_err(|e| PersistError::Other(format!("corpus load: {e}")))?;
        let corpus = mast_store::Corpus::from_specs(&graph, &root_str, &specs_dir_str);

        let spec_record = corpus
            .spec_by_id(spec_id)
            .ok_or_else(|| PersistError::Other(format!("spec {spec_id:?} not found")))?;

        let raw = if !spec_record.formatted.is_empty() {
            spec_record.formatted.clone()
        } else {
            std::fs::read_to_string(&spec_record.file_path)
                .map_err(|e| PersistError::Other(format!("read: {e}")))?
        };

        // ── Parse → mutate → pipeline_tail ───────────────────────────────────
        let mut sf: SpecFile =
            parse_spec_from_text(&raw).map_err(|e| PersistError::Other(format!("parse: {e}")))?;

        mutate(&mut sf).map_err(PersistError::Gate)?;

        match pipeline_tail(
            &self.root,
            spec_id,
            &Ast::Mspec(sf),
            false,
            false,
            base_fingerprint,
            dry_run,
        ) {
            Ok(result) => {
                let findings: Vec<Finding> = result
                    .warnings
                    .into_iter()
                    .map(lint_finding_to_wire)
                    .collect();
                Ok(PersistOutcome {
                    findings,
                    base_fingerprint: result.base_fingerprint,
                    canonical: result.canonical,
                })
            }
            Err(PipelineError::BaselineMismatch { expected, found }) => {
                Err(PersistError::BaselineMismatch { expected, found })
            }
            // POLISH-1: carry the real lint findings instead of collapsing
            // to PersistError::Other(e.to_string()) which drops the messages.
            Err(PipelineError::Lint(lints)) => Err(PersistError::Lint(
                lints.into_iter().map(lint_finding_to_wire).collect(),
            )),
            Err(e) => Err(PersistError::Other(e.to_string())),
        }
    }

    fn write_spec(
        &self,
        spec_id: &str,
        content: &str,
        base_fingerprint: Option<&str>,
        run_link: bool,
    ) -> Result<Vec<Finding>, PersistError> {
        match mc_write_spec(
            &self.root,
            spec_id,
            content,
            Some(spec_id),
            run_link,
            false,
            base_fingerprint,
        ) {
            Ok(result) => {
                let warnings: Vec<Finding> = result
                    .warnings
                    .into_iter()
                    .filter(|f| f.severity != mast_lint::Severity::Error)
                    .map(lint_finding_to_wire)
                    .collect();
                Ok(warnings)
            }
            // CARD FIX-2: return the STRUCTURED variant (like the `persist*`
            // methods) so the resolver routes it through `MutationResult::mismatch`
            // and the CLI emits the R25 message via `render_cas_mismatch`. An
            // absent file carries `found = "missing"`, preserving the R25
            // `missing` token inside the compliant wording. Cross-backend parity
            // with the executor backend is mandatory (R25).
            Err(PipelineError::BaselineMismatch { expected, found }) => {
                Err(PersistError::BaselineMismatch { expected, found })
            }
            Err(PipelineError::Lint(lints)) => Err(PersistError::Lint(
                lints.into_iter().map(lint_finding_to_wire).collect(),
            )),
            Err(e) => Err(PersistError::Other(e.to_string())),
        }
    }

    fn create_spec(
        &self,
        spec_id: &str,
        title: &str,
        status: Option<&str>,
        kind: Option<&str>,
    ) -> Result<(), String> {
        let kind = parse_kind(kind).ok_or_else(|| {
            format!(
                "unknown kind {:?} — expected one of: mspec, march, mtypes",
                kind.unwrap_or("")
            )
        })?;
        let status_str = status.unwrap_or("pending");
        mc_create_spec(&self.root, spec_id, title, status_str, kind).map_err(|e| e.to_string())?;
        Ok(())
    }

    fn delete_spec(&self, spec_id: &str) -> Result<(), String> {
        mc_delete_spec(&self.root, spec_id, true).map_err(|e| e.to_string())?;
        Ok(())
    }

    fn persist_march(
        &self,
        spec_id: &str,
        base_fingerprint: Option<&str>,
        dry_run: bool,
        mutate: &MarchMutateFn<'_>,
    ) -> Result<PersistOutcome, PersistError> {
        // `.march` files ingest as Domain nodes (NodeId::domain), NOT as
        // NodeId::spec — use `domain_by_id` instead of `spec_by_id` (BUGFIX-1).
        let (graph, _issues, root_str, specs_dir_str) =
            mast_lint::load_corpus_inputs(&self.root)
                .map_err(|e| PersistError::Other(format!("corpus load: {e}")))?;
        let corpus = mast_store::Corpus::from_specs(&graph, &root_str, &specs_dir_str);

        let domain_data = corpus
            .domain_by_id(spec_id)
            .ok_or_else(|| PersistError::Other(format!("march {spec_id:?} not found")))?;

        let raw = if !domain_data.formatted.is_empty() {
            domain_data.formatted.clone()
        } else {
            std::fs::read_to_string(&domain_data.file_path)
                .map_err(|e| PersistError::Other(format!("read: {e}")))?
        };

        let mut mf: MarchFile =
            parse_march_from_text(&raw).map_err(|e| PersistError::Other(format!("parse: {e}")))?;

        mutate(&mut mf).map_err(PersistError::Gate)?;

        match pipeline_tail(
            &self.root,
            spec_id,
            &Ast::March(mf),
            false,
            false,
            base_fingerprint,
            dry_run,
        ) {
            Ok(result) => {
                let findings: Vec<Finding> = result
                    .warnings
                    .into_iter()
                    .map(lint_finding_to_wire)
                    .collect();
                Ok(PersistOutcome {
                    findings,
                    base_fingerprint: result.base_fingerprint,
                    canonical: result.canonical,
                })
            }
            Err(PipelineError::BaselineMismatch { expected, found }) => {
                Err(PersistError::BaselineMismatch { expected, found })
            }
            // POLISH-1: carry the real lint findings (march path).
            Err(PipelineError::Lint(lints)) => Err(PersistError::Lint(
                lints.into_iter().map(lint_finding_to_wire).collect(),
            )),
            Err(e) => Err(PersistError::Other(e.to_string())),
        }
    }

    fn persist_mtypes(
        &self,
        spec_id: &str,
        base_fingerprint: Option<&str>,
        dry_run: bool,
        mutate: &MtypesMutateFn<'_>,
    ) -> Result<PersistOutcome, PersistError> {
        // `.mtypes` files ingest as EdgeType/ComponentType nodes — use
        // `vocab_file_by_id` instead of `spec_by_id` (BUGFIX-1).
        let (graph, _issues, root_str, specs_dir_str) =
            mast_lint::load_corpus_inputs(&self.root)
                .map_err(|e| PersistError::Other(format!("corpus load: {e}")))?;
        let corpus = mast_store::Corpus::from_specs(&graph, &root_str, &specs_dir_str);

        let (file_path, formatted) = corpus
            .vocab_file_by_id(spec_id)
            .ok_or_else(|| PersistError::Other(format!("mtypes {spec_id:?} not found")))?;

        let raw = if !formatted.is_empty() {
            formatted
        } else {
            std::fs::read_to_string(&file_path)
                .map_err(|e| PersistError::Other(format!("read: {e}")))?
        };

        let mut mf: MtypesFile =
            parse_mtypes_from_text(&raw).map_err(|e| PersistError::Other(format!("parse: {e}")))?;

        mutate(&mut mf).map_err(PersistError::Gate)?;

        match pipeline_tail(
            &self.root,
            spec_id,
            &Ast::MarchTypes(mf),
            false,
            false,
            base_fingerprint,
            dry_run,
        ) {
            Ok(result) => {
                let findings: Vec<Finding> = result
                    .warnings
                    .into_iter()
                    .map(lint_finding_to_wire)
                    .collect();
                Ok(PersistOutcome {
                    findings,
                    base_fingerprint: result.base_fingerprint,
                    canonical: result.canonical,
                })
            }
            Err(PipelineError::BaselineMismatch { expected, found }) => {
                Err(PersistError::BaselineMismatch { expected, found })
            }
            // POLISH-1: carry the real lint findings (mtypes path).
            Err(PipelineError::Lint(lints)) => Err(PersistError::Lint(
                lints.into_iter().map(lint_finding_to_wire).collect(),
            )),
            Err(e) => Err(PersistError::Other(e.to_string())),
        }
    }

    fn persist_batch(
        &self,
        ops: Vec<BatchPersistOp>,
        dry_run: bool,
        allow_breaking: bool,
    ) -> Result<BatchPersistOutcome, PersistError> {
        // ── Load corpus (shared for all ops) ─────────────────────────────────
        let (graph, _issues, root_str, specs_dir_str) =
            mast_lint::load_corpus_inputs(&self.root)
                .map_err(|e| PersistError::Other(format!("corpus load: {e}")))?;
        let corpus = mast_store::Corpus::from_specs(&graph, &root_str, &specs_dir_str);

        // ── Parse + apply mask for each op ───────────────────────────────────
        let mut batch_items: Vec<mast_manager::pipeline::BatchItem> = Vec::with_capacity(ops.len());

        for op in ops {
            let spec_id = op.selector.spec_id.clone();

            let spec_record = corpus.spec_by_id(&spec_id).ok_or_else(|| {
                PersistError::Other(format!("spec {spec_id:?} not found in corpus"))
            })?;

            let raw = if !spec_record.formatted.is_empty() {
                spec_record.formatted.clone()
            } else {
                std::fs::read_to_string(&spec_record.file_path)
                    .map_err(|e| PersistError::Other(format!("read spec {spec_id:?}: {e}")))?
            };

            let mut sf: SpecFile = parse_spec_from_text(&raw)
                .map_err(|e| PersistError::Other(format!("parse {spec_id:?}: {e}")))?;

            op.mask.apply_all(&mut sf).map_err(PersistError::Gate)?;

            batch_items.push(mast_manager::pipeline::BatchItem { spec_id, sf });
        }

        // ── Delegate to batch_pipeline (lint, gate, atomic write) ─────────────
        use mast_manager::pipeline::{batch_pipeline, PipelineError};

        match batch_pipeline(&self.root, batch_items, dry_run, allow_breaking) {
            Ok(result) => {
                let findings: Vec<Finding> = result
                    .warnings
                    .into_iter()
                    .map(lint_finding_to_wire)
                    .collect();
                if dry_run {
                    Ok(BatchPersistOutcome::DryRun {
                        previews: result.previews,
                        findings,
                    })
                } else {
                    Ok(BatchPersistOutcome::Committed { findings })
                }
            }
            Err(PipelineError::Lint(lints)) => {
                // POLISH-1: carry the real lint findings instead of collapsing
                // to the generic "batch rejected: <first msg>" string.
                Err(PersistError::Lint(
                    lints.into_iter().map(lint_finding_to_wire).collect(),
                ))
            }
            Err(e) => Err(PersistError::Other(e.to_string())),
        }
    }
}

// ─── Helpers ─────────────────────────────────────────────────────────────────

fn lint_finding_to_wire(f: mast_lint::Result) -> Finding {
    let severity = match f.severity {
        mast_lint::Severity::Error => Severity::Error,
        mast_lint::Severity::Warning => Severity::Warning,
        mast_lint::Severity::Info => Severity::Info,
    };
    Finding {
        code: f.code.to_string(),
        severity,
        line: f.pos.line as i32,
        col: f.pos.col as i32,
        message: f.message,
        entry: None,
    }
}

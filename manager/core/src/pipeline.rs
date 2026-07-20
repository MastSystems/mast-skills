#![forbid(unsafe_code)]

use mast_lang_ast::{Ast, SpecFile};
use mast_lint::Severity;
use mast_lint_export::Result as Finding;
use std::path::Path;

#[derive(thiserror::Error, Debug)]
pub enum PipelineError {
    #[error("parse error: {}", format_parse_errors(.0.as_slice()))]
    Parse(Vec<mast_lang_parser::ParseError>),

    #[error("spec ID mismatch: argument {argument:?} but content has {content:?}")]
    SpecIdMismatch { argument: String, content: String },

    #[error("lint error")]
    Lint(Vec<Finding>),

    #[error("corpus load failed: {0}")]
    CorpusLoad(String),

    #[error("invalid spec ID {0:?}")]
    InvalidSpecId(String),

    #[error("{0}")]
    Io(#[from] std::io::Error),

    #[error("{0}")]
    Containment(#[from] mast_internal_utils::path::OutsideRootError),

    #[error("cross-spec link errors after write; rolled back")]
    LinkAfterWrite(Vec<Finding>),

    #[error("post-write linker warnings under --strict")]
    LinkWarningsStrict(Vec<Finding>),

    #[error("config: {0}")]
    Config(String),

    #[error("non-ascii content: {0}")]
    NonAscii(String),

    #[error("spec already exists: {0}")]
    AlreadyExists(String),

    #[error("unknown spec {0:?}")]
    UnknownSpec(String),

    #[error("--confirm is required")]
    ConfirmRequired,

    #[error("patch failed: {0}")]
    PatchFailed(#[from] crate::patch::PatchError),

    #[error("baseline mismatch -- spec changed since read (expected {expected}, found {found})")]
    BaselineMismatch { expected: String, found: String },
}

/// Render a `PipelineError::Parse` payload into a single-line message that
/// preserves the `line N col M` the parser already computed. Each `ParseError`
/// Displays as `line {n} col {m}: <detail>`; the variant previously collapsed
/// the whole vec to a bare `parse error`, forcing agents to hand-bisect a
/// locationless rejection. We surface the first error (parse errors are emitted
/// in source order, so this is the earliest) plus a count of the rest, so
/// `spec write` / `spec patch` emit an actionable diagnostic.
///
/// The `parse error` prefix is load-bearing: the CLI's `finding_path` exit-code
/// classifier (cli-api-contract R7, exit 2) matches it via `starts_with` in
/// `render_write_mutation_result` and `is_finding_message`.
fn format_parse_errors(errs: &[mast_lang_parser::ParseError]) -> String {
    match errs.split_first() {
        None => "unspecified".to_string(),
        Some((first, [])) => first.to_string(),
        Some((first, rest)) => format!("{first} (+{} more)", rest.len()),
    }
}

#[derive(Debug)]
pub struct PipelineResult {
    pub path: String,
    pub warnings: Vec<Finding>,
    /// Canonical bytes that *would* land on disk, populated only on a dry run
    /// (the DryRun seam — manager-layer R26). `None` on a committed write,
    /// where the bytes have already been written to `path`.
    pub canonical: Option<String>,
    /// Post-patch fingerprint for CAS chaining (DRYRUNFP).
    ///
    /// On a dry run: `content_fingerprint(canonical.as_bytes())` — the fp that
    /// a real commit of the SAME patch would produce on disk.  Use this value
    /// as `--base-fingerprint` for the follow-up committed write so the
    /// preview→commit chaining contract works without a spurious BaselineMismatch.
    ///
    /// `None` on a committed write (bytes are already on disk).
    pub base_fingerprint: Option<String>,
}

/// Write pipeline tail: lint → format → CAS → atomic-write → optional link-check.
///
/// Accepts any `Ast` variant so `.mspec`, `.march`, and `.mtypes` files can
/// all flow through the same pipeline (`lint-kind-dispatch` $lint_entry,
/// P5-T1 `pipeline_tail_ast_generalized`).  Callers that hold a `SpecFile`
/// wrap it: `&Ast::Mspec(sf.clone())`.
pub fn pipeline_tail(
    root: &str,
    spec_id: &str,
    ast: &Ast,
    run_link: bool,
    strict: bool,
    base_fingerprint: Option<&str>,
    dry_run: bool,
) -> Result<PipelineResult, PipelineError> {
    let results = mast_lint::lint_ast(ast);
    let warnings: Vec<Finding> = results
        .iter()
        .filter(|r| r.severity != Severity::Error)
        .cloned()
        .collect();
    if results.iter().any(|r| r.severity == Severity::Error) {
        return Err(PipelineError::Lint(results));
    }

    let canonical = mast_lang_format::format(ast);

    // ── ASCII gate (corpus-encoding I1/I2; ASCIIGATE) ─────────────────────────
    //
    // The corpus is ASCII-only: the loader runs `AsciiBuffer::parse` over every
    // byte before the lexer sees it. The mask write path merges raw scalar
    // `String`s (title/design/plan, define name/value) straight into the AST and
    // formats them WITHOUT re-entering the lexer, so the ASCII gate was skipped
    // -- a non-ASCII scalar persisted as raw UTF-8, exit 0, bricking the spec
    // (load rejects it forever after). Validating the canonical bytes here makes
    // the write reject EXACTLY what the loader rejects (write/read symmetry) for
    // ALL fields and ALL kinds (.mspec/.march/.mtypes) in one chokepoint. Placed
    // before the dry-run return below so the preview cannot green-light a
    // corrupting write either.
    ascii_gate(&canonical)?;

    let (corpus, _issues) = load_corpus(root)?;

    let path_str = resolve_spec_path(spec_id, &corpus)
        .ok_or_else(|| PipelineError::InvalidSpecId(spec_id.to_string()))?;
    let path = Path::new(&path_str);

    // ── DryRun seam (manager-layer R26 `dry_run_seam`) ────────────────────────
    //
    // A dry run returns the would-be result — canonical bytes, lint warnings,
    // and the POST-patch fingerprint (DRYRUNFP) for CAS chaining — WITHOUT any
    // side effect: no directory creation, no write lock, no atomic write.
    // Placed after the lint gate above (so a dry run reports lint errors exactly
    // as a real write does) and after path containment, which is a pure check.
    //
    // Returned `base_fingerprint`: `content_fingerprint(canonical.as_bytes())`
    // — the fp that a real commit of the SAME patch would produce on disk, so
    // the caller can use it as `--base-fingerprint` for the follow-up commit
    // without a spurious BaselineMismatch (DRYRUNFP fix).
    //
    // CAS enforcement in dry-run (POLISH-2): when a `base_fingerprint` IS
    // supplied, a stale fingerprint is rejected here with the SAME
    // `BaselineMismatch` error (real hex in both fields) as the real-write path
    // (lines 162-183 below). When NO fingerprint is supplied, dry-run stays
    // permissive. This ensures `--dry-run --base-fingerprint X` pre-validates
    // staleness correctly rather than silently returning a false-clean preview.
    if dry_run {
        mast_internal_utils::path::ensure_within_root(Path::new(corpus.root()), path)?;
        let on_disk: Option<Vec<u8>> = match std::fs::read(path) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(PipelineError::Io(e)),
        };

        // CAS gate — identical logic to the real-write path; no write occurs.
        if let Some(expected_fp) = base_fingerprint {
            match &on_disk {
                None => {
                    return Err(PipelineError::BaselineMismatch {
                        expected: expected_fp.to_string(),
                        found: "missing".to_string(),
                    });
                }
                Some(existing) => {
                    let found_fp = mast_internal_utils::content_fingerprint(existing);
                    if found_fp != expected_fp {
                        return Err(PipelineError::BaselineMismatch {
                            expected: expected_fp.to_string(),
                            found: found_fp,
                        });
                    }
                }
            }
        }

        // DRYRUNFP fix: return the fingerprint of the WOULD-BE POST-patch
        // canonical bytes, not the pre-patch on-disk fingerprint.
        //
        // The documented preview→commit chaining contract requires that the
        // fingerprint returned by a dry-run equals what a real commit of the
        // SAME patch would produce on disk.  A committed write writes
        // `canonical.as_bytes()` atomically, so the post-commit on-disk fp is
        // `content_fingerprint(canonical.as_bytes())`.  Returning that same
        // value here makes `--dry-run` → `--base-fingerprint <dry-run-fp>`
        // chaining work without a spurious `BaselineMismatch`.
        //
        // (The pre-patch on-disk fp was the former value; it is still available
        // via the POLISH-2 CAS gate above, but is NOT what callers need for
        // chaining.)
        let post_patch_fp = mast_internal_utils::content_fingerprint(canonical.as_bytes());
        return Ok(PipelineResult {
            path: path_str,
            warnings,
            canonical: Some(canonical),
            base_fingerprint: Some(post_patch_fp),
        });
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    mast_internal_utils::path::ensure_within_root(Path::new(corpus.root()), path)?;

    // Lock ordering: no in-process Mutex in this path; acquire the file lock
    // directly.  In the persist/transact path, the in-process Mutex is
    // acquired first, then lock_spec_writes — see persist/src/transact.rs.
    // This makes the read-prior → write → rollback sequence an atomic unit
    // against other OS processes (manager-transact A3).
    let _write_lock = mast_internal_utils::fs::lock_spec_writes(Path::new(corpus.root()))?;

    // Read existing file bytes.  We need them for two purposes:
    //   1. Compare-and-swap: if `base_fingerprint` is supplied, the on-disk
    //      content must match; missing file → mismatch (manager-transact A3).
    //   2. Rollback: if run_link succeeds then errors, restore prior bytes.
    // We always attempt the read when either CAS or rollback is needed.
    let need_prior = base_fingerprint.is_some() || run_link;
    let prior_content: Option<Vec<u8>> = if need_prior {
        match std::fs::read(path) {
            Ok(c) => Some(c),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(PipelineError::Io(e)),
        }
    } else {
        None
    };

    // Compare-and-swap check — inside the write lock (validate-inside-the-lock,
    // manager-transact A3).  A missing file is always a mismatch when
    // base_fingerprint is supplied: the fingerprint of empty input is NOT
    // equivalent to a non-existent file.
    if let Some(expected_fp) = base_fingerprint {
        match &prior_content {
            None => {
                // File does not exist — always a mismatch. `missing` keeps
                // the found slot a single deterministic token without
                // implying an on-disk empty file the way fnv("") would.
                return Err(PipelineError::BaselineMismatch {
                    expected: expected_fp.to_string(),
                    found: "missing".to_string(),
                });
            }
            Some(existing) => {
                let found_fp = mast_internal_utils::content_fingerprint(existing);
                if found_fp != expected_fp {
                    return Err(PipelineError::BaselineMismatch {
                        expected: expected_fp.to_string(),
                        found: found_fp,
                    });
                }
            }
        }
    }

    mast_internal_utils::fs::atomic_write(path, canonical.as_bytes())?;

    if run_link {
        let link_results = mast_lint::check(root, None);
        let has_error = link_results.iter().any(|r| r.severity == Severity::Error);
        if has_error {
            match &prior_content {
                Some(content) => {
                    let _ = mast_internal_utils::fs::atomic_write(path, content);
                }
                None => {
                    let _ = std::fs::remove_file(path);
                }
            }
            return Err(PipelineError::LinkAfterWrite(link_results));
        }
        if strict {
            let link_warnings: Vec<_> = link_results
                .into_iter()
                .filter(|r| r.severity == Severity::Warning)
                .collect();
            if !link_warnings.is_empty() {
                return Err(PipelineError::LinkWarningsStrict(link_warnings));
            }
        }
    }

    Ok(PipelineResult {
        path: path_str,
        warnings,
        canonical: None,
        base_fingerprint: None,
    })
}

/// Reject canonical write bytes that contain any non-ASCII (byte >= 0x80) or
/// control/DEL char outside `{0x09,0x0A,0x0D,0x20..=0x7E}` -- the loader's exact
/// rule, reusing `AsciiBuffer::parse` so the write gate stays byte-for-byte
/// symmetric with the load gate (corpus-encoding I1/I2). REUSES the existing
/// `AsciiBuffer` entry point; no re-implementation of the ASCII logic here.
///
/// This is the single chokepoint that covers ALL scalar/header fields and ALL
/// three kinds (.mspec/.march/.mtypes), because every committed write formats
/// through this module just before persist.
fn ascii_gate(canonical: &str) -> Result<(), PipelineError> {
    mast_lang_ast::AsciiBuffer::parse(canonical.to_string())
        .map(|_| ())
        .map_err(|e| PipelineError::NonAscii(e.to_string()))
}

pub(crate) fn load_corpus(root: &str) -> Result<(mast_store::Corpus, Vec<Finding>), PipelineError> {
    let (graph, issues, root_str, specs_dir_str) = mast_lint::load_corpus_inputs(root)
        .map_err(|e| PipelineError::CorpusLoad(e.to_string()))?;
    let corpus = mast_store::Corpus::from_specs(&graph, &root_str, &specs_dir_str);
    Ok((corpus, issues))
}

pub(crate) fn resolve_spec_path(spec_id: &str, corpus: &mast_store::Corpus) -> Option<String> {
    // First: consult the corpus spec index. This covers .mspec records only —
    // .march domains and .mtypes files are indexed under different node kinds
    // (NodeId::domain etc.), so they fall through to the filesystem probe.
    if let Some(sr) = corpus.spec_by_id(spec_id) {
        return Some(sr.file_path);
    }
    if !valid_spec_id(spec_id) {
        return None;
    }
    // Second: probe the filesystem for an existing file of any supported extension.
    // This covers not-yet-indexed files (e.g. written but not yet reloaded).
    if let Some(p) = resolve_existing_spec_path(corpus.specs_dir(), spec_id) {
        return Some(p.to_string_lossy().into_owned());
    }
    // Fallback: new .mspec (back-compat: spec write can still create a new mspec).
    let path = Path::new(corpus.specs_dir()).join(format!("{}.mspec", spec_id));
    Some(path.to_string_lossy().into_owned())
}

/// Probe the filesystem for an existing spec file with any supported extension.
///
/// Probes `<specs_dir>/<spec_id>.mspec`, then `.march`, then `.mtypes`, in that
/// order. Returns the first path that exists, or `None` if none do.
///
/// Used as a fallback after `corpus.spec_by_id` for not-yet-indexed files, and
/// as the path resolution in `apply.rs` where no corpus record is available.
///
/// `spec_id` MUST already be validated via `valid_spec_id` before calling this;
/// callers are responsible for ensuring the result stays within `ensure_within_root`.
pub fn resolve_existing_spec_path(specs_dir: &str, spec_id: &str) -> Option<std::path::PathBuf> {
    for ext in &["mspec", "march", "mtypes"] {
        let p = Path::new(specs_dir).join(format!("{}.{}", spec_id, ext));
        if p.exists() {
            return Some(p);
        }
    }
    None
}

pub(crate) fn valid_spec_id(id: &str) -> bool {
    if id.is_empty() {
        return false;
    }
    let bytes = id.as_bytes();
    if bytes[0] == b'-' {
        return false;
    }
    bytes
        .iter()
        .all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

// ── Batch pipeline (P6-T1) ────────────────────────────────────────────────────

/// One item in a batch write: a spec ID and the post-mask `SpecFile`.
///
/// The caller (e.g. `FilePersistBackend::persist_batch`) resolves the file path,
/// parses the raw spec, and applies the mask before constructing this item.
pub struct BatchItem {
    pub spec_id: String,
    pub sf: SpecFile,
}

/// Result of a successful `batch_pipeline` call.
#[derive(Debug)]
pub struct BatchResult {
    /// Accumulated per-file lint warnings (non-blocking).
    pub warnings: Vec<Finding>,
    /// Per-spec `(spec_id, canonical_text)` previews — populated only on dry-run.
    pub previews: Vec<(String, String)>,
}

/// Apply a batch of pre-masked `SpecFile`s atomically.
///
/// ## Contract (P6-T1)
///
/// 1. Loads the corpus once (shared).
/// 2. For each item: runs per-file lint, formats to canonical bytes, resolves the
///    path. Aborts (returning `Err`) if any per-file lint produces an
///    error-severity finding — these carry `Barrier::Write` by construction (P4-T2).
/// 3. End-state barrier gate evaluated ONCE across all accumulated findings:
///    `allow_breaking` suppresses warnings from `Barrier::Link` codes only;
///    `Barrier::Write` findings (Severity::Error) always block.
/// 4. If `dry_run`: returns previews without writing.
/// 5. Otherwise: acquires the cross-process write lock ONCE and writes all
///    files atomically (temp-rename per file). On any I/O failure, already-
///    written files are rolled back to their prior bytes — no partial commit.
///
/// P6-T1: one lock, one gate, all-or-nothing.
// `written_count` is a rollback cursor (how many files committed so far), not a
// plain index — keep the explicit counter rather than risk an `.enumerate()`
// off-by-one in the failure/rollback path.
#[allow(clippy::explicit_counter_loop)]
pub fn batch_pipeline(
    root: &str,
    items: Vec<BatchItem>,
    dry_run: bool,
    allow_breaking: bool,
) -> Result<BatchResult, PipelineError> {
    use mast_lint_export::Barrier;

    // ── Step 1: Load corpus (shared) ─────────────────────────────────────────
    let (corpus, _issues) = load_corpus(root)?;

    // ── Step 2: Per-file lint + format + path resolution ─────────────────────
    // Aborts on any error-severity (Barrier::Write) lint finding before writes.
    struct Prepared {
        spec_id: String,
        path: String,
        canonical: String,
    }

    let mut prepared: Vec<Prepared> = Vec::with_capacity(items.len());
    let mut all_warnings: Vec<Finding> = Vec::new();

    for item in items {
        let findings = mast_lint::lint(&item.sf);

        // Error-severity ≡ Barrier::Write by construction (P4-T2). Reject the
        // whole batch — the end-state gate fires on Write for this item.
        if findings.iter().any(|f| f.severity == Severity::Error) {
            return Err(PipelineError::Lint(findings));
        }

        // Non-error findings accumulate for the end-state report.
        all_warnings.extend(
            findings
                .into_iter()
                .filter(|f| f.severity != Severity::Error),
        );

        let canonical = mast_lang_format::format_spec(&item.sf);

        // ASCII gate (ASCIIGATE): reject non-ASCII canonical bytes before any
        // write -- same loader-symmetric rule as the single-write `pipeline_tail`
        // path. The mask scalar resolvers (title/define/header) merge raw strings
        // without re-entering the lexer, so this is the chokepoint that closes the
        // write-accepts-what-read-rejects gap for the batch (GraphQL `patchSpec`)
        // path. Runs before the dry-run preview return below.
        ascii_gate(&canonical)?;

        let path = resolve_spec_path(&item.spec_id, &corpus)
            .ok_or_else(|| PipelineError::InvalidSpecId(item.spec_id.clone()))?;

        // Containment check: every target must be within the workspace root.
        mast_internal_utils::path::ensure_within_root(
            std::path::Path::new(corpus.root()),
            std::path::Path::new(&path),
        )?;

        prepared.push(Prepared {
            spec_id: item.spec_id,
            path,
            canonical,
        });
    }

    // ── Step 3: End-state barrier gate (once across all items) ───────────────
    //
    // Write-barrier violations were already caught in Step 2 (per-file lint).
    //
    // Cross-spec linker gate (D7): run `check_with_overrides` over the
    // post-mask corpus SET — the full repository with the batch's canonical
    // text substituted for on-disk content — to catch jointly-invalid batches
    // that per-file lint cannot detect (e.g. two ops minting the same spec ID,
    // or a cross-spec ref that resolves only after both land).
    //
    // The `Overrides` map injects each item's canonical text by absolute path
    // so the linker reads post-mask bytes instead of the current on-disk bytes.
    // `allow_breaking` gates whether Link-barrier findings block the batch.
    {
        let mut overrides: std::collections::HashMap<String, String> =
            std::collections::HashMap::with_capacity(prepared.len());
        for p in &prepared {
            overrides.insert(p.path.clone(), p.canonical.clone());
        }

        let cross_spec_findings = mast_lint::check_with_overrides(root, None, Some(&overrides));

        // Collect Link-barrier findings from the cross-spec pass.
        let link_findings: Vec<Finding> = cross_spec_findings
            .into_iter()
            .filter(|f| f.code.barrier() == Barrier::Link)
            .collect();

        if !link_findings.is_empty() && !allow_breaking {
            return Err(PipelineError::Lint(link_findings));
        }

        // Accumulate any non-blocking Link-barrier findings as warnings.
        if allow_breaking {
            all_warnings.extend(
                link_findings
                    .into_iter()
                    .filter(|f| f.severity != mast_lint::Severity::Error),
            );
        }
    }

    // ── Step 4: Dry-run — return previews without writing ────────────────────
    if dry_run {
        let previews: Vec<(String, String)> = prepared
            .into_iter()
            .map(|p| (p.spec_id, p.canonical))
            .collect();
        return Ok(BatchResult {
            warnings: all_warnings,
            previews,
        });
    }

    // ── Step 5: Acquire write lock ONCE, write all files atomically ───────────
    //
    // Lock ordering: no in-process Mutex on the pipeline_tail path (same as
    // single-spec writes); acquire the cross-process file write lock once for
    // the whole batch (manager-transact A3, P6-T1 one-lock contract).
    let _write_lock =
        mast_internal_utils::fs::lock_spec_writes(std::path::Path::new(corpus.root()))?;

    // Capture prior bytes for rollback INSIDE the write lock (consistent read).
    // All-or-nothing: on any write failure, restore already-written files.
    let mut prior_bytes: Vec<(String, Option<Vec<u8>>)> = Vec::with_capacity(prepared.len());
    for p in &prepared {
        let pb = match std::fs::read(std::path::Path::new(&p.path)) {
            Ok(b) => Some(b),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(PipelineError::Io(e)),
        };
        prior_bytes.push((p.path.clone(), pb));
    }

    // Write all files. Track how many succeed; on failure roll back all prior.
    let mut written_count = 0usize;
    for p in &prepared {
        if let Err(io_err) = mast_internal_utils::fs::atomic_write(
            std::path::Path::new(&p.path),
            p.canonical.as_bytes(),
        ) {
            // Roll back the files already written in this batch.
            for (path, prior) in prior_bytes.iter().take(written_count) {
                match prior {
                    Some(b) => {
                        let _ =
                            mast_internal_utils::fs::atomic_write(std::path::Path::new(path), b);
                    }
                    None => {
                        let _ = std::fs::remove_file(std::path::Path::new(path));
                    }
                }
            }
            return Err(PipelineError::Io(io_err));
        }
        written_count += 1;
    }

    Ok(BatchResult {
        warnings: all_warnings,
        previews: Vec::new(),
    })
}

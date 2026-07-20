#![forbid(unsafe_code)]

use crate::patch::Patch;
use crate::pipeline::{self, PipelineError, PipelineResult};
use mast_lang_ast::{Ast, FileKind, SpecFile};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpecCreateKind {
    Mspec,
    March,
    Mtypes,
}

/// Returns the `(extension, scaffold_content)` for a given `SpecCreateKind`.
///
/// The extension is the file extension (without the leading dot).
/// The scaffold content is a minimal valid file for that kind.
///
/// Consumed by `create_spec` (in-process) and by the serve resolver
/// (`mast-serve`) as seam S1 — both sides must call this helper so
/// daemon and in-process scaffolds stay byte-identical
/// (serve-daemon R7 `byte_identical_scaffold`).
///
/// `spec_id`, `title`, and `status` are interpolated into the content.
pub fn scaffold(
    kind: SpecCreateKind,
    spec_id: &str,
    title: &str,
    status: &str,
) -> (&'static str, String) {
    match kind {
        SpecCreateKind::Mspec => {
            let content = format!(
                "spec: {}\ntitle: {}\nstatus: {}\nversion: 1\n",
                spec_id, title, status
            );
            ("mspec", content)
        }
        SpecCreateKind::March => {
            // Minimal parseable march header — no body blocks.  The canonical
            // formatter emits NO `Components` header and NO `Edges` block for
            // empty slices (`lang-format` R13 `empty_block_omission`), so the
            // scaffold must NOT include those headers.
            let content = format!(
                "spec: {}\ntitle: {}\nstatus: {}\nversion: 1\n",
                spec_id, title, status
            );
            ("march", content)
        }
        SpecCreateKind::Mtypes => {
            // Minimal parseable mtypes header — no body blocks.  The canonical
            // formatter emits nothing for empty `EdgeTypes` / `ComponentTypes`
            // slices (`lang-format` R13 `empty_block_omission`), so the
            // scaffold must NOT include those headers.
            let content = format!(
                "spec: {}\ntitle: {}\nstatus: {}\nversion: 1\n",
                spec_id, title, status
            );
            ("mtypes", content)
        }
    }
}

pub fn write_spec(
    root: &str,
    spec_id: &str,
    raw_text: &str,
    expected_spec_id: Option<&str>,
    run_link: bool,
    strict: bool,
    base_fingerprint: Option<&str>,
) -> Result<PipelineResult, PipelineError> {
    // Validate spec_id first (path-traversal defense) — resolve AFTER validation
    // per the task guardrail.  The filesystem probe is only reachable with a
    // valid spec_id.
    if !pipeline::valid_spec_id(spec_id) {
        return Err(PipelineError::InvalidSpecId(spec_id.to_string()));
    }
    let cfg = mast_config::load(root).map_err(|e| PipelineError::Config(e.to_string()))?;
    let specs_dir_str = cfg.specs_dir.to_string_lossy().into_owned();

    // Resolve the file kind from the existing file on disk.  If no file exists
    // yet, default to `.mspec` (back-compat: `spec write` can still create a
    // new mspec, and `resolve_spec_path` in `pipeline_tail` will target that
    // extension).  P5-T2: all three kinds now flow through `pipeline_tail`; the
    // old `UnsupportedKind` rejection for `.march`/`.mtypes` is removed.
    let kind = pipeline::resolve_existing_spec_path(&specs_dir_str, spec_id)
        .and_then(|p| {
            p.extension().and_then(|e| e.to_str()).map(|ext| match ext {
                "march" => FileKind::March,
                "mtypes" => FileKind::MarchTypes,
                _ => FileKind::Mspec,
            })
        })
        .unwrap_or(FileKind::Mspec);

    let buf = mast_lang_ast::AsciiBuffer::parse(raw_text.to_string())
        .map_err(|e| PipelineError::NonAscii(e.to_string()))?;
    let (ast, parse_errs) = mast_lang_parser::parse_str(&buf, kind);
    if !parse_errs.is_empty() {
        return Err(PipelineError::Parse(parse_errs));
    }

    // Spec-ID mismatch check: all three file kinds carry a `spec:` header.
    // For `.mspec` the field is `SpecFile.spec_id`; for `.march`/`.mtypes` it
    // lives in `header_fields` under the `"spec"` key.
    if let Some(expected) = expected_spec_id {
        let actual = match &ast {
            Ast::Mspec(sf) => sf.spec_id.as_str().to_string(),
            Ast::March(mf) => mf
                .header_fields
                .iter()
                .find(|hf| hf.key == "spec")
                .map(|hf| hf.value.clone())
                .unwrap_or_default(),
            Ast::MarchTypes(mf) => mf
                .header_fields
                .iter()
                .find(|hf| hf.key == "spec")
                .map(|hf| hf.value.clone())
                .unwrap_or_default(),
        };
        if !actual.is_empty() && actual != expected {
            return Err(PipelineError::SpecIdMismatch {
                argument: expected.to_string(),
                content: actual,
            });
        }
    }

    pipeline::pipeline_tail(
        root,
        spec_id,
        &ast,
        run_link,
        strict,
        base_fingerprint,
        false,
    )
}

pub fn write_from_ast(root: &str, sf: &SpecFile) -> Result<PipelineResult, PipelineError> {
    let spec_id = sf.spec_id.as_str();
    pipeline::pipeline_tail(
        root,
        spec_id,
        &Ast::Mspec(sf.clone()),
        false,
        false,
        None,
        false,
    )
}

pub fn create_spec(
    root: &str,
    spec_id: &str,
    title: &str,
    status: &str,
    kind: SpecCreateKind,
) -> Result<PipelineResult, PipelineError> {
    let status = if status.is_empty() { "draft" } else { status };
    let cfg = mast_config::load(root).map_err(|e| PipelineError::Config(e.to_string()))?;

    match kind {
        SpecCreateKind::Mspec => create_mspec(root, spec_id, title, status, &cfg),
        SpecCreateKind::March | SpecCreateKind::Mtypes => {
            let (ext, content) = scaffold(kind, spec_id, title, status);
            create_template(spec_id, &cfg, ext, kind, &content)
        }
    }
}

fn create_mspec(
    root: &str,
    spec_id: &str,
    title: &str,
    status: &str,
    cfg: &mast_config::Config,
) -> Result<PipelineResult, PipelineError> {
    let path = cfg.specs_dir.join(format!("{}.mspec", spec_id));
    let path_str = path.to_string_lossy().into_owned();
    if path.exists() {
        return Err(PipelineError::AlreadyExists(path_str));
    }
    let content = format!(
        "spec: {}\ntitle: {}\nstatus: {}\nversion: 1\n",
        spec_id, title, status
    );
    let buf = mast_lang_ast::AsciiBuffer::parse(content)
        .map_err(|e| PipelineError::NonAscii(e.to_string()))?;
    let (sf, parse_errs) = mast_lang_parser::parse(&buf);
    if !parse_errs.is_empty() {
        return Err(PipelineError::Parse(parse_errs));
    }

    pipeline::pipeline_tail(root, spec_id, &Ast::Mspec(sf), false, false, None, false)
}

/// Create a `.march` or `.mtypes` file with canonical, parseable, lint-clean
/// bytes derived from the scaffold string.
///
/// BUGFIX-3: the old implementation raw-wrote the scaffold string, which
/// contained `Components\n`, `Edges\n`, `EdgeTypes\n`, `ComponentTypes\n`
/// block headers that the canonical formatter (`fmt_march_body` /
/// `fmt_mtypes_body`) emits ONLY when the corresponding slices are non-empty
/// (`lang-format` R13 `empty_block_omission`).  Those headers caused a
/// parse error ("header field 'Components' MUST be followed by ':'") and
/// `mast lint check` would fail while `create_spec` exited 0.
///
/// Fix: parse the scaffold through `parse_str` with the correct `FileKind`,
/// gate on lint errors, format to canonical bytes via `mast_lang_format::format`,
/// and write those canonical bytes — mirroring how `create_mspec` routes its
/// scaffold through `pipeline_tail`.
fn create_template(
    spec_id: &str,
    cfg: &mast_config::Config,
    ext: &str,
    kind: SpecCreateKind,
    content: &str,
) -> Result<PipelineResult, PipelineError> {
    let path = cfg.specs_dir.join(format!("{}.{}", spec_id, ext));
    let path_str = path.to_string_lossy().into_owned();
    if path.exists() {
        return Err(PipelineError::AlreadyExists(path_str));
    }

    // Derive the FileKind from the SpecCreateKind so the parser interprets
    // the scaffold correctly.
    let file_kind = match kind {
        SpecCreateKind::March => FileKind::March,
        SpecCreateKind::Mtypes => FileKind::MarchTypes,
        SpecCreateKind::Mspec => unreachable!("create_template only called for March/Mtypes"),
    };

    // Parse → lint-gate → format into canonical bytes.
    let buf = mast_lang_ast::AsciiBuffer::parse(content.to_string())
        .map_err(|e| PipelineError::NonAscii(e.to_string()))?;
    let (ast, parse_errs) = mast_lang_parser::parse_str(&buf, file_kind);
    if !parse_errs.is_empty() {
        return Err(PipelineError::Parse(parse_errs));
    }

    // Lint gate: per-file errors block the write (same barrier as pipeline_tail).
    let findings = mast_lint::lint_ast(&ast);
    let warnings: Vec<mast_lint_export::Result> = findings
        .iter()
        .filter(|r| r.severity != mast_lint::Severity::Error)
        .cloned()
        .collect();
    if findings
        .iter()
        .any(|r| r.severity == mast_lint::Severity::Error)
    {
        return Err(PipelineError::Lint(findings));
    }

    // Format to canonical bytes — the formatter guarantees idempotency and
    // empty-block omission, so the written file will parse + round-trip cleanly.
    let canonical = mast_lang_format::format(&ast);

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    mast_internal_utils::path::ensure_within_root(&cfg.root, &path)?;
    mast_internal_utils::fs::atomic_write(&path, canonical.as_bytes())?;
    Ok(PipelineResult {
        path: path_str,
        warnings,
        canonical: None,
        base_fingerprint: None,
    })
}

pub fn patch_spec(
    root: &str,
    spec_id: &str,
    patch: Patch,
) -> Result<PipelineResult, PipelineError> {
    use crate::patch::{upsert_header_field, validate_header_set, PatchError};

    let (corpus, _issues) = pipeline::load_corpus(root)?;

    // ── 3-way target resolution (REM-C): mirrors BUGFIX-1 in `run_spec_read` ──
    // Probe spec → domain → vocab to resolve all three file kinds.  Before this
    // fix only `spec_by_id` (mspec-only) was tried, so `.march`/`.mtypes`
    // targets exited 1 with "unknown spec".

    // 1. Try .mspec (existing path).
    if let Some(spec) = corpus.spec_by_id(spec_id) {
        let raw = if !spec.formatted.is_empty() {
            spec.formatted.clone()
        } else {
            std::fs::read_to_string(&spec.file_path)?
        };

        let buf = mast_lang_ast::AsciiBuffer::parse(raw)
            .map_err(|e| PipelineError::NonAscii(e.to_string()))?;
        let (mut sf, parse_errs) = mast_lang_parser::parse(&buf);
        if !parse_errs.is_empty() {
            return Err(PipelineError::Parse(parse_errs));
        }

        patch.apply(&mut sf).map_err(PipelineError::PatchFailed)?;

        return pipeline::pipeline_tail(root, spec_id, &Ast::Mspec(sf), false, false, None, false);
    }

    // 2. Try .march (domain).
    if let Some(domain) = corpus.domain_by_id(spec_id) {
        let raw = if !domain.formatted.is_empty() {
            domain.formatted.clone()
        } else {
            std::fs::read_to_string(&domain.file_path)?
        };

        // Only HeaderSet is valid for .march files.
        let (key, value) = match patch {
            Patch::HeaderSet { key, value } => (key, value),
            other => {
                let label = other.kind_label().to_string();
                return Err(PipelineError::PatchFailed(
                    PatchError::UnsupportedPatchKind(label, "march".to_string()),
                ));
            }
        };

        // Run the same write-gate validation as apply_header_set (reusing
        // validate_header_set so the empty-value guard is not duplicated).
        validate_header_set(&key, &value).map_err(PipelineError::PatchFailed)?;

        let buf = mast_lang_ast::AsciiBuffer::parse(raw)
            .map_err(|e| PipelineError::NonAscii(e.to_string()))?;
        let (ast, parse_errs) = mast_lang_parser::parse_str(&buf, mast_lang_ast::FileKind::March);
        if !parse_errs.is_empty() {
            return Err(PipelineError::Parse(parse_errs));
        }
        let mut mf = match ast {
            Ast::March(mf) => mf,
            _ => unreachable!("parse_str with FileKind::March returns Ast::March"),
        };

        upsert_header_field(&mut mf.header_fields, key, value);

        return pipeline::pipeline_tail(root, spec_id, &Ast::March(mf), false, false, None, false);
    }

    // 3. Try .mtypes (vocab file).
    if let Some((file_path, formatted)) = corpus.vocab_file_by_id(spec_id) {
        let raw = if !formatted.is_empty() {
            formatted
        } else {
            std::fs::read_to_string(&file_path)?
        };

        // Only HeaderSet is valid for .mtypes files.
        let (key, value) = match patch {
            Patch::HeaderSet { key, value } => (key, value),
            other => {
                let label = other.kind_label().to_string();
                return Err(PipelineError::PatchFailed(
                    PatchError::UnsupportedPatchKind(label, "mtypes".to_string()),
                ));
            }
        };

        validate_header_set(&key, &value).map_err(PipelineError::PatchFailed)?;

        let buf = mast_lang_ast::AsciiBuffer::parse(raw)
            .map_err(|e| PipelineError::NonAscii(e.to_string()))?;
        let (ast, parse_errs) =
            mast_lang_parser::parse_str(&buf, mast_lang_ast::FileKind::MarchTypes);
        if !parse_errs.is_empty() {
            return Err(PipelineError::Parse(parse_errs));
        }
        let mut mf = match ast {
            Ast::MarchTypes(mf) => mf,
            _ => unreachable!("parse_str with FileKind::MarchTypes returns Ast::MarchTypes"),
        };

        upsert_header_field(&mut mf.header_fields, key, value);

        return pipeline::pipeline_tail(
            root,
            spec_id,
            &Ast::MarchTypes(mf),
            false,
            false,
            None,
            false,
        );
    }

    Err(PipelineError::UnknownSpec(spec_id.to_string()))
}

pub fn delete_spec(
    root: &str,
    spec_id: &str,
    confirm: bool,
) -> Result<PipelineResult, PipelineError> {
    if !confirm {
        return Err(PipelineError::ConfirmRequired);
    }

    let (corpus, _issues) = pipeline::load_corpus(root)?;

    let path_str = pipeline::resolve_spec_path(spec_id, &corpus)
        .ok_or_else(|| PipelineError::InvalidSpecId(spec_id.to_string()))?;
    let path = Path::new(&path_str);

    mast_internal_utils::path::ensure_within_root(Path::new(corpus.root()), path)?;

    match std::fs::metadata(path) {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(PipelineError::UnknownSpec(spec_id.to_string()));
        }
        Err(e) => return Err(PipelineError::Io(e)),
    }

    std::fs::remove_file(path)?;

    Ok(PipelineResult {
        path: format!("deleted: {}", path_str),
        warnings: vec![],
        canonical: None,
        base_fingerprint: None,
    })
}

/// Parse a spec from its raw text into a `SpecFile`.
///
/// Returns `Err(String)` for non-ASCII input or parse errors so callers
/// (e.g. `cmd/mast`'s `FilePersistBackend`) don't need direct edges to
/// `mast-lang-ast` / `mast-lang-parser`.
///
/// On a successful parse, any parse WARNINGS are discarded (non-fatal);
/// a non-empty error list returns `Err`.
pub fn parse_spec_from_text(raw_text: &str) -> Result<SpecFile, PipelineError> {
    let buf = mast_lang_ast::AsciiBuffer::parse(raw_text.to_string())
        .map_err(|e| PipelineError::NonAscii(e.to_string()))?;
    let (sf, parse_errs) = mast_lang_parser::parse(&buf);
    if !parse_errs.is_empty() {
        return Err(PipelineError::Parse(parse_errs));
    }
    Ok(sf)
}

/// Parse raw `.march` text into a `MarchFile` transient (P5-T3).
///
/// Parallel to `parse_spec_from_text` but uses `FileKind::March` so
/// `FilePersistBackend::persist_march` doesn't need a direct `mast-lang-*` edge.
pub fn parse_march_from_text(raw_text: &str) -> Result<mast_lang_ast::MarchFile, PipelineError> {
    let buf = mast_lang_ast::AsciiBuffer::parse(raw_text.to_string())
        .map_err(|e| PipelineError::NonAscii(e.to_string()))?;
    let (ast, parse_errs) = mast_lang_parser::parse_str(&buf, mast_lang_ast::FileKind::March);
    if !parse_errs.is_empty() {
        return Err(PipelineError::Parse(parse_errs));
    }
    match ast {
        mast_lang_ast::Ast::March(mf) => Ok(mf),
        _ => Err(PipelineError::Parse(vec![])), // defensive; parse_str always returns March
    }
}

/// Parse raw `.mtypes` text into a `MtypesFile` transient (P5-T3).
///
/// Parallel to `parse_spec_from_text` but uses `FileKind::MarchTypes`.
pub fn parse_mtypes_from_text(raw_text: &str) -> Result<mast_lang_ast::MtypesFile, PipelineError> {
    let buf = mast_lang_ast::AsciiBuffer::parse(raw_text.to_string())
        .map_err(|e| PipelineError::NonAscii(e.to_string()))?;
    let (ast, parse_errs) = mast_lang_parser::parse_str(&buf, mast_lang_ast::FileKind::MarchTypes);
    if !parse_errs.is_empty() {
        return Err(PipelineError::Parse(parse_errs));
    }
    match ast {
        mast_lang_ast::Ast::MarchTypes(mf) => Ok(mf),
        _ => Err(PipelineError::Parse(vec![])), // defensive
    }
}

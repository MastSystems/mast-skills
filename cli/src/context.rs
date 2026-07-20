//! `mast context import` and `mast context onboard` — the AGENTS.md <-> .mspec
//! bridge.
//!
//! `import`: deterministic, offline transform from AGENTS.md to draft .mspec
//! via AST construction and the shared `mast_manager_core::write::write_from_ast` entry point.
//! Owned by `specs/agents-import.mspec`.
//!
//! `onboard`: idempotent insertion of a sentinel-bounded mast-managed zone
//! into AGENTS.md. The narrow exception to agents-import's read-only-AGENTS.md
//! contract (`agents_md_exception`). Owned by `specs/context-onboard.mspec`.
//!
//! Both operations share `$discover_with_filter` (the regular-file walker
//! restricted to `AGENTS.md`), `$compare_and_maybe_write` (drift classifier
//! with atomic rename routing), and `$normative_prefixes` (single source of
//! truth for `MUST`, `MUST NOT`, `SHOULD`, `SHOULD NOT`, `MAY`). They MUST
//! NOT inline parallel walkers, drift loops, or prefix lists.

#![forbid(unsafe_code)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use mast_lang_ast::{
    BoundaryEntry, Constraint, Direction, HeaderField, Lifecycle, Pos, RefEntry, Rule, RuleId,
    RuleSegment, SpecFile, SpecId, NORMATIVE_PREFIXES,
};
use mast_store::{Corpus, SpecRecord, TargetRecord};

use crate::fs_write::{compare_and_maybe_write, Verdict, WriteMode};

// ── Exit codes from cli-api-contract R7 ────────────────────────────────────
const EXIT_SUCCESS: i32 = 0;
#[allow(dead_code)]
const EXIT_USER_ERROR: i32 = 1;
#[allow(dead_code)]
const EXIT_FINDING: i32 = 2;
#[allow(dead_code)]
const EXIT_INTERNAL: i32 = 3;

// ── Onboard sentinel constants ($sentinel_begin, $sentinel_end, etc.) ─────
//
// Whitespace tolerance on classification (`<!--MAST:BEGIN-->` and
// `<!-- MAST:BEGIN -->` both match) is handled in `is_sentinel_match`; these
// are the emission forms.
// These constants are the spec's named anchors (`context-onboard` Targets);
// the surface contract is the literal byte sequence each one carries, so they
// stay exported even though only `INITIAL_ZONE_BODY` is consumed in code.
#[allow(dead_code)]
pub const SENTINEL_BEGIN: &str = "<!-- MAST:BEGIN -->";
#[allow(dead_code)]
pub const SENTINEL_END: &str = "<!-- MAST:END -->";
#[allow(dead_code)]
pub const PLACEHOLDER_MARKER: &str = "<!-- MAST:PLACEHOLDER -->";
pub const INITIAL_ZONE_BODY: &str = concat!(
    "<!-- MAST:BEGIN -->\n",
    "<!-- MAST:PLACEHOLDER -->\n",
    "Run `mast context render` to populate.\n",
    "<!-- MAST:END -->\n",
);

// ── Render constants (context-render invariant.byte_pinned_constants) ──────
//
// These are the named-anchor Targets the context-render spec pins. Order in
// STATUS_GROUP_ORDER is load-bearing (status priority -- not alphabetical),
// so adding a keep-sorted marker around it would be a contract violation.
// FOOTER_TEMPLATE is ASCII-only per the spec; a regression test below
// rejects smart-punctuation drift (the U+2014 em-dash trap, etc.).
#[allow(dead_code)]
pub const GENERATED_MARKER: &str = "<!-- MAST:GENERATED -->";
#[allow(dead_code)]
pub const TITLE_MAX_LEN: usize = 72;
#[allow(dead_code)]
pub const ROW_LIMIT_PER_GROUP: usize = 25;
#[allow(dead_code)]
pub const SPARSE_THRESHOLD: usize = 4;
#[allow(dead_code)]
// `queued` sits between `pending` and `draft`: it's a real Lifecycle variant
// (`lang/ast/src/lib.rs`) and `lint/` treats `{Pending, Queued}` together. The
// grouped renderer iterates this slice exactly, so omitting a real lifecycle
// here means specs with that status get counted in `target_specs.len()` but
// never emitted -- a silent drop.
pub const STATUS_GROUP_ORDER: &[&str] =
    &["active", "amended", "pending", "queued", "draft", "retired"];
#[allow(dead_code)]
pub const FOOTER_TEMPLATE: &str = "\
Specs MUST be read/written via `mast spec read|create|write|patch|delete` -- parse, lint, format runs before bytes land on disk.

## Discovering the CLI

- `mast --help` lists the closed top-level command set (verbs and noun-groups).
- `mast <command> --help` lists subcommands and flags within a group -- e.g. `mast spec --help`, `mast list --help`, `mast describe --help`, `mast context --help`.
- The closed verb set is normative -- if a command is not surfaced by --help, it does not exist. Agents MUST NOT invent CLI invocations.

## Discovery pointers

- `mast spec read <id> [--with-rules]` -- full spec content.
- `mast spec read <id> --with-blocked-by` -- non-Active specs in this one's transitive `Depends on` and `extends` closure; empty = ready to ship.
- `mast describe cited-by <spec> R<n>` -- rules elsewhere that cite this rule (content-pinned).
- `mast describe cites <spec> R<n>` -- what a rule depends on.
- `mast describe inbound <id>` -- every inbound relationship for a spec.
- `mast graph <id> --edge deps --direction out` -- walk the dependency graph.
";

const IMPORT_PROVENANCE_KEY: &str = "import-source";

// ── ContextError ───────────────────────────────────────────────────────────
//
// The single error surface for the `mast context` family. The
// $context_onboard_error open marker (provisional: new variant on
// $context_error) is resolved by folding onboard-specific failures into this
// enum.
#[derive(Debug)]
pub enum ContextError {
    Io(std::io::Error),
    PathMissing(PathBuf),
    OutsideRoot(PathBuf),
    UnsupportedFileKind(PathBuf),
    InvalidBaseName(PathBuf),
    NonUtf8Path(PathBuf),
    NoH1(PathBuf),
    SpecIdCollision {
        id: String,
        paths: Vec<PathBuf>,
    },
    /// Existing import-owned .mspec on disk differs from the bytes the
    /// current import run would produce. Distinct from `WouldCreateImport`
    /// because the operator's mental model differs — "fix the drift" vs
    /// "run the first import."
    DriftAgainstImport {
        source: PathBuf,
        target: PathBuf,
    },
    /// `--check` mode would write the destination .mspec but no on-disk
    /// file exists yet. Same exit-code class as drift (finding) so CI
    /// catches an unrun first-import the same way it catches drift.
    WouldCreateImport {
        source: PathBuf,
        target: PathBuf,
    },
    ForeignConflict {
        source: PathBuf,
        target: PathBuf,
    },
    #[allow(dead_code)]
    InvalidSpecId {
        id: String,
        source: PathBuf,
    },
    Pipeline(String),
    Malformed {
        path: PathBuf,
        kind: &'static str,
    },
    /// `--check` mode determined the AGENTS.md would receive the sentinel
    /// zone but no mutation occurred. Distinct from import drift so the
    /// diagnostic uses onboard-shaped wording.
    OnboardWouldChange {
        path: PathBuf,
    },
    /// `mast context render` classified the mast-managed zone as
    /// `{foreign_zone}` (neither $placeholder_marker nor $generated_marker
    /// present) and refused to overwrite it per context-render
    /// invariant.foreign_refuses.
    RenderForeignZone {
        path: PathBuf,
    },
    /// `--check` mode determined the zone bytes would change. The
    /// render-shaped sibling of `OnboardWouldChange` so per-family wording is
    /// consistent (context-render R6 exit_code_table).
    RenderWouldChange {
        path: PathBuf,
    },
    /// Loading the corpus failed (mast.toml missing or discovery error).
    /// Routes to `internal_path` per cli-api-contract R7 — the operator did
    /// not pass a bad input, the data plane could not be constructed.
    CorpusLoad {
        message: String,
    },
    /// The project root has not been initialized — `mast.toml` is absent.
    /// User-error class with an actionable pointer at the explicit
    /// bootstrap command (`mast spec init`). Surfaces only for write-mode
    /// import so `--check` retains its probe-anywhere semantics.
    NeedsBootstrap {
        root: PathBuf,
    },
    Discover(mast_index::DiscoverError),
}

impl std::fmt::Display for ContextError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{}", e),
            Self::PathMissing(p) => write!(f, "no such path: {}", p.display()),
            Self::OutsideRoot(p) => write!(f, "path outside root: {}", p.display()),
            Self::UnsupportedFileKind(p) => write!(f, "unsupported file kind: {}", p.display()),
            Self::InvalidBaseName(p) => {
                write!(f, "import operates only on files named AGENTS.md: {}", p.display())
            }
            Self::NonUtf8Path(p) => {
                write!(f, "path is not valid UTF-8: {}", p.display())
            }
            Self::NoH1(p) => write!(f, "{}: missing level-one heading", p.display()),
            Self::SpecIdCollision { id, paths } => {
                let names: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
                write!(f, "two AGENTS.md sources derive the same spec id {}: {}", id, names.join(", "))
            }
            Self::DriftAgainstImport { source, target } => {
                write!(f, "drift: {} differs from current import of {}", target.display(), source.display())
            }
            Self::WouldCreateImport { source, target } => {
                write!(f, "would create {} from {}", target.display(), source.display())
            }
            Self::ForeignConflict { source, target } => write!(
                f,
                "refusing to overwrite hand-authored spec {} from {}; remove or rename the conflicting spec first",
                target.display(),
                source.display()
            ),
            Self::InvalidSpecId { id, source } => {
                write!(f, "derived spec id {:?} from {} is not a valid spec id", id, source.display())
            }
            Self::Pipeline(s) => write!(f, "{}", s),
            Self::Malformed { path, kind } => write!(f, "{}: malformed sentinel zone: {}", path.display(), kind),
            Self::OnboardWouldChange { path } => {
                write!(f, "would onboard {}", path.display())
            }
            Self::RenderForeignZone { path } => write!(
                f,
                "zone is foreign (human-edited): {} -- inspect the zone and replace its content with {} before re-running",
                path.display(),
                PLACEHOLDER_MARKER,
            ),
            Self::RenderWouldChange { path } => {
                write!(f, "would render {}", path.display())
            }
            Self::CorpusLoad { message } => write!(f, "corpus load: {}", message),
            Self::NeedsBootstrap { root } => write!(
                f,
                "no mast.toml at {} — run `mast spec init` first to bootstrap the project",
                root.display(),
            ),
            Self::Discover(e) => write!(f, "discover: {}", e),
        }
    }
}

impl From<std::io::Error> for ContextError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<mast_index::DiscoverError> for ContextError {
    fn from(e: mast_index::DiscoverError) -> Self {
        Self::Discover(e)
    }
}

impl ContextError {
    fn exit_code(&self) -> i32 {
        match self {
            Self::Io(_) | Self::Discover(_) | Self::CorpusLoad { .. } => EXIT_INTERNAL,
            // Drift, would-create, and would-change (onboard and render) are
            // all finding-class — they tell the operator that something must
            // be run, not that they passed bad input.
            Self::DriftAgainstImport { .. }
            | Self::WouldCreateImport { .. }
            | Self::OnboardWouldChange { .. }
            | Self::RenderWouldChange { .. } => EXIT_FINDING,
            // Every other variant is a user-error per cli-api-contract R7
            // user_error_path (missing path, invalid arg, foreign conflict,
            // foreign zone refusal, malformed sentinel pair).
            _ => EXIT_USER_ERROR,
        }
    }
}

// ── Discovery: shared path resolution + walker dispatch ───────────────────

fn resolve_input_paths(
    root: &str,
    positional: &Path,
    require_agents_basename: bool,
) -> Result<Vec<PathBuf>, ContextError> {
    let root_path = Path::new(root);
    mast_internal_utils::path::ensure_within_root(root_path, positional)
        .map_err(|_| ContextError::OutsideRoot(positional.to_path_buf()))?;
    let meta = match fs::symlink_metadata(positional) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(ContextError::PathMissing(positional.to_path_buf()))
        }
        Err(e) => return Err(ContextError::Io(e)),
    };
    let ftype = meta.file_type();
    if ftype.is_dir() {
        let dir_str = positional
            .to_str()
            .ok_or_else(|| ContextError::NonUtf8Path(positional.to_path_buf()))?;
        let walked = mast_index::discover_with_filter(dir_str, |name| name == "AGENTS.md")?;
        return Ok(walked.into_iter().map(PathBuf::from).collect());
    }
    // Files (and symlinks pointing at files) go through the short-circuit.
    let target_is_file = if ftype.is_symlink() {
        match fs::metadata(positional) {
            Ok(m) => m.file_type().is_file(),
            Err(_) => false,
        }
    } else {
        ftype.is_file()
    };
    if !target_is_file {
        return Err(ContextError::UnsupportedFileKind(positional.to_path_buf()));
    }
    if require_agents_basename {
        let base = positional
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        if base != "AGENTS.md" {
            return Err(ContextError::InvalidBaseName(positional.to_path_buf()));
        }
    }
    Ok(vec![positional.to_path_buf()])
}

fn relative_to(root: &Path, path: &Path) -> PathBuf {
    path.strip_prefix(root)
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|_| path.to_path_buf())
}

// ── Import: markdown -> AST ────────────────────────────────────────────────

/// Parsed view of an AGENTS.md source file.
///
/// Deliberately minimal: a title (extracted from the first level-one heading)
/// and a flat list of normative bullets (each carrying its prefix verbatim and
/// the remaining bullet body). Anything else in the file is dropped per R3
/// `no_inference` — only the first h1 and normative-prefix bullets influence
/// the emitted spec structure.
#[derive(Debug, Clone)]
pub(crate) struct MarkdownDoc {
    pub(crate) title: String,
    pub(crate) bullets: Vec<NormativeBullet>,
}

#[derive(Debug, Clone)]
pub(crate) struct NormativeBullet {
    pub(crate) prefix: String,
    pub(crate) body: String,
}

pub(crate) fn parse_agents_md(bytes: &[u8]) -> Option<MarkdownDoc> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut title: Option<String> = None;
    let mut bullets: Vec<NormativeBullet> = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r');
        // Title from the first `# heading`.
        if title.is_none() {
            if let Some(rest) = line.strip_prefix("# ") {
                let t = rest.trim().to_string();
                if !t.is_empty() {
                    title = Some(t);
                }
                continue;
            }
        }
        if let Some(content) = list_bullet_content(line) {
            if let Some(b) = extract_normative_bullet(content) {
                bullets.push(b);
            }
        }
    }
    title.map(|t| MarkdownDoc { title: t, bullets })
}

fn list_bullet_content(line: &str) -> Option<&str> {
    let stripped = line.trim_start();
    for marker in ["- ", "* ", "+ "] {
        if let Some(rest) = stripped.strip_prefix(marker) {
            return Some(rest);
        }
    }
    None
}

fn extract_normative_bullet(content: &str) -> Option<NormativeBullet> {
    for prefix in NORMATIVE_PREFIXES {
        if let Some(rest) = content.strip_prefix(prefix) {
            // Require word boundary (a trailing letter would mean the prefix
            // is part of a longer word like `MUSTACHE`).
            let mut chars = rest.chars();
            match chars.next() {
                None => {
                    return Some(NormativeBullet {
                        prefix: (*prefix).to_string(),
                        body: String::new(),
                    });
                }
                Some(c) if c.is_whitespace() || c == ':' => {
                    return Some(NormativeBullet {
                        prefix: (*prefix).to_string(),
                        body: rest.trim_start().to_string(),
                    });
                }
                _ => continue,
            }
        }
    }
    None
}

/// Derive the spec ID from the relative directory of an AGENTS.md source per
/// the {spec_id_derivation} contract: lowercase, replace each path separator
/// with a single hyphen, append `-agents-md`. A root-level source derives
/// `agents-md`.
pub(crate) fn derive_spec_id(relative_path: &Path) -> String {
    let parent = relative_path.parent().unwrap_or_else(|| Path::new(""));
    let parent_str = parent.to_string_lossy();
    if parent_str.is_empty() || parent_str == "." {
        return "agents-md".to_string();
    }
    let normalized = parent_str.replace('\\', "/");
    let mut out = String::new();
    for (i, part) in normalized.split('/').filter(|p| !p.is_empty()).enumerate() {
        if i > 0 {
            out.push('-');
        }
        out.push_str(&part.to_lowercase());
    }
    out.push_str("-agents-md");
    out
}

/// Construct the draft `SpecFile` AST for a parsed AGENTS.md document. The
/// AST value is the deliverable of R4 — `$context_render` does no formatting
/// or writing (per `invariant.single_pipeline_boundary` and R4 `ast_only`).
fn render_draft_ast(spec_id: &str, doc: &MarkdownDoc, relative_source: &Path) -> SpecFile {
    let lang = "mast/2".to_string();
    let spec_id_val = SpecId::new(spec_id);
    let title = doc.title.clone();
    let status = Lifecycle::Pending;
    let version: u32 = 1;
    let rel = relative_source.to_string_lossy().replace('\\', "/");
    let header_pos = Pos { line: 1, col: 1 };

    // The header-fields validator iterates `spec.header_fields` for both core
    // and extension keys. The parser populates this vector for every header
    // line; an AST built in-memory must mirror that contract or the linter
    // reports `missing required field: <name>` for every core key.
    let mut header_fields = vec![
        HeaderField {
            key: "lang".to_string(),
            value: lang.clone(),
            pos: header_pos.clone(),
            ..Default::default()
        },
        HeaderField {
            key: "spec".to_string(),
            value: spec_id_val.to_string(),
            pos: header_pos.clone(),
            ..Default::default()
        },
        HeaderField {
            key: "title".to_string(),
            value: title.clone(),
            pos: header_pos.clone(),
            ..Default::default()
        },
        HeaderField {
            key: "status".to_string(),
            value: status.as_str().to_string(),
            pos: header_pos.clone(),
            ..Default::default()
        },
        HeaderField {
            key: "version".to_string(),
            value: version.to_string(),
            pos: header_pos.clone(),
            ..Default::default()
        },
    ];
    // Import provenance ({import_provenance}). Provisional answer to the R4
    // open marker: emit as a custom header field so the surface is declarative
    // and does not leak into the spec's semantic block content.
    header_fields.push(HeaderField {
        key: IMPORT_PROVENANCE_KEY.to_string(),
        value: rel.clone(),
        pos: header_pos,
        ..Default::default()
    });

    // Single Targets entry anchoring the draft to its source directory. Root
    // sources emit `AGENTS.md` (no `./` prefix) to match the linker's
    // canonical file-reference normalization per R4 `single_target`.
    let targets = vec![RefEntry {
        symbol: "dir".to_string(),
        file_ref: format!("@file={}", rel),
        method: String::new(),
        pos: Pos::default(),
        ..Default::default()
    }];

    // Boundary entries describe the import scope. Kept minimal — the import
    // operation imports only normative bullets; everything else is explicitly
    // out of scope and the human author refines from there.
    let boundary = vec![
        BoundaryEntry {
            direction: Direction::In,
            text: format!(
                "the constraints recognized by the import operation: every list bullet whose body begins with a normative prefix in $normative_prefixes sourced from {}",
                rel
            ),
            pos: Pos::default(),
            multiline: false,
            ..Default::default()
        },
        BoundaryEntry {
            direction: Direction::Out,
            text: "the human-authored prose in the source AGENTS.md that did not match a normative prefix ; refine into rules manually as needed".to_string(),
            pos: Pos::default(),
            multiline: false,
            ..Default::default()
        },
    ];

    // Single rule R1 carrying every imported constraint, or an open marker
    // if the source produced zero normative bullets (per R3
    // `other_content_open`).
    let given = vec![RuleSegment::Text {
        value: format!("the AGENTS.md sourced from {}", rel),
        gap: 0,
    }];
    let then = vec![RuleSegment::Text {
        value: "every imported normative bullet holds as one constraint below".to_string(),
        gap: 0,
    }];
    let (constraints, open_markers): (Vec<Constraint>, Vec<mast_lang_ast::OpenMarker>) =
        if doc.bullets.is_empty() {
            (
                Vec::new(),
                vec![mast_lang_ast::OpenMarker {
                    value: format!(
                        "no normative bullets in {}; graduate this rule manually",
                        rel
                    ),
                    pos: Pos::default(),
                }],
            )
        } else {
            // Each bullet becomes a constraint with the normative prefix
            // preserved verbatim. Key: synthesized `c<n>` (the AGENTS.md
            // bullets carry no explicit key — the human author renames them
            // post-import). Value: the remaining bullet body.
            let cs = doc
                .bullets
                .iter()
                .enumerate()
                .map(|(i, b)| {
                    let (key, value) = split_constraint_keyval(&b.body, i);
                    Constraint {
                        key,
                        // The AGENTS.md importer builds constraint values
                        // from plain prose; wrap as a single Text segment
                        // so the segment-based shape stays uniform across
                        // every Constraint constructor in the workspace.
                        value: vec![mast_lang_ast::RuleSegment::text(value, 0)],
                        // `b.prefix` is one of the canonical `NORMATIVE_PREFIXES`
                        // literals (`extract_normative_bullet` filters to that
                        // set), so `Normative::parse` is guaranteed to succeed.
                        // `expect` surfaces invariant violations loudly rather
                        // than silently mapping them to `Normative::None`.
                        normative: mast_lang_ast::Normative::parse(&b.prefix).expect(
                            "extract_normative_bullet guarantees prefix is in NORMATIVE_PREFIXES",
                        ),
                        multiline: false,
                        pos: Pos::default(),
                        ..Default::default()
                    }
                })
                .collect();
            (cs, Vec::new())
        };
    let rule = Rule {
        rule_id: RuleId::new(1),
        rule_status: Lifecycle::Pending,
        given,
        then,
        constraints,
        open_markers,
        ..Rule::default()
    };

    SpecFile {
        lang,
        spec_id: spec_id_val,
        spec_title: title,
        status,
        version: Some(version),
        header_fields,
        targets,
        boundary,
        rules: vec![rule],
        ..SpecFile::default()
    }
}

fn split_constraint_keyval(body: &str, index: usize) -> (String, String) {
    // If the body looks like `key: rest`, split on the first colon so the
    // emitted constraint has a meaningful key. Otherwise synthesize `c<n>`.
    if let Some(idx) = body.find(':') {
        let (k, v) = body.split_at(idx);
        let key = k.trim();
        let value = v[1..].trim();
        if !key.is_empty()
            && key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return (key.to_string(), value.to_string());
        }
    }
    (format!("c{}", index + 1), body.trim().to_string())
}

// ── Import: orchestration ──────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
pub fn run_context_import(
    root: &str,
    positional: Option<&str>,
    check: bool,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
    in_process_exec: &crate::read_transport::InProcessExec,
    stateless_exec: &crate::read_transport::StatelessExec,
) -> i32 {
    let pos_path = PathBuf::from(positional.unwrap_or("."));
    let sources = match resolve_input_paths(root, &pos_path, true) {
        Ok(v) => v,
        Err(e) => {
            writeln!(stderr, "context import: {}", e).ok();
            return e.exit_code();
        }
    };
    let root_path = Path::new(root);

    // Write-mode precondition: `mast.toml` must exist so the
    // WritePipeline's Corpus load succeeds. Fail-fast with a pointer to
    // the explicit bootstrap command rather than silently materializing
    // config on the operator's behalf. Check mode does not enter the
    // pipeline (it returns WouldCreateImport per source) so it can still
    // probe a bare directory and report what import would produce.
    if !check && !root_path.join("mast.toml").exists() {
        let err = ContextError::NeedsBootstrap {
            root: root_path.to_path_buf(),
        };
        writeln!(stderr, "context import: {}", err).ok();
        return err.exit_code();
    }

    // Derive spec IDs and detect collisions before any AST construction
    // (per R4 `collision_error`).
    let mut by_id: std::collections::BTreeMap<String, Vec<PathBuf>> =
        std::collections::BTreeMap::new();
    for source in &sources {
        let rel = relative_to(root_path, source);
        let id = derive_spec_id(&rel);
        by_id.entry(id).or_default().push(source.clone());
    }
    for (id, paths) in &by_id {
        if paths.len() > 1 {
            let err = ContextError::SpecIdCollision {
                id: id.clone(),
                paths: paths.clone(),
            };
            writeln!(stderr, "context import: {}", err).ok();
            return err.exit_code();
        }
    }

    let mut worst: i32 = EXIT_SUCCESS;
    for source in &sources {
        let rel = relative_to(root_path, source);
        let id = derive_spec_id(&rel);
        let outcome = process_import_one(
            root_path,
            source,
            &rel,
            &id,
            check,
            in_process_exec,
            stateless_exec,
        );
        match outcome {
            Ok((label, dest)) => {
                // The mutator output names the file that changed — the
                // destination .mspec — matching `mast spec write` and `mast
                // agent init` (which print the path that was written, not
                // the input that drove the write). The source AGENTS.md
                // path appears in the trailing `(from <source>)` clause so
                // operators can correlate when running over a tree.
                writeln!(
                    stdout,
                    "{} {} (from {})",
                    label,
                    dest.display(),
                    source.display()
                )
                .ok();
            }
            Err(e) => {
                writeln!(stderr, "context import: {}", e).ok();
                worst = worst.max(e.exit_code());
            }
        }
    }
    worst
}

#[allow(clippy::too_many_arguments)]
fn process_import_one(
    root: &Path,
    source: &Path,
    relative_source: &Path,
    spec_id: &str,
    check: bool,
    in_process_exec: &crate::read_transport::InProcessExec,
    stateless_exec: &crate::read_transport::StatelessExec,
) -> Result<(&'static str, PathBuf), ContextError> {
    let bytes = fs::read(source).map_err(ContextError::Io)?;
    let doc = parse_agents_md(&bytes).ok_or_else(|| ContextError::NoH1(source.to_path_buf()))?;
    let sf = render_draft_ast(spec_id, &doc, relative_source);

    // Format the AST so we can drift-detect against the on-disk spec.
    //
    // Card F6 (narrow waist): this draft-format path now routes through the
    // GraphQL `formatSpecAst` resolver via the injected corpus-free
    // `stateless_exec`, replacing the prior direct `mast_lang_format::format_spec`
    // call. The DRAFT AST has no source text, so the text-based `formatText`
    // resolver could not serve it; `formatSpecAst` deserializes the serialized
    // `SpecFile` and formats it. Crucially the *stateless* executor
    // (`mast_executor::run_in_process_stateless`) loads NO corpus, so the
    // `import --check` probe still works on a bare root **before** `spec init`
    // (agents-import R5; `import_check_mode_probes_without_init`) — that property
    // is preserved precisely because the stateless seam never touches `root`.
    // The returned bytes are byte-identical to the prior direct call.
    let canonical = crate::lint::format_spec_via_graphql(stateless_exec, &sf)
        .map_err(ContextError::Pipeline)?;

    // Resolve the destination path. Specs live under `<root>/specs/<id>.mspec`
    // by default; honor `mast.toml` specs_dir when present.
    let specs_dir: PathBuf = mast_config::load(root.to_str().unwrap_or("."))
        .ok()
        .map(|c| c.specs_dir)
        .unwrap_or_else(|| root.join("specs"));
    let dest = specs_dir.join(format!("{}.mspec", spec_id));

    // Classify on-disk state before any write (R5 `classify_before_write`).
    let existing = match fs::read(&dest) {
        Ok(b) => Some(b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(ContextError::Io(e)),
    };
    if let Some(prior_bytes) = &existing {
        let prior_text = match std::str::from_utf8(prior_bytes) {
            Ok(s) => s,
            Err(_) => {
                return Err(ContextError::Malformed {
                    path: dest.clone(),
                    kind: "non-utf8 on disk",
                });
            }
        };
        let prior_has_provenance = prior_text
            .lines()
            .any(|l| l.starts_with(&format!("{}:", IMPORT_PROVENANCE_KEY)));
        if !prior_has_provenance {
            return Err(ContextError::ForeignConflict {
                source: source.to_path_buf(),
                target: dest,
            });
        }
        if prior_text.as_bytes() == canonical.as_bytes() {
            return Ok(("unchanged", dest));
        }
        // An import-owned spec differing from the freshly rendered bytes
        // is a drift error in both check and write modes per R5
        // `drift_error` — never silently overwrite.
        return Err(ContextError::DriftAgainstImport {
            source: source.to_path_buf(),
            target: dest,
        });
    }

    // No prior file. In check mode, this is a would-create (distinct from
    // drift so the diagnostic tells the operator "first import is needed"
    // not "the spec has drifted"); in write mode, route through the
    // pipeline.
    if check {
        return Err(ContextError::WouldCreateImport {
            source: source.to_path_buf(),
            target: dest,
        });
    }
    write_via_pipeline(root, sf, in_process_exec, stateless_exec)?;
    Ok(("wrote", dest))
}

/// Persist a freshly-rendered draft `SpecFile` for `mast context import`.
///
/// Card 2.1 (narrow waist): routes through the `writeSpec` GraphQL facade
/// mutation — executed via the injected in-process executor — instead of
/// calling `mast_manager_core::write::write_from_ast` directly. The AST is
/// formatted to canonical content and sent as a full-content replacement with
/// last-writer-wins semantics (`link: false`, no `baseFingerprint`), matching
/// the pre-routing `write_from_ast` behavior exactly. Pipeline errors surface
/// through the `MutationResult` envelope (`message`) and are mapped back to
/// `ContextError::Pipeline`.
///
/// Card F6: the AST-to-canonical-text serialization now routes through the
/// GraphQL `formatSpecAst` resolver via the injected corpus-free
/// `stateless_exec` (the DRAFT AST has no source text, so `formatText` cannot
/// serve it). The returned bytes are byte-identical to the prior direct
/// `mast_lang_format::format_spec(&sf)` call, so the `writeSpec` payload is
/// unchanged.
fn write_via_pipeline(
    root: &Path,
    sf: SpecFile,
    in_process_exec: &crate::read_transport::InProcessExec,
    stateless_exec: &crate::read_transport::StatelessExec,
) -> Result<(), ContextError> {
    let root_str = root.to_str().unwrap_or("");
    let spec_id = sf.spec_id.as_str().to_string();
    let content = crate::lint::format_spec_via_graphql(stateless_exec, &sf)
        .map_err(ContextError::Pipeline)?;

    let mutation_doc = concat!(
        "mutation WriteSpec($input: WriteSpecInput!) {\n",
        "  writeSpec(input: $input) {\n",
        "    success\n",
        "    message\n",
        "    findings { code severity line col message entry }\n",
        "  }\n",
        "}\n",
    );
    let vars = serde_json::json!({
        "input": {
            "specId": spec_id,
            "content": content,
            "link": false,
        }
    });

    let data = in_process_exec(mutation_doc, vars, root_str).map_err(ContextError::Pipeline)?;

    let result = data.get("writeSpec").ok_or_else(|| {
        ContextError::Pipeline("writeSpec: unexpected response shape".to_string())
    })?;
    let success = result
        .get("success")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if success {
        return Ok(());
    }

    // Surface the first error finding, else the envelope message.
    let msg = result
        .get("findings")
        .and_then(|v| v.as_array())
        .and_then(|a| {
            a.iter()
                .find(|f| f.get("severity").and_then(|s| s.as_str()) == Some("error"))
        })
        .and_then(|f| f.get("message").and_then(|m| m.as_str()))
        .map(str::to_string)
        .or_else(|| {
            result
                .get("message")
                .and_then(|v| v.as_str())
                .map(str::to_string)
        })
        .unwrap_or_else(|| "writeSpec failed".to_string());
    Err(ContextError::Pipeline(msg))
}

// ── Onboard: classification + append ───────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OnboardState {
    Onboarded,
    Unonboarded,
    MalformedOrphanBegin,
    MalformedOrphanEnd,
    MalformedInverted,
    MalformedDuplicateBegin,
    MalformedDuplicateEnd,
}

impl OnboardState {
    fn malformed_kind(self) -> Option<&'static str> {
        match self {
            Self::MalformedOrphanBegin => Some("orphan BEGIN"),
            Self::MalformedOrphanEnd => Some("orphan END"),
            Self::MalformedInverted => Some("END before BEGIN"),
            Self::MalformedDuplicateBegin => Some("duplicate BEGIN"),
            Self::MalformedDuplicateEnd => Some("duplicate END"),
            _ => None,
        }
    }
}

pub(crate) fn classify_onboard_state(text: &str) -> OnboardState {
    let mut begin_offsets: Vec<usize> = Vec::new();
    let mut end_offsets: Vec<usize> = Vec::new();
    // Open-fence state: `Some((marker_char, marker_len))` when inside a
    // fence opened by `marker_len` consecutive `marker_char` bytes; closing
    // requires the same character and at least as many of them, per
    // CommonMark §4.5. None when outside any fence.
    let mut open_fence: Option<(u8, usize)> = None;
    let mut byte_offset = 0usize;
    for raw_line in text.split_inclusive('\n') {
        let line = raw_line.trim_end_matches('\n').trim_end_matches('\r');
        // CommonMark allows 0–3 leading spaces before a fence marker; four
        // or more spaces turns the line into an indented code block instead.
        let leading_spaces = line.bytes().take_while(|&b| b == b' ').count();
        let unindented = if leading_spaces <= 3 {
            &line[leading_spaces..]
        } else {
            line
        };
        match open_fence {
            Some((opener, opener_len)) => {
                // Closing fence must use the same marker char and at least
                // as many of them; trailing whitespace after the marker is
                // ignored. No info string allowed on close lines.
                let count = unindented.bytes().take_while(|&b| b == opener).count();
                let after = &unindented[count..];
                if leading_spaces <= 3
                    && count >= opener_len
                    && after.bytes().all(|b| b == b' ' || b == b'\t')
                {
                    open_fence = None;
                }
                byte_offset += raw_line.len();
                continue;
            }
            None => {
                if leading_spaces <= 3 {
                    if let Some((c, n)) = fence_opener(unindented) {
                        open_fence = Some((c, n));
                        byte_offset += raw_line.len();
                        continue;
                    }
                }
            }
        }
        if open_fence.is_none() {
            // Only column-0 sentinels count (per R3 `column_zero_required`).
            if line == line.trim_start() {
                if is_sentinel_match(line, "MAST:BEGIN") {
                    begin_offsets.push(byte_offset);
                } else if is_sentinel_match(line, "MAST:END") {
                    end_offsets.push(byte_offset);
                }
            }
        }
        byte_offset += raw_line.len();
    }
    match (begin_offsets.len(), end_offsets.len()) {
        (0, 0) => OnboardState::Unonboarded,
        (1, 1) => {
            if begin_offsets[0] < end_offsets[0] {
                OnboardState::Onboarded
            } else {
                OnboardState::MalformedInverted
            }
        }
        (0, _) => OnboardState::MalformedOrphanEnd,
        (_, 0) => OnboardState::MalformedOrphanBegin,
        (b, _) if b > 1 => OnboardState::MalformedDuplicateBegin,
        _ => OnboardState::MalformedDuplicateEnd,
    }
}

/// Recognize a fence opener at the start of `s` (post-indent stripping).
/// Returns the marker character and the run length on match.
fn fence_opener(s: &str) -> Option<(u8, usize)> {
    for marker in [b'`', b'~'] {
        let n = s.bytes().take_while(|&b| b == marker).count();
        if n >= 3 {
            return Some((marker, n));
        }
    }
    None
}

/// Returns true if `line` matches the whitespace-tolerant grammar
/// `<!--\s*<inner>\s*-->`. `<inner>` is matched verbatim (case-sensitive).
fn is_sentinel_match(line: &str, inner: &str) -> bool {
    let rest = match line.strip_prefix("<!--") {
        Some(r) => r,
        None => return false,
    };
    let rest = rest.trim_start_matches([' ', '\t']);
    let rest = match rest.strip_prefix(inner) {
        Some(r) => r,
        None => return false,
    };
    let rest = rest.trim_start_matches([' ', '\t']);
    rest == "-->"
}

/// Construct the post-mutation bytes for an unonboarded AGENTS.md per the R4
/// EOL / empty-input / trailing-EOL rules.
pub(crate) fn build_onboarded_bytes(input: &[u8]) -> Vec<u8> {
    if input.is_empty() {
        // Empty input: no leading LF; appended region starts with `<`
        // (R4 `empty_input_no_leading_lf`).
        let mut out = Vec::with_capacity(INITIAL_ZONE_BODY.len());
        out.extend_from_slice(INITIAL_ZONE_BODY.as_bytes());
        return out;
    }
    let dominant = dominant_eol(input);
    let mut out = Vec::with_capacity(input.len() + INITIAL_ZONE_BODY.len() + 4);
    out.extend_from_slice(input);
    // Align to EOL boundary before BEGIN sentinel (R4 `trailing_eol_alignment`).
    if !ends_with_eol(input, dominant) {
        out.extend_from_slice(dominant);
    }
    // Append the initial zone body, translating its embedded LFs to the
    // dominant EOL convention (R4 `eol_preservation`).
    if dominant == b"\r\n" {
        for line in INITIAL_ZONE_BODY.split_inclusive('\n') {
            let trimmed = line.strip_suffix('\n').unwrap_or(line);
            out.extend_from_slice(trimmed.as_bytes());
            if line.ends_with('\n') {
                out.extend_from_slice(b"\r\n");
            }
        }
    } else {
        out.extend_from_slice(INITIAL_ZONE_BODY.as_bytes());
    }
    out
}

/// The prefix content of a freshly-scaffolded AGENTS.md (cold-start creation
/// path of `mast context onboard`). Carries an H1 so a later `mast context
/// import` can derive a spec from the file; the sentinel zone is appended by
/// [`build_initial_agents_md`] via the same [`build_onboarded_bytes`] path an
/// existing file takes, so the created file classifies as `Onboarded` and a
/// re-run reports `unchanged` (idempotent fixed point).
pub(crate) const INITIAL_AGENTS_MD_PREFIX: &str = "# AGENTS.md\n\n";

/// Byte content of the minimal AGENTS.md that onboard creates when the target
/// directory has none: the H1 prefix plus the standard initial sentinel zone.
pub(crate) fn build_initial_agents_md() -> Vec<u8> {
    build_onboarded_bytes(INITIAL_AGENTS_MD_PREFIX.as_bytes())
}

fn dominant_eol(bytes: &[u8]) -> &'static [u8] {
    let mut lf = 0usize;
    let mut crlf = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            if i > 0 && bytes[i - 1] == b'\r' {
                crlf += 1;
            } else {
                lf += 1;
            }
        }
        i += 1;
    }
    if crlf > lf {
        b"\r\n"
    } else {
        b"\n"
    }
}

fn ends_with_eol(bytes: &[u8], dominant: &[u8]) -> bool {
    if bytes.is_empty() {
        return false;
    }
    if dominant == b"\r\n" {
        bytes.ends_with(b"\r\n")
    } else {
        bytes.ends_with(b"\n")
    }
}

// ── Onboard: orchestration ─────────────────────────────────────────────────

pub fn run_context_onboard(
    root: &str,
    positional: Option<&str>,
    check: bool,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    let pos_path = PathBuf::from(positional.unwrap_or("."));
    let sources = match resolve_input_paths(root, &pos_path, false) {
        Ok(v) => v,
        Err(e) => {
            writeln!(stderr, "context onboard: {}", e).ok();
            return e.exit_code();
        }
    };
    // Cold-start: the walked directory contains no AGENTS.md at all (the
    // file-positional branch either errors or yields one entry, so an empty
    // set means the directory branch found nothing). This used to be a
    // silent exit-0 no-op — the definitional cold-start state looked like
    // success. Write mode scaffolds a minimal AGENTS.md carrying the
    // sentinel zone (analogous to `spec init` scaffolding config); `--check`
    // stays read-only and prints an explicit notice. The notice is exit-0
    // (NOT a finding): `mast lint ci` runs this gate with `--check` on every
    // corpus, and the context gate is a drift check over EXISTING zones —
    // it does not mandate that the file exist. `mast doctor` carries the
    // matching `agents-present` advisory.
    if sources.is_empty() {
        let target = pos_path.join("AGENTS.md");
        if check {
            writeln!(
                stdout,
                "no AGENTS.md found under {}; run `mast context onboard` (without --check) to create {}",
                pos_path.display(),
                target.display(),
            )
            .ok();
            return EXIT_SUCCESS;
        }
        let bytes = build_initial_agents_md();
        if let Err(e) = mast_internal_utils::fs::atomic_write(&target, &bytes) {
            let err = ContextError::Io(e);
            writeln!(stderr, "context onboard: {}", err).ok();
            return err.exit_code();
        }
        writeln!(stdout, "created {}", target.display()).ok();
        return EXIT_SUCCESS;
    }
    let mut worst: i32 = EXIT_SUCCESS;
    for source in &sources {
        match process_onboard_one(source, check) {
            Ok(label) => {
                writeln!(stdout, "{} {}", label, source.display()).ok();
            }
            Err(e) => {
                writeln!(stderr, "context onboard: {}", e).ok();
                worst = worst.max(e.exit_code());
            }
        }
    }
    worst
}

// ── Render: classification, zone-content builder, orchestration ────────────

/// Structural zone classification for `mast context render`, per context-render
/// R3. The classifier is read-only: it never mutates the file. Marker priority
/// is enforced (Placeholder wins when both markers appear in the zone).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RenderZoneState {
    /// Zone content contains `$placeholder_marker` (with `$generated_marker`
    /// possibly also present — marker_priority resolves the tie). Render
    /// treats it as equivalent to empty per invariant.placeholder_replaces.
    Placeholder,
    /// Zone content contains `$generated_marker` and not `$placeholder_marker`
    /// — a prior render's output that may or may not have drifted.
    Generated,
    /// Zone content has neither marker — a hand-edited zone. Render refuses
    /// per invariant.foreign_refuses.
    Foreign,
    /// The surrounding sentinels themselves are in onboard's `malformed_state`
    /// (orphan, inverted, duplicate). Render skips the file and exits with
    /// user-error per R3 malformed_outer_skip.
    Malformed,
}

/// Span of the mast-managed zone inside an AGENTS.md file: byte offsets of the
/// BEGIN sentinel line, the END sentinel line, and the slice strictly between
/// them (the zone content). The sentinel lines themselves are NOT part of the
/// zone and are immutable per invariant.sentinels_untouched.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ZoneSpan {
    /// Byte offset of the first byte of the BEGIN sentinel line.
    #[allow(dead_code)]
    pub(crate) begin_line_start: usize,
    /// Byte offset one past the trailing newline of the BEGIN sentinel line.
    pub(crate) begin_line_end: usize,
    /// Byte offset of the first byte of the END sentinel line.
    pub(crate) end_line_start: usize,
    /// Byte offset one past the trailing newline of the END sentinel line.
    /// Equal to `end_line_start + end_line_len` (no trailing newline if the
    /// sentinel is the last line of the file).
    #[allow(dead_code)]
    pub(crate) end_line_end: usize,
}

/// Locate the BEGIN/END sentinel lines using the same code-block masking and
/// whitespace-tolerant match as `classify_onboard_state`. Returns `Some(span)`
/// only for the {Onboarded} structural case (exactly one BEGIN line followed
/// by exactly one END line, both at column 0, both outside any fence).
fn locate_zone_span(text: &str) -> Option<ZoneSpan> {
    let mut begin_offsets: Vec<(usize, usize)> = Vec::new();
    let mut end_offsets: Vec<(usize, usize)> = Vec::new();
    let mut open_fence: Option<(u8, usize)> = None;
    let mut byte_offset = 0usize;
    for raw_line in text.split_inclusive('\n') {
        let line = raw_line.trim_end_matches('\n').trim_end_matches('\r');
        let leading_spaces = line.bytes().take_while(|&b| b == b' ').count();
        let unindented = if leading_spaces <= 3 {
            &line[leading_spaces..]
        } else {
            line
        };
        match open_fence {
            Some((opener, opener_len)) => {
                let count = unindented.bytes().take_while(|&b| b == opener).count();
                let after = &unindented[count..];
                if leading_spaces <= 3
                    && count >= opener_len
                    && after.bytes().all(|b| b == b' ' || b == b'\t')
                {
                    open_fence = None;
                }
                byte_offset += raw_line.len();
                continue;
            }
            None => {
                if leading_spaces <= 3 {
                    if let Some((c, n)) = fence_opener(unindented) {
                        open_fence = Some((c, n));
                        byte_offset += raw_line.len();
                        continue;
                    }
                }
            }
        }
        if open_fence.is_none() && line == line.trim_start() {
            if is_sentinel_match(line, "MAST:BEGIN") {
                begin_offsets.push((byte_offset, byte_offset + raw_line.len()));
            } else if is_sentinel_match(line, "MAST:END") {
                end_offsets.push((byte_offset, byte_offset + raw_line.len()));
            }
        }
        byte_offset += raw_line.len();
    }
    if begin_offsets.len() != 1 || end_offsets.len() != 1 {
        return None;
    }
    let (bs, be) = begin_offsets[0];
    let (es, ee) = end_offsets[0];
    if bs >= es {
        return None;
    }
    Some(ZoneSpan {
        begin_line_start: bs,
        begin_line_end: be,
        end_line_start: es,
        end_line_end: ee,
    })
}

/// Classify the zone state of an AGENTS.md by structural marker scan, per
/// context-render R3. Locates sentinels first; if the pair is malformed,
/// returns `Malformed`. Otherwise scans the zone content for the two markers
/// on their own line at column 0 outside any code-block context. Marker
/// priority: Placeholder wins over Generated when both appear.
pub(crate) fn classify_render_state(text: &str) -> (RenderZoneState, Option<ZoneSpan>) {
    let span = match locate_zone_span(text) {
        Some(s) => s,
        None => return (RenderZoneState::Malformed, None),
    };
    let zone = &text[span.begin_line_end..span.end_line_start];
    let mut has_placeholder = false;
    let mut has_generated = false;
    let mut open_fence: Option<(u8, usize)> = None;
    for raw_line in zone.split_inclusive('\n') {
        let line = raw_line.trim_end_matches('\n').trim_end_matches('\r');
        let leading_spaces = line.bytes().take_while(|&b| b == b' ').count();
        let unindented = if leading_spaces <= 3 {
            &line[leading_spaces..]
        } else {
            line
        };
        match open_fence {
            Some((opener, opener_len)) => {
                let count = unindented.bytes().take_while(|&b| b == opener).count();
                let after = &unindented[count..];
                if leading_spaces <= 3
                    && count >= opener_len
                    && after.bytes().all(|b| b == b' ' || b == b'\t')
                {
                    open_fence = None;
                }
                continue;
            }
            None => {
                if leading_spaces <= 3 {
                    if let Some((c, n)) = fence_opener(unindented) {
                        open_fence = Some((c, n));
                        continue;
                    }
                }
            }
        }
        if open_fence.is_none() && line == line.trim_start() {
            if line == PLACEHOLDER_MARKER {
                has_placeholder = true;
            } else if line == GENERATED_MARKER {
                has_generated = true;
            }
        }
    }
    // Marker priority (R3 marker_priority): Placeholder wins when both appear.
    let state = if has_placeholder {
        RenderZoneState::Placeholder
    } else if has_generated {
        RenderZoneState::Generated
    } else {
        RenderZoneState::Foreign
    };
    (state, Some(span))
}

/// Position of a status name in `STATUS_GROUP_ORDER`. Unknown statuses sort
/// after every known status (the canonical sort treats them as a single
/// trailing bucket; within the bucket, byte-lex spec_id remains the tiebreak).
fn status_priority(status: &str) -> usize {
    STATUS_GROUP_ORDER
        .iter()
        .position(|s| *s == status)
        .unwrap_or(STATUS_GROUP_ORDER.len())
}

/// Sort {target_specs} into the canonical render order — status priority
/// position first, then byte-lex spec_id within each group (R4 canonical_sort).
fn sort_target_specs(specs: &mut [SpecRecord]) {
    specs.sort_by(|a, b| {
        let pa = status_priority(a.status.as_str());
        let pb = status_priority(b.status.as_str());
        pa.cmp(&pb)
            .then_with(|| a.spec_id.as_str().cmp(b.spec_id.as_str()))
    });
}

/// Cut a title at the last whitespace boundary at or before `TITLE_MAX_LEN`
/// bytes and append the literal three-byte ASCII ellipsis `...`. Titles at
/// or below the limit are returned verbatim. The ellipsis MUST be three
/// 0x2E bytes (never U+2026) so byte-diff and grep stay stable
/// ({truncated_title}).
fn truncate_title(title: &str) -> String {
    // The spec specifies truncation in CHARACTERS (Unicode scalars), not
    // bytes. A title under the 72-character limit that happens to contain
    // multi-byte UTF-8 would be silently shortened if we used `title.len()`.
    let total_chars = title.chars().count();
    if total_chars <= TITLE_MAX_LEN {
        return title.to_string();
    }
    // Walk `char_indices` to find the last whitespace at or before the
    // TITLE_MAX_LEN-th character. `cut_byte` is a valid UTF-8 boundary by
    // construction.
    let mut cut_byte: usize = 0;
    let mut last_ws_byte: Option<usize> = None;
    for (char_idx, (byte_idx, ch)) in title.char_indices().enumerate() {
        if char_idx >= TITLE_MAX_LEN {
            break;
        }
        cut_byte = byte_idx + ch.len_utf8();
        if ch.is_whitespace() {
            last_ws_byte = Some(byte_idx);
        }
    }
    let mut kept_end = match last_ws_byte {
        Some(b) => b,
        // No whitespace boundary inside the first TITLE_MAX_LEN characters;
        // hard-cut at the character boundary we walked to.
        None => cut_byte,
    };
    // Trim trailing whitespace chars from the kept slice so the ellipsis
    // sits flush. Walk backward char by char (whitespace can be multi-byte).
    while kept_end > 0 {
        let prev_char = title[..kept_end].chars().next_back();
        match prev_char {
            Some(c) if c.is_whitespace() => kept_end -= c.len_utf8(),
            _ => break,
        }
    }
    let mut out = String::with_capacity(kept_end + 3);
    out.push_str(&title[..kept_end]);
    out.push_str("...");
    out
}

/// Render one spec row in the canonical 3-column grouped format
/// (`Spec | v | Title`). Retired specs render their spec ID wrapped in
/// markdown strikethrough (`~~id~~`) per R5 table_row_format. The spec ID
/// cell is padded to `id_width` so columns line up within a group. No
/// count column is rendered per invariant.no_count_columns.
fn render_row_grouped(spec: &SpecRecord, id_width: usize) -> String {
    let raw_id = spec.spec_id.as_str();
    let id_cell = if spec.status.as_str() == "retired" {
        format!("~~`{}`~~", raw_id)
    } else {
        format!("`{}`", raw_id)
    };
    let pad = id_width.saturating_sub(id_cell.chars().count());
    let padded = format!("{}{}", id_cell, " ".repeat(pad));
    format!(
        "| {} | {} | {} |",
        padded,
        spec.version,
        truncate_title(&spec.title),
    )
}

/// Render one spec row in the sparse-form 4-column format
/// (`Spec | Status | v | Title`). No count column is rendered per
/// invariant.no_count_columns.
fn render_row_sparse(spec: &SpecRecord, id_width: usize) -> String {
    let raw_id = spec.spec_id.as_str();
    let id_cell = if spec.status.as_str() == "retired" {
        format!("~~`{}`~~", raw_id)
    } else {
        format!("`{}`", raw_id)
    };
    let pad = id_width.saturating_sub(id_cell.chars().count());
    let padded = format!("{}{}", id_cell, " ".repeat(pad));
    format!(
        "| {} | {} | {} | {} |",
        padded,
        spec.status.as_str(),
        spec.version,
        truncate_title(&spec.title),
    )
}

/// Compute the max display width of the spec-id cell across `specs`, taking
/// strikethrough wrappers into account so retired-vs-non-retired rows align.
fn id_cell_width(specs: &[&SpecRecord]) -> usize {
    let mut w = 0usize;
    for s in specs {
        let raw = s.spec_id.as_str();
        let cell_len = if s.status.as_str() == "retired" {
            raw.chars().count() + 6 // "~~`" + id + "`~~"
        } else {
            raw.chars().count() + 2 // "`" + id + "`"
        };
        if cell_len > w {
            w = cell_len;
        }
    }
    w
}

/// Per-group overflow line per R5 overflow_emission. The leading character is
/// the literal ASCII three-period ellipsis (no U+2026). `rel_dir` is the
/// backticked relative directory used in the heading; for root case, the
/// `--file-prefix` argument is omitted entirely.
fn overflow_line(group: &str, remaining: usize, rel_dir: &str) -> String {
    if rel_dir == "." {
        format!(
            "_... and {} more {} specs. Run `mast list specs --status {}` for the full list._",
            remaining, group, group,
        )
    } else {
        format!(
            "_... and {} more {} specs. Run `mast list specs --status {} --file-prefix {}/` for the full list._",
            remaining, group, group, rel_dir,
        )
    }
}

/// Construct the canonical zone bytes per context-render R5 and R8. Output
/// order: $generated_marker, do-not-edit comment, heading (root only), body
/// (root tables OR per-domain target section), $footer_template. The bytes
/// are ASCII-only by construction.
///
/// `rel_dir` is the literal `.` for root and `<dir>` (no trailing slash) for
/// non-root callers. Layout selection dispatches purely on `rel_dir == "."`
/// per invariant.layout_fork.
///
/// `corpus` is required because the per-domain layout sources its target
/// section from `all_targets`. Root layout ignores `corpus` and only
/// consults the supplied spec roster.
pub(crate) fn build_zone_content(
    corpus: &Corpus,
    target_specs: &[SpecRecord],
    rel_dir: &str,
    total_in_corpus: usize,
) -> String {
    let mut out = String::new();
    out.push_str(GENERATED_MARKER);
    out.push('\n');
    out.push_str("<!-- This zone is auto-generated by `mast context render`. Do not edit by\n");
    out.push_str("     hand -- re-render replaces between MAST:BEGIN and MAST:END only. -->\n");
    out.push('\n');

    if rel_dir == "." {
        render_root_layout(&mut out, target_specs, total_in_corpus);
    } else {
        render_per_domain_layout(&mut out, corpus, target_specs, rel_dir);
    }

    out.push_str(FOOTER_TEMPLATE);
    out
}

/// Emit {root_layout} per R5: a `## Specs governing \`.\` (N of TOTAL)` H2
/// heading followed by either {sparse_form} (single 4-col table) or grouped
/// form (one H3 + 3-col table per non-empty status group, with overflow
/// lines for groups exceeding $row_limit_per_group). No R/T/R column per
/// invariant.no_count_columns.
fn render_root_layout(out: &mut String, target_specs: &[SpecRecord], total_in_corpus: usize) {
    let n = target_specs.len();
    out.push_str(&format!(
        "## Specs governing `.` ({} of {})\n",
        n, total_in_corpus,
    ));
    out.push('\n');

    if n <= SPARSE_THRESHOLD {
        // Sparse form: single 4-column table, no H3 status headings.
        let refs: Vec<&SpecRecord> = target_specs.iter().collect();
        if !refs.is_empty() {
            let w = id_cell_width(&refs);
            let spec_header_pad = w.saturating_sub("Spec".len());
            out.push_str(&format!(
                "| Spec{} | Status | v | Title |\n",
                " ".repeat(spec_header_pad),
            ));
            let dash_width = w.max("Spec".len());
            out.push_str(&format!(
                "|{}|--------|---|-------|\n",
                "-".repeat(dash_width + 2),
            ));
            for s in &refs {
                out.push_str(&render_row_sparse(s, w));
                out.push('\n');
            }
            out.push('\n');
        }
        return;
    }
    // Grouped form: one H3 per non-empty status group, in canonical order.
    for group in STATUS_GROUP_ORDER {
        let mut rows: Vec<&SpecRecord> = target_specs
            .iter()
            .filter(|s| s.status.as_str() == *group)
            .collect();
        if rows.is_empty() {
            continue;
        }
        let total_rows = rows.len();
        let mut overflow: Option<usize> = None;
        if total_rows > ROW_LIMIT_PER_GROUP {
            // R5 root_overflow_emission: rank by `rule_count` desc alone
            // (rules are the load-bearing semantic unit; target/ref counts
            // are linkage telemetry). Ties by byte-lex spec_id.
            rows.sort_by(|a, b| {
                b.rule_count
                    .cmp(&a.rule_count)
                    .then_with(|| a.spec_id.as_str().cmp(b.spec_id.as_str()))
            });
            let remaining = total_rows - ROW_LIMIT_PER_GROUP;
            rows.truncate(ROW_LIMIT_PER_GROUP);
            overflow = Some(remaining);
        }
        // Capitalize the group name for the H3 heading (e.g. "active" ->
        // "Active"). All group names are ASCII single-word.
        let mut titled = String::with_capacity(group.len());
        for (i, c) in group.chars().enumerate() {
            if i == 0 {
                for u in c.to_uppercase() {
                    titled.push(u);
                }
            } else {
                titled.push(c);
            }
        }
        out.push_str(&format!("### {} ({})\n", titled, total_rows));
        out.push('\n');
        let w = id_cell_width(&rows);
        let spec_header_pad = w.saturating_sub("Spec".len());
        out.push_str(&format!(
            "| Spec{} | v | Title |\n",
            " ".repeat(spec_header_pad),
        ));
        let dash_width = w.max("Spec".len());
        out.push_str(&format!("|{}|---|-------|\n", "-".repeat(dash_width + 2),));
        for s in &rows {
            out.push_str(&render_row_grouped(s, w));
            out.push('\n');
        }
        if let Some(remaining) = overflow {
            out.push('\n');
            out.push_str(&overflow_line(group, remaining, "."));
            out.push('\n');
        }
        out.push('\n');
    }
}

/// Emit {per_domain_layout} per R8 (v4): a single {target_section}
/// followed by {footer_template} (appended by `build_zone_content`). v4
/// ablated the inbound/outbound cite tables, the inbound ref table, and the
/// spec roster — agents reach them via the CLI pointers in the footer.
fn render_per_domain_layout(
    out: &mut String,
    corpus: &Corpus,
    _target_specs: &[SpecRecord],
    rel_dir: &str,
) {
    let targets_section = build_target_section(corpus, rel_dir);
    out.push_str(&targets_section);
}

/// Render {help_discovery_block} per R5 footer_emission. The literal lines
/// that prompt agents to discover the CLI via `mast --help` rather than
/// speculate. Exposed as a standalone helper so the help-discovery surface
/// can be inspected without reading the full FOOTER_TEMPLATE. The returned
/// slice is the canonical substring of FOOTER_TEMPLATE — v4 absorbs the
/// discovery pointers (cited-by, cites, inbound, spec read, graph) so the
/// per-domain layout no longer pre-caches them as data tables.
#[allow(dead_code)]
pub(crate) fn render_help_discovery() -> &'static str {
    concat!(
        "- `mast --help` lists the closed top-level command set (verbs and noun-groups).\n",
        "- `mast <command> --help` lists subcommands and flags within a group -- e.g. `mast spec --help`, `mast list --help`, `mast describe --help`, `mast context --help`.\n",
        "- The closed verb set is normative -- if a command is not surfaced by --help, it does not exist. Agents MUST NOT invent CLI invocations.\n",
    )
}

/// Build {target_section} per R8 target_section_emitted. Returns the empty
/// string when no targets land under `rel_dir/` (per invariant.per_domain_target_only,
/// the per-domain layout collapses to footer-only when this section is empty).
fn build_target_section(corpus: &Corpus, rel_dir: &str) -> String {
    let prefix = format!("{}/", rel_dir);
    let mut targets: Vec<TargetRecord> = corpus
        .all_targets()
        .into_iter()
        .filter(|t| t.file_path.starts_with(&prefix))
        .collect();
    if targets.is_empty() {
        return String::new();
    }
    // Group by file_path; within each group, list targets in byte-lex
    // (spec_id, symbol). `all_targets()` is sorted by (spec_id, symbol) so a
    // stable sort by file_path preserves the inner order.
    targets.sort_by(|a, b| {
        a.file_path
            .cmp(&b.file_path)
            .then_with(|| a.spec_id.as_str().cmp(b.spec_id.as_str()))
            .then_with(|| a.symbol.cmp(&b.symbol))
    });
    let total_chips = targets.len();
    let mut by_file: Vec<(String, Vec<TargetRecord>)> = Vec::new();
    {
        let mut current_path: Option<String> = None;
        for t in targets {
            match current_path.as_deref() {
                Some(p) if p == t.file_path => {
                    by_file.last_mut().unwrap().1.push(t);
                }
                _ => {
                    current_path = Some(t.file_path.clone());
                    by_file.push((t.file_path.clone(), vec![t]));
                }
            }
        }
    }
    let mut out = String::new();
    out.push_str(&format!(
        "## Targets in `{}/` ({} files, {} target chips)\n\n",
        rel_dir,
        by_file.len(),
        total_chips,
    ));
    for (file_path, chips) in &by_file {
        out.push_str(&format!("### `{}`\n\n", file_path));
        for chip in chips {
            // Look up the spec to render its status and title; falls back to
            // empty fields rather than panicking so a partial corpus does
            // not crash render.
            let spec_id = chip.spec_id.as_str();
            let (status, title) = match corpus.spec_by_id(spec_id) {
                Some(s) => (s.status.as_str().to_string(), s.title.clone()),
                None => (String::new(), String::new()),
            };
            out.push_str(&format!(
                "- `{}` ${} [{}] -- {}\n",
                spec_id,
                chip.symbol,
                status,
                truncate_title(&title),
            ));
        }
        out.push('\n');
    }
    out
}

/// Compute the relative directory of an AGENTS.md `source` against `root`.
/// Returns the literal `.` for a root-level AGENTS.md and the forward-slash
/// joined parent path for nested files. Path separators are normalized to
/// `/` so the output is portable.
fn agents_md_rel_dir(root: &Path, source: &Path) -> String {
    let rel = relative_to(root, source);
    let parent = rel.parent().unwrap_or_else(|| Path::new(""));
    let parent_str = parent.to_string_lossy();
    if parent_str.is_empty() || parent_str == "." {
        ".".to_string()
    } else {
        parent_str.replace('\\', "/")
    }
}

/// Splice new zone content between the existing sentinel lines without
/// touching any byte outside the zone, per R6 splice_only.
/// `original` is the source bytes; `span` locates the sentinels; `zone`
/// is the new zone content. The output is:
///   pre-BEGIN bytes (verbatim)
///   + BEGIN line (verbatim, including its trailing newline)
///   + zone bytes
///   + (newline if `zone` does not already end with one)
///   + END line (verbatim)
///   + post-END bytes (verbatim)
fn splice_zone_bytes(original: &[u8], span: &ZoneSpan, zone: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(original.len() + zone.len());
    out.extend_from_slice(&original[..span.begin_line_end]);
    out.extend_from_slice(zone.as_bytes());
    if !zone.ends_with('\n') {
        out.push(b'\n');
    }
    out.extend_from_slice(&original[span.end_line_start..]);
    out
}

/// Process a single AGENTS.md file: classify the zone, refuse Foreign and
/// Malformed states, build the zone content for Placeholder and Generated
/// states, splice, and route the post-mutation bytes through
/// `compare_and_maybe_write`. Returns a per-file outcome label on success
/// and a typed error otherwise.
fn process_render_one(
    corpus: &Corpus,
    root: &Path,
    source: &Path,
    check: bool,
) -> Result<&'static str, ContextError> {
    let bytes = fs::read(source).map_err(ContextError::Io)?;
    let text = std::str::from_utf8(&bytes).map_err(|_| ContextError::Malformed {
        path: source.to_path_buf(),
        kind: "non-utf8 source",
    })?;
    let (state, span_opt) = classify_render_state(text);
    let span = match (state, span_opt) {
        (RenderZoneState::Malformed, _) | (_, None) => {
            // Reuse onboard's diagnostic vocabulary by recomputing the
            // structural kind via classify_onboard_state — R3
            // malformed_outer_skip cites context-onboard's diagnostic set.
            let onboard_state = classify_onboard_state(text);
            let kind = onboard_state.malformed_kind().unwrap_or("malformed zone");
            return Err(ContextError::Malformed {
                path: source.to_path_buf(),
                kind,
            });
        }
        (RenderZoneState::Foreign, _) => {
            return Err(ContextError::RenderForeignZone {
                path: source.to_path_buf(),
            });
        }
        (_, Some(s)) => s,
    };

    let rel_dir = agents_md_rel_dir(root, source);
    let mut target_specs: Vec<SpecRecord> = if rel_dir == "." {
        corpus.all_specs()
    } else {
        // R4 nonroot_uses_prefix: append trailing `/` per the canonical form.
        let prefix = format!("{}/", rel_dir);
        corpus
            .specs_by_file_prefix(&prefix)
            .into_iter()
            .filter_map(|id| corpus.spec_by_id(&id))
            .collect()
    };
    sort_target_specs(&mut target_specs);

    let zone = build_zone_content(corpus, &target_specs, &rel_dir, corpus.all_specs().len());
    let new_bytes = splice_zone_bytes(&bytes, &span, &zone);
    let mode = if check {
        WriteMode::Check
    } else {
        WriteMode::Write
    };
    let verdict = compare_and_maybe_write(source, &new_bytes, mode).map_err(ContextError::Io)?;
    match verdict {
        Verdict::Unchanged => Ok("unchanged"),
        Verdict::Wrote => Ok("rendered"),
        Verdict::WouldChange => Err(ContextError::RenderWouldChange {
            path: source.to_path_buf(),
        }),
    }
}

pub fn run_context_render(
    root: &str,
    positional: Option<&str>,
    check: bool,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    let pos_path = PathBuf::from(positional.unwrap_or("."));
    let sources = match resolve_input_paths(root, &pos_path, false) {
        Ok(v) => v,
        Err(e) => {
            writeln!(stderr, "context render: {}", e).ok();
            return e.exit_code();
        }
    };
    // Load the corpus once and reuse across every file (R4 root_uses_all_specs
    // / nonroot_uses_prefix). Failure to load is internal-error class per the
    // exit code table.
    let (corpus, issues) = match crate::spec::load_corpus(root) {
        Ok(r) => r,
        Err(e) => {
            let err = ContextError::CorpusLoad {
                message: e.to_string(),
            };
            writeln!(stderr, "context render: {}", err).ok();
            return err.exit_code();
        }
    };
    // Mirror `cli/src/spec.rs::report_load_issues`: surface error-class load
    // issues on stderr but do not abort render -- a partial corpus still
    // produces a useful TOC for the specs that did load.
    for iss in &issues {
        if iss.severity == mast_lint::Severity::Error {
            let id: &str = if !iss.spec_id.is_empty() {
                iss.spec_id.as_str()
            } else {
                iss.file.as_str()
            };
            writeln!(stderr, "context render: load: {}: {}", id, iss.message).ok();
        }
    }
    let root_path = Path::new(root);
    let mut worst: i32 = EXIT_SUCCESS;
    for source in &sources {
        match process_render_one(&corpus, root_path, source, check) {
            Ok(label) => {
                writeln!(stdout, "{} {}", label, source.display()).ok();
            }
            Err(e) => {
                writeln!(stderr, "context render: {}", e).ok();
                worst = worst.max(e.exit_code());
            }
        }
    }
    worst
}

fn process_onboard_one(source: &Path, check: bool) -> Result<&'static str, ContextError> {
    let bytes = fs::read(source).map_err(ContextError::Io)?;
    let text = std::str::from_utf8(&bytes).map_err(|_| ContextError::Malformed {
        path: source.to_path_buf(),
        kind: "non-utf8 source",
    })?;
    let state = classify_onboard_state(text);
    match state {
        OnboardState::Onboarded => Ok("unchanged"),
        OnboardState::Unonboarded => {
            let new_bytes = build_onboarded_bytes(&bytes);
            let mode = if check {
                WriteMode::Check
            } else {
                WriteMode::Write
            };
            let verdict =
                compare_and_maybe_write(source, &new_bytes, mode).map_err(ContextError::Io)?;
            // In `--check`, the `WouldChange` verdict is surfaced as the
            // onboard-shaped `OnboardWouldChange` error so the exit code
            // class is `exit_finding` (per R5 `exit_code_table`) and the
            // diagnostic uses onboard wording rather than import drift.
            match verdict {
                Verdict::Unchanged => Ok("unchanged"),
                Verdict::Wrote => Ok("onboarded"),
                Verdict::WouldChange => Err(ContextError::OnboardWouldChange {
                    path: source.to_path_buf(),
                }),
            }
        }
        st => {
            if let Some(kind) = st.malformed_kind() {
                Err(ContextError::Malformed {
                    path: source.to_path_buf(),
                    kind,
                })
            } else {
                unreachable!()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── Render-constant pins ────────────────────────────────────────────────

    #[test]
    fn footer_template_is_ascii_only_no_smart_punctuation() {
        // FOOTER_TEMPLATE feeds directly into AGENTS.md zones consumed by
        // AI agents; smart-quote drift (em-dash U+2014, ellipsis U+2026,
        // typographic apostrophes) would also break the spec's byte-pin
        // contract and `--check` byte-diff stability. Catch the most
        // common offender: any byte >= 0x80.
        for (i, b) in FOOTER_TEMPLATE.bytes().enumerate() {
            assert!(
                b < 0x80,
                "non-ASCII byte 0x{:02x} at offset {} in FOOTER_TEMPLATE",
                b,
                i
            );
        }
        assert!(FOOTER_TEMPLATE.contains("Discovering the CLI"));
        assert!(FOOTER_TEMPLATE.contains("Discovery pointers"));
        assert!(FOOTER_TEMPLATE.contains("mast spec read"));
        // Symmetric write-via-CLI requirement — pinned so the renderer can
        // never silently drop the mutator surface from the footer.
        assert!(FOOTER_TEMPLATE.contains("mast spec read|create|write|patch|delete"));
        assert!(FOOTER_TEMPLATE.contains("mast --help"));
        // v4 discovery pointers — replace pre-cached cite/ref/roster tables
        // with one-line CLI pointers (context-render v4 ablation).
        assert!(FOOTER_TEMPLATE.contains("mast describe cited-by"));
        assert!(FOOTER_TEMPLATE.contains("mast describe cites"));
        assert!(FOOTER_TEMPLATE.contains("mast describe inbound"));
        assert!(FOOTER_TEMPLATE.contains("mast graph"));
        // The footer must not leak harness-internal hook plumbing. AGENTS.md
        // is read by many agents; the contract is "use the CLI tool", not
        // "the hook will block you."
        assert!(!FOOTER_TEMPLATE.contains("/mast:spec"));
        assert!(!FOOTER_TEMPLATE.contains("PreToolUse"));
    }

    #[test]
    fn render_constants_are_byte_pinned() {
        assert_eq!(TITLE_MAX_LEN, 72);
        assert_eq!(ROW_LIMIT_PER_GROUP, 25);
        assert_eq!(SPARSE_THRESHOLD, 4);
        assert_eq!(
            STATUS_GROUP_ORDER,
            &["active", "amended", "pending", "queued", "draft", "retired"]
        );
        assert_eq!(GENERATED_MARKER, "<!-- MAST:GENERATED -->");
    }

    // ── Render: classify_render_state ───────────────────────────────────────

    fn wrap_zone(body: &str) -> String {
        format!(
            "# Title\n\n<!-- MAST:BEGIN -->\n{}<!-- MAST:END -->\n",
            body
        )
    }

    #[test]
    fn classify_render_state_placeholder() {
        let s = wrap_zone("<!-- MAST:PLACEHOLDER -->\nRun render.\n");
        let (state, span) = classify_render_state(&s);
        assert_eq!(state, RenderZoneState::Placeholder);
        assert!(span.is_some());
    }

    #[test]
    fn classify_render_state_generated() {
        let s = wrap_zone("<!-- MAST:GENERATED -->\nrendered body\n");
        let (state, _) = classify_render_state(&s);
        assert_eq!(state, RenderZoneState::Generated);
    }

    #[test]
    fn classify_render_state_foreign() {
        let s = wrap_zone("Hand-edited content with no markers.\n");
        let (state, _) = classify_render_state(&s);
        assert_eq!(state, RenderZoneState::Foreign);
    }

    #[test]
    fn classify_render_state_marker_priority() {
        // Both markers present -- placeholder wins (R3 marker_priority).
        let s = wrap_zone("<!-- MAST:GENERATED -->\nstale body\n<!-- MAST:PLACEHOLDER -->\n");
        let (state, _) = classify_render_state(&s);
        assert_eq!(state, RenderZoneState::Placeholder);
    }

    #[test]
    fn classify_render_state_malformed_outer() {
        // Orphan BEGIN, no END.
        let s = "# Title\n<!-- MAST:BEGIN -->\nbody\n";
        let (state, span) = classify_render_state(s);
        assert_eq!(state, RenderZoneState::Malformed);
        assert!(span.is_none());
        // Inverted.
        let s = "<!-- MAST:END -->\nx\n<!-- MAST:BEGIN -->\n";
        let (state, _) = classify_render_state(s);
        assert_eq!(state, RenderZoneState::Malformed);
    }

    #[test]
    fn classify_render_state_ignores_markers_in_code_blocks() {
        // Fenced code block: markers inside must be ignored. The zone
        // outside the fence is therefore Foreign.
        let s = wrap_zone("```\n<!-- MAST:PLACEHOLDER -->\n<!-- MAST:GENERATED -->\n```\n");
        let (state, _) = classify_render_state(&s);
        assert_eq!(state, RenderZoneState::Foreign);
    }

    // ── Render: build_zone_content ──────────────────────────────────────────

    /// Owns both the on-disk `TempProject` and the in-process `Corpus` loaded
    /// from it so the two have the same lifetime. The previous implementation
    /// leaked the `TempProject` via `std::mem::forget` to keep its directory
    /// alive past the constructor; that worked but left the cleanup implicit
    /// (only the process-exit reaper deleted the files). The fixture struct
    /// makes the relationship explicit -- `Drop` on `CorpusFixture` runs the
    /// `TempProject` destructor on scope exit, cleaning the tempdir as soon
    /// as the test's `let _fx = ...` binding falls out of scope.
    ///
    /// Construction never panics for an empty project: `Corpus::load` over a
    /// freshly created `TempProject` yields a `Corpus<Indexed>` with zero
    /// specs, which is exactly what root-layout tests need.
    struct CorpusFixture {
        // Kept for its `Drop` impl; the on-disk path is no longer read once
        // the corpus is loaded, but the directory MUST outlive the corpus
        // (and any borrow of it) so dropping the corpus first then the
        // tempdir is safe in either declaration order.
        _proj: mast_lang_testutil::TempProject,
        corpus: Corpus,
    }

    /// Construct an empty in-process Corpus for tests that exercise only the
    /// root layout. Root layout never consults the corpus -- it operates on
    /// the pre-built `target_specs` slice and the total count -- so an empty
    /// corpus is sufficient for any root-layout assertion. The returned
    /// fixture owns the underlying `TempProject`; bind it (e.g. `let fx =
    /// empty_corpus();`) and reach the corpus via `fx.corpus`.
    fn empty_corpus() -> CorpusFixture {
        let proj = mast_lang_testutil::TempProject::new();
        let (corpus, _) = crate::spec::load_corpus(&proj.path).expect("Corpus::load empty failed");
        CorpusFixture {
            _proj: proj,
            corpus,
        }
    }

    fn fake_spec(id: &str, status: Lifecycle, title: &str) -> SpecRecord {
        SpecRecord {
            spec_id: SpecId::new(id),
            title: title.to_string(),
            status,
            version: 1,
            file_path: format!("{}/x.mspec", id),
            rule_count: 1,
            ref_count: 0,
            target_count: 0,
            extends_id: SpecId::new(""),
            dep_count: 0,
            def_count: 0,
            inv_count: 0,
            custom_fields: std::collections::HashMap::new(),
            archetype: String::new(),
            certifies: Vec::new(),
            formatted: String::new(),
            mspec_compliance: Box::new(std::collections::HashMap::new()),
        }
    }

    fn fake_spec_with_counts(
        id: &str,
        status: Lifecycle,
        title: &str,
        rules: usize,
        targets: usize,
        refs: usize,
    ) -> SpecRecord {
        SpecRecord {
            spec_id: SpecId::new(id),
            title: title.to_string(),
            status,
            version: 1,
            file_path: format!("{}/x.mspec", id),
            rule_count: rules,
            ref_count: refs,
            target_count: targets,
            extends_id: SpecId::new(""),
            dep_count: 0,
            def_count: 0,
            inv_count: 0,
            custom_fields: std::collections::HashMap::new(),
            archetype: String::new(),
            certifies: Vec::new(),
            formatted: String::new(),
            mspec_compliance: Box::new(std::collections::HashMap::new()),
        }
    }

    #[test]
    fn build_zone_content_grouped_form_root() {
        // 5 specs (> SPARSE_THRESHOLD) at root, three statuses present.
        // Grouped form applies only at root; non-root always uses
        // per_domain_layout. R/T/R column is dropped per invariant.no_count_columns.
        let mut specs = vec![
            fake_spec("alpha", Lifecycle::Active, "first active"),
            fake_spec("beta", Lifecycle::Active, "second active"),
            fake_spec("gamma", Lifecycle::Pending, "a new spec"),
            fake_spec("delta", Lifecycle::Draft, "still draft"),
            fake_spec("epsilon", Lifecycle::Retired, "retired one"),
        ];
        sort_target_specs(&mut specs);
        let fx = empty_corpus();
        let corpus = &fx.corpus;
        let out = build_zone_content(corpus, &specs, ".", 100);
        assert!(out.starts_with(GENERATED_MARKER));
        assert!(out.contains("## Specs governing `.` (5 of 100)"));
        assert!(out.contains("### Active (2)"));
        assert!(out.contains("### Pending (1)"));
        assert!(out.contains("### Draft (1)"));
        assert!(out.contains("### Retired (1)"));
        // 3-column grouped header: no R/T/R, no Status (Status is implied by H3).
        assert!(out.contains("| v | Title |"));
        assert!(!out.contains("R/T/R"));
        // Footer present (v4 wording).
        assert!(out.contains("Discovering the CLI"));
    }

    #[test]
    fn build_zone_content_sparse_form_two_specs() {
        let specs = vec![
            fake_spec("alpha", Lifecycle::Active, "first"),
            fake_spec("beta", Lifecycle::Pending, "second"),
        ];
        // Sparse form applies only to root layout (R4 sparse_form_threshold).
        let fx = empty_corpus();
        let corpus = &fx.corpus;
        let out = build_zone_content(corpus, &specs, ".", 10);
        // No H3 headings in sparse form.
        assert!(!out.contains("### Active"));
        assert!(!out.contains("### Pending"));
        // 4-column sparse header: Spec | Status | v | Title (no R/T/R).
        assert!(out.contains("| Status |"));
        assert!(!out.contains("R/T/R"));
    }

    #[test]
    fn build_zone_content_omits_empty_groups() {
        // Five specs but only `active` and `retired` are populated.
        let mut specs = vec![
            fake_spec("alpha", Lifecycle::Active, "a"),
            fake_spec("beta", Lifecycle::Active, "b"),
            fake_spec("gamma", Lifecycle::Active, "c"),
            fake_spec("delta", Lifecycle::Active, "d"),
            fake_spec("epsilon", Lifecycle::Retired, "e"),
        ];
        sort_target_specs(&mut specs);
        let fx = empty_corpus();
        let corpus = &fx.corpus;
        let out = build_zone_content(corpus, &specs, ".", 10);
        assert!(out.contains("### Active (4)"));
        assert!(out.contains("### Retired (1)"));
        assert!(!out.contains("### Pending"));
        assert!(!out.contains("### Draft"));
        assert!(!out.contains("### Amended"));
    }

    #[test]
    fn build_zone_content_truncates_long_titles() {
        // 80-char title with word boundaries; expect a cut <= 72 + literal "...".
        let long = "this is a very long title that exceeds the seventy two character limit by some";
        assert!(long.len() > TITLE_MAX_LEN);
        let mut specs = vec![
            fake_spec("alpha", Lifecycle::Active, long),
            fake_spec("beta", Lifecycle::Active, "b"),
            fake_spec("gamma", Lifecycle::Active, "c"),
            fake_spec("delta", Lifecycle::Active, "d"),
            fake_spec("epsilon", Lifecycle::Active, "e"),
        ];
        sort_target_specs(&mut specs);
        let fx = empty_corpus();
        let corpus = &fx.corpus;
        let out = build_zone_content(corpus, &specs, ".", 10);
        // Three literal ASCII period bytes, not U+2026.
        assert!(out.contains("..."));
        for b in out.bytes() {
            assert!(b < 0x80, "non-ASCII byte 0x{:02x} leaked into output", b);
        }
        // The truncated title must be shorter than the raw one in the output.
        assert!(!out.contains(long));
    }

    #[test]
    fn build_zone_content_retired_strikethrough() {
        let mut specs = vec![
            fake_spec("alpha", Lifecycle::Active, "a"),
            fake_spec("beta", Lifecycle::Active, "b"),
            fake_spec("gamma", Lifecycle::Active, "c"),
            fake_spec("delta", Lifecycle::Active, "d"),
            fake_spec("zombie", Lifecycle::Retired, "z"),
        ];
        sort_target_specs(&mut specs);
        let fx = empty_corpus();
        let corpus = &fx.corpus;
        let out = build_zone_content(corpus, &specs, ".", 10);
        assert!(out.contains("~~`zombie`~~"));
        // Active specs do NOT get strikethrough.
        assert!(!out.contains("~~`alpha`~~"));
    }

    #[test]
    fn build_zone_content_overflow_line_emitted_at_root() {
        // 27 active specs at root -> top 25 + overflow line with N=2.
        let mut specs: Vec<SpecRecord> = (0..27)
            .map(|i| {
                fake_spec_with_counts(
                    &format!("s{:02}", i),
                    Lifecycle::Active,
                    &format!("title {}", i),
                    // Distinct rule_count so ranking is deterministic.
                    i + 1,
                    0,
                    0,
                )
            })
            .collect();
        sort_target_specs(&mut specs);
        let fx = empty_corpus();
        let corpus = &fx.corpus;
        let out = build_zone_content(corpus, &specs, ".", 100);
        let expected_overflow =
            "_... and 2 more active specs. Run `mast list specs --status active` for the full list._";
        assert!(
            out.contains(expected_overflow),
            "expected overflow_line not present; out=\n{}",
            out
        );
    }

    #[test]
    fn build_zone_content_overflow_ranks_by_rule_count_alone() {
        // 26 specs: 25 with rule_count=0 (s00..s24) + 1 with high target_count
        // and rule_count=0 (s99). Overflow rank uses rule_count alone, so
        // ties on rule_count fall back to byte-lex spec_id. The "winner"
        // bumped out is the lexicographically last byte-lex spec when all
        // ranks tie -- here `s99` is byte-greater than every `s0x` so it
        // overflows. If the old rank used `rule_count + target_count`, s99
        // would have higher rank and would NOT be the overflow row.
        let mut specs: Vec<SpecRecord> = (0..25)
            .map(|i| fake_spec_with_counts(&format!("s{:02}", i), Lifecycle::Active, "t", 0, 0, 0))
            .collect();
        specs.push(fake_spec_with_counts(
            "s99",
            Lifecycle::Active,
            "with high target count",
            0,    // rule_count -- same as all the others
            1000, // target_count -- would dominate if rank was rule+target
            0,
        ));
        sort_target_specs(&mut specs);
        let fx = empty_corpus();
        let corpus = &fx.corpus;
        let out = build_zone_content(corpus, &specs, ".", 100);
        // Exactly one overflow row remaining -- s99 is the one that got cut.
        assert!(out.contains("_... and 1 more active specs."));
        // Specifically: s99 is NOT in the table body, but s00..s24 are.
        assert!(!out.contains("| `s99` |"));
        assert!(out.contains("| `s00` |"));
    }

    #[test]
    fn build_zone_content_root_heading_uses_dot_literal() {
        let mut specs = vec![
            fake_spec("alpha", Lifecycle::Active, "a"),
            fake_spec("beta", Lifecycle::Active, "b"),
            fake_spec("gamma", Lifecycle::Active, "c"),
            fake_spec("delta", Lifecycle::Active, "d"),
            fake_spec("epsilon", Lifecycle::Active, "e"),
        ];
        sort_target_specs(&mut specs);
        let fx = empty_corpus();
        let corpus = &fx.corpus;
        let out = build_zone_content(corpus, &specs, ".", 5);
        assert!(out.contains("## Specs governing `.` (5 of 5)"));
        // Root overflow line drops --file-prefix entirely.
        let specs_27: Vec<SpecRecord> = (0..27)
            .map(|i| {
                fake_spec_with_counts(&format!("r{:02}", i), Lifecycle::Active, "t", i + 1, 0, 0)
            })
            .collect();
        let mut sorted = specs_27.clone();
        sort_target_specs(&mut sorted);
        let out2 = build_zone_content(corpus, &sorted, ".", 27);
        assert!(out2
            .contains("_... and 2 more active specs. Run `mast list specs --status active` for the full list._"));
    }

    #[test]
    fn build_zone_content_idempotent() {
        let mut specs = vec![
            fake_spec("alpha", Lifecycle::Active, "a"),
            fake_spec("beta", Lifecycle::Pending, "b"),
            fake_spec("gamma", Lifecycle::Retired, "g"),
        ];
        sort_target_specs(&mut specs);
        let fx = empty_corpus();
        let corpus = &fx.corpus;
        let a = build_zone_content(corpus, &specs, ".", 7);
        let b = build_zone_content(corpus, &specs, ".", 7);
        assert_eq!(a, b);
    }

    // ── Render: per-domain layout (R8) ──────────────────────────────────────

    #[test]
    fn build_zone_content_per_domain_layout_basic() {
        // Build a tiny project where a spec lives under `lint/` and has a
        // target file under `lint/src/foo.rs`. The per-domain layout (v4)
        // emits exactly one body section -- {target_section} -- plus the
        // footer. Cite tables, inbound ref tables, and the spec roster were
        // ablated in v4 (replaced with discovery pointers in the footer).
        let proj = mast_lang_testutil::TempProject::new();
        let spec_body = concat!(
            "lang: mast/2\n",
            "spec: lint-alpha\n",
            "title: an alpha spec under lint\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "Targets\n",
            "  $foo @file=lint/src/foo.rs#Foo\n",
        );
        mast_lang_testutil::write_file(&proj.path, "lint/alpha.mspec", spec_body);
        let (corpus, _) = crate::spec::load_corpus(&proj.path).expect("load failed");
        let specs: Vec<SpecRecord> = corpus
            .specs_by_file_prefix("lint/")
            .into_iter()
            .filter_map(|id| corpus.spec_by_id(&id))
            .collect();
        assert!(!specs.is_empty(), "test spec did not load");
        let out = build_zone_content(&corpus, &specs, "lint", corpus.all_specs().len());
        // Target section heading + file H3 + chip bullet.
        assert!(
            out.contains("## Targets in `lint/`"),
            "missing target section heading; out=\n{}",
            out,
        );
        assert!(
            out.contains("### `lint/src/foo.rs`"),
            "missing file H3; out=\n{}",
            out,
        );
        assert!(
            out.contains("- `lint-alpha` $foo [active] -- an alpha spec under lint"),
            "missing target bullet; out=\n{}",
            out,
        );
        // v4 ablation: no cite tables, no inbound ref tables, no roster.
        assert!(!out.contains("## Inbound cites"));
        assert!(!out.contains("## Outbound cites"));
        assert!(!out.contains("## Inbound refs"));
        assert!(!out.contains("## Specs cited above"));
        // No root-layout heading and no R/T/R column anywhere.
        assert!(!out.contains("## Specs governing"));
        assert!(!out.contains("R/T/R"));
    }

    #[test]
    fn build_zone_content_per_domain_v4_omits_cite_ref_roster_sections() {
        // v4 regression guard. Even with a spec under the directory that has
        // both an inbound cite and a cross-domain ref, the per-domain layout
        // MUST NOT pre-cache those as data tables -- they were ablated in
        // favour of the footer's discovery pointers.
        let proj = mast_lang_testutil::TempProject::new();
        let cited = concat!(
            "lang: mast/2\n",
            "spec: lint-cited\n",
            "title: a spec that is cited\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "Targets\n",
            "  $sym @file=lint/src/cited.rs#Sym\n",
            "\n",
            "Rule R1 [pending]\n",
            "  Given a thing\n",
            "  Then it holds\n",
            "    MUST cited_rule_holds: it must hold\n",
        );
        mast_lang_testutil::write_file(&proj.path, "lint/cited.mspec", cited);
        let outsider_with_cite = concat!(
            "lang: mast/2\n",
            "spec: outsider-citer\n",
            "title: outsider with a cite into lint\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "Targets\n",
            "  $home @file=outsider.rs#Home\n",
            "\n",
            "References\n",
            "  $into_lint @file=lint/src/cited.rs#Sym\n",
            "\n",
            "Rule R1 [pending]\n",
            "  Cites lint-cited.R1\n",
            "  Given a thing\n",
            "  Then it cites the lint rule\n",
            "    MUST consumes_citation: consumes the cited rule\n",
        );
        mast_lang_testutil::write_file(&proj.path, "outsider.mspec", outsider_with_cite);
        let (corpus, _) = crate::spec::load_corpus(&proj.path).expect("load failed");
        let specs: Vec<SpecRecord> = corpus
            .specs_by_file_prefix("lint/")
            .into_iter()
            .filter_map(|id| corpus.spec_by_id(&id))
            .collect();
        let out = build_zone_content(&corpus, &specs, "lint", corpus.all_specs().len());
        // Target section emits.
        assert!(out.contains("## Targets in `lint/`"), "out=\n{}", out);
        // Every ablated section is gone.
        assert!(!out.contains("## Inbound cites"), "out=\n{}", out);
        assert!(!out.contains("## Outbound cites"), "out=\n{}", out);
        assert!(!out.contains("## Inbound refs"), "out=\n{}", out);
        assert!(!out.contains("## Specs cited above"), "out=\n{}", out);
        // No cite-row shape (`| ... | ... | unknown |`).
        assert!(!out.contains("| unknown |"), "out=\n{}", out);
        // Footer discovery pointers ARE present so the agent can reach the
        // ablated data via the CLI.
        assert!(out.contains("mast describe cited-by"), "out=\n{}", out);
        assert!(out.contains("mast describe cites"), "out=\n{}", out);
        assert!(out.contains("mast describe inbound"), "out=\n{}", out);
    }

    #[test]
    fn build_zone_content_per_domain_empty_emits_only_footer() {
        // A rel_dir with zero target specs. The body before the footer is
        // empty under v4 (no roster, no cite tables to emit anyway).
        let proj = mast_lang_testutil::TempProject::new();
        let (corpus, _) = crate::spec::load_corpus(&proj.path).expect("load failed");
        let out = build_zone_content(&corpus, &[], "empty-dir", 0);
        assert!(!out.contains("## Targets in"));
        assert!(!out.contains("## Inbound"));
        assert!(!out.contains("## Outbound"));
        assert!(!out.contains("## Specs cited above"));
        // Footer is always present.
        assert!(out.contains("Discovering the CLI"));
        assert!(out.contains("Discovery pointers"));
    }

    #[test]
    fn footer_contains_help_discovery_block() {
        // R5 footer_emission + R8: the footer MUST embed the literal three
        // help-discovery lines verbatim in both layouts.
        let help = render_help_discovery();
        assert!(help.contains("mast --help"));
        assert!(help.contains("mast <command> --help"));
        assert!(help.contains("The closed verb set is normative"));
        assert!(FOOTER_TEMPLATE.contains(help));
        // And it must appear in any build_zone_content output, root or per-domain.
        let fx = empty_corpus();
        let corpus = &fx.corpus;
        let root = build_zone_content(corpus, &[], ".", 0);
        assert!(root.contains("mast --help"));
        let per_dom = build_zone_content(corpus, &[], "anywhere", 0);
        assert!(per_dom.contains("mast --help"));
    }

    // ── Render: run_context_render orchestration ────────────────────────────

    fn write_minimal_spec(dir: &str, name: &str, spec_id: &str, title: &str) {
        let body = format!(
            "lang: mast/2\nspec: {}\ntitle: {}\nstatus: pending\nversion: 1\n",
            spec_id, title,
        );
        mast_lang_testutil::write_file(dir, name, &body);
    }

    fn pre_rendered_zone(rel_dir: &str, total: usize, specs: &[SpecRecord]) -> String {
        let fx = empty_corpus();
        let corpus = &fx.corpus;
        let zone = build_zone_content(corpus, specs, rel_dir, total);
        format!(
            "# Title\n\n<!-- MAST:BEGIN -->\n{}\n<!-- MAST:END -->\n",
            zone,
        )
    }

    #[test]
    fn run_context_render_check_would_change_on_placeholder_zone() {
        let proj = mast_lang_testutil::TempProject::new();
        write_minimal_spec(&proj.path, "a.mspec", "alpha", "first");
        write_minimal_spec(&proj.path, "b.mspec", "beta", "second");
        // A placeholder AGENTS.md at the root.
        let agents = mast_lang_testutil::write_file(&proj.path, "AGENTS.md", INITIAL_ZONE_BODY);
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_context_render(&proj.path, Some(&agents), true, &mut out, &mut err);
        assert_eq!(
            code,
            EXIT_FINDING,
            "stderr={}",
            String::from_utf8_lossy(&err)
        );
        let err_s = String::from_utf8(err).unwrap();
        assert!(err_s.contains("would render"), "stderr={}", err_s);
    }

    #[test]
    fn run_context_render_check_unchanged_on_already_rendered_zone() {
        let proj = mast_lang_testutil::TempProject::new();
        write_minimal_spec(&proj.path, "a.mspec", "alpha", "first");
        write_minimal_spec(&proj.path, "b.mspec", "beta", "second");
        // Render once with the live algorithm.
        let agents = mast_lang_testutil::write_file(&proj.path, "AGENTS.md", INITIAL_ZONE_BODY);
        let mut sink_o = Vec::new();
        let mut sink_e = Vec::new();
        let code = run_context_render(&proj.path, Some(&agents), false, &mut sink_o, &mut sink_e);
        assert_eq!(
            code,
            EXIT_SUCCESS,
            "initial render failed; stderr={}",
            String::from_utf8_lossy(&sink_e)
        );
        // Second --check run on the freshly rendered file must be Unchanged.
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code2 = run_context_render(&proj.path, Some(&agents), true, &mut out, &mut err);
        assert_eq!(
            code2,
            EXIT_SUCCESS,
            "stderr={}",
            String::from_utf8_lossy(&err)
        );
        let out_s = String::from_utf8(out).unwrap();
        assert!(out_s.contains("unchanged"), "stdout={}", out_s);
    }

    #[test]
    fn run_context_render_refuses_foreign_zone() {
        let proj = mast_lang_testutil::TempProject::new();
        write_minimal_spec(&proj.path, "a.mspec", "alpha", "first");
        // Hand-edited zone: no markers, just prose.
        let foreign = "# Title\n\n<!-- MAST:BEGIN -->\nHand edits here, no markers at all.\n<!-- MAST:END -->\n";
        let agents = mast_lang_testutil::write_file(&proj.path, "AGENTS.md", foreign);
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_context_render(&proj.path, Some(&agents), false, &mut out, &mut err);
        assert_eq!(code, EXIT_USER_ERROR);
        let err_s = String::from_utf8(err).unwrap();
        assert!(err_s.contains("zone is foreign"), "stderr={}", err_s);
        // The file content must be untouched after refusal.
        let after = std::fs::read_to_string(&agents).unwrap();
        assert_eq!(after, foreign);
    }

    #[test]
    fn run_context_render_splice_only_preserves_outside_bytes() {
        let proj = mast_lang_testutil::TempProject::new();
        write_minimal_spec(&proj.path, "a.mspec", "alpha", "first");
        let prefix = "# Top heading\n\nProse before the zone.\n";
        let suffix = "\nTrailing prose after the zone.\nFinal paragraph.\n";
        let input = format!(
            "{}<!-- MAST:BEGIN -->\n<!-- MAST:PLACEHOLDER -->\nRun render.\n<!-- MAST:END -->\n{}",
            prefix, suffix,
        );
        let agents = mast_lang_testutil::write_file(&proj.path, "AGENTS.md", &input);
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_context_render(&proj.path, Some(&agents), false, &mut out, &mut err);
        assert_eq!(
            code,
            EXIT_SUCCESS,
            "stderr={}",
            String::from_utf8_lossy(&err)
        );
        let after = std::fs::read(&agents).unwrap();
        // Bytes before BEGIN are byte-identical to input.
        assert!(after.starts_with(prefix.as_bytes()), "prefix bytes mutated");
        // Bytes from END (inclusive) onward are byte-identical to input.
        let want_tail = format!("<!-- MAST:END -->\n{}", suffix);
        let tail_start = after
            .windows(want_tail.len())
            .position(|w| w == want_tail.as_bytes())
            .expect("END sentinel + suffix preserved verbatim");
        assert_eq!(&after[tail_start..], want_tail.as_bytes());
    }

    #[test]
    fn run_context_render_check_no_tempfile() {
        let proj = mast_lang_testutil::TempProject::new();
        write_minimal_spec(&proj.path, "a.mspec", "alpha", "first");
        let agents = mast_lang_testutil::write_file(&proj.path, "AGENTS.md", INITIAL_ZONE_BODY);
        // List entries before the --check run.
        let before: Vec<String> = std::fs::read_dir(&proj.path)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().to_string()))
            .collect();
        let mut out = Vec::new();
        let mut err = Vec::new();
        let _ = run_context_render(&proj.path, Some(&agents), true, &mut out, &mut err);
        let after: Vec<String> = std::fs::read_dir(&proj.path)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().to_string()))
            .collect();
        // No new files; in particular, no atomic_write tempfile leaked.
        let mut before_sorted = before.clone();
        let mut after_sorted = after.clone();
        before_sorted.sort();
        after_sorted.sort();
        assert_eq!(
            before_sorted, after_sorted,
            "directory contents changed under --check; before={:?} after={:?}",
            before, after
        );
    }

    // Smoke test: pre_rendered_zone helper produces a Generated zone that the
    // classifier recognizes; without this assertion the round-trip would
    // silently regress to Placeholder/Foreign on future refactors.
    #[test]
    fn pre_rendered_zone_is_generated() {
        let specs = vec![fake_spec("alpha", Lifecycle::Active, "a")];
        let s = pre_rendered_zone(".", 1, &specs);
        let (state, _) = classify_render_state(&s);
        assert_eq!(state, RenderZoneState::Generated);
    }

    // ── Operation tests follow ──────────────────────────────────────────────

    #[test]
    fn derive_root_is_agents_md() {
        assert_eq!(derive_spec_id(Path::new("AGENTS.md")), "agents-md");
    }

    #[test]
    fn derive_nested_is_path_joined_hyphen() {
        assert_eq!(
            derive_spec_id(Path::new("lang/parser/AGENTS.md")),
            "lang-parser-agents-md"
        );
        assert_eq!(
            derive_spec_id(Path::new("lint/AGENTS.md")),
            "lint-agents-md"
        );
    }

    #[test]
    fn derive_lowercases_path_components() {
        assert_eq!(
            derive_spec_id(Path::new("Foo/Bar/AGENTS.md")),
            "foo-bar-agents-md"
        );
    }

    #[test]
    fn parse_agents_md_extracts_title_and_normative_bullets() {
        let src = b"# Title Here\n\nIntro prose.\n\n## Rules\n\n- MUST one_positional: only one path\n- normal bullet ignored\n- SHOULD NOT panic: keep error paths typed\n";
        let doc = parse_agents_md(src).expect("title present");
        assert_eq!(doc.title, "Title Here");
        assert_eq!(doc.bullets.len(), 2);
        assert_eq!(doc.bullets[0].prefix, "MUST");
        assert!(doc.bullets[0].body.starts_with("one_positional:"));
        assert_eq!(doc.bullets[1].prefix, "SHOULD NOT");
    }

    #[test]
    fn parse_agents_md_requires_h1() {
        let src = b"## subheading only\n- MUST foo: bar\n";
        assert!(parse_agents_md(src).is_none());
    }

    #[test]
    fn parse_agents_md_skips_must_inside_word() {
        let src = b"# Title\n- MUSTACHE: not a normative\n- MUST x: yes a normative\n";
        let doc = parse_agents_md(src).unwrap();
        assert_eq!(doc.bullets.len(), 1);
        assert_eq!(doc.bullets[0].prefix, "MUST");
    }

    #[test]
    fn classify_empty_is_unonboarded() {
        assert_eq!(classify_onboard_state(""), OnboardState::Unonboarded);
    }

    #[test]
    fn classify_well_formed_is_onboarded() {
        let s = "# Title\n\n<!-- MAST:BEGIN -->\nbody\n<!-- MAST:END -->\n";
        assert_eq!(classify_onboard_state(s), OnboardState::Onboarded);
    }

    #[test]
    fn classify_whitespace_tolerant_match() {
        let s = "<!--MAST:BEGIN-->\nbody\n<!--   MAST:END   -->\n";
        assert_eq!(classify_onboard_state(s), OnboardState::Onboarded);
    }

    #[test]
    fn classify_indented_sentinel_is_not_a_match() {
        let s = "  <!-- MAST:BEGIN -->\n  <!-- MAST:END -->\n";
        assert_eq!(classify_onboard_state(s), OnboardState::Unonboarded);
    }

    #[test]
    fn classify_sentinel_inside_code_block_is_ignored() {
        let s = "```\n<!-- MAST:BEGIN -->\n<!-- MAST:END -->\n```\n";
        assert_eq!(classify_onboard_state(s), OnboardState::Unonboarded);
    }

    #[test]
    fn classify_orphan_begin_is_malformed() {
        let s = "<!-- MAST:BEGIN -->\nno end\n";
        assert_eq!(
            classify_onboard_state(s),
            OnboardState::MalformedOrphanBegin
        );
    }

    #[test]
    fn classify_orphan_end_is_malformed() {
        let s = "no begin\n<!-- MAST:END -->\n";
        assert_eq!(classify_onboard_state(s), OnboardState::MalformedOrphanEnd);
    }

    #[test]
    fn classify_inverted_is_malformed() {
        let s = "<!-- MAST:END -->\n<!-- MAST:BEGIN -->\n";
        assert_eq!(classify_onboard_state(s), OnboardState::MalformedInverted);
    }

    #[test]
    fn build_empty_input_no_leading_lf() {
        let out = build_onboarded_bytes(b"");
        assert!(out.starts_with(b"<!-- MAST:BEGIN -->\n"));
    }

    #[test]
    fn build_existing_lf_file_aligns_to_eol() {
        let out = build_onboarded_bytes(b"# Title\n\nprose\n");
        let s = std::str::from_utf8(&out).unwrap();
        assert!(s.contains("\n<!-- MAST:BEGIN -->\n"));
        assert!(s.contains("<!-- MAST:PLACEHOLDER -->"));
        assert!(s.ends_with("<!-- MAST:END -->\n"));
    }

    #[test]
    fn build_missing_trailing_lf_prepends_separator() {
        let out = build_onboarded_bytes(b"# Title\n\nprose");
        let s = std::str::from_utf8(&out).unwrap();
        // The pre-existing bytes still appear at the start; an LF separates
        // them from BEGIN.
        assert!(s.starts_with("# Title\n\nprose\n<!-- MAST:BEGIN -->"));
    }

    #[test]
    fn build_crlf_file_preserves_crlf() {
        let out = build_onboarded_bytes(b"# Title\r\n\r\nprose\r\n");
        let s = std::str::from_utf8(&out).unwrap();
        assert!(s.contains("\r\n<!-- MAST:BEGIN -->\r\n"));
    }

    // ── Onboard: cold-start creation (P2 — no AGENTS.md anywhere) ──────────

    #[test]
    fn initial_agents_md_classifies_onboarded_and_has_h1() {
        let bytes = build_initial_agents_md();
        let s = std::str::from_utf8(&bytes).unwrap();
        assert!(s.starts_with("# AGENTS.md\n"), "importable H1 first: {s:?}");
        assert!(s.contains(PLACEHOLDER_MARKER));
        assert_eq!(
            classify_onboard_state(s),
            OnboardState::Onboarded,
            "the scaffolded file must already be in onboarded_state"
        );
    }

    #[test]
    fn onboard_cold_start_creates_agents_md_then_reaches_fixed_point() {
        let proj = mast_lang_testutil::TempProject::new();
        let mut out = Vec::<u8>::new();
        let mut err = Vec::<u8>::new();
        let code = run_context_onboard(&proj.path, Some(&proj.path), false, &mut out, &mut err);
        assert_eq!(code, 0, "err: {}", String::from_utf8_lossy(&err));
        let stdout = String::from_utf8_lossy(&out);
        assert!(
            stdout.contains("created") && stdout.contains("AGENTS.md"),
            "creation must be printed, not silent: {stdout:?}"
        );
        let created = Path::new(&proj.path).join("AGENTS.md");
        assert!(created.exists(), "AGENTS.md must exist after onboard");

        // Idempotent fixed point: a second run classifies Onboarded/unchanged.
        let mut out2 = Vec::<u8>::new();
        let mut err2 = Vec::<u8>::new();
        let code2 = run_context_onboard(&proj.path, Some(&proj.path), false, &mut out2, &mut err2);
        assert_eq!(code2, 0);
        assert!(
            String::from_utf8_lossy(&out2).contains("unchanged"),
            "second run must report unchanged: {}",
            String::from_utf8_lossy(&out2)
        );
    }

    #[test]
    fn onboard_check_cold_start_says_no_agents_md_found() {
        let proj = mast_lang_testutil::TempProject::new();
        let mut out = Vec::<u8>::new();
        let mut err = Vec::<u8>::new();
        let code = run_context_onboard(&proj.path, Some(&proj.path), true, &mut out, &mut err);
        // Exit 0, NOT a finding: `lint ci` runs this gate with --check on
        // every corpus and a missing AGENTS.md must not fail CI — but the
        // former total silence is gone.
        assert_eq!(code, EXIT_SUCCESS, "cold-start --check stays exit 0");
        let stdout = String::from_utf8_lossy(&out);
        assert!(
            stdout.contains("no AGENTS.md found") && stdout.contains("mast context onboard"),
            "--check must SAY the cold-start state and name the fix: {stdout:?}"
        );
        assert!(
            !Path::new(&proj.path).join("AGENTS.md").exists(),
            "--check stays read-only"
        );
    }

    // ── Import: project-init precondition ───────────────────────────────────

    #[test]
    fn import_on_uninitialized_root_points_at_spec_init() {
        let proj = mast_lang_testutil::TempProject::new();
        // TempProject seeds mast.toml; remove to simulate a never-init'd root.
        std::fs::remove_file(Path::new(&proj.path).join("mast.toml")).unwrap();
        mast_lang_testutil::write_file(
            &proj.path,
            "AGENTS.md",
            "# Sample Project\n\n- MUST do_thing: it must do the thing\n",
        );

        let mut out = Vec::<u8>::new();
        let mut err = Vec::<u8>::new();
        let code = run_context_import(
            &proj.path,
            Some(&proj.path),
            false,
            &mut out,
            &mut err,
            &mast_executor::run_in_process,
            &mast_executor::run_in_process_stateless,
        );

        assert_eq!(code, EXIT_USER_ERROR);
        let err_s = String::from_utf8_lossy(&err);
        assert!(
            err_s.contains("no mast.toml") && err_s.contains("mast spec init"),
            "diagnostic must name the missing artifact and the fix command:\n{}",
            err_s,
        );
        // Fail-fast: no spec written, no config materialized on the operator's behalf.
        assert!(!Path::new(&proj.path).join("mast.toml").exists());
        assert!(!Path::new(&proj.path).join("specs/agents-md.mspec").exists());
    }

    #[test]
    fn import_after_spec_init_writes_spec() {
        let proj = mast_lang_testutil::TempProject::new();
        let custom = "specs_dir = \"specs\"\n# operator-authored\n";
        std::fs::write(Path::new(&proj.path).join("mast.toml"), custom).unwrap();
        std::fs::create_dir_all(Path::new(&proj.path).join("specs")).unwrap();
        mast_lang_testutil::write_file(
            &proj.path,
            "AGENTS.md",
            "# Sample Project\n\n- MUST do_thing: it must do the thing\n",
        );

        let mut out = Vec::<u8>::new();
        let mut err = Vec::<u8>::new();
        let code = run_context_import(
            &proj.path,
            Some(&proj.path),
            false,
            &mut out,
            &mut err,
            &mast_executor::run_in_process,
            &mast_executor::run_in_process_stateless,
        );

        assert_eq!(
            code,
            EXIT_SUCCESS,
            "stderr: {}",
            String::from_utf8_lossy(&err)
        );
        // Existing mast.toml is left exactly as the operator wrote it.
        let cfg_after = std::fs::read_to_string(Path::new(&proj.path).join("mast.toml")).unwrap();
        assert_eq!(cfg_after, custom);
        assert!(Path::new(&proj.path).join("specs/agents-md.mspec").exists());
    }

    #[test]
    fn import_check_mode_probes_without_init() {
        let proj = mast_lang_testutil::TempProject::new();
        // Bare root — check mode is the "what would happen here?" probe and
        // must work even before `spec init`.
        std::fs::remove_file(Path::new(&proj.path).join("mast.toml")).unwrap();
        mast_lang_testutil::write_file(
            &proj.path,
            "AGENTS.md",
            "# Sample Project\n\n- MUST do_thing: it must do the thing\n",
        );

        let mut out = Vec::<u8>::new();
        let mut err = Vec::<u8>::new();
        let code = run_context_import(
            &proj.path,
            Some(&proj.path),
            true,
            &mut out,
            &mut err,
            &mast_executor::run_in_process,
            &mast_executor::run_in_process_stateless,
        );

        assert_eq!(
            code,
            EXIT_FINDING,
            "stderr: {}",
            String::from_utf8_lossy(&err)
        );
        // No writes in check mode under any flag combination.
        assert!(!Path::new(&proj.path).join("mast.toml").exists());
        assert!(!Path::new(&proj.path).join("specs").exists());
    }
}

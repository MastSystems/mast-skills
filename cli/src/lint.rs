#![forbid(unsafe_code)]
use crate::outcome::CliOutcome;
use crate::read_transport::{InProcessExec, StatelessExec};
use crate::text_row::{render, TextRow};
use mast_index::discover;
use mast_lang_ast::{AsciiBuffer, FileKind, Pos, SpecId};
use mast_lang_debug::dump_spec as dump;
use mast_lang_parser::{parse, parse_str};
use mast_lint::{FindingCode, Severity};
use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;

// ── Narrow-waist GraphQL routing (Cards 2.3 + F3/F4) ───────────────────────
//
// The corpus-requiring lint paths -- `lint check` (`run_lint_check`) and
// `lint ci` Phase 2 (cross-spec lint) -- route through the GraphQL `lintCheck`
// read resolver (widened lossless by Card 1.1b) via the injected
// [`InProcessExec`] seam, instead of importing `mast_lint::check` directly.
// `lintCheck` findings are projected back into the minimal `mast_lint::Result`
// shape the existing `LintResultRow` renderer and `CliOutcome` consume, so the
// rendering (incl. `hint:` / `example:` lines) and exit codes are untouched.
//
// The *stateless* format paths (`lint fmt` and `lint ci` Phase 1 fmt-check)
// route through the GraphQL `formatText` resolver via the injected
// [`StatelessExec`] seam (Cards F3+F4). `formatText` re-parses the supplied text
// and never touches the corpus, so the *corpus-free* executor
// (`run_in_process_stateless`, Card F1) serves it even where no `mast.toml`
// resolves -- the case the earlier Card 2.3 carve-out routed around by keeping a
// direct format call in-process. With the stateless entry that direct call is
// gone: the engine's formatter is reached only through `formatText`, and
// `lint fmt <file>` against a path with no resolvable `mast.toml` still formats
// cleanly at the default width (cli-api-contract R24 `NoConfigFound` fallback)
// -> exit 0. The corpus-requiring Phase-2 path still routes through `lintCheck`.

/// The `lintCheck(root, scope)` query, selecting every field the CLI renderer
/// needs to reconstruct the exact `lint check` output (code + severity +
/// message + file/spec + location + hint + example). `range` rides along for
/// completeness even though the text renderer does not surface it.
const LINT_CHECK_QUERY: &str = concat!(
    "query LintCheck($root: String, $scope: [String!]) {\n",
    "  lintCheck(root: $root, scope: $scope) {\n",
    "    findings {\n",
    "      code severity message file spec line col hint example\n",
    "      range { startLine startCol endLine endCol }\n",
    "    }\n",
    "    errorCount\n",
    "    warningCount\n",
    "  }\n",
    "}\n",
);

/// Reconstruct the minimal [`mast_lint::Result`] shape the CLI renderer and
/// [`CliOutcome`] consume from a single `lintCheck` `LintFinding` JSON object.
///
/// Populated fields: `severity`, `code`, `message`, `pos.line`, `spec_id`,
/// `file`, `hint`, `example`. The text renderer (`LintResultRow`) and exit-code
/// logic read only the first set, but `code` is parsed back from the wire
/// string too: `mast doctor` serializes the projected `Result` (including
/// `code`) into its JSON report, so dropping `code` would silently omit it from
/// doctor's `findings[].code` key (Card 2.5a byte-parity). `FindingCode::from_str`
/// is infallible (unknown strings round-trip through `Unknown`). `span` /
/// `related` / `fix` stay at their `Default` because no consumer of this
/// projection surfaces them.
fn finding_from_json(f: &serde_json::Value) -> mast_lint::Result {
    let severity = match f.get("severity").and_then(|v| v.as_str()) {
        Some("ERROR") => Severity::Error,
        Some("WARNING") => Severity::Warning,
        Some("INFO") => Severity::Info,
        // The resolver only emits the three enum members above; default to
        // Error so an unexpected member never silently downgrades a finding.
        _ => Severity::Error,
    };
    let line = f.get("line").and_then(|v| v.as_i64()).unwrap_or(0).max(0) as usize;
    let col = f.get("col").and_then(|v| v.as_i64()).unwrap_or(0).max(0) as usize;
    let code = f
        .get("code")
        .and_then(|v| v.as_str())
        .map(|s| s.parse::<FindingCode>().unwrap_or_default())
        .unwrap_or_default();
    mast_lint::Result {
        severity,
        code,
        message: f
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        pos: Pos { line, col },
        file: f
            .get("file")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        spec_id: SpecId::new(f.get("spec").and_then(|v| v.as_str()).unwrap_or("")),
        hint: f.get("hint").and_then(|v| v.as_str()).map(str::to_string),
        example: f
            .get("example")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        ..mast_lint::Result::default()
    }
}

/// Run the unified lint check through the GraphQL `lintCheck` resolver and
/// project its findings back into the `Vec<mast_lint::Result>` the existing
/// renderer + outcome consume. `scope == None` lints every discovered spec;
/// `Some(paths)` restricts the per-file pass (the linker always runs on the
/// full root).
///
/// **Missing-`mast.toml` parity.** The in-process executor eagerly loads the
/// corpus from `root` *before* the `lintCheck` resolver runs, so when
/// `mast.toml` cannot be located the executor returns an `Err` and the resolver
/// (whose own `mast_lint::check` would have emitted the hard-fail finding) never
/// executes. The direct path surfaces this as a single `Severity::Error`
/// finding (`file = root`, message = the config error) -> exit 2 (R7
/// `finding_path`; lint-load R15). To preserve that contract byte-for-byte the
/// executor error -- which is the bare `mast_config::ConfigError` display, the
/// same string the direct `check` puts in the finding -- is reconstructed into
/// the identical Error finding here.
pub(crate) fn lint_check_via_graphql(
    exec: &InProcessExec,
    root: &str,
    scope: Option<&[String]>,
) -> Vec<mast_lint::Result> {
    let vars = serde_json::json!({
        "root": root,
        "scope": scope,
    });
    let data = match exec(LINT_CHECK_QUERY, vars, root) {
        Ok(d) => d,
        Err(msg) => {
            // Corpus-load failure (missing/invalid mast.toml): reproduce the
            // direct `mast_lint::check` hard-fail finding so the exit code and
            // rendered diagnostic match the pre-routing path exactly.
            return vec![mast_lint::Result {
                severity: Severity::Error,
                message: msg,
                file: root.to_string(),
                ..mast_lint::Result::default()
            }];
        }
    };
    data.get("lintCheck")
        .and_then(|lc| lc.get("findings"))
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().map(finding_from_json).collect())
        .unwrap_or_default()
}

/// Maps a file path's extension to the parser's `FileKind` dispatch value so
/// `mast lint fmt` and `mast lint ci` can roundtrip `.march` and `.mtypes`
/// files through the unified parser entry per `lang-march` R3. `.mspec` is
/// the fallback for any unrecognized extension to preserve prior behavior.
fn file_kind_from_extension(path: &str) -> FileKind {
    match std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
    {
        Some("march") => FileKind::March,
        Some("mtypes") => FileKind::MarchTypes,
        _ => FileKind::Mspec,
    }
}

/// The `formatText(text, kind, width)` query (Cards F3+F4). The resolver is
/// stateless — it re-parses `text` from scratch and returns the same canonical
/// bytes the engine formatter produces for that parsed input at `width` — so it
/// routes through the corpus-free [`StatelessExec`] seam, not the corpus-loading
/// [`InProcessExec`].
const FORMAT_TEXT_QUERY: &str = concat!(
    "query FormatText($text: String!, $kind: FileKindGql!, $width: Int!) {\n",
    "  formatText(text: $text, kind: $kind, width: $width)\n",
    "}\n",
);

/// The async-graphql `FileKindGql` enum value (SCREAMING_SNAKE) the `formatText`
/// resolver expects, mapped from the parser's [`FileKind`] dispatch value.
fn file_kind_gql(kind: FileKind) -> &'static str {
    match kind {
        FileKind::Mspec => "MSPEC",
        FileKind::March => "MARCH",
        FileKind::MarchTypes => "MTYPES",
    }
}

/// Format `text` of the given [`FileKind`] at `width` through the GraphQL
/// `formatText` resolver, returning the canonical bytes (Cards F3+F4).
///
/// This replaces the carved-out direct engine-formatter call in
/// `run_lint_fmt_inner` and `run_lint_ci` Phase-1. The resolver mirrors the
/// CLI's own `AsciiBuffer::parse` -> `parse_str` -> format pipeline, so for any
/// `(text, kind, width)` triple the returned bytes are byte-identical to the
/// pre-routing direct call.
///
/// **Parse-error parity.** Both call sites already run the local
/// `AsciiBuffer::parse` + `parse_str` gate and `continue` on any error *before*
/// reaching this helper, so the text handed here is ASCII and parse-clean and
/// the resolver cannot fail on it. The `Err` arm is nonetheless reconstructed
/// defensively — mirroring `lint_check_via_graphql` — so that a resolver field
/// error (`formatText: parse error: …`, joined with `"; "`) surfaces on stderr
/// rather than silently dropping the file: the caller writes it under the file
/// name and escalates to exit-2 (R7 finding), matching the direct path's
/// per-file parse-error contract.
fn format_text_via_graphql(
    exec: &StatelessExec,
    text: &str,
    kind: FileKind,
    width: usize,
) -> std::result::Result<String, String> {
    let vars = serde_json::json!({
        "text": text,
        "kind": file_kind_gql(kind),
        "width": width as i64,
    });
    let data = exec(FORMAT_TEXT_QUERY, vars)?;
    data.get("formatText")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| "formatText: missing or non-string response".to_string())
}

/// The `formatSpecAst(spec)` query (Card F6). The resolver is stateless — it
/// deserializes the JSON-serialized `SpecFile` AST passed as `spec` and returns
/// the canonical bytes `mast_lang_format::format_spec` produces for it — so it
/// routes through the corpus-free [`StatelessExec`] seam. Unlike `formatText`,
/// the input is a serialized AST (no source text), which is exactly what the
/// CLI's `context import` draft path holds.
const FORMAT_SPEC_AST_QUERY: &str = concat!(
    "query FormatSpecAst($spec: String!) {\n",
    "  formatSpecAst(spec: $spec)\n",
    "}\n",
);

/// The `formatRuleAst(spec, ruleId)` query (Card F6). The resolver deserializes
/// the JSON-serialized one-rule `SpecFile` AST and returns the canonical single
/// `Rule R<ruleId>` text, byte-identical to `mast_lang_format::format_rule` for
/// the same AST. Stateless — routes through [`StatelessExec`].
const FORMAT_RULE_AST_QUERY: &str = concat!(
    "query FormatRuleAst($spec: String!, $ruleId: Int!) {\n",
    "  formatRuleAst(spec: $spec, ruleId: $ruleId)\n",
    "}\n",
);

/// Format a synthesized draft [`SpecFile`](mast_lang_ast::SpecFile) AST to
/// canonical `.mspec` text through the GraphQL `formatSpecAst` resolver,
/// returning the canonical bytes (Card F6).
///
/// The `SpecFile` has NO source text (it is a synthesized DRAFT AST — the
/// markdown-import draft the `context import` path renders), so the text-based
/// `formatText` resolver cannot serve it. This helper serializes the AST with
/// `serde_json::to_string` and routes it through the AST-formatting resolver, so
/// the returned bytes are byte-identical to the pre-routing direct
/// `mast_lang_format::format_spec(sf)` call.
pub(crate) fn format_spec_via_graphql(
    exec: &StatelessExec,
    sf: &mast_lang_ast::SpecFile,
) -> std::result::Result<String, String> {
    let spec_json = serde_json::to_string(sf)
        .map_err(|e| format!("formatSpecAst: serializing spec AST: {e}"))?;
    let vars = serde_json::json!({ "spec": spec_json });
    let data = exec(FORMAT_SPEC_AST_QUERY, vars)?;
    data.get("formatSpecAst")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| "formatSpecAst: missing or non-string response".to_string())
}

/// Format a single `Rule R<rule_id>` block of a [`SpecFile`](mast_lang_ast::SpecFile)
/// AST through the GraphQL `formatRuleAst` resolver, returning the canonical rule
/// text (Card F6).
///
/// The caller builds a one-rule `SpecFile` (`SpecFile { rules: vec![rule], .. }`)
/// that has NO source text, serializes it with `serde_json::to_string`, and
/// routes it through the AST-formatting resolver. The returned bytes are
/// byte-identical to the pre-routing direct
/// `mast_lang_format::format_rule(&Ast::Mspec(sf), rule_id)` call.
pub(crate) fn format_rule_via_graphql(
    exec: &StatelessExec,
    sf: &mast_lang_ast::SpecFile,
    rule_id: i64,
) -> std::result::Result<String, String> {
    let spec_json = serde_json::to_string(sf)
        .map_err(|e| format!("formatRuleAst: serializing spec AST: {e}"))?;
    let vars = serde_json::json!({ "spec": spec_json, "ruleId": rule_id });
    let data = exec(FORMAT_RULE_AST_QUERY, vars)?;
    data.get("formatRuleAst")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| "formatRuleAst: missing or non-string response".to_string())
}

/// Errors from [`discover_specs_in_project`].
///
/// Modeled as a sum of the two underlying error sources so the caller can
/// pattern-match if needed; both variants emit a useful `Display` for the
/// `writeln!(stderr, …)` paths in `run_lint_fmt` / `run_lint_ci`.
#[derive(Debug, thiserror::Error)]
pub(crate) enum LintDiscoverError {
    #[error(transparent)]
    Discover(#[from] mast_index::DiscoverError),
    /// `mast.toml` was located but rejected (malformed TOML, unknown keys,
    /// `specs_dir` escapes root, etc.). Distinct from `NoConfigFound`,
    /// which is the legitimate "no project here, fall back to literal
    /// walk" signal.
    #[error(transparent)]
    Config(#[from] mast_config::ConfigError),
}

/// Resolves a user-supplied directory path to the project's `specs_dir` via
/// ancestor-walk for `mast.toml`, then discovers `.mspec` files there.
///
/// When the user invokes `mast lint fmt --check .` or `mast lint ci .` from
/// the worktree root, the literal `.` argument is a "find the project from
/// here" hint — not a filesystem walk root. Walking `.` directly recurses
/// through `target/`, `.git/`, etc., paying tens of thousands of `lstat`
/// syscalls just to find 42 spec files in `specs/`. The corpus is anchored
/// on `specs_dir` (declared in `mast.toml`), so discovery should be too.
///
/// Falls back to walking `dir` directly **only** when `mast.toml` cannot be
/// located ([`mast_config::ConfigError::NoConfigFound`]). Real configuration
/// errors — malformed TOML, `specs_dir` escaping root, unknown keys — are
/// surfaced to the caller instead of silently re-enabling the expensive
/// full-tree walk.
fn discover_specs_in_project(dir: &str) -> Result<Vec<String>, LintDiscoverError> {
    match mast_config::load(dir) {
        Ok(cfg) => {
            let specs_dir = cfg.specs_dir.to_string_lossy().into_owned();
            Ok(discover(&specs_dir)?)
        }
        Err(mast_config::ConfigError::NoConfigFound { .. }) => Ok(discover(dir)?),
        Err(e) => Err(LintDiscoverError::Config(e)),
    }
}

/// Typed boundary between CLI argument parsing and the lint crate's
/// `Option<&[String]>` "all vs subset" knob.
///
/// Pre-fix (H3) the runner always passed `Some(paths)` to `mast_lint::check`,
/// which interprets `Some(&[])` as "lint nothing per-file" — silently
/// dropping every weasel-word, missing-field, etc. finding when the user
/// invoked `mast lint check` with no path args. Collapsing the boolean
/// "is this the empty case" into a closed sum at the type level eliminates
/// the `Some(&[])` ambiguity at the source: `Full` and `Subset(non-empty)`
/// are the only two legal states, and the conversion to `Option<&[String]>`
/// happens in exactly one place ([`Self::as_check_arg`]).
enum LintScope {
    /// Lint every discovered spec (CLI: no positional path arguments).
    Full,
    /// Lint only the listed paths (CLI: one or more positional path args).
    /// Invariant: the inner `Vec` is non-empty.
    Subset(Vec<String>),
}

impl LintScope {
    /// Construct from CLI args. Empty slice → `Full`; non-empty → `Subset`.
    fn from_args(paths: &[String]) -> Self {
        if paths.is_empty() {
            LintScope::Full
        } else {
            LintScope::Subset(paths.to_vec())
        }
    }

    /// Produce the `Option<&[String]>` shape `mast_lint::check` expects.
    /// `Full → None` (lint everything), `Subset(v) → Some(&v)`.
    fn as_check_arg(&self) -> Option<&[String]> {
        match self {
            LintScope::Full => None,
            LintScope::Subset(paths) => Some(paths),
        }
    }

    /// Pick the directory the project-root walk should start from.
    ///
    /// **M8:** when the user passes an explicit file/dir path, the start dir
    /// must derive from that path's location — *not* the runner's `root`
    /// argument (which is hard-wired to `"."` by the dispatch layer). Pre-fix,
    /// `mast lint check /tmp/foo/specs/a.mspec` would error with "no mast.toml
    /// found starting from <cwd>" because the runner never consulted the path
    /// arg when locating config.
    ///
    /// Returns an owned `String` (not `&str`) because in the `Subset` arm we
    /// need to canonicalize and possibly read the path's parent — neither
    /// borrows from `self`.
    fn start_dir(&self, fallback_root: &str) -> String {
        match self {
            LintScope::Full => fallback_root.to_string(),
            LintScope::Subset(paths) => {
                let first = PathBuf::from(&paths[0]);
                // Canonicalize; if that fails, fall back to the lexical form.
                // mast_config::load will canonicalize again (and surface its
                // own error if the path is bogus), so this is best-effort.
                let canonical = fs::canonicalize(&first).unwrap_or(first);
                // If the path points at a file, walk from its parent dir;
                // mast_config::discover walks upward looking for mast.toml,
                // so a file path technically works, but a directory is the
                // semantically honest start point.
                if canonical.is_file() {
                    canonical
                        .parent()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_else(|| canonical.to_string_lossy().into_owned())
                } else {
                    canonical.to_string_lossy().into_owned()
                }
            }
        }
    }
}

/// Mirrors Go's RunLintCheck: run per-file lint + linker on paths.
///
/// **H3 fix:** scope decision goes through [`LintScope`] so the
/// "empty paths means lint everything" semantic is encoded in the type rather
/// than buried in a `Some(&[])` boundary that `mast_lint::check` interprets
/// (correctly, but surprisingly) as "no per-file output."
///
/// **M8 fix:** when an explicit path is given, the project-root walk starts
/// from that path's dir — not the runner's hard-coded `"."` root.
///
/// **M8 (typed outcome):** the runner constructs a [`CliOutcome::Findings`]
/// from the results vector and returns its `exit_code()` — same wire shape
/// as Go's `cli.ExitCode` mapping, but with a typed boundary instead of a
/// free-form integer. Per §1.6 / §2 Move 5 the lint family stays in
/// `Findings(...)` even on missing-`mast.toml` (Go surfaces it as a
/// `Severity::Error` finding, exit 1, so byte-parity requires Rust to do the
/// same).
///
/// **R2 `no_silent_pass`:** directory-path arguments (`mast lint check .`,
/// `mast lint check specs/`) are expanded to their contained spec files
/// before the scope is built. Pre-fix, the dir path was passed verbatim to
/// `mast_lint::check`, which filters per-file results by exact path match —
/// no file's path equals `.`, so every error finding was silently dropped
/// and the process exited 0. This is the dir-form analogue of the
/// single-file bug PR #71 fixed; `diagnostic-surface` R2 `no_silent_pass`
/// requires the dir form to surface findings just like the no-args form.
///
/// Delegates to [`run_lint_check_fmt`] with [`crate::OutputFormat::Text`].
pub fn run_lint_check(
    root: &str,
    paths: &[String],
    strict: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
    in_process_exec: &InProcessExec,
) -> i32 {
    run_lint_check_fmt(
        root,
        paths,
        strict,
        &crate::OutputFormat::Text,
        out,
        err,
        in_process_exec,
    )
}

/// Like [`run_lint_check`] but with an explicit output format.
///
/// `--format text` (default) produces the same human-readable output as
/// `run_lint_check`. `--format json` emits a single-line JSON object:
///
/// ```json
/// {"findings":[{"code":"open-marker","severity":"warning","spec":"...","file":"...","line":5,"col":0,"message":"...","hint":null,"example":null}],"summary":{"error":0,"warning":1}}
/// ```
///
/// Exit codes are identical to text mode: 0 = clean / warning-only (unless
/// `--strict`), 2 = any Error finding or any finding with `--strict`, 3 = IO
/// failure.
pub fn run_lint_check_fmt(
    root: &str,
    paths: &[String],
    strict: bool,
    format: &crate::OutputFormat,
    out: &mut dyn Write,
    err: &mut dyn Write,
    in_process_exec: &InProcessExec,
) -> i32 {
    let expanded = match expand_dir_paths(paths, err) {
        Ok(v) => v,
        Err(code) => return code,
    };
    let scope = LintScope::from_args(&expanded);
    let start_dir = scope.start_dir(root);
    // Card 2.3 (narrow waist): route through the GraphQL `lintCheck` resolver
    // (lossless after Card 1.1b) instead of calling `mast_lint::check` directly.
    // The resolver re-runs the same unified check (per-file lint + linker) and
    // returns every finding; the projection back into `mast_lint::Result`
    // reconstructs the exact CLI rendering incl. hint/example.
    let results = lint_check_via_graphql(in_process_exec, &start_dir, scope.as_check_arg());
    match format {
        crate::OutputFormat::Json => emit_lint_check_json(&results, out, err, strict),
        crate::OutputFormat::Text => {
            let outcome = render_results_to_outcome(&results, out, err);
            outcome.exit_code_with_strict(strict)
        }
    }
}

/// Emit `mast lint check --format json` output: a single-line JSON object
/// containing the full findings list and a pre-counted summary.
///
/// JSON shape (stable contract):
/// ```json
/// {"findings":[{"code":"...","severity":"warning","spec":"...","file":"...","line":1,"col":0,"message":"...","hint":null,"example":null}],"summary":{"error":0,"warning":1}}
/// ```
///
/// Exit codes mirror text mode: 0 = clean or warning-only (unless `strict`),
/// 2 = any Error finding or any non-empty findings with `strict`, 3 = IO or
/// JSON serialization failure.
fn emit_lint_check_json(
    results: &[mast_lint::Result],
    out: &mut dyn Write,
    err: &mut dyn Write,
    strict: bool,
) -> i32 {
    let error_count = results
        .iter()
        .filter(|r| r.severity == Severity::Error)
        .count() as i64;
    let warning_count = results
        .iter()
        .filter(|r| r.severity == Severity::Warning)
        .count() as i64;
    let findings: Vec<serde_json::Value> = results
        .iter()
        .map(|r| {
            serde_json::json!({
                "code": r.code.to_string(),
                "severity": match r.severity {
                    Severity::Error => "error",
                    Severity::Warning => "warning",
                    Severity::Info => "info",
                },
                "spec": r.spec_id.as_str(),
                "file": r.file.as_str(),
                "line": r.pos.line,
                "col": r.pos.col,
                "message": r.message.as_str(),
                "hint": r.hint.as_deref(),
                "example": r.example.as_deref(),
            })
        })
        .collect();
    let json = serde_json::json!({
        "findings": findings,
        "summary": {
            "error": error_count,
            "warning": warning_count,
        }
    });
    match serde_json::to_string(&json) {
        Ok(s) => {
            if writeln!(out, "{}", s).is_err() {
                return 3;
            }
        }
        Err(e) => {
            writeln!(err, "lint check: json error: {}", e).ok();
            return 3;
        }
    }
    // Reuse the same exit-code semantics as text mode.
    let outcome = if results.is_empty() {
        CliOutcome::Success
    } else {
        CliOutcome::Findings(results.to_vec())
    };
    outcome.exit_code_with_strict(strict)
}

/// Expand any directory-path arguments to their contained spec files via
/// [`discover_specs_in_project`]. Files pass through unchanged. Missing
/// paths and configuration errors short-circuit with exit code 3 (R7
/// `exit_internal`), matching [`run_lint_fmt`]'s behavior on the same
/// classes of failure.
fn expand_dir_paths(paths: &[String], err: &mut dyn Write) -> Result<Vec<String>, i32> {
    let mut out = Vec::with_capacity(paths.len());
    for p in paths {
        match fs::metadata(p) {
            Err(e) => {
                writeln!(err, "{}: {}", p, e).ok();
                return Err(3);
            }
            Ok(meta) if meta.is_dir() => match discover_specs_in_project(p) {
                Ok(discovered) => out.extend(discovered),
                Err(e) => {
                    writeln!(err, "{}: {}", p, e).ok();
                    return Err(3);
                }
            },
            Ok(_) => out.push(p.clone()),
        }
    }
    Ok(out)
}

/// Mirrors Go's RunLintFmt: parse + format + write/check/diff/stdout each file.
///
/// Mode semantics (pairwise-exclusive via clap `conflicts_with_all`; R5):
/// - `write`: reformat files in place.
/// - `check_mode`: exit non-zero if any file would change; print filename.
/// - `diff_mode`: print a line-by-line diff for files that would change; exit non-zero.
/// - `stdout_mode` or neither: print formatted content to stdout, exit zero.
///
/// This wrapper takes no [`StatelessExec`] so its (test-only) call sites are
/// unchanged by Cards F3+F4. The format path still routes through `formatText`,
/// but the executor is supplied here: under `cfg(test)` it is the real
/// corpus-free executor (`mast_executor::run_in_process_stateless`, available
/// as a dev-dependency), so formatting works; in a non-test build it falls back
/// to a stub that errs (the binary uses `run_lint_fmt_with_root` with the
/// injected executor instead, so this stub is never hit in production).
pub fn run_lint_fmt(
    paths: &[String],
    write: bool,
    check_mode: bool,
    diff_mode: bool,
    stdout_mode: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    #[cfg(test)]
    let stateless: &StatelessExec = &mast_executor::run_in_process_stateless;
    #[cfg(not(test))]
    let stateless: &StatelessExec = &|_q, _v| {
        Err(
            "stateless GraphQL execution is unavailable (run_lint_fmt called without an injected executor)"
                .to_string(),
        )
    };
    run_lint_fmt_inner(
        paths,
        write,
        check_mode,
        diff_mode,
        stdout_mode,
        false,
        None,
        out,
        err,
        stateless,
    )
}

/// Resolve the prose line-width budget for a fmt/ci batch: load `mast.toml`
/// (from `root`, else the first path's directory) and read `line_width`.
///
/// Per cli-api-contract R24 `config_once` and `propagate_config_error`:
/// - Config is loaded exactly once per invocation here.
/// - `NoConfigFound` is the legitimate "no project here" signal; the caller
///   falls back to [`mast_config::DEFAULT_LINE_WIDTH`] in that case.
/// - All other `ConfigError` variants (malformed TOML, `InvalidLineWidth`,
///   unknown keys, etc.) propagate as `Err` so the caller exits with code 3
///   rather than silently defaulting to 180.
fn resolve_line_width(root: Option<&str>, paths: &[String]) -> Result<usize, LintDiscoverError> {
    let start = root
        .map(str::to_string)
        .or_else(|| paths.first().cloned())
        .unwrap_or_else(|| ".".to_string());
    // `mast_config::load` walks up from a directory; for a file path, hand it
    // the parent so the ancestor walk starts in the right place.
    let dir = match fs::metadata(&start) {
        Ok(m) if m.is_dir() => start.clone(),
        _ => std::path::Path::new(&start)
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| ".".to_string()),
    };
    match mast_config::load(&dir) {
        Ok(cfg) => Ok(cfg.line_width as usize),
        Err(mast_config::ConfigError::NoConfigFound { .. }) => {
            Ok(mast_config::DEFAULT_LINE_WIDTH as usize)
        }
        Err(e) => Err(LintDiscoverError::Config(e)),
    }
}

/// Full-featured entry point for `mast lint fmt` that accepts an optional
/// project root (used to resolve the prose line-width from `mast.toml` and to
/// discover spec files under `--root` when no positional path is given). The
/// public `run_lint_fmt` wrapper passes `None` for backward compatibility with
/// tests that don't need root-relative discovery.
#[allow(clippy::too_many_arguments)]
pub fn run_lint_fmt_with_root(
    paths: &[String],
    write: bool,
    check_mode: bool,
    diff_mode: bool,
    stdout_mode: bool,
    wrap: bool,
    root: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
    stateless_exec: &StatelessExec,
) -> i32 {
    run_lint_fmt_inner(
        paths,
        write,
        check_mode,
        diff_mode,
        stdout_mode,
        wrap,
        Some(root),
        out,
        err,
        stateless_exec,
    )
}

#[allow(clippy::too_many_arguments)]
fn run_lint_fmt_inner(
    paths: &[String],
    write: bool,
    check_mode: bool,
    diff_mode: bool,
    stdout_mode: bool,
    wrap: bool,
    root: Option<&str>,
    out: &mut dyn Write,
    err: &mut dyn Write,
    stateless_exec: &StatelessExec,
) -> i32 {
    // Resolve the prose line-width budget from mast.toml exactly once for
    // the whole batch (cli-api-contract R24 `config_once`). A ConfigError
    // (including InvalidLineWidth) propagates as exit code 3 rather than
    // silently falling back to 180 (R24 `propagate_config_error`).
    let width = match resolve_line_width(root, paths) {
        Ok(w) => w,
        Err(e) => {
            writeln!(err, "{e}").ok();
            return 3;
        }
    };
    let mut files: Vec<String> = Vec::new();
    if paths.is_empty() {
        // No positional path: discover spec files under `--root` (default `.`)
        // via the SAME project-aware discovery `mast lint ci` uses. Pre-fix,
        // an empty `paths` left the work list empty, so `--check` exited 0
        // (false "clean"), `--write` was a no-op, and `--stdout` printed
        // nothing — making `mast lint fmt --check --root .` a green-always CI
        // gate. `index::discover()` is the sole discovery path (AGENTS.md).
        let dir = root.unwrap_or(".");
        match discover_specs_in_project(dir) {
            Err(e) => {
                writeln!(err, "{}: {}", dir, e).ok();
                return 3;
            }
            Ok(discovered) => files.extend(discovered),
        }
    }
    for p in paths {
        match fs::metadata(p) {
            Err(e) => {
                writeln!(err, "{}: {}", p, e).ok();
                // R7: filesystem failure → exit_internal (3)
                return 3;
            }
            Ok(meta) if meta.is_dir() => match discover_specs_in_project(p) {
                Err(e) => {
                    writeln!(err, "{}: {}", p, e).ok();
                    return 3;
                }
                Ok(discovered) => files.extend(discovered),
            },
            Ok(_) => files.push(p.clone()),
        }
    }

    let _ = stdout_mode; // explicit --stdout is equivalent to the default (print to out)
                         // R7: track worst exit code across files.
                         // 0 = success, 2 = finding (parse error / format violation), 3 = IO failure.
    let mut code = 0i32;
    for file in &files {
        let raw = match fs::read_to_string(file) {
            Err(e) => {
                writeln!(err, "{}: {}", file, e).ok();
                code = code.max(3);
                continue;
            }
            Ok(s) => s,
        };
        // ASCII-only refinement (`lsp-adapter`): refuse any file whose
        // bytes lie outside the corpus convention before the lexer ever
        // sees them. Surfaces as exit code 2 (finding) attributed to the
        // named file.
        let buf = match AsciiBuffer::parse(raw) {
            Ok(b) => b,
            Err(e) => {
                writeln!(err, "{}: non-ascii-content: {}", file, e).ok();
                code = code.max(2);
                continue;
            }
        };
        let kind = file_kind_from_extension(file);
        // Local parse gate: emit per-file parse errors (one stderr line each)
        // and skip the file on any error, exactly as the direct path did. The
        // AST itself is no longer formatted here — the `formatText` resolver
        // re-parses `buf` — but the local parse stays so the per-file
        // parse-error stderr shape and exit-2 escalation are byte-identical.
        let (_ast, parse_errs) = parse_str(&buf, kind);
        if !parse_errs.is_empty() {
            for e in &parse_errs {
                writeln!(err, "{}: {}", file, e).ok();
            }
            // R7: parse errors are error-severity findings → exit_finding (2)
            code = code.max(2);
            continue;
        }
        // Canonical formatter: pipe-or-fail policy (mast/3), width-based
        // pipe-block reflow, and verbatim round-trip. The `--wrap` flag is
        // a no-op now that continuation lines are retired.
        //
        // Cards F3+F4: route the format through the stateless GraphQL
        // `formatText` resolver via the corpus-free [`StatelessExec`] seam. The
        // resolver re-parses `buf` and formats at `width`, byte-identical to the
        // retired direct call. Because the executor is corpus-free, this still
        // formats `mast lint fmt <file>` against a path with no resolvable
        // `mast.toml` cleanly (exit 0, default width per cli-api-contract R24).
        // The text is already ASCII (AsciiBuffer) and parse-clean (gate above),
        // so the resolver cannot error here; a defensive `Err` still surfaces as
        // a per-file finding (exit 2). The corpus-requiring `lint check` /
        // `lint ci` Phase-2 paths route through `lintCheck` (see `run_lint_check`).
        let _ = wrap;
        let canonical = match format_text_via_graphql(stateless_exec, buf.as_str(), kind, width) {
            Ok(c) => c,
            Err(msg) => {
                writeln!(err, "{}: {}", file, msg).ok();
                code = code.max(2);
                continue;
            }
        };
        if write {
            use crate::fs_write::{compare_and_maybe_write, Verdict, WriteMode};
            match compare_and_maybe_write(
                std::path::Path::new(file),
                canonical.as_bytes(),
                WriteMode::Write,
            ) {
                Ok(Verdict::Wrote) => {
                    writeln!(out, "reformatted: {}", file).ok();
                }
                Ok(_) => {}
                Err(e) => {
                    writeln!(err, "{}: {}", file, e).ok();
                    code = code.max(3);
                    continue;
                }
            }
        } else if check_mode {
            // The shared-helpers invariant in `fs_write` forbids inlined
            // read-then-compare-then-write loops against disk; that rule
            // does not apply here. `input` was already read once at the
            // top of this loop and `canonical` is computed from it in
            // memory, so this comparison is parse-output-against-source,
            // not a second disk read. Routing through
            // `compare_and_maybe_write(..., WriteMode::Check)` would
            // re-open the file purely to re-read the bytes we already
            // hold, which trades clarity for a redundant syscall.
            if canonical != buf.as_str() {
                writeln!(out, "{}", file).ok();
                // Detail on stderr so scripts consuming the stdout file list
                // are untouched (`diagnostic-surface` stream split).
                report_fmt_drift(file, buf.as_str(), &canonical, err);
                // R7: format violation is a finding → exit_finding (2)
                code = code.max(2);
            }
        } else if diff_mode {
            // Same in-memory rationale as check_mode above — diff_mode
            // operates on the already-read `input` against the formatter's
            // canonical output, not against disk state.
            if canonical != buf.as_str() {
                fmt_diff(file, buf.as_str(), &canonical, out);
                code = code.max(2);
            }
        } else {
            write!(out, "{}", canonical).ok();
        }
    }
    code
}

/// Report a format-drift finding for `file` to `err`: name the file, the
/// 1-based line number of the first divergence between the on-disk bytes
/// (`actual`) and the canonical formatter output (`expected`), the two
/// divergent lines, and the fix hint.
///
/// Shared by `lint fmt --check` and `lint ci` Phase 1 so an operator (or an
/// agent reading a CI log) can see *which* file drifted and *where* without
/// re-running `lint fmt --diff` — pre-fix, `lint ci` exited 2 on drift while
/// printing nothing at all about it. The `{file}:{line}: error[code]: message`
/// shape matches the `LintResultRow` text rendering; `fmt-drift` is a
/// CLI-surface code (the drift is computed here, not by a `lint/` validator,
/// so it has no `FindingCode` variant).
fn report_fmt_drift(file: &str, actual: &str, expected: &str, err: &mut dyn Write) {
    let actual_lines: Vec<&str> = actual.lines().collect();
    let expected_lines: Vec<&str> = expected.lines().collect();
    let len = actual_lines.len().max(expected_lines.len());
    for i in 0..len {
        let a = actual_lines.get(i).copied();
        let e = expected_lines.get(i).copied();
        if a == e {
            continue;
        }
        writeln!(
            err,
            "{}:{}: error[fmt-drift]: file is not canonically formatted",
            file,
            i + 1
        )
        .ok();
        writeln!(err, "  expected: {}", e.unwrap_or("<end of file>")).ok();
        writeln!(err, "  actual:   {}", a.unwrap_or("<end of file>")).ok();
        writeln!(err, "  hint: run `mast lint fmt --write {}`", file).ok();
        return;
    }
    // Byte-unequal but line-wise equal: the drift is invisible to a line
    // diff (trailing newline / trailing whitespace). Still name the file.
    writeln!(
        err,
        "{}:1: error[fmt-drift]: file is not canonically formatted (trailing whitespace or missing final newline)",
        file
    )
    .ok();
    writeln!(err, "  hint: run `mast lint fmt --write {}`", file).ok();
}

/// Emit a line-by-line diff of `old` vs `new` for `file` to `out`.
/// Lines that differ show the old line prefixed with `-` and the new with `+`.
/// Identical lines are omitted. Files with different lengths show the surplus
/// lines as pure additions or deletions.
fn fmt_diff(file: &str, old: &str, new: &str, out: &mut dyn Write) {
    writeln!(out, "--- {}", file).ok();
    writeln!(out, "+++ {} (canonical)", file).ok();
    let old_lines: Vec<&str> = old.lines().collect();
    let new_lines: Vec<&str> = new.lines().collect();
    let len = old_lines.len().max(new_lines.len());
    for i in 0..len {
        match (old_lines.get(i), new_lines.get(i)) {
            (Some(o), Some(n)) if o == n => {}
            (Some(o), Some(n)) => {
                writeln!(out, "-{}", o).ok();
                writeln!(out, "+{}", n).ok();
            }
            (Some(o), None) => {
                writeln!(out, "-{}", o).ok();
            }
            (None, Some(n)) => {
                writeln!(out, "+{}", n).ok();
            }
            (None, None) => unreachable!(),
        }
    }
}

/// Mirrors Go's RunLintCI: format-check + link-check in one walk.
///
/// **M8:** the format-check half short-circuits to `1` on parse / read
/// failures (same as Go); the link-check half builds a [`CliOutcome::Findings`]
/// and returns its `exit_code()`. The format-check + link-check halves are
/// joined by `max` semantics — if either set finds something, the higher
/// exit code wins.
/// `mast lint ci` entry point. Defaults to the fail-closed empty-discovery
/// guard (no `--allow-empty`); the in-process `mast ci specs` gate and the
/// historical 3-arg call sites route through here.
pub fn run_lint_ci(
    root: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
    in_process_exec: &InProcessExec,
    stateless_exec: &StatelessExec,
) -> i32 {
    run_lint_ci_with_opts(root, false, out, err, in_process_exec, stateless_exec)
}

/// `mast lint ci` with the `--allow-empty` opt-out (cli-ci R8 `no-vacuous-pass`).
/// When `allow_empty` is false (the default), a discovery of zero spec files
/// escalates the exit code to 2 (cli-api-contract R7 finding) instead of
/// passing the gate vacuously — the guard that makes a mangled path or an
/// emptied specs_dir fail loudly rather than report a silent green. The guard
/// folds into the phase maximum, so a real phase failure (e.g. a bare repo's
/// exit-3 context-phase error) still dominates and keeps its message.
#[allow(clippy::too_many_arguments)]
pub fn run_lint_ci_with_opts(
    root: &str,
    allow_empty: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
    in_process_exec: &InProcessExec,
    stateless_exec: &StatelessExec,
) -> i32 {
    let meta = match fs::metadata(root) {
        Err(e) => {
            writeln!(err, "{}: {}", root, e).ok();
            // R7: filesystem failure → exit_internal (3)
            return 3;
        }
        Ok(m) => m,
    };
    let files = if meta.is_dir() {
        match discover_specs_in_project(root) {
            Err(e) => {
                writeln!(err, "{}: {}", root, e).ok();
                return 3;
            }
            Ok(f) => f,
        }
    } else {
        vec![root.to_string()]
    };

    // Prose line-width budget from mast.toml — loaded exactly once per
    // invocation (cli-api-contract R24 `config_once`). ConfigError propagates
    // as exit code 3 (R24 `propagate_config_error`). NoConfigFound falls back
    // to DEFAULT_LINE_WIDTH (the "no project here" legitimate signal).
    let width = match resolve_line_width(Some(root), &[]) {
        Ok(w) => w,
        Err(e) => {
            writeln!(err, "{e}").ok();
            return 3;
        }
    };

    // cli-ci R4 combined: surfaced exit equals the maximum of the three phase
    // return codes. cli-ci R3 always_run + cli-ci R6 always_run: every phase
    // runs regardless of prior-phase failure so an operator sees every class
    // of failure in one CI invocation.
    let mut code = 0i32;

    // ── Phase 1: fmt-check (cli-ci R2) ──────────────────────────────────────
    for file in &files {
        let raw = match fs::read_to_string(file) {
            Err(e) => {
                writeln!(err, "{}: {}", file, e).ok();
                code = code.max(3);
                continue;
            }
            Ok(s) => s,
        };
        // ASCII-only refinement (`lsp-adapter`): reject non-ASCII content
        // before the lexer sees it. Surfaces as exit code 2 attributed to
        // the named file; sibling phases continue per cli-ci R3 / R6
        // `always_run`.
        let buf = match AsciiBuffer::parse(raw) {
            Ok(b) => b,
            Err(e) => {
                writeln!(err, "{}: non-ascii-content: {}", file, e).ok();
                code = code.max(2);
                continue;
            }
        };
        let kind = file_kind_from_extension(file);
        // Local parse gate (per-file stderr + exit-2), as the direct path did.
        // The AST is no longer formatted here — `formatText` re-parses `buf` —
        // but the gate stays so per-file parse-error reporting is byte-identical.
        let (_ast, parse_errs) = parse_str(&buf, kind);
        if !parse_errs.is_empty() {
            for e in &parse_errs {
                writeln!(err, "{}: {}", file, e).ok();
            }
            // R7: parse errors = error-severity findings → exit_finding (2)
            code = code.max(2);
            continue;
        }
        // Cards F3+F4 (see `run_lint_fmt_inner`): fmt-check routes through the
        // stateless GraphQL `formatText` resolver via the corpus-free
        // [`StatelessExec`] seam, so it formats cleanly even when the corpus
        // cannot load. Phase 2 (cross-spec lint) below routes through
        // `lintCheck`, which legitimately needs the corpus.
        let canonical = match format_text_via_graphql(stateless_exec, buf.as_str(), kind, width) {
            Ok(c) => c,
            Err(msg) => {
                writeln!(err, "{}: {}", file, msg).ok();
                code = code.max(2);
                continue;
            }
        };
        // Pre-fix this mirrored Go, where format mismatches were silent in CI
        // (exit code only) — which meant a `lint ci` exit 2 with no visible
        // cause when the only failure was fmt drift. Name the file and the
        // first divergent line on stderr so the operator can act on it.
        if canonical != buf.as_str() {
            report_fmt_drift(file, buf.as_str(), &canonical, err);
            code = code.max(2);
        }
    }

    // ── Phase 2: cross-spec lint (cli-ci R3) ────────────────────────────────
    // Mirror Go's RunLintCI → lint.Check(root, nil): lint all discovered specs.
    // Card 2.3 (narrow waist): route through the GraphQL `lintCheck` resolver
    // (scope = None → lint everything) instead of calling `mast_lint::check`
    // directly. The linker always runs on the full root regardless of scope.
    let results = lint_check_via_graphql(in_process_exec, root, None);
    let outcome = render_results_to_outcome(&results, out, err);
    code = code.max(outcome.exit_code());

    // ── Phase 3: AGENTS.md context drift (cli-ci R6) ────────────────────────
    // Onboard-check first per R6 onboard_first so malformed sentinels are
    // reported before render's stale-zone classifier sees them. Both run
    // with --check so no AGENTS.md is mutated. Diagnostics for both go to
    // stderr per R5 stream_split. Single-source-of-truth gate -- the
    // redundant standalone workflow / lefthook steps are removed in the
    // same change that lands this phase (R6 unified_gate).
    //
    // Both functions take a positional argument that defaults to "." (cwd)
    // when None; we pass Some(root) explicitly so the context walk anchors
    // on the same path lint ci already resolved -- otherwise running ci
    // against a non-cwd root (e.g. in tests under a TempProject) trips
    // ensure_within_root with "path outside root: .".
    let onboard_code = crate::context::run_context_onboard(root, Some(root), true, out, err);
    let render_code = crate::context::run_context_render(root, Some(root), true, out, err);
    let context_code = onboard_code.max(render_code);
    code = code.max(context_code);

    // ── Phase 4: plugin / binary version coupling (claude-plugin R4) ────────
    // {ci_version_gate}: the `version` field in plugins/mast/.claude-plugin/
    // plugin.json must equal the workspace.package.version key in Cargo.toml.
    // This runs as a sub-check inside the `mast` gate (cli-api-contract R22)
    // rather than as a new top-level gate so the byte-pinned six-entry
    // gate set in `run_ci` is left intact.
    code = code.max(run_plugin_version_gate(root, err));

    // ── cli-ci R8 `no-vacuous-pass` ─────────────────────────────────────────
    // A gate that verified nothing must not report success. If discovery
    // found zero spec files, fail closed (exit 2) unless the operator opted
    // in with --allow-empty. Folded into the max so a real phase failure
    // (e.g. a bare repo's exit-3 context-phase error) still dominates and
    // keeps its own message (R8 `defer_to_real_failure`).
    if files.is_empty() {
        if allow_empty {
            writeln!(
                err,
                "mast lint ci: 0 spec files discovered under {root} (--allow-empty); passing"
            )
            .ok();
        } else if code == 0 {
            writeln!(
                err,
                "mast lint ci: discovered 0 spec files under {root}; refusing to pass \
                 vacuously — pass --allow-empty if this repo intentionally has no specs"
            )
            .ok();
            code = 2;
        }
    }

    code
}

/// claude-plugin R4 `ci_version_check`: compare the `version` field in
/// `plugins/mast/.claude-plugin/plugin.json` against the
/// `[workspace.package].version` value in `Cargo.toml`. Returns exit
/// code 2 (R7 exit_finding) on drift or missing/malformed inputs, 0
/// when the two values agree.
///
/// Diagnostics go to `err` to match the rest of `run_lint_ci`'s
/// stream-split convention. Output is intentionally terse: a single
/// `plugin-version-mismatch: <cargo> vs <plugin>` line on drift, or
/// a single `plugin-version-check: <reason>` line when an input is
/// unreadable. The check is implemented as a free function rather
/// than a `LinkVerifier` because it is a CLI-level cross-artifact
/// check (binary <-> plugin manifest) and does not belong in the
/// per-spec linker registry.
fn run_plugin_version_gate(root: &str, err: &mut dyn Write) -> i32 {
    let root_path = PathBuf::from(root);
    let cargo_toml_path = root_path.join("Cargo.toml");
    let plugin_manifest_path = root_path
        .join("plugins")
        .join("mast")
        .join(".claude-plugin")
        .join("plugin.json");

    // Applicability gate: this sub-check only fires when the surrounding
    // project actually ships a `mast` plugin (i.e., both Cargo.toml and the
    // plugin manifest exist). A generic `.mspec` corpus that has nothing
    // to do with the mast-spec repository must not be punished for the
    // mast plugin's existence -- it has no `version` to compare. Skip
    // silently in that case so `mast lint ci` against an unrelated repo
    // still exits 0.
    if !cargo_toml_path.exists() || !plugin_manifest_path.exists() {
        return 0;
    }

    let cargo_version = match read_workspace_package_version(&cargo_toml_path) {
        Ok(v) => v,
        Err(e) => {
            writeln!(
                err,
                "plugin-version-check: {}: {}",
                cargo_toml_path.display(),
                e
            )
            .ok();
            return 2;
        }
    };

    let plugin_version = match read_plugin_manifest_version(&plugin_manifest_path) {
        Ok(v) => v,
        Err(e) => {
            writeln!(
                err,
                "plugin-version-check: {}: {}",
                plugin_manifest_path.display(),
                e
            )
            .ok();
            return 2;
        }
    };

    if cargo_version != plugin_version {
        writeln!(
            err,
            "plugin-version-mismatch: Cargo.toml workspace.package.version = {} but {} version = {}",
            cargo_version,
            plugin_manifest_path.display(),
            plugin_version,
        )
        .ok();
        return 2;
    }
    0
}

/// Parse `Cargo.toml` and return the `[workspace.package].version` string.
/// Surfaces a terse error string suitable for direct emission to stderr
/// rather than a structured error type because the only caller routes
/// it straight into `plugin-version-check: <path>: <reason>`.
fn read_workspace_package_version(path: &std::path::Path) -> std::result::Result<String, String> {
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let doc: toml::Value = toml::from_str(&raw).map_err(|e| e.to_string())?;
    doc.get("workspace")
        .and_then(|w| w.get("package"))
        .and_then(|p| p.get("version"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| "missing [workspace.package].version".to_string())
}

/// Parse the plugin manifest JSON and return the top-level `version` string.
fn read_plugin_manifest_version(path: &std::path::Path) -> std::result::Result<String, String> {
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let doc: serde_json::Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    doc.get("version")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| "missing top-level `version` field".to_string())
}

/// Mirrors Go's RunLintDebug: parse a file and dump its AST as S-expressions.
pub fn run_lint_debug(path: &str, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let raw = match fs::read_to_string(path) {
        Err(e) => {
            writeln!(err, "{}: {}", path, e).ok();
            // R7: filesystem failure → exit_internal (3)
            return 3;
        }
        Ok(s) => s,
    };
    // ASCII-only refinement (`lsp-adapter`): the debug-dump pipeline reads
    // the same file types as the formatter and lint paths, so the input
    // refinement applies here too.
    let buf = match AsciiBuffer::parse(raw) {
        Ok(b) => b,
        Err(e) => {
            writeln!(err, "{}: non-ascii-content: {}", path, e).ok();
            return 2;
        }
    };
    let (sf, parse_errs) = parse(&buf);
    if !parse_errs.is_empty() {
        for e in &parse_errs {
            writeln!(err, "{}: {}", path, e).ok();
        }
        // R7: parse errors = error-severity findings → exit_finding (2)
        return 2;
    }
    write!(out, "{}", dump(&sf)).ok();
    0
}

/// CLI-private wire-shape adapter for `mast_lint::Result`. Implements
/// `TextRow` so the unified `render(&items, out, err)` helper dispatches text
/// rendering (three-shape per-result format) through one call site.
struct LintResultRow<'a> {
    severity: &'static str,
    /// Stable machine-readable finding code (kebab-case, e.g. `weasel-word`).
    /// Rendered as `error[<code>]:` so text output carries the same stable
    /// identifier `mast doctor --format json` exposes in `findings[].code`.
    /// Empty (never rendered) for findings with no typed code, e.g. the
    /// missing-`mast.toml` hard-fail.
    code: &'a str,
    message: &'a str,
    line: usize,
    spec: Option<&'a str>,
    file: &'a str,
    hint: Option<&'a str>,
    example: Option<&'a str>,
}

impl<'a> LintResultRow<'a> {
    fn from_result(r: &'a mast_lint::Result) -> Self {
        LintResultRow {
            severity: if r.severity == Severity::Error {
                "error"
            } else {
                "warning"
            },
            code: r.code.as_str(),
            message: &r.message,
            line: r.pos.line,
            spec: if r.spec_id.is_empty() {
                None
            } else {
                Some(r.spec_id.as_str())
            },
            file: r.file.as_str(),
            hint: r.hint.as_deref(),
            example: r.example.as_deref(),
        }
    }

    /// `error[weasel-word]` / `warning[target-conflict]` — or the bare
    /// severity when the finding carries no typed code.
    fn severity_with_code(&self) -> String {
        if self.code.is_empty() {
            self.severity.to_string()
        } else {
            format!("{}[{}]", self.severity, self.code)
        }
    }
}

impl TextRow for LintResultRow<'_> {
    fn render_row(&self, w: &mut dyn Write) -> io::Result<()> {
        let sev = self.severity_with_code();
        match self.spec {
            Some(spec) => writeln!(w, "link: spec {}: {}: {}", spec, sev, self.message)?,
            None if !self.file.is_empty() => {
                writeln!(w, "{}:{}: {}: {}", self.file, self.line, sev, self.message)?
            }
            None => writeln!(w, "{}: {}", sev, self.message)?,
        }
        if let Some(hint) = self.hint {
            writeln!(w, "  hint: {}", hint)?;
        }
        if let Some(example) = self.example {
            for line in example.lines() {
                writeln!(w, "  example: {}", line)?;
            }
        }
        Ok(())
    }
}

/// Renders findings to `out`/`err` and returns the typed outcome the runner
/// will collapse to an exit code.
fn render_results_to_outcome(
    results: &[mast_lint::Result],
    out: &mut dyn Write,
    err: &mut dyn io::Write,
) -> CliOutcome {
    let wire: Vec<LintResultRow> = results.iter().map(LintResultRow::from_result).collect();
    let rc = render(&wire, out, err);
    if rc != 0 {
        return CliOutcome::ResolveError(io::Error::other("text rendering error"));
    }
    if results.is_empty() {
        CliOutcome::Success
    } else {
        CliOutcome::Findings(results.to_vec())
    }
}

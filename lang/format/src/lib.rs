#![forbid(unsafe_code)]
use mast_lang_ast::{
    is_core_header_key, Ast, BlockKind, BoundaryEntry, CiteTarget, ComplianceAttr, ComplianceBlock,
    Component, ComponentTypeDecl, Constraint, DebtStatus, DefineEntry, Dependency, EdgeDecl,
    EdgeProof, EdgeTypeDecl, ExportEntry, HeaderField, Invariant, Lifecycle, MarchFile, MspecCert,
    MtypesFile, RefEntry, Rule, RuleBinding, RuleId, SpecFile, TierEntry, TiersBlock,
    UsesStatement, FORMAT_ORDER,
};

const CONT_INDENT_BLOCK: &str = "    ";
const CONT_INDENT_CONSTRAINT: &str = "      ";

/// Width sentinel meaning "no reflow" — the bare [`format`] / [`format_spec`]
/// entry points do not reflow; they preserve existing line breaks. Reflow only
/// happens when a real width is provided via [`format_with_width`].
const NO_WIDTH: usize = 0;

thread_local! {
    /// Active line-width budget for the current format pass. `NO_WIDTH` means
    /// verbatim (no reflow). Set via [`with_width`]; never mutated directly.
    static ACTIVE_WIDTH: std::cell::Cell<usize> =
        const { std::cell::Cell::new(NO_WIDTH) };
}

fn active_width() -> usize {
    ACTIVE_WIDTH.with(std::cell::Cell::get)
}

fn with_width<R>(width: usize, f: impl FnOnce() -> R) -> R {
    ACTIVE_WIDTH.with(|w| {
        let prev = w.replace(width);
        let out = f();
        w.set(prev);
        out
    })
}

/// Reflow a pipe-block value to fit within `width`.
///
/// Line breaks the author (or a previous format pass) placed are preserved:
/// each `\n`-separated body line is kept **verbatim** when its emitted form
/// (`indent + "| " + content`) already fits within `width`. Only an
/// over-budget line is rewritten — its words are greedily packed onto as few
/// lines as fit the budget. A word that alone exceeds the budget is emitted
/// on its own line (no infinite loop, always terminates).
///
/// This split-only policy is what makes the width-aware entry points
/// ([`format_with_width`] / [`format_spec_with_width`]) agree byte-for-byte
/// with the bare verbatim entry points ([`format`] / [`format_spec`]) on any
/// input whose pipe lines all fit the budget. The `mast spec write` pipeline
/// formats through the bare entry while `mast lint fmt` / `mast lint ci`
/// format-check through the width-aware entry; with a joining reflow the two
/// produced *different* canonical forms for short-line pipe blocks, so a file
/// written through `spec write` failed `lint fmt --check` forever. Under the
/// split-only policy both paths converge on one canonical form.
fn reflow_pipe_block(value: &str, indent: &str, width: usize) -> Vec<String> {
    let prefix_len = indent.len() + 2; // "| " = 2 chars
    let avail = width.saturating_sub(prefix_len);
    let mut lines: Vec<String> = Vec::new();
    for line in value.split('\n') {
        if line.len() <= avail {
            // Within budget: preserve the authored line verbatim, byte-for-
            // byte identical to what the no-width path emits.
            lines.push(line.to_string());
            continue;
        }
        // Over budget: greedily pack this line's words to the budget. Words
        // never migrate across authored line breaks.
        let mut current = String::new();
        for word in line.split_whitespace() {
            if current.is_empty() {
                current.push_str(word);
            } else if current.len() + 1 + word.len() <= avail {
                current.push(' ');
                current.push_str(word);
            } else {
                lines.push(std::mem::take(&mut current));
                current.push_str(word);
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }
    lines
}

/// Corpus-wide canonical formatter entry per `lang-format` R1 `entry_point` /
/// `ast_dispatch`. Accepts a root `Ast` value and dispatches on its variant to
/// the per-kind body helpers (`format_mspec` / `format_march` / `format_mtypes`).
///
/// The output is idempotent across every `FileKind` per `lang-format` R10
/// `corpus_wide_proptest`: `format(parse(format(parse(x)))) == format(parse(x))`
/// holds for `.mspec`, `.march`, and `.mtypes` alike. The exhaustive match
/// here is the static gate — adding a new `FileKind` is a compile error until
/// a new arm + per-kind helper is wired.
pub fn format(ast: &Ast) -> String {
    match ast {
        Ast::Mspec(sf) => format_mspec(sf),
        Ast::March(mf) => format_march(mf),
        Ast::MarchTypes(mf) => format_mtypes(mf),
    }
}

/// Backward-compat wrapper for the L7-only entry point. Existing callers that
/// hold a `&SpecFile` (CLI lint/fmt surface, store consumers, the per-file
/// proptests, etc.) call this without churn. Produces byte-identical output
/// to the pre-Wave-B4 `format(&SpecFile)` per `lang-format` R1 `entry_point`.
pub fn format_spec(sf: &SpecFile) -> String {
    format_mspec(sf)
}

/// Format a single rule from an `.mspec` AST by its numeric rule ID.
///
/// Finds the [`Rule`] with `rule_id == id.get()` in the `Ast::Mspec` variant,
/// formats it via the same [`fmt_rule`] helper used by [`format`], and returns
/// the canonical text (without the leading blank line that separates rules in a
/// full spec). Returns `None` when:
///
/// - `ast` is not `Ast::Mspec` (`.march` / `.mtypes` have no rules), or
/// - no rule with the given ID exists in the spec.
///
/// The returned string is the exact bytes a consumer would see when slicing the
/// output of [`format`] to the relevant `Rule R<n>` block, making it a
/// semantics-preserving drop-in for the old line-scanning `extract_rule_text`
/// helper in `mast-cli`.
pub fn format_rule(ast: &Ast, id: mast_lang_ast::RuleId) -> Option<String> {
    let sf = match ast {
        Ast::Mspec(sf) => sf,
        _ => return None,
    };
    let rule = sf.rules.iter().find(|r| r.rule_id == id)?;
    let mut b = String::new();
    fmt_rule(&mut b, rule);
    // fmt_rule always leads with "\n\nRule R<n>…"; strip the two leading newlines
    // so the returned text starts with "Rule R<n>" (matching the old
    // extract_rule_text convention that returns just the block, no blank prefix).
    let trimmed = b.trim_start_matches('\n');
    Some(trimmed.to_string())
}

/// Like [`format`] but reflows over-budget pipe-block prose lines to fit
/// within `width` columns. Lines that already fit are preserved verbatim
/// (byte-identical to the bare [`format`] output); an over-budget line has
/// its words greedily packed so each `indent + "| " + content` line is
/// ≤ `width`. Idempotent: a second pass at the same width is a no-op. See
/// [`reflow_pipe_block`] for why the reflow is split-only.
pub fn format_with_width(ast: &Ast, width: usize) -> String {
    with_width(width, || format(ast))
}

/// Like [`format_spec`] but reflows over-budget pipe-block prose lines to
/// `width` columns (split-only; within-budget lines are preserved verbatim).
pub fn format_spec_with_width(sf: &SpecFile, width: usize) -> String {
    with_width(width, || format_spec(sf))
}

// ── Per-kind body emit ─────────────────────────────────────────────────────

/// Emit the canonical text for an `.mspec` (L7) AST. Shared preamble blocks
/// (References, Targets, Depends on, Exports, Define, Boundary, Invariants)
/// are rendered by `fmt_preamble` so every file kind agrees on the surface;
/// the body is the L7-specific `Rule` slice.
fn format_mspec(sf: &SpecFile) -> String {
    let mut b = String::new();
    fmt_header_fields(&mut b, mspec_header_fields(sf));
    fmt_uses(&mut b, &sf.uses);
    fmt_preamble(
        &mut b,
        &sf.references,
        &sf.targets,
        &sf.deps,
        &sf.exports,
        &sf.defines,
        &sf.boundary,
        sf.tiers.as_ref(),
    );
    // mast/3 PR6: `Compliance <C>` blocks are emitted after the preamble,
    // before the rules section.
    fmt_compliance(&mut b, &sf.compliance);
    // mast/3 rules-section `Invariant I<n>[.name]` entries are emitted before
    // the `Rule R<n>` blocks, matching the canonical worked example in
    // docs/MAST_V3_SPEC.md (invariants first, then rules).
    for inv in &sf.invariant_entries {
        fmt_invariant_decl(&mut b, inv);
    }
    for rule in &sf.rules {
        fmt_rule(&mut b, rule);
    }
    if !b.ends_with('\n') {
        b.push('\n');
    }
    b
}

/// Emit the canonical text for an L6 `.march` AST per `lang-format` R13
/// `march_body_order` / `edges_block_emission`. Shared preamble first, then
/// `component` declarations in document order, then the optional `Edges`
/// block.
fn format_march(mf: &MarchFile) -> String {
    let mut b = String::new();
    fmt_header_fields(&mut b, march_or_mtypes_header_fields(&mf.header_fields));
    fmt_uses(&mut b, &mf.uses);
    fmt_preamble(
        &mut b,
        &mf.references,
        &mf.targets,
        &mf.deps,
        &mf.exports,
        &mf.defines,
        &mf.boundary,
        None,
    );
    // mast/3: `.march` `Compliance <C>` blocks (the `MarchEnforcement` variant)
    // are emitted after the shared preamble, before the L6 body — mirroring the
    // `.mspec` placement in `format_mspec`.
    fmt_compliance(&mut b, &mf.compliance);
    fmt_march_body(&mut b, &mf.components, &mf.edges);
    if !b.ends_with('\n') {
        b.push('\n');
    }
    b
}

/// Emit the canonical text for an L5 `.mtypes` AST per `lang-format` R13
/// `mtypes_body_order`. Shared preamble first, then the optional `EdgeTypes`
/// block. The `default-edge-type:` field is emitted via the standard
/// header-field machinery in the shared preamble — not in this body helper
/// per R13 `mtypes_body_order`.
fn format_mtypes(mf: &MtypesFile) -> String {
    let mut b = String::new();
    fmt_header_fields(&mut b, march_or_mtypes_header_fields(&mf.header_fields));
    fmt_uses(&mut b, &mf.uses);
    fmt_preamble(
        &mut b,
        &mf.references,
        &mf.targets,
        &mf.deps,
        &mf.exports,
        &mf.defines,
        &mf.boundary,
        None,
    );
    fmt_mtypes_body(&mut b, &mf.edge_types, &mf.component_types);
    if !b.ends_with('\n') {
        b.push('\n');
    }
    b
}

/// Converts rule segments to a canonical string preserving gaps between
/// segments. Mirrors Go's `format.RenderSegments`.
///
/// Single-sourced from `lang-ast` (the leaf crate) and re-exported here so
/// `Constraint::value_text`, the formatter, and the GraphQL projection
/// share one byte-identical renderer rather than two copies kept in sync
/// by comment.
pub use mast_lang_ast::render_segments;

// ── Uses statements (lang-march R24) ──────────────────────────────────────

/// Emit `uses { kind:name, ... } from <spec-id>` statements. Canonical
/// placement is between the header and the first preamble block; one
/// statement per line, entries comma-separated with a single space, no
/// trailing comma. A single blank line separates the `uses` group from the
/// header; consecutive statements within the group are not blank-separated.
/// Empty `uses` slice emits nothing.
fn fmt_uses(b: &mut String, uses: &[UsesStatement]) {
    for (i, u) in uses.iter().enumerate() {
        // Blank line before the first statement (separating the group from the
        // header); a single newline keeps the rest one-per-line, no gap.
        b.push_str(if i == 0 { "\n\nuses {" } else { "\nuses {" });
        for (i, e) in u.entries.iter().enumerate() {
            if i == 0 {
                b.push(' ');
            } else {
                b.push_str(", ");
            }
            b.push_str(e.kind.as_str());
            b.push(':');
            b.push_str(&e.name);
        }
        if !u.entries.is_empty() {
            b.push(' ');
        }
        b.push_str("} from ");
        b.push_str(&u.from);
    }
}

// ── Compliance blocks (mast/3 PR6) ─────────────────────────────────────────

/// Emit `Compliance <constitution>` blocks. One block per element, separated
/// from the preamble and each other by a blank line. Canonical attribute order
/// is `enforces`, `certified`, `pending`, `waive`. Empty slice emits nothing.
fn fmt_compliance(b: &mut String, blocks: &[ComplianceBlock]) {
    for block in blocks {
        b.push_str("\n\nCompliance ");
        b.push_str(&block.constitution);
        match &block.attr {
            ComplianceAttr::MspecCertification(cert) => match cert {
                MspecCert::All => {
                    b.push_str("\n  certified: yes");
                }
                MspecCert::PerRule {
                    certified,
                    pending,
                    waived,
                } => {
                    if !certified.is_empty() {
                        b.push_str("\n  certified: ");
                        b.push_str(&fmt_rule_ids(certified));
                    }
                    fmt_pending_waive(b, pending, waived);
                }
            },
            ComplianceAttr::MarchEnforcement {
                tier,
                certified,
                pending,
                waived,
            } => {
                b.push_str("\n  enforces: ");
                b.push_str(tier);
                if !certified.is_empty() {
                    b.push_str("\n  certified: ");
                    b.push_str(&fmt_rule_ids(certified));
                }
                fmt_pending_waive(b, pending, waived);
            }
        }
    }
}

/// Emit the optional `pending:` line and one `waive:` line per waived rule.
/// Shared by both the `.mspec` per-rule and `.march` enforcement arms so the
/// canonical attribute order (`pending`, then `waive`) is identical.
fn fmt_pending_waive(b: &mut String, pending: &[RuleId], waived: &[(RuleId, String)]) {
    if !pending.is_empty() {
        b.push_str("\n  pending: ");
        b.push_str(&fmt_rule_ids(pending));
    }
    for (rid, justification) in waived {
        b.push_str("\n  waive: R");
        b.push_str(&rid.to_string());
        b.push_str(" \"");
        b.push_str(justification);
        b.push('"');
    }
}

/// Render a rule-id slice as a comma-separated `R<n>` list.
fn fmt_rule_ids(rules: &[RuleId]) -> String {
    rules
        .iter()
        .map(|r| format!("R{}", r))
        .collect::<Vec<_>>()
        .join(", ")
}

// ── Shared preamble emit (R1 ast_dispatch) ─────────────────────────────────

/// Emit the shared preamble blocks (References, Targets, Depends on,
/// Exports, Define, Boundary, Invariants) in `FORMAT_ORDER`.
///
/// Each block is omitted when its entry slice is empty per
/// `empty_block_omission` (and `empty_block_omission_l6_l5` for Edges/
/// EdgeTypes).
#[allow(clippy::too_many_arguments)]
fn fmt_preamble(
    b: &mut String,
    references: &[RefEntry],
    targets: &[RefEntry],
    deps: &[Dependency],
    exports: &[ExportEntry],
    defines: &[DefineEntry],
    boundary: &[BoundaryEntry],
    tiers: Option<&TiersBlock>,
) {
    for kind in FORMAT_ORDER {
        match kind {
            BlockKind::References => {
                if !references.is_empty() {
                    b.push_str("\n\n");
                    b.push_str(BlockKind::References.keyword());
                    for e in references {
                        fmt_ref_entry(b, e);
                    }
                }
            }
            BlockKind::Targets => {
                if !targets.is_empty() {
                    b.push_str("\n\n");
                    b.push_str(BlockKind::Targets.keyword());
                    for e in targets {
                        fmt_ref_entry(b, e);
                    }
                }
            }
            BlockKind::Depends => {
                if !deps.is_empty() {
                    // "Depends on" — two-word header; do not collapse to keyword().
                    b.push_str("\n\nDepends on");
                    for d in deps {
                        b.push('\n');
                        b.push_str("  ");
                        b.push_str(d.spec_id.as_str());
                        b.push_str(" >= ");
                        b.push_str(&d.min_version.to_string());
                    }
                }
            }
            BlockKind::Exports => {
                if !exports.is_empty() {
                    b.push_str("\n\n");
                    b.push_str(BlockKind::Exports.keyword());
                    for e in exports {
                        fmt_export_entry(b, e);
                    }
                }
            }
            BlockKind::Defines => {
                if !defines.is_empty() {
                    b.push_str("\n\n");
                    b.push_str(BlockKind::Defines.keyword());
                    for e in defines {
                        fmt_define_entry(b, e);
                    }
                }
            }
            BlockKind::Boundary => {
                if !boundary.is_empty() {
                    b.push_str("\n\n");
                    b.push_str(BlockKind::Boundary.keyword());
                    for e in boundary {
                        fmt_boundary_entry(b, e);
                    }
                }
            }
            BlockKind::Tiers => {
                // `gov-constitution` R4/R5/R10/R11: emit Tiers block after
                // Boundary when the block is present.
                if let Some(tb) = tiers {
                    if !tb.entries.is_empty() {
                        b.push_str("\n\n");
                        b.push_str(BlockKind::Tiers.keyword());
                        for e in &tb.entries {
                            fmt_tier_entry(b, e);
                        }
                    }
                }
            }
        }
    }
}

// ── Header emit ────────────────────────────────────────────────────────────

/// A header field triple: `(key, value, multiline)`. `multiline == true`
/// when the field was authored as a `|`-prefixed pipe block and the
/// formatter must re-emit it with `| ` framing.
type HeaderTriple = (String, String, bool);

/// Emit header fields. Single-line fields render as `key: value` (the
/// canonical form). Pipe-block fields (`multiline == true`) render as a
/// bare `key:` line followed by `  | body_line` lines — the same shape
/// `format_multiline` produces for Define/Boundary entries, at the
/// header-depth 2-space indent (`CONT_INDENT_BLOCK`).
fn fmt_header_fields(b: &mut String, fields: Vec<HeaderTriple>) {
    for (i, (key, val, multiline)) in fields.iter().enumerate() {
        if i > 0 {
            b.push('\n');
        }
        if *multiline {
            // Pipe-block header: bare `key:` then `  | body` lines at the
            // 1-indent header depth (2 spaces), shallower than block entries
            // (`CONT_INDENT_BLOCK` = 4 spaces).
            b.push_str(key);
            b.push(':');
            emit_pipe_block(b, "  ", val.split('\n'));
        } else {
            b.push_str(key);
            b.push_str(": ");
            b.push_str(val);
        }
    }
}

/// Returns header fields in canonical order for an `.mspec` file: core fields
/// first (`lang`, `spec`, `title`, `status`, `version`, `extends`) followed by
/// extension fields in document order. Mirrors Go's `format.headerOrder`.
fn mspec_header_fields(sf: &SpecFile) -> Vec<HeaderTriple> {
    let mut out: Vec<HeaderTriple> = Vec::with_capacity(6 + sf.header_fields.len());
    if !sf.lang.is_empty() {
        out.push(("lang".to_string(), sf.lang.clone(), false));
    }
    if !sf.spec_id.is_empty() {
        out.push(("spec".to_string(), sf.spec_id.to_string(), false));
    }
    if !sf.spec_title.is_empty() {
        out.push(("title".to_string(), sf.spec_title.clone(), false));
    }
    if !matches!(sf.status, Lifecycle::Unset) {
        out.push(("status".to_string(), sf.status.as_str().to_string(), false));
    }
    // mast/3 PR6c: `version` is optional in source. The formatter ALWAYS emits
    // an explicit version, defaulting absent (`None`) to `1`. A present value
    // (including the explicit-zero `Some(0)`) is emitted unchanged — mast/2
    // files carry `Some(2)` and so round-trip byte-identically.
    let version = sf.version.unwrap_or(1);
    out.push(("version".to_string(), version.to_string(), false));
    if let Some(c) = &sf.extends {
        if !c.spec_id.is_empty() {
            let v = if let Some(mv) = c.min_version {
                format!("{} >= {}", c.spec_id, mv)
            } else {
                c.spec_id.to_string()
            };
            out.push(("extends".to_string(), v, false));
        }
    }
    // Extension fields in document order. Carry `multiline` from the AST so
    // pipe-block headers (e.g. `design:`, `plan:`) re-emit with `| ` framing.
    for hf in &sf.header_fields {
        if is_core_header_key(&hf.key) {
            continue;
        }
        out.push((hf.key.clone(), hf.value.clone(), hf.multiline));
    }
    out
}

/// Returns header fields for an L6 `.march` or L5 `.mtypes` file. These file
/// kinds don't carry typed-convenience header-field projections on the AST
/// (the lang/spec/title/status/version values live directly in the
/// `header_fields` Vec), so emission walks `header_fields` in document order,
/// with core fields (`lang`, `spec`, `title`, `status`, `version`, `extends`)
/// emitted first to match the canonical L7 ordering per R8 `core_order`.
fn march_or_mtypes_header_fields(header_fields: &[HeaderField]) -> Vec<HeaderTriple> {
    let mut out: Vec<HeaderTriple> = Vec::with_capacity(header_fields.len());
    // Core fields first in canonical order; pull from header_fields by key.
    for &core in mast_lang_ast::CORE_HEADER_KEYS {
        if let Some(hf) = header_fields.iter().find(|h| h.key == core) {
            out.push((hf.key.clone(), hf.value.clone(), hf.multiline));
        }
    }
    // Extension fields in document order.
    for hf in header_fields {
        if is_core_header_key(&hf.key) {
            continue;
        }
        out.push((hf.key.clone(), hf.value.clone(), hf.multiline));
    }
    out
}

// ── Block entries ──────────────────────────────────────────────────────────

fn fmt_ref_entry(b: &mut String, e: &RefEntry) {
    b.push_str("\n  $");
    b.push_str(&e.symbol);
    b.push(' ');
    b.push_str(&e.file_ref);
}

fn fmt_export_entry(b: &mut String, e: &ExportEntry) {
    b.push_str("\n  ");
    b.push_str(&e.name);
}

fn fmt_define_entry(b: &mut String, e: &DefineEntry) {
    b.push_str("\n  ");
    b.push_str(&fmt_define(e));
}

fn fmt_boundary_entry(b: &mut String, e: &BoundaryEntry) {
    b.push_str("\n  ");
    b.push_str(&fmt_boundary(e));
}

/// `gov-constitution` R10 `entry_format`: emit `  name: value` per tier entry.
/// The structured `TierValue` is rendered via `to_source_string()` which
/// produces the canonical form: `R*`, `R1, R2`, or `baseline + R3, R4`.
fn fmt_tier_entry(b: &mut String, e: &TierEntry) {
    b.push_str("\n  ");
    b.push_str(&e.name);
    b.push_str(": ");
    b.push_str(&e.value.to_source_string());
}

fn fmt_define(e: &DefineEntry) -> String {
    if e.multiline {
        let mut s = String::with_capacity(e.name.len() + e.value.len() + 16);
        s.push_str(&e.name);
        s.push(':');
        emit_pipe_body(&mut s, CONT_INDENT_BLOCK, &e.value);
        s
    } else {
        format!("{}: {}", e.name, e.value)
    }
}

fn fmt_boundary(e: &BoundaryEntry) -> String {
    if e.multiline {
        let mut s = String::with_capacity(e.direction.as_str().len() + e.text.len() + 16);
        s.push_str(e.direction.as_str());
        s.push(':');
        emit_pipe_body(&mut s, CONT_INDENT_BLOCK, &e.text);
        s
    } else {
        format!("{}: {}", e.direction.as_str(), e.text)
    }
}

fn fmt_constraint(c: &Constraint) -> String {
    let mut key = String::new();
    if !c.normative.is_empty() {
        key.push_str(c.normative.as_str());
        key.push(' ');
    }
    key.push_str(&c.key);
    if c.multiline {
        let body = c.value_text();
        let mut b = key;
        b.push(':');
        emit_pipe_body(&mut b, CONT_INDENT_CONSTRAINT, &body);
        b
    } else {
        let mut b = key;
        b.push_str(": ");
        b.push_str(&render_segments(&c.value));
        b
    }
}

fn fmt_rule(b: &mut String, r: &Rule) {
    b.push_str("\n\nRule R");
    b.push_str(&r.rule_id.to_string());
    // mast/3 optional `.name` suffix on the rule header (`Rule R1.load-once`).
    if let Some(name) = &r.name_suffix {
        b.push('.');
        b.push_str(name);
    }
    b.push_str(&render_status_chip(r));
    b.push('\n');
    if !r.cites.is_empty() {
        b.push_str("  Cites ");
        for (i, entry) in r.cites.iter().enumerate() {
            if i > 0 {
                b.push_str(", ");
            }
            b.push_str(&entry.spec_id);
            match &entry.target {
                CiteTarget::Rule => {
                    b.push_str(".R");
                    b.push_str(&entry.rule_id.to_string());
                }
                CiteTarget::Invariant { name } => {
                    b.push_str(".I");
                    b.push_str(&entry.rule_id.to_string());
                    if let Some(name) = name {
                        b.push('.');
                        b.push_str(name);
                    }
                }
            }
        }
        b.push('\n');
    }
    fmt_clause(b, "Given", &r.given);
    // Given's trailing \n is consumed by the next clause, mirroring {{- if .When}}/{{- end}}.
    if !r.when.is_empty() {
        b.push('\n');
        fmt_clause(b, "When", &r.when);
    }
    b.push('\n');
    fmt_clause(b, "Then", &r.then);
    // No trailing \n: each constraint/marker leads with \n, matching {{- range}}{{- end}}.
    for c in &r.constraints {
        b.push('\n');
        b.push_str("    ");
        b.push_str(&fmt_constraint(c));
    }
    for m in &r.open_markers {
        b.push('\n');
        b.push_str("    open: ");
        b.push_str(&m.value);
    }
    // No trailing \n: next rule's \n\n or the final safety check provides it.
}

/// Emit a rule clause (`Given` / `When` / `Then`) at 2-space indent.
///
/// - **Inline:** `  <Keyword> <rendered segments>` when no `\n` in the rendered
///   segments — the canonical single-line form.
/// - **Pipe block:** when the rendered segments carry an embedded `\n` (the
///   parser's `parse_clause_value` signal for a `|`-authored block), emit the
///   keyword line followed by `    | body` lines. Verbatim so re-parse yields
///   the same body and `format(parse(x))` is idempotent.
fn fmt_clause(b: &mut String, keyword: &str, segs: &[mast_lang_ast::RuleSegment]) {
    b.push_str("  ");
    b.push_str(keyword);
    let rendered = render_segments(segs);
    if rendered.contains('\n') {
        emit_pipe_block(b, CONT_INDENT_BLOCK, rendered.split('\n'));
    } else {
        b.push(' ');
        b.push_str(&rendered);
    }
}

/// The single pipe-framing emitter (lang-format R14 `one_emitter`).
/// Emits `\n{indent}| {line}` per body line (an empty body line becomes
/// `\n{indent}|` with no trailing space). `indent` is `CONT_INDENT_BLOCK`
/// (4 spaces) for Define/Boundary/clause bodies and `CONT_INDENT_CONSTRAINT`
/// (6 spaces) for rule-constraint bodies.
fn emit_pipe_block<'a>(b: &mut String, indent: &str, lines: impl Iterator<Item = &'a str>) {
    for line in lines {
        b.push('\n');
        b.push_str(indent);
        if line.is_empty() {
            b.push('|');
        } else {
            b.push_str("| ");
            b.push_str(line);
        }
    }
}

/// Shared multiline pipe-body emitter for the reflowable carriers (Define,
/// Boundary, constraint, invariant body). Width-aware: when a positive width
/// is active the body is reflowed through [`reflow_pipe_block`]; otherwise it
/// is emitted verbatim through [`emit_pipe_block`].
///
/// Empty-body round-trip stability (lang-format / lang-sci R4): a
/// blank/whitespace-only body makes [`reflow_pipe_block`] yield zero lines.
/// Emitting only the bare `key:` would re-parse as an INLINE empty value
/// (`multiline = false`), which re-emits as `key: ` WITH A TRAILING SPACE —
/// breaking `format(format(x)) == format(x)`. To keep the empty multiline
/// state round-trip-stable we emit a single canonical empty pipe line
/// (`{indent}|`), exactly the shape the verbatim path already produces for an
/// empty body (`"".split('\n')` yields one empty line). Both formatting modes
/// therefore agree byte-for-byte on the empty-body shape, and re-parse keeps
/// `multiline = true`.
fn emit_pipe_body(b: &mut String, indent: &str, body: &str) {
    let w = active_width();
    if w > NO_WIDTH {
        let lines = reflow_pipe_block(body, indent, w);
        if lines.is_empty() {
            // Empty/whitespace-only body: emit one bare `|` line so the value
            // re-parses as an empty MULTILINE value, not inline-empty.
            emit_pipe_block(b, indent, std::iter::once(""));
        } else {
            // Route through the single pipe-framing emitter (lang-format R14
            // `one_emitter`) so preserved-verbatim empty body lines render as
            // a bare `|` — byte-identical to the no-width path.
            emit_pipe_block(b, indent, lines.iter().map(String::as_str));
        }
    } else {
        emit_pipe_block(b, indent, body.split('\n'));
    }
}

/// Emit a mast/3 rules-section `Invariant I<n>[.name] [status]` entry: the
/// header line, then the indented body prose (2-space indent, continuation
/// lines re-indented), then any inline constraints at 4-space indent — the
/// same constraint surface `fmt_rule` emits.
fn fmt_invariant_decl(b: &mut String, inv: &Invariant) {
    b.push_str("\n\nInvariant I");
    b.push_str(&inv.id.n.to_string());
    if let Some(name) = &inv.id.name {
        b.push('.');
        b.push_str(name);
    }
    if !matches!(inv.status, Lifecycle::Unset) {
        b.push_str(" [");
        b.push_str(inv.status.as_str());
        b.push(']');
    }
    let body = render_segments(&inv.text);
    if !body.is_empty() {
        // Invariant body sits at 1 indent (2 spaces, anchor+1). Pipe blocks are
        // the sole multi-line carrier (lang-sci R11): a multiline body re-emits
        // as `| ` lines, width-aware like Define/Boundary so over-budget bodies
        // reflow. A non-multiline body is a single line.
        if inv.multiline {
            emit_pipe_body(b, "  ", &body);
        } else {
            b.push_str("\n  ");
            b.push_str(&body);
        }
    }
    for c in &inv.constraints {
        b.push('\n');
        b.push_str("    ");
        b.push_str(&fmt_constraint(c));
    }
}

fn render_status_chip(r: &Rule) -> String {
    if matches!(r.rule_status, Lifecycle::Unset) {
        return String::new();
    }
    let mut b = String::new();
    b.push_str(" [");
    b.push_str(r.rule_status.as_str());
    for a in &r.anchors {
        b.push_str(" $");
        b.push_str(a);
    }
    // mast/3 Phase 4b: `.march`-layer component/port/edge bindings render as
    // bare dotted refs (no `$` sigil), preserving author order. Emitted after
    // file anchors for canonical output.
    for bind in &r.bindings {
        b.push(' ');
        match bind {
            RuleBinding::Component(c) => {
                b.push_str(&c.domain);
                b.push('.');
                b.push_str(&c.component);
                if let Some(port) = &c.port {
                    b.push('.');
                    b.push_str(port);
                }
            }
            RuleBinding::Edge(e) => {
                b.push_str(&e.domain);
                b.push('.');
                b.push_str(&e.edge);
            }
        }
    }
    b.push(']');
    b
}

// ── L6 body emit (R13 march_body_order / edges_block_emission) ─────────────

/// Emit the `.march` body: zero-or-more `component` declarations (in document
/// order) followed by the optional `Edges` block per `lang-format` R13
/// `march_body_order`.
fn fmt_march_body(b: &mut String, components: &[Component], edges: &[EdgeDecl]) {
    for c in components {
        fmt_component_decl(b, c);
    }
    if !edges.is_empty() {
        b.push_str("\n\nEdges");
        for e in edges {
            fmt_edge_decl(b, e);
        }
    }
}

/// Emit one `<component-kind> <Name>[ extends <BaseName>]` header line followed
/// by its indented attribute lines.
fn fmt_component_decl(b: &mut String, c: &Component) {
    b.push_str("\n\n");
    b.push_str(c.component_kind.as_str());
    b.push(' ');
    b.push_str(&c.name);
    if let Some(base) = &c.extends {
        b.push_str(" extends ");
        b.push_str(base);
    }
    for port in &c.ports {
        b.push_str("\n  port: ");
        b.push_str(port);
    }
    for ex in &c.exposes {
        b.push_str("\n  expose: ");
        b.push_str(ex);
    }
    if !c.composes.is_empty() {
        let mut refs: Vec<&str> = c.composes.iter().map(|r| r.as_str()).collect();
        refs.sort_unstable();
        b.push_str("\n  composes: ");
        b.push_str(&refs.join(", "));
    }
}

/// Emit one `edge <id>: <from> -[<edge_type>]-> <to>` line per
/// `lang-format` R13 `edges_block_emission`. `arrow_form` is `-[<type>]->`
/// for a non-empty `edge_type` OR `-[]->` for the empty-bracket
/// default-edge-type case per `lang-march` R7. Trailing proof/note are
/// appended per `lang-march` R23 `edge_proof`: `@file=...` source-link or
/// `note: <text>` justification.
fn fmt_edge_decl(b: &mut String, e: &EdgeDecl) {
    b.push_str("\n  edge ");
    b.push_str(&e.id);
    b.push_str(": ");
    b.push_str(&e.from);
    b.push_str(" -[");
    if let Some(t) = &e.edge_type {
        b.push_str(t);
    }
    b.push_str("]-> ");
    b.push_str(&e.to);
    match &e.proof {
        Some(EdgeProof::FileRef(s)) => {
            b.push(' ');
            b.push_str(s);
        }
        Some(EdgeProof::Note(text)) => {
            b.push_str(" note: ");
            b.push_str(text);
        }
        None => {}
    }
    // mast/3 PR13 `edge_debt`: emit each `!<type>[(status)]` token in
    // document order after the proof. `ack` is the implicit default, so it is
    // elided in canonical form (`!bypass`, not `!bypass(ack)`) for
    // round-trip stability; any other status is emitted in parens.
    for d in &e.debt {
        b.push_str(" !");
        b.push_str(d.kind.as_str());
        if !matches!(d.status, DebtStatus::Ack) {
            b.push('(');
            b.push_str(d.status.as_str());
            b.push(')');
        }
    }
    // Optional `reason:` continuation at the body-deeper indent (4 spaces),
    // per the grammar's `indent , indent , "reason"`.
    if let Some(reason) = &e.reason {
        b.push_str("\n    reason: ");
        b.push_str(reason);
    }
}

// ── L5 body emit (R13 mtypes_body_order) ──────────────────────────────────

/// Emit the `.mtypes` body: the optional `EdgeTypes` block per
/// `lang-format` R13 `mtypes_body_order`. Each entry is `edge-type <name>`
/// at the block-keyword indent followed by indented `<attr-key>: <value>`
/// attribute lines in document order. The `default-edge-type:` header field
/// is emitted upstream via the standard header-field machinery — not here.
fn fmt_mtypes_body(
    b: &mut String,
    edge_types: &[EdgeTypeDecl],
    component_types: &[ComponentTypeDecl],
) {
    if edge_types.is_empty() && component_types.is_empty() {
        return;
    }
    if !edge_types.is_empty() {
        b.push_str("\n\nEdgeTypes");
        for et in edge_types {
            b.push_str("\n  edge-type ");
            b.push_str(&et.name);
            for (k, v) in &et.attrs {
                b.push_str("\n    ");
                b.push_str(k);
                b.push_str(": ");
                b.push_str(v);
            }
        }
    }
    if !component_types.is_empty() {
        b.push_str("\n\nComponentTypes");
        for ct in component_types {
            b.push_str("\n  component-type ");
            b.push_str(ct.name.as_str());
            for (k, v) in &ct.attrs {
                b.push_str("\n    ");
                b.push_str(k);
                b.push_str(": ");
                b.push_str(v);
            }
        }
    }
}

#![forbid(unsafe_code)]

pub use mast_inspect_export::*;

use mast_lang_ast::{RuleId, SpecFile, SpecId};
use mast_lint_export::{Linked, Spec};
use mast_store::{ChildNodeId, Corpus, NodeId};
use std::collections::{HashMap, HashSet};

pub mod catalog;
pub mod patterns;

// Type definitions live in mast-inspect-export (inspect/export/src/lib.rs).
// Re-exported wholesale via `pub use mast_inspect_export::*` above.

/// Compute the inbound-relationship projection for the given spec.
///
/// Pure function over `&Corpus`: walks `direct_importers`, `descendants_within`,
/// `targets_by_spec`, `specs_targeting_file`, `specs_by_file`, and
/// `cites_to_spec` to assemble the five-field aggregate. Unknown spec IDs
/// produce an [`InboundData`] populated with the natural empty values per the
/// `unknown_id_safe` invariant.
///
/// This is the projection the [`catalog::Inbound`] entry delegates to;
/// downstream consumers (the CLI's `mast describe inbound` text renderer
/// and the GraphQL `Spec.inbound` field) should call the catalog entry
/// rather than this helper directly so the catalog stays the canonical
/// surface per `data-plane` v3 R22 `canonical_lives_in_inspect`.
pub fn inbound(spec_id: &str, corpus: &Corpus) -> InboundData {
    let depended_on_by = corpus.direct_importers(spec_id);
    let extended_by = corpus.descendants_within(spec_id, 1);
    let targets = corpus.targets_by_spec(spec_id);
    let mut shared_targets: HashMap<String, Vec<String>> = HashMap::new();
    let mut referenced_by: HashMap<String, Vec<String>> = HashMap::new();
    for tgt in &targets {
        let targeting = corpus.specs_targeting_file(&tgt.file_path);
        for id in &targeting {
            if id != spec_id {
                let entry = shared_targets.entry(tgt.file_path.clone()).or_default();
                if !entry.contains(id) {
                    entry.push(id.clone());
                }
            }
        }
        let all_by_file = corpus.specs_by_file(&tgt.file_path);
        for id in &all_by_file {
            if id != spec_id && !targeting.contains(id) {
                let entry = referenced_by.entry(tgt.file_path.clone()).or_default();
                if !entry.contains(id) {
                    entry.push(id.clone());
                }
            }
        }
    }
    let cited_by = corpus.cites_to_spec(spec_id);
    // `.march` domains that import one of this domain's components via `uses`.
    // Empty for `.mspec` specs (which have no components to be imported).
    let used_by = corpus.domain_importers(&SpecId::from(spec_id.to_string()));
    InboundData {
        depended_on_by,
        extended_by,
        shared_targets,
        referenced_by,
        cited_by,
        used_by,
    }
}

/// Computes the deterministic inspector scope for a diff.
///
/// Returns every spec whose .mspec file is in the diff (spec-touched) plus
/// every spec whose Targets anchor file is touched (target-touched). Sorted by
/// SpecID, deduplicated; spec-touched wins when a spec matches both conditions.
pub fn scope(corpus: &Corpus, root: &str, changed_files: &[&str]) -> Vec<ScopeEntry> {
    if changed_files.is_empty() {
        return Vec::new();
    }

    // Canonicalize root to match the canonicalized paths stored in the corpus
    // (mast_config::load calls std::fs::canonicalize on the project root).
    let canonical_root = std::fs::canonicalize(root)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| root.to_string());

    let changed: HashSet<String> = changed_files.iter().map(|f| clean_slash(f)).collect();

    let mut out: HashMap<SpecId, ScopeEntry> = HashMap::new();

    // spec-touched: the .mspec file itself is in the diff
    for sr in corpus.all_specs() {
        let spec_path = rel_slash(&canonical_root, &sr.file_path);
        if changed.contains(&spec_path) {
            out.insert(
                sr.spec_id.clone(),
                ScopeEntry::SpecTouched {
                    spec_id: sr.spec_id.clone(),
                    path: spec_path,
                },
            );
        }
    }

    // target-touched: a changed file is targeted by a spec; spec-touched wins
    for f in &changed {
        for spec_id in corpus.specs_targeting_file(f) {
            let sid = SpecId::from(spec_id.clone());
            if out.contains_key(&sid) {
                continue;
            }
            if let Some(sr) = corpus.spec_by_id(&spec_id) {
                out.insert(
                    sid.clone(),
                    ScopeEntry::TargetTouched {
                        spec_id: sid,
                        spec_path: rel_slash(&canonical_root, &sr.file_path),
                        target_path: f.clone(),
                    },
                );
            }
        }
    }

    let mut ids: Vec<SpecId> = out.keys().cloned().collect();
    ids.sort();
    ids.into_iter().map(|id| out.remove(&id).unwrap()).collect()
}

/// Returns every rule in the given spec whose status chip is [pending].
/// Result is sorted by RuleID ascending. Rules with RuleID == 0 are skipped.
pub fn pending(spec_id: &str, corpus: &Corpus) -> Vec<PendingRule> {
    let mut out: Vec<PendingRule> = corpus
        .rules_by_spec(spec_id)
        .into_iter()
        .filter(|r| r.rule_id.get() != 0 && r.status == Lifecycle::Pending)
        .map(|r| PendingRule {
            spec_id: SpecId::from(spec_id),
            rule_id: r.rule_id,
        })
        .collect();
    out.sort_by_key(|r| r.rule_id);
    out
}

/// Returns every rules-section `Invariant I<n>[.name]` in the given spec whose
/// status chip is [pending]. Result is sorted by invariant number ascending.
///
/// The invariant sibling of [`pending`]: a `[pending]` invariant is spec-wide
/// work that has not been implemented, so it must be surfaced by the same
/// status/graduation tooling. Legacy mast/2 preamble `Invariants` entries carry
/// `Lifecycle::Unset` (never `Pending`) so they are naturally excluded.
pub fn pending_invariants(spec_id: &str, corpus: &Corpus) -> Vec<PendingInvariant> {
    let mut out: Vec<PendingInvariant> = corpus
        .invs_by_spec(spec_id)
        .into_iter()
        .filter(|i| i.status == Lifecycle::Pending)
        .map(|i| PendingInvariant {
            spec_id: SpecId::from(spec_id),
            inv_id: i.inv_id,
            name: i.name,
        })
        .collect();
    out.sort_by_key(|i| i.inv_id);
    out
}

/// Returns the spec-level graduation-relevant state.
pub fn status(spec_id: &str, corpus: &Corpus) -> SpecStatus {
    let sr = match corpus.spec_by_id(spec_id) {
        Some(sr) => sr,
        None => {
            return SpecStatus {
                spec_id: SpecId::from(spec_id),
                ..Default::default()
            }
        }
    };

    let mut pending_rule_ids: Vec<RuleId> = Vec::new();
    let mut has_numbered = false;

    for r in corpus.rules_by_spec(spec_id) {
        if r.rule_id.get() == 0 {
            continue;
        }
        has_numbered = true;
        if r.status == Lifecycle::Pending {
            pending_rule_ids.push(r.rule_id);
        }
    }

    // A [pending] rules-section invariant is spec-wide work that has not been
    // implemented, so it blocks full-implementation the same way a [pending]
    // rule does (mirrors the invariant flip in `graduate`).
    let pending_invariant_ids: Vec<String> = pending_invariants(spec_id, corpus)
        .iter()
        .map(PendingInvariant::label)
        .collect();

    let fully_implemented =
        has_numbered && pending_rule_ids.is_empty() && pending_invariant_ids.is_empty();
    let graduation_eligible = fully_implemented && sr.status == Lifecycle::Pending;

    SpecStatus {
        spec_id: SpecId::from(spec_id),
        status: sr.status,
        pending_rule_ids,
        pending_invariant_ids,
        fully_implemented,
        graduation_eligible,
    }
}

/// Resolves the L6 attachment set for a spec (mast/3 Phase 4a).
///
/// Pure function over `&Corpus`. Returns the dotted `<domain>.<component>`
/// component list a spec is attached to.
///
/// **mast/3 derivation.** The attachment set is derived from the spec's
/// `uses { component:X } from <domain>` imports (and, from Phase 4b, rule
/// chip component bindings), surfaced uniformly through the corpus's
/// `cross_layer_links()`: every link importing this spec whose resolved
/// target is an L6 Component, rendered as `<domain>.<component>`. The
/// retired `attached_to:` header is gone — attachment is purely computed
/// from imports and rule-chip bindings, with no explicit source.
///
/// The result is deduplicated by dotted string and preserves first-seen
/// order (which mirrors the corpus's deterministic `cross_layer_links`
/// ordering). Unknown spec IDs (and specs with no attachment) yield an
/// empty `Vec` per the `unknown_id_safe` invariant. This is the single
/// source of truth the CLI's `mast describe attached <spec-id>` text
/// renderer delegates to.
pub fn attachment_set(corpus: &Corpus, spec_id: &str) -> Vec<String> {
    if corpus.spec_by_id(spec_id).is_none() {
        return Vec::new();
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = Vec::new();
    for link in corpus.cross_layer_links() {
        if link.importing_spec_id.as_str() != spec_id {
            continue;
        }
        if let Some(dotted) = node_id_to_dotted(link.resolved_node_id) {
            if seen.insert(dotted.clone()) {
                out.push(dotted);
            }
        }
    }
    out
}

/// Render a `NodeId::Child(ChildNodeId::Component(domain, name))` as the
/// canonical `<domain>.<name>` text form. Non-Component node IDs yield `None`.
fn node_id_to_dotted(id: NodeId) -> Option<String> {
    match id {
        NodeId::Child(ChildNodeId::Component(d, n)) => Some(format!("{}.{}", d, n)),
        _ => None,
    }
}

/// Produces a canonical .mspec text in which every [pending] rule is flipped to
/// [active $anchor ...] using the provided anchor map. If all rules become
/// active and the spec status is "pending", the status line is also flipped.
///
/// Returns (nil, error) on any failure; there is no partial-result mode.
///
/// **M29:** error type is now the typed `GraduateError` enum (was
/// `Box<dyn std::error::Error>` pre-M29).
pub fn graduate(
    linked: &Spec<Linked>,
    anchors: &HashMap<RuleId, Vec<String>>,
) -> Result<GraduationResult, GraduateError> {
    let sf = &linked.sf;

    let symbols: HashSet<&str> = sf
        .references
        .iter()
        .map(|r| r.symbol.as_str())
        .chain(sf.targets.iter().map(|t| t.symbol.as_str()))
        .collect();

    let mut missing: Vec<RuleId> = Vec::new();
    let mut undeclared: Vec<String> = Vec::new();

    for rule in &sf.rules {
        if rule.rule_status != Lifecycle::Pending || rule.rule_id.get() == 0 {
            continue;
        }
        match anchors.get(&rule.rule_id) {
            None => missing.push(rule.rule_id),
            Some(names) if names.is_empty() => missing.push(rule.rule_id),
            Some(names) => {
                for a in names {
                    if !symbols.contains(a.as_str()) {
                        undeclared.push(format!("R{}:{}", rule.rule_id, a));
                    }
                }
            }
        }
    }

    if !missing.is_empty() {
        missing.sort();
        let names: Vec<String> = missing.iter().map(|id| format!("R{}", id)).collect();
        // Mirror Go's %v format on []string: "[R1 R2]" not ["R1", "R2"].
        return Err(GraduateError::MissingAnchors {
            ids: names.join(" "),
        });
    }
    if !undeclared.is_empty() {
        return Err(GraduateError::UndeclaredAnchors { undeclared });
    }

    // R6: reject graduation if any rule anchor is a Design anchor.
    let ref_map: HashMap<&str, &mast_lang_ast::RefEntry> = sf
        .references
        .iter()
        .chain(sf.targets.iter())
        .map(|r| (r.symbol.as_str(), r))
        .collect();
    let mut design_anchors: Vec<String> = Vec::new();
    for rule in &sf.rules {
        if rule.rule_status != Lifecycle::Pending || rule.rule_id.get() == 0 {
            continue;
        }
        if let Some(names) = anchors.get(&rule.rule_id) {
            for a in names {
                if let Some(entry) = ref_map.get(a.as_str()) {
                    if entry.anchor_kind.blocks_graduation() {
                        design_anchors.push(format!("R{}:{}", rule.rule_id, a));
                    }
                }
            }
        }
    }
    if !design_anchors.is_empty() {
        return Err(GraduateError::DesignDocAnchors {
            anchors: design_anchors,
        });
    }

    let mut clone_sf = sf.clone();
    let mut graduated: Vec<RuleId> = Vec::new();

    for rule in &mut clone_sf.rules {
        if rule.rule_status != Lifecycle::Pending || rule.rule_id.get() == 0 {
            continue;
        }
        rule.rule_status = Lifecycle::Active;
        rule.anchors = anchors[&rule.rule_id].clone();
        graduated.push(rule.rule_id);
    }

    // Prep 4: rules-section `Invariant I<n>` entries participate in the
    // graduation workflow the same way `[pending]` rules do. Invariants carry no
    // code anchors, so there is no anchor map to consult — a `[pending]`
    // invariant simply flips to `[active]`. Already-`[active]` (or otherwise
    // non-`[pending]`) entries are left untouched. Both the per-rule flip above
    // and this per-invariant flip must complete before the spec-status
    // auto-flip below, so a spec only graduates once every numbered rule AND
    // every invariant entry is implemented.
    for inv in &mut clone_sf.invariant_entries {
        if inv.status == Lifecycle::Pending {
            inv.status = Lifecycle::Active;
        }
    }

    let remaining = clone_sf
        .rules
        .iter()
        .filter(|r| r.rule_status == Lifecycle::Pending && r.rule_id.get() != 0)
        .count()
        + clone_sf
            .invariant_entries
            .iter()
            .filter(|i| i.status == Lifecycle::Pending)
            .count();
    if remaining == 0 && clone_sf.status == Lifecycle::Pending {
        clone_sf.status = Lifecycle::Active;
        update_status_header(&mut clone_sf, "active");
    }

    Ok(GraduationResult {
        spec_id: linked.spec_id.clone(),
        canonical_text: mast_lang_format::format_spec(&clone_sf),
        graduated_ids: graduated,
    })
}

/// Opaque holder for the linked-spec AST inputs the [`graduate`] projection
/// needs, plus the L6/L5 id sets required to reproduce the legacy CLI's
/// lookup-failure wording.
///
/// **Why this type exists (ADR-009 Lane U / US-D).** Graduation is the one
/// inspect projection that cannot run over a pure `mast_store::Corpus` — it
/// re-formats a mutated `SpecFile` AST and therefore needs the live
/// `Spec<Linked>` (which the data plane deliberately does not store). The
/// GraphQL `Query.graduate` resolver lives in `mast-schema`, which per
/// `build-topology` MUST NOT depend on `mast-lint`/`mast-lint-export` and so
/// cannot name `Spec<Linked>`. This holder is owned by `mast-inspect` (which
/// legally imports `mast-lint-export`) and exposed as an opaque type the
/// schema injects into the GraphQL context, calling [`graduate_by_id`] without
/// ever naming the forbidden linked-AST type. The binary crate (which links
/// both `mast-lint` and `mast-schema`) builds it from the live link graph.
pub struct GraduateInputs {
    specs: HashMap<SpecId, Spec<Linked>>,
    arch_ids: HashSet<SpecId>,
    vocab_ids: HashSet<SpecId>,
}

impl GraduateInputs {
    /// Build the holder from the three linked registries of a link graph
    /// (`graph.specs`, `graph.archs` keys, `graph.vocabs` keys). The L6/L5
    /// id sets are kept only to reproduce the `"… is not an .mspec file"`
    /// vs `"unknown spec …"` distinction in [`graduate_by_id`].
    pub fn new(
        specs: HashMap<SpecId, Spec<Linked>>,
        arch_ids: impl IntoIterator<Item = SpecId>,
        vocab_ids: impl IntoIterator<Item = SpecId>,
    ) -> Self {
        GraduateInputs {
            specs,
            arch_ids: arch_ids.into_iter().collect(),
            vocab_ids: vocab_ids.into_iter().collect(),
        }
    }
}

/// Graduate the spec identified by `spec_id` against `anchors`, looking the
/// live `Spec<Linked>` up in `inputs` (ADR-009 Lane U / US-D).
///
/// This is the topology-safe entry point the `mast-schema` `Query.graduate`
/// resolver calls: it hides the `Spec<Linked>` argument of [`graduate`] behind
/// the inspect-owned [`GraduateInputs`] holder so the schema never names a
/// `mast-lint-export` type. On lookup failure it returns the byte-identical
/// stderr wording the legacy in-process `run_inspect_graduate` emitted
/// (`"inspect graduate: {id:?} is not an .mspec file"` for an `.march`/`.mtypes`
/// id, `"inspect graduate: unknown spec {id:?}"` otherwise) as the `Err`
/// string; graduation failures forward the [`GraduateError`] `Display`.
///
/// `anchors` arrives as `(rule_id, symbols)` primitive pairs (not a typed
/// `RuleId` map) so the schema caller — which per `build-topology` may not name
/// any `mast-lang-*` type — passes plain `u32`/`String`s; the typed
/// `HashMap<RuleId, Vec<String>>` graduation needs is rebuilt here. Repeated
/// rule ids accumulate their symbol lists, matching the CLI's `--anchor`
/// flag-merge behaviour.
pub fn graduate_by_id(
    inputs: &GraduateInputs,
    spec_id: &str,
    anchors: &[(u32, Vec<String>)],
) -> Result<GraduationResult, String> {
    let sid = SpecId::new(spec_id);
    match inputs.specs.get(&sid) {
        Some(linked) => {
            let mut map: HashMap<RuleId, Vec<String>> = HashMap::new();
            for (rid, syms) in anchors {
                map.entry(RuleId::new(*rid))
                    .or_default()
                    .extend(syms.clone());
            }
            graduate(linked, &map).map_err(|e| e.to_string())
        }
        None => {
            if inputs.arch_ids.contains(&sid) || inputs.vocab_ids.contains(&sid) {
                Err(format!(
                    "inspect graduate: {:?} is not an .mspec file",
                    spec_id
                ))
            } else {
                Err(format!("inspect graduate: unknown spec {:?}", spec_id))
            }
        }
    }
}

/// Format the canonical text of the spec identified by `spec_id`, looking the
/// live `Spec<Linked>` up in `inputs` (Card 1.1 — narrow-waist `Query.format`).
///
/// This is the topology-safe entry point the `mast-schema` `Query.format`
/// resolver calls. Like [`graduate_by_id`], it hides the `Spec<Linked>` /
/// `SpecFile` AST behind the inspect-owned [`GraduateInputs`] holder so the
/// schema never names a `mast-lint-export` or `mast-lang-ast` type. The
/// already-built linked-spec map is reused from the request context — no disk
/// reload — preserving the read-path perf floor.
///
/// Returns `None` when `spec_id` is unknown or is an `.march`/`.mtypes` file
/// (which the linked-spec map does not hold).
pub fn format_spec_by_id(inputs: &GraduateInputs, spec_id: &str) -> Option<String> {
    let sid = SpecId::new(spec_id);
    inputs
        .specs
        .get(&sid)
        .map(|linked| mast_lang_format::format_spec(&linked.sf))
}

/// Format a single rule (`Rule R<rule_id>`) of the spec identified by
/// `spec_id`, looking the live `Spec<Linked>` up in `inputs` (Card 1.1 —
/// narrow-waist `Query.formatRule`).
///
/// Same topology-hiding contract as [`format_spec_by_id`]: the schema caller
/// passes a plain `&str` spec id plus a `u32` rule id and receives canonical
/// text back, never naming a `mast-lang-*` AST type. The linked-spec map is
/// reused from the request context (no disk reload).
///
/// Returns `None` when the spec id is unknown (or not an `.mspec`) or no rule
/// with the given id exists in the spec.
pub fn format_rule_by_id(inputs: &GraduateInputs, spec_id: &str, rule_id: u32) -> Option<String> {
    let sid = SpecId::new(spec_id);
    let linked = inputs.specs.get(&sid)?;
    let ast = mast_lang_ast::Ast::Mspec(linked.sf.clone());
    mast_lang_format::format_rule(&ast, RuleId::new(rule_id))
}

/// Which of the three spec layers a [`format_text`] payload is (Card 1.1b).
///
/// This is the inspect-owned, schema-neutral kind discriminant the
/// `mast-schema` `Query.formatText` resolver maps its own `FileKindGql` onto,
/// so the schema crate never has to name `mast_lang_ast::FileKind` directly
/// (`build-topology`: schema-read reaches the lang layer only through inspect).
/// It is a 1:1 mirror of [`mast_lang_ast::FileKind`] and is translated to it
/// inside [`format_text`].
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormatKind {
    /// `.mspec` — L7 specifications.
    Mspec,
    /// `.march` — L6 architecture.
    March,
    /// `.mtypes` — project-global edge-type vocabulary.
    Mtypes,
}

impl From<FormatKind> for mast_lang_ast::FileKind {
    fn from(k: FormatKind) -> Self {
        match k {
            FormatKind::Mspec => mast_lang_ast::FileKind::Mspec,
            FormatKind::March => mast_lang_ast::FileKind::March,
            FormatKind::Mtypes => mast_lang_ast::FileKind::MarchTypes,
        }
    }
}

/// Error returned by [`format_text`] when the supplied raw text cannot be
/// turned into canonical output.
///
/// The two failure modes are mutually exclusive: either the bytes violated the
/// corpus ASCII-only contract before the lexer ran ([`FormatTextError::NonAscii`]),
/// or the parser produced one or more syntactic errors ([`FormatTextError::Parse`]).
/// Both carry a rendered, single-line human message so the GraphQL resolver can
/// surface a field error without naming a `mast-lang-*` AST type.
#[derive(Debug, Clone)]
pub enum FormatTextError {
    /// The input contained a byte outside the allowed ASCII set. The string is
    /// the rendered [`mast_lang_ast::NonAsciiByte`] diagnostic.
    NonAscii(String),
    /// The parser produced at least one error. The string joins every
    /// `ParseError` with `"; "` in emit order.
    Parse(String),
}

impl std::fmt::Display for FormatTextError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FormatTextError::NonAscii(msg) => write!(f, "non-ascii content: {msg}"),
            FormatTextError::Parse(msg) => write!(f, "parse error: {msg}"),
        }
    }
}

impl std::error::Error for FormatTextError {}

/// Format arbitrary raw text of the given [`FileKind`] at the given width
/// (Card 1.1b — narrow-waist stateless `Query.formatText`).
///
/// Unlike [`format_spec_by_id`] / [`format_rule_by_id`] (which read the live
/// `Spec<Linked>` AST out of the already-built corpus and therefore only serve
/// `.mspec` corpus members), this entry point is **stateless**: it parses the
/// `text` argument from scratch and formats the result. That makes it the
/// topology-safe home for the CLI's `fmt` / `lint fmt` / `lint ci` paths, which
/// must format:
///
/// * arbitrary on-disk file paths (not just corpus members),
/// * not-yet-persisted DRAFT ASTs that are not corpus members, and
/// * all three file kinds (`.mspec`, `.march`, `.mtypes`),
///
/// at a configurable `width` (the `mast.toml` `line_width` the CLI applies via
/// `format_with_width`). The function mirrors the CLI's own
/// `AsciiBuffer::parse` -> `parse_str` -> `format_with_width` pipeline exactly
/// (`cli/src/lint.rs`), so for any `(text, kind, width)` triple the returned
/// bytes are identical to what `mast_lang_format::format_with_width` produces
/// for the same parsed input.
///
/// This is the topology-hiding entry the `mast-schema` `Query.formatText`
/// resolver calls: the schema passes a plain `&str` plus a `FileKind` and a
/// `usize` width, and never names a `mast-lang-parser` / `mast-lang-format` /
/// `mast-lang-ast` type. No corpus lookup and no filesystem read happen — the
/// text rides in as an argument, preserving inspect's "never read the
/// filesystem" invariant.
///
/// Returns [`FormatTextError`] when the input is non-ASCII or the parser
/// reports any error (mirroring the CLI, which refuses to write canonical
/// output for a file that does not parse cleanly).
pub fn format_text(
    text: &str,
    kind: FormatKind,
    width: usize,
) -> std::result::Result<String, FormatTextError> {
    let buf = mast_lang_ast::AsciiBuffer::parse(text.to_string())
        .map_err(|e| FormatTextError::NonAscii(e.to_string()))?;
    let (ast, parse_errs) = mast_lang_parser::parse_str(&buf, kind.into());
    if !parse_errs.is_empty() {
        let joined = parse_errs
            .iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; ");
        return Err(FormatTextError::Parse(joined));
    }
    Ok(mast_lang_format::format_with_width(&ast, width))
}

/// Error returned by [`format_rule_text`] when the supplied raw text cannot be
/// parsed, or no rule with the requested id exists in the parsed spec.
///
/// The three failure modes are mutually exclusive: the bytes violated the
/// corpus ASCII-only contract ([`FormatRuleTextError::NonAscii`]), the parser
/// produced one or more syntactic errors ([`FormatRuleTextError::Parse`]), or
/// the text parsed cleanly but carried no rule with the requested id — or was
/// not an `.mspec` at all ([`FormatRuleTextError::UnknownRule`]). Each carries a
/// rendered, single-line human message so the GraphQL resolver can surface a
/// field error without naming a `mast-lang-*` AST type.
#[derive(Debug, Clone)]
pub enum FormatRuleTextError {
    /// The input contained a byte outside the allowed ASCII set. The string is
    /// the rendered [`mast_lang_ast::NonAsciiByte`] diagnostic.
    NonAscii(String),
    /// The parser produced at least one error. The string joins every
    /// `ParseError` with `"; "` in emit order.
    Parse(String),
    /// The text parsed cleanly but no rule with the requested id exists (or the
    /// text was not an `.mspec`, which has no rules). Carries the requested id.
    UnknownRule(u32),
}

impl std::fmt::Display for FormatRuleTextError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FormatRuleTextError::NonAscii(msg) => write!(f, "non-ascii content: {msg}"),
            FormatRuleTextError::Parse(msg) => write!(f, "parse error: {msg}"),
            FormatRuleTextError::UnknownRule(id) => {
                write!(f, "no rule R{id} in the supplied text (or non-mspec text)")
            }
        }
    }
}

impl std::error::Error for FormatRuleTextError {}

/// Format a single `Rule R<rule_id>` block from arbitrary raw `.mspec` text
/// (Card F2 — stateless sibling of [`format_rule_by_id`]).
///
/// Unlike [`format_rule_by_id`] (which reads the live `Spec<Linked>` AST out of
/// the already-built corpus and therefore only serves `.mspec` corpus members),
/// this entry point is **stateless**: it parses the `text` argument from scratch
/// and extracts the single rule. That makes it the topology-safe home for the
/// CLI's `spec read <id> R<n>` path, which formats a single rule from
/// already-formatted text rather than a corpus member.
///
/// The function mirrors [`format_text`]'s ASCII-buffer -> `parse_str` pipeline
/// exactly and then routes the parsed AST through
/// `mast_lang_format::format_rule(&ast, RuleId::new(rule_id))`, so for any
/// `(text, rule_id)` pair the returned bytes are byte-identical to what
/// `mast_lang_format::format_rule` produces for the same parsed input. No corpus
/// lookup and no filesystem read happen — the text rides in as an argument,
/// preserving inspect's "never read the filesystem" invariant.
///
/// This is the topology-hiding entry the `mast-schema` `Query.formatRuleText`
/// resolver calls: the schema passes a plain `&str` plus a `u32` rule id and
/// never names a `mast-lang-parser` / `mast-lang-format` / `mast-lang-ast` type.
///
/// Returns [`FormatRuleTextError`] when the input is non-ASCII, the parser
/// reports any error, or no rule with the requested id exists in the parsed
/// text (mirroring `format_rule`'s `None` for an unknown rule or non-mspec AST).
pub fn format_rule_text(
    text: &str,
    rule_id: u32,
) -> std::result::Result<String, FormatRuleTextError> {
    let buf = mast_lang_ast::AsciiBuffer::parse(text.to_string())
        .map_err(|e| FormatRuleTextError::NonAscii(e.to_string()))?;
    // A single rule only exists in an `.mspec`; parse under that kind so the
    // resolver can reject `.march` / `.mtypes` text via the `UnknownRule` arm.
    let (ast, parse_errs) = mast_lang_parser::parse_str(&buf, mast_lang_ast::FileKind::Mspec);
    if !parse_errs.is_empty() {
        let joined = parse_errs
            .iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; ");
        return Err(FormatRuleTextError::Parse(joined));
    }
    mast_lang_format::format_rule(&ast, RuleId::new(rule_id))
        .ok_or(FormatRuleTextError::UnknownRule(rule_id))
}

/// Error returned by [`format_spec_ast`] / [`format_rule_ast`] when the supplied
/// JSON cannot be deserialized into a [`mast_lang_ast::SpecFile`], or when no
/// rule with the requested id exists in the deserialized spec.
///
/// Both helpers accept a JSON-serialized `SpecFile` (an AST that has NO source
/// text, so the text-based [`format_text`] / [`format_rule_text`] entries cannot
/// serve them). Each carries a rendered, single-line human message so the
/// GraphQL resolver can surface a field error without naming a `mast-lang-*` AST
/// type.
#[derive(Debug, Clone)]
pub enum FormatAstError {
    /// The supplied JSON did not deserialize into a `SpecFile`. The string is
    /// the rendered `serde_json` error.
    Deserialize(String),
    /// The spec deserialized cleanly but carried no rule with the requested id.
    /// Carries the requested id.
    UnknownRule(u32),
}

impl std::fmt::Display for FormatAstError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FormatAstError::Deserialize(msg) => write!(f, "deserialize error: {msg}"),
            FormatAstError::UnknownRule(id) => {
                write!(f, "no rule R{id} in the supplied spec AST")
            }
        }
    }
}

impl std::error::Error for FormatAstError {}

/// Format a JSON-serialized [`mast_lang_ast::SpecFile`] to canonical `.mspec`
/// text (Card F6 — narrow-waist stateless AST formatting).
///
/// Unlike [`format_text`] (which parses raw source text) this helper deserializes
/// a `SpecFile` value that has NO source text — a synthesized DRAFT AST (e.g. the
/// markdown-import draft the CLI's `context import` path renders). The CLI
/// serializes the `SpecFile` with `serde_json::to_string`; this helper
/// deserializes it and routes through `mast_lang_format::format_spec`, so the
/// returned bytes are byte-identical to the pre-routing direct
/// `mast_lang_format::format_spec(&sf)` call (F6-pre proved the `Serialize` /
/// `Deserialize` round-trip is format-stable).
///
/// This is the topology-hiding entry the `mast-schema` `Query.formatSpecAst`
/// resolver calls: the schema passes a plain `&str` of JSON and never names a
/// `mast-lang-format` / `mast-lang-ast` type. No corpus lookup and no filesystem
/// read happen.
///
/// Returns [`FormatAstError::Deserialize`] when the JSON does not deserialize
/// into a `SpecFile`.
pub fn format_spec_ast(spec_json: &str) -> std::result::Result<String, FormatAstError> {
    let sf: SpecFile =
        serde_json::from_str(spec_json).map_err(|e| FormatAstError::Deserialize(e.to_string()))?;
    Ok(mast_lang_format::format_spec(&sf))
}

/// Format a single `Rule R<rule_id>` block from a JSON-serialized
/// [`mast_lang_ast::SpecFile`] (Card F6 — sibling of [`format_spec_ast`]).
///
/// The CLI serializes a one-rule `SpecFile` (`SpecFile { rules: vec![rule], .. }`)
/// with `serde_json::to_string`; this helper deserializes it and routes through
/// `mast_lang_format::format_rule(&Ast::Mspec(sf), RuleId::new(rule_id))`, so the
/// returned bytes are byte-identical to the pre-routing direct
/// `mast_lang_format::format_rule` call for the same AST.
///
/// This is the topology-hiding entry the `mast-schema` `Query.formatRuleAst`
/// resolver calls: the schema passes a plain `&str` of JSON plus a `u32` rule id
/// and never names a `mast-lang-format` / `mast-lang-ast` type.
///
/// Returns [`FormatAstError::Deserialize`] when the JSON does not deserialize,
/// or [`FormatAstError::UnknownRule`] when no rule with the requested id exists.
pub fn format_rule_ast(
    spec_json: &str,
    rule_id: u32,
) -> std::result::Result<String, FormatAstError> {
    let sf: SpecFile =
        serde_json::from_str(spec_json).map_err(|e| FormatAstError::Deserialize(e.to_string()))?;
    let ast = mast_lang_ast::Ast::Mspec(sf);
    mast_lang_format::format_rule(&ast, RuleId::new(rule_id))
        .ok_or(FormatAstError::UnknownRule(rule_id))
}

/// Updates the status field in header_fields to keep it in sync with sf.status.
fn update_status_header(sf: &mut SpecFile, new_status: &str) {
    for hf in &mut sf.header_fields {
        if hf.key == "status" {
            hf.value = new_status.to_string();
            return;
        }
    }
}

/// Converts an absolute path to a root-relative slash path.
///
/// Thin wrapper around [`mast_internal_utils::path::rel_slash`] that accepts
/// the legacy `&str` signature used by `scope`'s callers.
fn rel_slash(root: &str, path: &str) -> String {
    mast_internal_utils::path::rel_slash(std::path::Path::new(root), std::path::Path::new(path))
}

/// Normalizes a path to a clean slash form (removes `.`, resolves `..`,
/// strips redundant separators).
///
/// Thin re-export of [`mast_internal_utils::path::clean_slash`].
fn clean_slash(path: &str) -> String {
    mast_internal_utils::path::clean_slash(path)
}

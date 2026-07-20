#![forbid(unsafe_code)]
use crate::{
    facet_select::select_or_exit,
    spec::{load_corpus_for_cli, report_load_issues},
    text_row::render,
    EdgeKind,
};
use mast_store::{CiteRecord, Corpus, FacetSel};
use std::io::Write;

/// R3: closed-set filter for `--kind` on `list symbols`.
#[derive(Clone, Debug, clap::ValueEnum)]
pub enum SymbolKind {
    Ref,
    Target,
    All,
}

impl std::fmt::Display for SymbolKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SymbolKind::Ref => write!(f, "ref"),
            SymbolKind::Target => write!(f, "target"),
            SymbolKind::All => write!(f, "all"),
        }
    }
}

/// Load corpus + report issues. `None` on failure (error already written).
///
/// When the loaded corpus carries linker errors, emit a single stderr warning
/// so read projections (`graph`, `list components|connections|patterns`) flag
/// that their output may materialize unresolved endpoints. stdout stays
/// machine-stable and the exit code is unchanged — refusing to project would be
/// too strict for exploratory use.
fn load_or_exit(root: &str, err: &mut dyn Write) -> Option<Corpus> {
    let (corpus, issues) = load_corpus_for_cli(root, err)?;
    report_load_issues(&issues, err);
    warn_on_link_errors(&corpus, err);
    Some(corpus)
}

/// Emit the shared link-error warning to stderr when the corpus is link-broken.
/// Read projections call this so `graph` / `list …` agree on signaling a
/// corpus whose edges may reference undeclared components.
fn warn_on_link_errors(corpus: &Corpus, err: &mut dyn Write) {
    let n = corpus.link_error_count();
    if n > 0 {
        writeln!(
            err,
            "warning: corpus has {} link error(s); output may include unresolved endpoints",
            n
        )
        .ok();
    }
}

fn render_string_list(items: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    render(items, out, err)
}

/// `--count` short-circuit (recurred 8× pre-M18).
fn maybe_count_emit<T>(items: &[T], count: bool, out: &mut dyn Write) -> Option<i32> {
    if count {
        writeln!(out, "{}", items.len()).ok();
        Some(0)
    } else {
        None
    }
}

/// `select_or_exit + load_or_exit` combined into one `let-else`.
fn select_and_load(
    subcommand: &'static str,
    flags: &[(&'static str, &str)],
    root: &str,
    err: &mut dyn Write,
) -> Option<(FacetSel, Corpus)> {
    let sel = select_or_exit(subcommand, flags, err)?;
    let corpus = load_or_exit(root, err)?;
    Some((sel, corpus))
}

/// `mast list specs` runner.
///
/// Dispatches through `corpus.specs(&sel)` — the mutual-exclusion check
/// on `--status` / `--file` / `--file-prefix` / `--search` stays on
/// `select_or_exit` (returning a `FacetSel`).
#[allow(clippy::too_many_arguments)] // mirrors Go signature
pub fn run_query_specs(
    root: &str,
    status: &str,
    file: &str,
    file_prefix: &str,
    search: &str,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some((sel, corpus)) = select_and_load(
        "query specs",
        &[
            ("--status", status),
            ("--file", file),
            ("--file-prefix", file_prefix),
            ("--search", search),
        ],
        root,
        err,
    ) else {
        return 1;
    };
    let specs = corpus.specs(&sel);
    if let Some(rc) = maybe_count_emit(&specs, count, out) {
        return rc;
    }
    render(&specs, out, err)
}

/// `mast list rules` runner.
pub fn run_query_rules(
    root: &str,
    spec: &str,
    status: &str,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some((sel, corpus)) = select_and_load(
        "query rules",
        &[("--spec", spec), ("--status", status)],
        root,
        err,
    ) else {
        return 1;
    };
    let rules = corpus.rules(&sel);
    if let Some(rc) = maybe_count_emit(&rules, count, out) {
        return rc;
    }
    render(&rules, out, err)
}

/// `mast list refs` runner.
pub fn run_query_refs(
    root: &str,
    spec: &str,
    search: &str,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some((sel, corpus)) = select_and_load(
        "query refs",
        &[("--spec", spec), ("--search", search)],
        root,
        err,
    ) else {
        return 1;
    };
    let refs = corpus.refs(&sel);
    if let Some(rc) = maybe_count_emit(&refs, count, out) {
        return rc;
    }
    render(&refs, out, err)
}

/// `mast list targets` runner.
pub fn run_query_targets(
    root: &str,
    spec: &str,
    search: &str,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some((sel, corpus)) = select_and_load(
        "query targets",
        &[("--spec", spec), ("--search", search)],
        root,
        err,
    ) else {
        return 1;
    };
    let targets = corpus.targets(&sel);
    if let Some(rc) = maybe_count_emit(&targets, count, out) {
        return rc;
    }
    render(&targets, out, err)
}

/// R11/R18: unified graph traversal rooted at a spec ID.
///
/// `edge` selects deps/extends/cites/connects graph.
/// `direction_in` walks inbound edges; otherwise outbound.
/// `depth == 0` means unbounded; `depth > 0` limits to that many hops.
///
/// For `EdgeKind::Connects` the `spec_id` argument is interpreted as a dotted
/// `<domain>.<component>` identifier per lang-march R14 / R21; the output is a
/// sorted list of component IDs rendered as `<domain>.<name>` (cli-api-contract
/// R10 `graph_returns_ids`). Splitting on the LAST `.` keeps multi-segment
/// domain IDs like `arch.user` parseable.
pub fn run_graph_traverse(
    root: &str,
    spec_id: &str,
    edge: &EdgeKind,
    direction_in: bool,
    depth: i32,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some(corpus) = load_or_exit(root, err) else {
        return 1;
    };
    // R14 graph_edge_value / R21 graph_connects_walks_edges: the connects edge
    // walks L6 component nodes, not L7 specs. Resolve the dotted argument and
    // call `connected_components` instead of the L7 spec-rooted paths below.
    // Composes edges use the same pattern (march-typing R7 graph_composes).
    if matches!(edge, EdgeKind::Connects) {
        return run_graph_connects(&corpus, spec_id, direction_in, depth, out, err);
    }
    if matches!(edge, EdgeKind::Composes) {
        return run_graph_composes(&corpus, spec_id, direction_in, depth, out, err);
    }
    if corpus.spec_by_id(spec_id).is_none() {
        writeln!(err, "graph: unknown spec {:?}", spec_id).ok();
        return 1;
    }
    // Direct corpus traversal for Extends/Deps/Cites edges. Bounded
    // traversal uses depth > 0; unbounded uses the zero-depth variants.
    let ids = match (edge, direction_in) {
        (EdgeKind::Extends, true) => {
            if depth > 0 {
                corpus.ancestors_within(spec_id, depth)
            } else {
                corpus.ancestors(spec_id)
            }
        }
        (EdgeKind::Extends, false) => {
            if depth > 0 {
                corpus.descendants_within(spec_id, depth)
            } else {
                corpus.descendants(spec_id)
            }
        }
        (EdgeKind::Deps, true) => {
            if depth > 0 {
                corpus.importers_within(spec_id, depth)
            } else {
                corpus.importers(spec_id)
            }
        }
        (EdgeKind::Deps, false) => {
            if depth > 0 {
                corpus.importees_within(spec_id, depth)
            } else {
                corpus.importees(spec_id)
            }
        }
        (EdgeKind::Cites, true) => {
            if depth > 0 {
                corpus.cites_inbound(spec_id, depth)
            } else {
                corpus.cites_inbound(spec_id, 0)
            }
        }
        (EdgeKind::Cites, false) => {
            if depth > 0 {
                corpus.cites_outbound(spec_id, depth)
            } else {
                corpus.cites_outbound(spec_id, 0)
            }
        }
        (EdgeKind::Connects | EdgeKind::Composes, _) => {
            unreachable!("Connects/Composes handled above")
        }
    };
    render_string_list(&ids, out, err)
}

/// `mast graph <domain>.<component> --edge connects` body (lang-march R14
/// `graph_edge_value`, R21 `graph_connects_walks_edges`,
/// `graph_connects_honors_direction`, `attribute_navigable`).
fn run_graph_connects(
    corpus: &Corpus,
    raw: &str,
    direction_in: bool,
    depth: i32,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    run_graph_component_walk(
        corpus,
        raw,
        direction_in,
        depth,
        Corpus::connected_components,
        out,
        err,
    )
}

/// `mast graph <domain>.<component> --edge composes` body (march-typing R7
/// `graph_composes`).
fn run_graph_composes(
    corpus: &Corpus,
    raw: &str,
    direction_in: bool,
    depth: i32,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    run_graph_component_walk(
        corpus,
        raw,
        direction_in,
        depth,
        Corpus::composes_components,
        out,
        err,
    )
}

/// Shared body for the L6 component-walk `mast graph` arms (`connects`,
/// `composes`). The two surfaces differ only in which `Corpus` walk method
/// expands neighbors, so it is passed in as `walk`.
///
/// Splits the argument on the LAST `.` to support multi-segment domain IDs
/// (e.g. `arch.user`). Invalid input -> R7 `exit_user_error` (1). Unknown
/// component -> same exit code with an "unknown component" message.
fn run_graph_component_walk(
    corpus: &Corpus,
    raw: &str,
    direction_in: bool,
    depth: i32,
    walk: impl Fn(
        &Corpus,
        &mast_store::SpecId,
        &str,
        mast_store::Direction,
        Option<usize>,
    ) -> Vec<mast_store::NodeId>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some(idx) = raw.rfind('.') else {
        writeln!(
            err,
            "graph: expected dotted <domain>.<component>; got {:?}",
            raw
        )
        .ok();
        return 1;
    };
    let (domain, name) = raw.split_at(idx);
    let name = &name[1..]; // strip the leading '.'
    if domain.is_empty() || name.is_empty() {
        writeln!(
            err,
            "graph: expected dotted <domain>.<component>; got {:?}",
            raw
        )
        .ok();
        return 1;
    }
    let domain_spec = mast_store::SpecId::from(domain);
    // Verify the component exists before walking; the walk engine would just
    // return an empty Vec otherwise, masking a typo as "no neighbors".
    let known = corpus
        .components_by_domain(&domain_spec)
        .into_iter()
        .any(|c| c.name == name);
    if !known {
        writeln!(err, "graph: unknown component {:?}", raw).ok();
        return 1;
    }
    let direction = if direction_in {
        mast_store::Direction::Inbound
    } else {
        mast_store::Direction::Outbound
    };
    let depth_opt = if depth > 0 {
        Some(depth as usize)
    } else {
        None
    };
    let nodes = walk(corpus, &domain_spec, name, direction, depth_opt);
    let ids: Vec<String> = nodes
        .into_iter()
        .filter_map(|id| node_id_to_dotted(corpus, id))
        .collect();
    render_string_list(&ids, out, err)
}

/// Render a `NodeId::Child(ChildNodeId::Component(domain, name))` as the
/// canonical `<domain>.<name>` text form. Non-Component `NodeId`s are
/// filtered out (the L6 connects walk only ever yields Component variants).
///
/// An endpoint the walk reaches through an edge but for which no `Component`
/// node exists (a dangling `.march` edge on a link-broken corpus) is rendered
/// `<domain>.<name> (unresolved)` so it is never presented as a real component.
fn node_id_to_dotted(corpus: &Corpus, id: mast_store::NodeId) -> Option<String> {
    match id {
        mast_store::NodeId::Child(mast_store::ChildNodeId::Component(d, n)) => {
            let dotted = format!("{}.{}", d, n);
            if corpus.component_by_id(d.as_str(), &n).is_some() {
                Some(dotted)
            } else {
                Some(format!("{} (unresolved)", dotted))
            }
        }
        _ => None,
    }
}

// ── L6 list dispatchers (lang-march R14 list_subcommands + R21 R*) ───────
//
// One generic Vec-of-record return per subcommand per cli-api-contract R10
// list_returns_records. Each honors `--count` (R9 uniform_count) and emits a
// text rendering via the shared `render` dispatcher.

/// `mast list components [--domain <id>]` — L6 components.
pub fn run_list_components(
    root: &str,
    domain: &str,
    component_type_filter: Option<&str>,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some(corpus) = load_or_exit(root, err) else {
        return 1;
    };
    let mut items = if domain.is_empty() {
        corpus.components()
    } else {
        corpus.components_by_domain(&mast_store::SpecId::from(domain))
    };
    // Apply component_type filter if provided
    if let Some(filter_kind) = component_type_filter {
        items.retain(|item| item.component_kind == *filter_kind);
    }
    if let Some(rc) = maybe_count_emit(&items, count, out) {
        return rc;
    }
    render(&items, out, err)
}

/// Canonical text token for a single edge-debt annotation: `<kind>(<status>)`,
/// mirroring the `.march` source form (e.g. `dep-inversion(pending)`).
fn debt_token(d: &mast_store::ConnectionDebt) -> String {
    format!("{}({})", d.kind, d.status)
}

/// `mast list connections` — L6 connections (every `edge <id>: A -[type]-> B`).
///
/// `--with-debt` filters to connections carrying >=1 edge-debt annotation and
/// surfaces the debt token(s) in each row (mast/3 PR4d).
pub fn run_list_connections(
    root: &str,
    with_debt: bool,
    fmt: &crate::OutputFormat,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some(corpus) = load_or_exit(root, err) else {
        return 1;
    };
    let mut items = corpus.connections();
    if with_debt {
        items.retain(|c| !c.debt.is_empty());
    }
    if let Some(rc) = maybe_count_emit(&items, count, out) {
        return rc;
    }

    if matches!(fmt, crate::OutputFormat::Json) {
        // ConnectionData derives Serialize (debt/has_reason are skipped when
        // empty/false), so the filtered list encodes directly.
        match serde_json::to_string_pretty(&items) {
            Ok(json) => {
                writeln!(out, "{}", json).ok();
                0
            }
            Err(e) => {
                writeln!(err, "Failed to serialize connections to JSON: {}", e).ok();
                1
            }
        }
    } else {
        // Text: when surfacing debt, append a 7th DEBT column with the
        // semicolon-joined debt tokens; otherwise keep the canonical 6-column
        // shape via TextRow.
        if with_debt {
            for c in &items {
                let tokens = c.debt.iter().map(debt_token).collect::<Vec<_>>().join(";");
                let edge_type = c.edge_type.as_deref().unwrap_or("-");
                if writeln!(
                    out,
                    "{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    c.domain_id, c.id, c.from, c.to, edge_type, c.file_path, tokens
                )
                .is_err()
                {
                    return 3;
                }
            }
            0
        } else {
            render(&items, out, err)
        }
    }
}

/// `mast list domains` — L6 domains declared by `.march` files.
pub fn run_list_domains(root: &str, count: bool, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let Some(corpus) = load_or_exit(root, err) else {
        return 1;
    };
    let items = corpus.domains();
    if let Some(rc) = maybe_count_emit(&items, count, out) {
        return rc;
    }
    render(&items, out, err)
}

/// `mast list edge-types` — L6 edge types declared by the project's
/// `.mtypes`.
pub fn run_list_edge_types(
    root: &str,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some(corpus) = load_or_exit(root, err) else {
        return 1;
    };
    let items = corpus.edge_types();
    if let Some(rc) = maybe_count_emit(&items, count, out) {
        return rc;
    }
    render(&items, out, err)
}

/// `mast list component-types` runner.
pub fn run_list_component_types(
    root: &str,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some(corpus) = load_or_exit(root, err) else {
        return 1;
    };
    let items = corpus.component_types();
    if let Some(rc) = maybe_count_emit(&items, count, out) {
        return rc;
    }
    render(&items, out, err)
}

/// `mast list deps` runner.
pub fn run_list_deps(
    root: &str,
    spec: &str,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some((sel, corpus)) = select_and_load("list deps", &[("--spec", spec)], root, err) else {
        return 1;
    };
    let deps = corpus.deps(&sel);
    if let Some(rc) = maybe_count_emit(&deps, count, out) {
        return rc;
    }
    render(&deps, out, err)
}

/// `mast list extends` runner.
pub fn run_list_extends(
    root: &str,
    spec: &str,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some((sel, corpus)) = select_and_load("list extends", &[("--spec", spec)], root, err)
    else {
        return 1;
    };
    let exts = corpus.extends(&sel);
    if let Some(rc) = maybe_count_emit(&exts, count, out) {
        return rc;
    }
    render(&exts, out, err)
}

/// R19: list rule-to-rule citation edges, optionally filtered by citing or target spec/rule.
///
/// `from` restricts to citations declared by the given spec (e.g. "spec-a") or rule ("spec-a.R1").
/// `to` restricts to citations pointing at the given spec or rule.
/// Empty strings mean no filter. The two filters are independent (can be combined).
pub fn run_list_cites(
    root: &str,
    from: &str,
    to: &str,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some(corpus) = load_or_exit(root, err) else {
        return 1;
    };
    let raw: Vec<CiteRecord> = if !from.is_empty() {
        if let Some((spec, rule_id)) = parse_rule_ref(from) {
            corpus.cites_by_rule(spec, rule_id)
        } else {
            corpus.cites_from_spec(from)
        }
    } else if !to.is_empty() {
        if let Some((spec, rule_id)) = parse_rule_ref(to) {
            corpus.rule_cited_by(spec, rule_id)
        } else {
            corpus.cites_to_spec(to)
        }
    } else {
        corpus.all_cites()
    };
    // Apply --to filter after --from load (combined filter case).
    let raw: Vec<CiteRecord> = if !from.is_empty() && !to.is_empty() {
        raw.into_iter()
            .filter(|r| {
                if let Some((spec, rule_id)) = parse_rule_ref(to) {
                    r.target_spec_id.as_str() == spec && r.target_rule_id.get() == rule_id
                } else {
                    r.target_spec_id.as_str() == to
                }
            })
            .collect()
    } else {
        raw
    };
    let pairs: Vec<crate::text_row::CitePairRecord> = raw
        .iter()
        .map(crate::text_row::CitePairRecord::from_cite)
        .collect();
    if let Some(rc) = maybe_count_emit(&pairs, count, out) {
        return rc;
    }
    render(&pairs, out, err)
}

/// Parse a `"spec.Rn"` string into `(spec_id, rule_id)`.
fn parse_rule_ref(s: &str) -> Option<(&str, u32)> {
    let dot_r = s.rfind(".R")?;
    let spec = &s[..dot_r];
    let n: u32 = s[dot_r + 2..].parse().ok()?;
    Some((spec, n))
}

/// A parsed cite reference: a rule (`R<n>`) or a rules-section invariant
/// (`I<n>.name`). Used by `mast describe cited-by`/`cites` to address either
/// citation namespace (mast/3 4c).
enum CiteRef {
    Rule(u32),
    Invariant { id: u32, name: String },
}

/// Parse a cite reference argument: `R<n>` or `I<n>.name`. The `spec` is passed
/// separately, so this parses only the trailing ref token.
fn parse_cite_ref(s: &str) -> Option<CiteRef> {
    if let Some(rest) = s.strip_prefix('R') {
        return rest.parse::<u32>().ok().map(CiteRef::Rule);
    }
    if let Some(rest) = s.strip_prefix('I') {
        let (num, name) = rest.split_once('.')?;
        let id: u32 = num.parse().ok()?;
        if name.is_empty() {
            return None;
        }
        return Some(CiteRef::Invariant {
            id,
            name: name.to_string(),
        });
    }
    None
}

/// Emit a list of `CiteRecord`s as either text rows or a JSON array of
/// `{from, to}` pairs, honoring `--format`.
fn render_cite_pairs(
    raw: &[CiteRecord],
    format: &crate::OutputFormat,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let pairs: Vec<crate::text_row::CitePairRecord> = raw
        .iter()
        .map(crate::text_row::CitePairRecord::from_cite)
        .collect();
    if matches!(format, crate::OutputFormat::Json) {
        let arr: Vec<serde_json::Value> = pairs
            .iter()
            .map(|p| serde_json::json!({ "from": p.from, "to": p.to }))
            .collect();
        match serde_json::to_string(&arr) {
            Ok(s) => {
                writeln!(out, "{s}").ok();
                0
            }
            Err(e) => {
                writeln!(err, "describe cites: json error: {e}").ok();
                1
            }
        }
    } else {
        render(&pairs, out, err)
    }
}

/// `mast describe cited-by <spec> <ref>` runner: rules elsewhere that cite the
/// rule (`R<n>`) or rules-section invariant (`I<n>.name`) named by `<ref>`
/// (cites R20 / mast/3 4c). Honors `--format text|json`.
pub fn run_describe_cited_by_ref(
    root: &str,
    spec: &str,
    cite_ref: &str,
    format: &crate::OutputFormat,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some(parsed) = parse_cite_ref(cite_ref) else {
        writeln!(
            err,
            "describe cited-by: invalid cite reference {cite_ref:?} (expected R<n> or I<n>.name)"
        )
        .ok();
        return 1;
    };
    let Some(corpus) = load_or_exit(root, err) else {
        return 1;
    };
    let raw: Vec<CiteRecord> = match parsed {
        CiteRef::Rule(n) => corpus.rule_cited_by(spec, n),
        CiteRef::Invariant { id, name } => corpus.invariant_cited_by(spec, id, &name),
    };
    render_cite_pairs(&raw, format, out, err)
}

/// `mast describe cites <spec> <ref>` runner: what the rule (`R<n>`) named by
/// `<ref>` cites, including any rules-section invariant targets (cites R20 /
/// mast/3 4c). Honors `--format text|json`.
pub fn run_describe_cites_ref(
    root: &str,
    spec: &str,
    cite_ref: &str,
    format: &crate::OutputFormat,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let rule_id = match parse_cite_ref(cite_ref) {
        Some(CiteRef::Rule(n)) => n,
        _ => {
            writeln!(
                err,
                "describe cites: invalid rule reference {cite_ref:?} (expected R<n>)"
            )
            .ok();
            return 1;
        }
    };
    let Some(corpus) = load_or_exit(root, err) else {
        return 1;
    };
    let raw = corpus.cites_by_rule(spec, rule_id);
    render_cite_pairs(&raw, format, out, err)
}

/// `mast list defines` runner.
pub fn run_query_defines(
    root: &str,
    spec: &str,
    name: &str,
    search: &str,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some((sel, corpus)) = select_and_load(
        "query defines",
        &[("--spec", spec), ("--name", name), ("--search", search)],
        root,
        err,
    ) else {
        return 1;
    };
    let defs = corpus.defines(&sel);
    if let Some(rc) = maybe_count_emit(&defs, count, out) {
        return rc;
    }
    render(&defs, out, err)
}

/// `mast list invariants` runner.
pub fn run_query_invariants(
    root: &str,
    spec: &str,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some((sel, corpus)) = select_and_load("query invariants", &[("--spec", spec)], root, err)
    else {
        return 1;
    };
    let invs = corpus.invariants(&sel);
    if let Some(rc) = maybe_count_emit(&invs, count, out) {
        return rc;
    }
    render(&invs, out, err)
}

/// Mirrors Go's RunQuerySymbols.
///
/// R10 list_returns_records / no_morphing: always returns Vec<JsonSymbol>
/// regardless of which filter flags are present. Previously --name and
/// --prefix returned Vec<String> (spec IDs), which violated the shape
/// invariant — they now filter the symbol records in place.
#[allow(clippy::too_many_arguments)]
pub fn run_query_symbols(
    root: &str,
    name: &str,
    prefix: &str,
    search: &str,
    kind: SymbolKind,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some(corpus) = load_or_exit(root, err) else {
        return 1;
    };
    let sel = if !search.is_empty() {
        FacetSel::Search(search.to_string())
    } else {
        FacetSel::All
    };
    let refs = corpus.refs(&sel);
    let targets = corpus.targets(&sel);
    let include_refs = matches!(kind, SymbolKind::Ref | SymbolKind::All);
    let include_targets = matches!(kind, SymbolKind::Target | SymbolKind::All);
    let mut arr: Vec<crate::text_row::JsonSymbol> = Vec::with_capacity(refs.len() + targets.len());
    if include_refs {
        for r in &refs {
            if !name.is_empty() && r.symbol != name {
                continue;
            }
            if !prefix.is_empty() && !r.symbol.starts_with(prefix) {
                continue;
            }
            arr.push(crate::text_row::JsonSymbol {
                spec_id: r.spec_id.as_str(),
                symbol: &r.symbol,
                kind: "ref",
                file_path: &r.file_path,
            });
        }
    }
    if include_targets {
        for t in &targets {
            if !name.is_empty() && t.symbol != name {
                continue;
            }
            if !prefix.is_empty() && !t.symbol.starts_with(prefix) {
                continue;
            }
            arr.push(crate::text_row::JsonSymbol {
                spec_id: t.spec_id.as_str(),
                symbol: &t.symbol,
                kind: "target",
                file_path: &t.file_path,
            });
        }
    }
    if let Some(rc) = maybe_count_emit(&arr, count, out) {
        return rc;
    }
    render(&arr, out, err)
}

/// `mast describe cited-by` runner.
pub fn run_query_cited_by(root: &str, name: &str, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let Some(corpus) = load_or_exit(root, err) else {
        return 1;
    };
    let specs = corpus.cited_by(name);
    render_string_list(&specs, out, err)
}

/// `mast describe stats` runner.
pub fn run_query_stats(root: &str, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let Some(corpus) = load_or_exit(root, err) else {
        return 1;
    };
    let stats = corpus.stats();
    writeln!(out, "specs: {}", stats.spec_count).ok();
    let mut specs_by_status: Vec<(&str, usize)> = stats
        .specs_by_status
        .iter()
        .map(|(k, v)| (k.as_str(), *v))
        .collect();
    specs_by_status.sort_by(|a, b| a.0.cmp(b.0));
    for (k, v) in &specs_by_status {
        writeln!(out, "  {}: {}", k, v).ok();
    }
    writeln!(out, "rules: {}", stats.rule_count).ok();
    let mut rules_by_status: Vec<(&str, usize)> = stats
        .rules_by_status
        .iter()
        .map(|(k, v)| (k.as_str(), *v))
        .collect();
    rules_by_status.sort_by(|a, b| a.0.cmp(b.0));
    for (k, v) in &rules_by_status {
        writeln!(out, "  {}: {}", k, v).ok();
    }
    writeln!(out, "refs: {}", stats.ref_count).ok();
    writeln!(out, "targets: {}", stats.target_count).ok();
    writeln!(out, "deps: {}", stats.dep_count).ok();
    writeln!(out, "defines: {}", stats.def_count).ok();
    writeln!(out, "invariants: {}", stats.inv_count).ok();

    // Governance summary — the single `Corpus::governance_stats` facet sums the
    // per-constitution rollups and deduplicates governed specs (data-plane
    // single-home rule; no rollup arithmetic in the CLI body).
    let gov = corpus.governance_stats();

    writeln!(out, "governance:").ok();
    writeln!(out, "  constitutions: {}", gov.constitutions).ok();
    writeln!(out, "  governed_specs: {}", gov.governed_specs).ok();
    writeln!(out, "  governed_specs_raw: {}", gov.governed_specs_raw).ok();
    writeln!(out, "  compliance:").ok();
    writeln!(out, "    certified: {}", gov.certified).ok();
    writeln!(out, "    pending: {}", gov.pending).ok();
    writeln!(out, "    waived: {}", gov.waived).ok();

    0
}

/// `mast describe inbound <spec-id>` runner.
pub fn run_query_inbound(
    root: &str,
    spec_id: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some(corpus) = load_or_exit(root, err) else {
        return 1;
    };
    let spec = match corpus.spec_by_id(spec_id) {
        None => {
            writeln!(err, "describe inbound: unknown spec {:?}", spec_id).ok();
            return 1;
        }
        Some(s) => s,
    };
    let rule_count = spec.rule_count;
    let inb = mast_inspect::inbound(spec_id, &corpus);
    writeln!(
        out,
        "{}\t{:?}\tstatus={}\tv{}\trules={}\n",
        spec.spec_id,
        spec.title,
        spec.status.as_str(),
        spec.version,
        rule_count
    )
    .ok();
    write_id_list(out, "Depended on by:", &inb.depended_on_by);
    writeln!(out).ok();
    write_id_list(out, "Extended by:", &inb.extended_by);
    writeln!(out).ok();
    // Sort HashMap keys for deterministic output.
    let mut shared_targets: Vec<(String, Vec<String>)> = inb.shared_targets.into_iter().collect();
    shared_targets.sort_by(|a, b| a.0.cmp(&b.0));
    write_file_id_pairs(out, "Shares targets with:", &shared_targets);
    writeln!(out).ok();
    let mut referenced_by: Vec<(String, Vec<String>)> = inb.referenced_by.into_iter().collect();
    referenced_by.sort_by(|a, b| a.0.cmp(&b.0));
    write_file_id_pairs(out, "Referenced by:", &referenced_by);
    writeln!(out).ok();
    write_cite_list(out, "Cited by:", &inb.cited_by);
    0
}

fn write_id_list(out: &mut dyn Write, header: &str, ids: &[String]) {
    writeln!(out, "{}", header).ok();
    if ids.is_empty() {
        writeln!(out, "  (none)").ok();
    } else {
        for id in ids {
            writeln!(out, "  {}", id).ok();
        }
    }
}

/// Renders a sorted `Vec<(file_path, spec_ids)>` for the
/// `Shares targets with:` and `Referenced by:` sections of
/// `mast describe inbound`.
fn write_file_id_pairs(out: &mut dyn Write, header: &str, m: &[(String, Vec<String>)]) {
    writeln!(out, "{}", header).ok();
    if m.is_empty() {
        writeln!(out, "  (none)").ok();
    } else {
        for (path, ids) in m {
            writeln!(out, "  {}: {}", path, ids.join(", ")).ok();
        }
    }
}

fn write_cite_list(out: &mut dyn Write, header: &str, cites: &[CiteRecord]) {
    writeln!(out, "{}", header).ok();
    if cites.is_empty() {
        writeln!(out, "  (none)").ok();
    } else {
        for r in cites {
            // The target label tracks the cite kind: rule cites point at
            // `R<n>`; invariant cites (mast/3 4c) point at `I<n>.name`.
            let target = match &r.target_kind {
                mast_store::CiteTargetKind::Rule => format!("R{}", r.target_rule_id.get()),
                mast_store::CiteTargetKind::Invariant { name } => {
                    format!("I{}.{}", r.target_rule_id.get(), name)
                }
            };
            writeln!(
                out,
                "  {}.R{} -> {}",
                r.citing_spec_id.as_str(),
                r.citing_rule_id.get(),
                target
            )
            .ok();
        }
    }
}

/// Convert a PatternKind debug string to kebab-case for matching.
fn kind_to_kebab_case(kind: &mast_inspect::PatternKind) -> String {
    let debug_str = format!("{:?}", kind);
    let mut result = String::new();
    for c in debug_str.chars() {
        if c.is_uppercase() && !result.is_empty() {
            result.push('-');
            result.extend(c.to_lowercase());
        } else {
            result.push(c.to_lowercase().next().unwrap_or(c));
        }
    }
    result
}

/// `mast list patterns` runner.
pub fn run_list_patterns(
    root: &str,
    kind: &str,
    format: &crate::PatternFormat,
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let corpus = match load_or_exit(root, err) {
        Some(c) => c,
        None => return 1,
    };

    let mut matches = mast_inspect::patterns::detect_all(&corpus);

    // Filter by kind if provided
    if !kind.is_empty() {
        matches.retain(|m| {
            let pattern_kind_str = kind_to_kebab_case(&m.kind);
            pattern_kind_str == kind
                || pattern_kind_str.contains(&format!("-{}", kind))
                || kind.contains(&pattern_kind_str)
        });
    }

    if count {
        writeln!(out, "{}", matches.len()).ok();
        return 0;
    }

    match format {
        crate::PatternFormat::Json => match serde_json::to_string(&matches) {
            Ok(json) => {
                writeln!(out, "{}", json).ok();
                0
            }
            Err(e) => {
                writeln!(err, "Failed to serialize patterns to JSON: {}", e).ok();
                1
            }
        },
        crate::PatternFormat::Text => {
            for m in matches {
                let pattern_kind_str = kind_to_kebab_case(&m.kind);
                writeln!(out, "{}\t{}", pattern_kind_str, m.summary).ok();
            }
            0
        }
    }
}

// ─── governance query ─────────────────────────────────────────────────────────

/// `mast list constitutions` runner — gov-cli R1–R3.
///
/// Returns every spec with `kind: constitution` in the corpus as a list of
/// records with columns CONSTITUTION, STATUS, TIERS, CERTIFIED, CERTIFYING, UNCLAIMED.
pub fn run_list_constitutions(
    root: &str,
    fmt: &crate::OutputFormat,
    count: bool,
    out: &mut dyn Write,
    _err: &mut dyn Write,
) -> i32 {
    let Some(corpus) = load_or_exit(root, _err) else {
        return 1;
    };

    let constitutions = corpus.constitutions();

    if count {
        writeln!(out, "{}", constitutions.len()).ok();
        return 0;
    }

    // Build records from Corpus facets (data-plane invariant: never raw SpecGraph).
    struct ConstitutionRecord {
        id: String,
        status: String,
        tiers: String,
        certified: String,
        certifying: String,
        unclaimed: String,
    }

    let records: Vec<ConstitutionRecord> = constitutions
        .iter()
        .map(|c_spec| {
            let id = c_spec.spec_id.as_str();
            let status_str = c_spec.status.as_str().to_string();
            let is_draft = matches!(c_spec.status, mast_lang_ast::Lifecycle::Draft);

            // Tier names in document order from Corpus
            let tier_names = corpus.tier_names_for(&c_spec.spec_id);
            let tiers_str = tier_names.join(", ");

            if is_draft {
                return ConstitutionRecord {
                    id: id.to_string(),
                    status: status_str,
                    tiers: tiers_str,
                    certified: "-".to_string(),
                    certifying: "-".to_string(),
                    unclaimed: "-".to_string(),
                };
            }

            // Single source of truth: the per-constitution rollup facet. No
            // rollup arithmetic in the CLI body (cli/AGENTS.md "no facet logic
            // in cli").
            let rollup = corpus.constitution_compliance(&c_spec.spec_id);
            let total_enforcing = rollup.governed;

            ConstitutionRecord {
                id: id.to_string(),
                status: status_str,
                tiers: tiers_str,
                certified: format!("{}/{}", rollup.certified, total_enforcing),
                certifying: format!("{}/{}", rollup.certifying, total_enforcing),
                unclaimed: format!("{}/{}", rollup.unclaimed, total_enforcing),
            }
        })
        .collect();

    if matches!(fmt, crate::OutputFormat::Json) {
        let arr: Vec<serde_json::Value> = records
            .iter()
            .map(|r| {
                serde_json::json!({
                    "constitution": r.id,
                    "status": r.status,
                    "tiers": r.tiers,
                    "certified": r.certified,
                    "certifying": r.certifying,
                    "unclaimed": r.unclaimed,
                })
            })
            .collect();
        writeln!(
            out,
            "{}",
            serde_json::to_string_pretty(&arr).unwrap_or_default()
        )
        .ok();
        return 0;
    }

    // Text format
    writeln!(
        out,
        "CONSTITUTION\tSTATUS\tTIERS\tCERTIFIED\tCERTIFYING\tUNCLAIMED"
    )
    .ok();
    for r in &records {
        writeln!(
            out,
            "{}\t{}\t{}\t{}\t{}\t{}",
            r.id, r.status, r.tiers, r.certified, r.certifying, r.unclaimed
        )
        .ok();
    }
    0
}

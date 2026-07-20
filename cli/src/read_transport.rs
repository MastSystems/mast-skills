#![forbid(unsafe_code)]

//! Read-path transport seam (ADR-009 Lane U / ADR-009-A1 Phase 2).
//!
//! GraphQL is the single query layer for every read subcommand, and after
//! ADR-009-A1 Phase 2 every read executes IN-PROCESS (presentation-layer v3
//! `read_dispatch`). There is no `--endpoint` and no daemon dispatch:
//!
//! - [`ReadTransport::InProcess`]: the query runs against an in-memory `Corpus`
//!   via `mast_schema`'s synchronous executor. The `mast-cli` library stays
//!   schema-free (and tokio-free): the executor is *injected* as the
//!   [`InProcessExec`] callback from `cmd/mast`, exactly like `serve_handler` /
//!   `schema_dump_handler` in [`crate::run_with_handlers`].
//!
//! The transport hands back the GraphQL `Response`'s `data` object as a
//! `serde_json::Value`, so one renderer per response shape (e.g.
//! [`render_list_specs`]) drives the output.

use std::io::Write;

use crate::safe_text::SafeText;

/// In-process GraphQL executor, injected by `cmd/mast` (which links
/// `mast-schema`). Given a GraphQL query string, JSON variables, and the
/// project root, it loads the corpus, runs `mast_schema::execute_sync`, and
/// returns the GraphQL response `data` object (or an error string).
///
/// The `mast-cli` library *defines* this type but supplies no
/// implementation — keeping the async-graphql closure off the library's
/// dependency graph.
pub type InProcessExec<'a> =
    dyn Fn(&str, serde_json::Value, &str) -> Result<serde_json::Value, String> + 'a;

/// Corpus-free in-process GraphQL executor, injected by `cmd/mast` (which links
/// `mast-schema`). Given a GraphQL query string and JSON variables — but *no*
/// project root — it builds the schema and runs
/// `mast_schema::execute_sync_stateless` (no `.data(corpus)` injection),
/// returning the GraphQL response `data` object (or an error string).
///
/// This is the seam for *stateless* read queries — `formatText` /
/// `formatRuleText` — which re-parse raw text passed as arguments and never
/// touch the corpus. It takes no `root` because, unlike [`InProcessExec`], it
/// deliberately does NOT load the corpus from disk: that eager load is exactly
/// what makes [`InProcessExec`] `Err` against a path with no resolvable
/// `mast.toml`, which would regress the corpus-free format paths
/// (`lint fmt <file>`, `lint ci` Phase-1) from a clean exit-0 format to an
/// exit-2 corpus-load error (cli-api-contract R24 `NoConfigFound` fallback).
///
/// Like [`InProcessExec`], the `mast-cli` library *defines* this type but
/// supplies no real implementation — the async-graphql closure stays off the
/// library's dependency graph (injected from `cmd/mast`).
pub type StatelessExec<'a> =
    dyn Fn(&str, serde_json::Value) -> Result<serde_json::Value, String> + 'a;

/// The read transport for a single read-subcommand invocation. ADR-009-A1
/// Phase 2: in-process execution is the sole transport.
pub(crate) enum ReadTransport<'a> {
    /// Run the query in-process via the injected executor callback.
    InProcess {
        exec: &'a InProcessExec<'a>,
        root: &'a str,
    },
}

impl ReadTransport<'_> {
    /// Execute `query` with `vars`, returning the GraphQL `data` object.
    ///
    /// The result is a `serde_json::Value` that is the contents of the GraphQL
    /// response's `data` field. GraphQL-level errors surface as `Err(message)`.
    pub(crate) fn query(
        &self,
        query: &str,
        vars: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        match self {
            ReadTransport::InProcess { exec, root } => exec(query, vars, root),
        }
    }
}

// ── Renderers (one per response shape) ───────────────────────────────────
//
// A renderer consumes the GraphQL `data` object and produces the exact byte
// sequence the historical direct-Corpus path emitted. Both transports feed
// the *same* renderer, so byte-parity is structural rather than asserted
// per-transport.

/// Map a GraphQL `Lifecycle` enum value (async-graphql serializes enums as
/// SCREAMING_SNAKE_CASE, e.g. `"ACTIVE"`) to the lowercase status string the
/// CLI text wire shape uses (`"active"`). Mirrors `Lifecycle::as_str` on the
/// data-plane side and the daemon path's `lifecycle_str`.
fn lifecycle_str(raw: &str) -> &'static str {
    match raw {
        "UNSET" => "unset",
        "DRAFT" => "draft",
        "PENDING" => "pending",
        "QUEUED" => "queued",
        "ACTIVE" => "active",
        "AMENDED" => "amended",
        "RETIRED" => "retired",
        _ => "unknown",
    }
}

/// Render the `listSpecs` GraphQL response into the `mast list specs` text
/// (or `--count`) wire shape. Used by *both* transports.
///
/// Text shape (byte-identical to `text_row::TextRow for SpecRecord`):
/// `{id}\t{title}\tstatus={status}\tv{version}\trules={ruleCount}\n`.
pub(crate) fn render_list_specs(data: &serde_json::Value, count: bool) -> String {
    let specs = data
        .get("listSpecs")
        .and_then(|v| v.as_array())
        .map(|v| v.as_slice())
        .unwrap_or(&[]);

    if count {
        return format!("{}\n", specs.len());
    }

    let mut buf = Vec::new();
    for s in specs {
        let id = s.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let title = s.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let status = s.get("status").and_then(|v| v.as_str()).unwrap_or("UNSET");
        let version = s.get("version").and_then(|v| v.as_i64()).unwrap_or(0);
        let rule_count = s.get("ruleCount").and_then(|v| v.as_i64()).unwrap_or(0);
        // `id` is a constrained identifier (passes through unwrapped); the
        // title is free-form and goes through SafeText, matching the
        // direct-Corpus `SpecRecord` render.
        let _ = writeln!(
            buf,
            "{}\t{}\tstatus={}\tv{}\trules={}",
            id,
            SafeText(title),
            lifecycle_str(status),
            version,
            rule_count
        );
    }
    String::from_utf8(buf).unwrap_or_default()
}

// ── JSON field accessors ─────────────────────────────────────────────────
//
// The GraphQL `data` object is a `serde_json::Value`. These thin helpers keep
// each renderer's body free of `.get(...).and_then(...).unwrap_or(...)` noise.

/// Borrow `data.<root>` as a slice of objects (empty on absence / wrong type).
fn rows<'a>(data: &'a serde_json::Value, root: &str) -> &'a [serde_json::Value] {
    data.get(root)
        .and_then(|v| v.as_array())
        .map(|v| v.as_slice())
        .unwrap_or(&[])
}

fn s<'a>(v: &'a serde_json::Value, key: &str) -> &'a str {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("")
}

fn i(v: &serde_json::Value, key: &str) -> i64 {
    v.get(key).and_then(|x| x.as_i64()).unwrap_or(0)
}

/// `--count` short-circuit: render the row count as its own line.
fn count_line(n: usize) -> String {
    format!("{}\n", n)
}

// ── Renderers for the remaining `list` subcommands (ADR-009 Lane U / U1) ──
//
// Each consumes the GraphQL `data` object and reproduces the exact bytes the
// historical direct-Corpus `text_row::TextRow` impl (or hand-rolled body)
// emitted. SafeText wraps the same free-form fields the oracle wraps; spec IDs
// and numeric fields pass through unwrapped.

/// `mast list rules` — `{specId}\tR{ruleId}\tstatus={status}\tconstraints={n}`.
/// `rows_key` is `listRules` (global) or, for the spec-scoped path, the caller
/// pre-normalizes the `spec.rules` array under the same `listRules` key with an
/// injected `specId`.
pub(crate) fn render_list_rules(data: &serde_json::Value, count: bool) -> String {
    let items = rows(data, "listRules");
    if count {
        return count_line(items.len());
    }
    let mut buf = Vec::new();
    for r in items {
        let _ = writeln!(
            buf,
            "{}\tR{}\tstatus={}\tconstraints={}",
            s(r, "specId"),
            i(r, "ruleId"),
            lifecycle_str(s(r, "status")),
            i(r, "constraintCount")
        );
    }
    String::from_utf8(buf).unwrap_or_default()
}

/// Shared renderer for `list refs` / `list targets`:
/// `{specId}\t${symbol}\t{filePath}`. `root` selects `listRefs`/`listTargets`.
pub(crate) fn render_symbol_table(data: &serde_json::Value, root: &str, count: bool) -> String {
    let items = rows(data, root);
    if count {
        return count_line(items.len());
    }
    let mut buf = Vec::new();
    for r in items {
        let _ = writeln!(
            buf,
            "{}\t${}\t{}",
            s(r, "specId"),
            SafeText(s(r, "symbol")),
            SafeText(s(r, "filePath"))
        );
    }
    String::from_utf8(buf).unwrap_or_default()
}

/// `mast list defines` — `{specId}\t{key}: {value}`.
pub(crate) fn render_list_defines(data: &serde_json::Value, count: bool) -> String {
    let items = rows(data, "listDefines");
    if count {
        return count_line(items.len());
    }
    let mut buf = Vec::new();
    for r in items {
        let _ = writeln!(
            buf,
            "{}\t{}: {}",
            s(r, "specId"),
            SafeText(s(r, "key")),
            SafeText(s(r, "value"))
        );
    }
    String::from_utf8(buf).unwrap_or_default()
}

/// `mast list invariants` — `{specId}\t{value}`.
pub(crate) fn render_list_invariants(data: &serde_json::Value, count: bool) -> String {
    let items = rows(data, "listInvariants");
    if count {
        return count_line(items.len());
    }
    let mut buf = Vec::new();
    for r in items {
        let _ = writeln!(buf, "{}\t{}", s(r, "specId"), SafeText(s(r, "value")));
    }
    String::from_utf8(buf).unwrap_or_default()
}

/// `mast list deps` — `{importer}\t→\t{imported}\t>={minVersion}`.
pub(crate) fn render_list_deps(data: &serde_json::Value, count: bool) -> String {
    let items = rows(data, "listDeps");
    if count {
        return count_line(items.len());
    }
    let mut buf = Vec::new();
    for r in items {
        let _ = writeln!(
            buf,
            "{}\t\u{2192}\t{}\t>={}",
            s(r, "importer"),
            s(r, "imported"),
            i(r, "minVersion")
        );
    }
    String::from_utf8(buf).unwrap_or_default()
}

/// `mast list extends` — `{child}\textends\t{parent}`.
pub(crate) fn render_list_extends(data: &serde_json::Value, count: bool) -> String {
    let items = rows(data, "listExtends");
    if count {
        return count_line(items.len());
    }
    let mut buf = Vec::new();
    for r in items {
        let _ = writeln!(buf, "{}\textends\t{}", s(r, "child"), s(r, "parent"));
    }
    String::from_utf8(buf).unwrap_or_default()
}

/// `mast list cites` — `{citingSpec}.R{citingRule}\t→\t{targetSpec}.R{targetRule}`.
/// The caller applies `--from` / `--to` filtering to the row set before
/// rendering. The GraphQL `Cite` object exposes only the rule-form target
/// (no invariant-target kind), so invariant-targeted cites render in `R`-form;
/// see the U1 report's STOP note.
pub(crate) fn render_list_cites(data: &serde_json::Value, count: bool) -> String {
    let items = rows(data, "cites");
    if count {
        return count_line(items.len());
    }
    let mut buf = Vec::new();
    for r in items {
        let _ = writeln!(
            buf,
            "{}.R{}\t\u{2192}\t{}.R{}",
            s(r, "citingSpec"),
            i(r, "citingRule"),
            s(r, "targetSpec"),
            i(r, "targetRule")
        );
    }
    String::from_utf8(buf).unwrap_or_default()
}

/// A pending rules-section invariant projected from the GraphQL `invariants`
/// field: `(specId, invId, label)` where `label` is the canonical `I<n>[.name]`
/// form. Mirrors `mast_inspect::PendingInvariant`.
struct PendingInv<'a> {
    spec_id: &'a str,
    inv_id: i64,
    label: String,
}

/// Extract every `[pending]` invariant from the GraphQL `invariants` array,
/// sorted by `(specId, invId)` — the same order the direct-Corpus oracle
/// (`run_inspect_pending`, walking lex-sorted specs then invId-ascending)
/// emits, so both transports stay in byte-parity. GraphQL serializes the
/// `Lifecycle` enum as SCREAMING_SNAKE, so the chip filter matches `"PENDING"`.
/// Legacy preamble entries carry `UNSET` and are excluded.
fn pending_invariants_from_gql(data: &serde_json::Value) -> Vec<PendingInv<'_>> {
    let mut invs: Vec<PendingInv<'_>> = rows(data, "invariants")
        .iter()
        .filter(|r| s(r, "status") == "PENDING")
        .map(|r| {
            let inv_id = i(r, "invId");
            let name = r.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let label = if name.is_empty() {
                format!("I{}", inv_id)
            } else {
                format!("I{}.{}", inv_id, name)
            };
            PendingInv {
                spec_id: s(r, "specId"),
                inv_id,
                label,
            }
        })
        .collect();
    invs.sort_by(|a, b| a.spec_id.cmp(b.spec_id).then(a.inv_id.cmp(&b.inv_id)));
    invs
}

/// `mast list pending` — `{specId}#R{ruleId}` for pending rules, then
/// `{specId}#I{invId}[.name]` for pending rules-section invariants. The caller
/// filters both row sets to the requested spec IDs before rendering.
pub(crate) fn render_list_pending(data: &serde_json::Value, count: bool) -> String {
    let items = rows(data, "pendingRules");
    let invs = pending_invariants_from_gql(data);
    if count {
        return count_line(items.len() + invs.len());
    }
    let mut buf = Vec::new();
    for r in items {
        let _ = writeln!(buf, "{}#R{}", s(r, "specId"), i(r, "ruleId"));
    }
    for inv in &invs {
        let _ = writeln!(buf, "{}#{}", inv.spec_id, inv.label);
    }
    String::from_utf8(buf).unwrap_or_default()
}

/// Render the `scope` GraphQL response into the `mast list scope` text shape
/// (ADR-009 Lane U / US-scope). Byte-identical to the direct-Corpus
/// `run_inspect_scope` → `TextRow for ScopeEntry` path: one
/// `{specId}\t{reason}\t{path}` line per entry (the path wrapped in `SafeText`,
/// matching the oracle). `count` mode prints just the row count. Row order is
/// the GraphQL `scope` resolver order, which is `SpecId`-sorted by the catalog
/// entry — the same order the oracle emits.
pub(crate) fn render_list_scope(data: &serde_json::Value, count: bool) -> String {
    let items = rows(data, "scope");
    if count {
        return count_line(items.len());
    }
    let mut buf = Vec::new();
    for e in items {
        let _ = writeln!(
            buf,
            "{}\t{}\t{}",
            s(e, "specId"),
            s(e, "reason"),
            SafeText(s(e, "path"))
        );
    }
    String::from_utf8(buf).unwrap_or_default()
}

/// One synthesized `list symbols` row: refs and targets merged with a `kind`
/// discriminator column. Built by the caller from `listRefs` + `listTargets`.
pub(crate) struct SymbolRow {
    pub spec_id: String,
    pub kind: &'static str,
    pub symbol: String,
    pub file_path: String,
}

/// `mast list symbols` — `{specId}\t{kind}\t${symbol}\t{filePath}`.
pub(crate) fn render_list_symbols(rows: &[SymbolRow], count: bool) -> String {
    if count {
        return count_line(rows.len());
    }
    let mut buf = Vec::new();
    for r in rows {
        let _ = writeln!(
            buf,
            "{}\t{}\t${}\t{}",
            r.spec_id,
            r.kind,
            SafeText(&r.symbol),
            SafeText(&r.file_path)
        );
    }
    String::from_utf8(buf).unwrap_or_default()
}

/// `mast list components` — `{domain}\t{name}\t{kind}\t{ports|-}\t{filePath}`.
/// The caller applies `--domain` / `--type` filtering before rendering.
pub(crate) fn render_list_components(items: &[serde_json::Value], count: bool) -> String {
    if count {
        return count_line(items.len());
    }
    let mut buf = Vec::new();
    for r in items {
        let ports_vec: Vec<&str> = r
            .get("ports")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str()).collect())
            .unwrap_or_default();
        let ports = ports_vec.join(",");
        let ports_str = if ports.is_empty() { "-" } else { &ports };
        let _ = writeln!(
            buf,
            "{}\t{}\t{}\t{}\t{}",
            s(r, "domain"),
            SafeText(s(r, "name")),
            SafeText(s(r, "componentKind")),
            SafeText(ports_str),
            SafeText(s(r, "filePath"))
        );
    }
    String::from_utf8(buf).unwrap_or_default()
}

/// `mast list connections` text shape. The caller pre-filters (`--with-debt`)
/// and pre-sorts the row set. With `with_debt`, a 7th DEBT column of
/// `{kind}({status})` tokens joined by `;` is appended (component IDs are
/// shortened to their last `/` segment, matching the direct-Corpus path).
pub(crate) fn render_list_connections(
    items: &[serde_json::Value],
    with_debt: bool,
    count: bool,
) -> String {
    if count {
        return count_line(items.len());
    }
    let mut buf = Vec::new();
    for r in items {
        let edge_type = r.get("edgeType").and_then(|v| v.as_str()).unwrap_or("-");
        let from_full = s(r, "fromComponent");
        let to_full = s(r, "toComponent");
        let from_short = from_full
            .rsplit_once('/')
            .map(|(_, n)| n)
            .unwrap_or(from_full);
        let to_short = to_full.rsplit_once('/').map(|(_, n)| n).unwrap_or(to_full);
        if with_debt {
            let tokens = r
                .get("debt")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .map(|d| format!("{}({})", s(d, "kind"), s(d, "status")))
                        .collect::<Vec<_>>()
                        .join(";")
                })
                .unwrap_or_default();
            let _ = writeln!(
                buf,
                "{}\t{}\t{}\t{}\t{}\t{}\t{}",
                s(r, "domain"),
                s(r, "id"),
                from_short,
                to_short,
                edge_type,
                s(r, "filePath"),
                tokens
            );
        } else {
            let _ = writeln!(
                buf,
                "{}\t{}\t{}\t{}\t{}\t{}",
                s(r, "domain"),
                s(r, "id"),
                from_short,
                to_short,
                edge_type,
                s(r, "filePath")
            );
        }
    }
    String::from_utf8(buf).unwrap_or_default()
}

/// `mast list connections --format json` (ADR-009 Lane U / US-A). Reshapes the
/// GraphQL `Connection` objects into the `ConnectionData` serde wire shape
/// (`internal/graph-core`), byte-identical to the direct-Corpus oracle's
/// `serde_json::to_string_pretty(&Vec<ConnectionData>)` plus a trailing newline.
///
/// Field reshape per `Connection`:
///   - `fromComponent`/`toComponent` carry the `"<domain>/<name>"` projection
///     prefix; the wire shape's `from`/`to` are the bare component name, so the
///     leading `"<domain>/"` is stripped (split on the LAST `/`).
///   - `debt` is omitted entirely when empty (`skip_serializing_if = "Vec::is_empty"`).
///   - `has_reason` is omitted when false (`skip_serializing_if = Not::not`).
///   - `edge_type` is `Option<String>` with no skip, so it renders as `null`
///     when absent.
///
/// The caller pre-filters (`--with-debt`) and short-circuits `--count`; this
/// renderer only handles the JSON body. Row order is the GraphQL `connections`
/// resolver order, which equals the oracle's `Corpus::connections()` order
/// (both project the same `Connections` catalog over the same corpus).
pub(crate) fn render_list_connections_json(items: &[serde_json::Value]) -> String {
    // Local mirror of `mast_internal_graph_core::ConnectionData`'s serde wire
    // shape. A derived `Serialize` emits fields in *declaration order* (not the
    // alphabetical order a `serde_json::Map`/BTreeMap would impose), and the
    // `skip_serializing_if` attributes reproduce the oracle's field-omission
    // semantics (`debt` when empty, `has_reason` when false) byte-for-byte.
    #[derive(serde::Serialize)]
    struct DebtWire {
        kind: String,
        status: String,
    }
    #[derive(serde::Serialize)]
    struct ConnWire {
        domain_id: String,
        id: String,
        from: String,
        to: String,
        edge_type: Option<String>,
        file_path: String,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        debt: Vec<DebtWire>,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        has_reason: bool,
    }

    let arr: Vec<ConnWire> = items
        .iter()
        .map(|r| {
            let from_full = s(r, "fromComponent");
            let to_full = s(r, "toComponent");
            let from = from_full
                .rsplit_once('/')
                .map(|(_, n)| n)
                .unwrap_or(from_full);
            let to = to_full.rsplit_once('/').map(|(_, n)| n).unwrap_or(to_full);
            let debt: Vec<DebtWire> = r
                .get("debt")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .map(|d| DebtWire {
                            kind: s(d, "kind").to_string(),
                            status: s(d, "status").to_string(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            ConnWire {
                domain_id: s(r, "domain").to_string(),
                id: s(r, "id").to_string(),
                from: from.to_string(),
                to: to.to_string(),
                edge_type: r
                    .get("edgeType")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                file_path: s(r, "filePath").to_string(),
                debt,
                has_reason: r
                    .get("hasReason")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
            }
        })
        .collect();
    // Oracle: `writeln!(out, "{}", to_string_pretty(&items))` → pretty + '\n'.
    format!(
        "{}\n",
        serde_json::to_string_pretty(&arr).unwrap_or_default()
    )
}

/// `mast list constitutions` (ADR-009 Lane U / US-A), text and JSON. Reshapes
/// the GraphQL `Constitution` objects into the direct-Corpus oracle's record
/// shape (`query::run_list_constitutions`).
///
/// Per-row mapping (oracle parity):
/// - `tiers` = the `tiers[].name` joined by `", "` (document order).
/// - draft status → `certified`/`certifying`/`unclaimed` are all `"-"`.
/// - otherwise `certified = "{certifiedCount}/{governedCount}"`,
///   `certifying = "{pendingCount}/{governedCount}"`,
///   `unclaimed = "{unclaimedCount}/{governedCount}"`. CLI "certifying" maps from
///   GraphQL `pendingCount`, which is the compliance rollup's `certifying`
///   bucket (see `schema/src/gov.rs`).
///
/// Row order is the GraphQL `constitutions` resolver order, which equals the
/// oracle's `Corpus::constitutions()` order.
pub(crate) fn render_list_constitutions(
    data: &serde_json::Value,
    json: bool,
    count: bool,
) -> String {
    let items = rows(data, "constitutions");
    if count {
        return count_line(items.len());
    }

    struct Row {
        id: String,
        status: String,
        tiers: String,
        certified: String,
        certifying: String,
        unclaimed: String,
    }

    let records: Vec<Row> = items
        .iter()
        .map(|c| {
            let id = s(c, "id").to_string();
            // GraphQL `Constitution.status` is already the lowercase
            // `Lifecycle::as_str()` value (e.g. "active"), matching the oracle's
            // `c_spec.status.as_str()` — pass through verbatim (no `lifecycle_str`).
            let status = s(c, "status").to_string();
            let tiers = c
                .get("tiers")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .map(|t| s(t, "name"))
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
            if status == "draft" {
                Row {
                    id,
                    status,
                    tiers,
                    certified: "-".to_string(),
                    certifying: "-".to_string(),
                    unclaimed: "-".to_string(),
                }
            } else {
                let governed = i(c, "governedCount");
                Row {
                    id,
                    status,
                    tiers,
                    certified: format!("{}/{}", i(c, "certifiedCount"), governed),
                    certifying: format!("{}/{}", i(c, "pendingCount"), governed),
                    unclaimed: format!("{}/{}", i(c, "unclaimedCount"), governed),
                }
            }
        })
        .collect();

    if json {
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
        return format!(
            "{}\n",
            serde_json::to_string_pretty(&arr).unwrap_or_default()
        );
    }

    let mut buf = Vec::new();
    let _ = writeln!(
        buf,
        "CONSTITUTION\tSTATUS\tTIERS\tCERTIFIED\tCERTIFYING\tUNCLAIMED"
    );
    for r in &records {
        let _ = writeln!(
            buf,
            "{}\t{}\t{}\t{}\t{}\t{}",
            r.id, r.status, r.tiers, r.certified, r.certifying, r.unclaimed
        );
    }
    String::from_utf8(buf).unwrap_or_default()
}

/// `mast describe governance <domain> --format json` (ADR-009 Lane U / US-A).
/// Reshapes the GraphQL `DomainGovernanceDetail` into the direct-Corpus oracle's
/// JSON shape (`cli/src/inspect.rs::run_describe_governance` json branch).
///
/// The `certified`/`pending`/`waived` JSON keys are arrays of rule IDs (the
/// `RuleIdSet` serde array), mapped by a pure key rename from the GraphQL
/// `certifiedRules`/`pendingRules`/`waivedRules` sorted-int arrays. The caller
/// has confirmed the domain exists (non-null `domainGovernanceDetail`).
pub(crate) fn render_describe_governance_json(
    domain_id: &str,
    detail: &serde_json::Value,
) -> String {
    let int_arr = |e: &serde_json::Value, key: &str| -> Vec<i64> {
        e.get(key)
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_i64()).collect())
            .unwrap_or_default()
    };
    let enforcements: Vec<serde_json::Value> = detail
        .get("enforcements")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .map(|e| {
                    serde_json::json!({
                        "constitution": s(e, "constitutionId"),
                        "tier": s(e, "tierName"),
                        "certified": int_arr(e, "certifiedRules"),
                        "pending": int_arr(e, "pendingRules"),
                        "waived": int_arr(e, "waivedRules"),
                        "status": s(e, "status"),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let str_arr = |key: &str| -> Vec<&str> {
        detail
            .get(key)
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str()).collect())
            .unwrap_or_default()
    };
    let obj = serde_json::json!({
        "domain": domain_id,
        "march_file": s(detail, "marchFile"),
        "roots": str_arr("roots"),
        "enforcements": enforcements,
        "unenforced_active_constitutions": str_arr("unenforcedActiveConstitutions"),
        "governed_spec_count": i(detail, "governedSpecCount"),
    });
    format!(
        "{}\n",
        serde_json::to_string_pretty(&obj).unwrap_or_default()
    )
}

/// `mast list domains` —
/// `{id}\t{title}\tstatus={status}\tv{version}\tcomponents={n}\tedges={n}\t{filePath}`.
pub(crate) fn render_list_domains(data: &serde_json::Value, count: bool) -> String {
    let items = rows(data, "domains");
    if count {
        return count_line(items.len());
    }
    let mut buf = Vec::new();
    for r in items {
        let _ = writeln!(
            buf,
            "{}\t{}\tstatus={}\tv{}\tcomponents={}\tedges={}\t{}",
            s(r, "id"),
            SafeText(s(r, "title")),
            lifecycle_str(s(r, "status")),
            i(r, "version"),
            i(r, "componentCount"),
            i(r, "edgeCount"),
            SafeText(s(r, "filePath"))
        );
    }
    String::from_utf8(buf).unwrap_or_default()
}

/// `mast list edge-types` — `{name}\t{attrs|-}\t{filePath}` where attrs are
/// `{key}={value}` pairs joined by `,`.
pub(crate) fn render_list_edge_types(data: &serde_json::Value, count: bool) -> String {
    let items = rows(data, "edgeTypes");
    if count {
        return count_line(items.len());
    }
    let mut buf = Vec::new();
    for r in items {
        let attrs = r
            .get("attrs")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .map(|x| format!("{}={}", s(x, "key"), s(x, "value")))
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        let attrs_str = if attrs.is_empty() { "-" } else { &attrs };
        let _ = writeln!(
            buf,
            "{}\t{}\t{}",
            SafeText(s(r, "name")),
            SafeText(attrs_str),
            SafeText(s(r, "filePath"))
        );
    }
    String::from_utf8(buf).unwrap_or_default()
}

/// `mast list component-types` — `{name}\t{description|-}\t{filePath}`.
pub(crate) fn render_list_component_types(data: &serde_json::Value, count: bool) -> String {
    let items = rows(data, "componentTypes");
    if count {
        return count_line(items.len());
    }
    let mut buf = Vec::new();
    for r in items {
        // Match the oracle's `description.as_deref().unwrap_or("-")`: only a
        // *null* description becomes `-`; an empty-string description stays "".
        let desc = r.get("description").and_then(|v| v.as_str()).unwrap_or("-");
        let _ = writeln!(
            buf,
            "{}\t{}\t{}",
            SafeText(s(r, "name")),
            SafeText(desc),
            SafeText(s(r, "filePath"))
        );
    }
    String::from_utf8(buf).unwrap_or_default()
}

/// Map a GraphQL `PatternKind` enum value (async-graphql serializes enums as
/// SCREAMING_SNAKE_CASE, e.g. `"CIRCULAR_DEPENDENCY"`) to the kebab-case kind
/// string the CLI wire shape uses (`"circular-dependency"`). Mirrors the
/// daemon path's `pattern_kind_to_kebab` / `gql_enum_to_kebab`: lowercase, then
/// `_` → `-`. (`InspectPatternKind`'s kebab forms are all exactly this
/// transform, so the table-free conversion is byte-faithful.)
fn pattern_kind_kebab(raw: &str) -> String {
    raw.to_ascii_lowercase().replace('_', "-")
}

/// `mast list patterns` (ADR-009 Lane U / US-U, the final read subcommand on
/// the unified GraphQL transport). The caller has already applied `--kind`
/// substring filtering and short-circuited `--count`; this renderer drives the
/// non-count text and JSON bodies over the GraphQL `patterns` field.
///
/// Both transports feed the same renderer, so the in-process and HTTP paths are
/// byte-identical (transport parity). The kind comes off the wire as the
/// async-graphql SCREAMING_SNAKE enum name and is kebab-cased here.
///
/// JSON shape (the deliberately *flat* contract — a simpler, stable record than
/// the retired `#[serde(tag = "shape")]` 17-variant `Participants` union):
/// a compact (`to_string`, not pretty) array of
/// `{kind, participants: [ids], summary, confidence}` objects with a trailing
/// newline. `participants` is the GraphQL `PatternMatch.participants` flat
/// `[String]` of spec/component IDs.
///
/// Text shape: one `{kind}\t{summary}` line per match.
pub(crate) fn render_list_patterns(data: &serde_json::Value, json: bool) -> String {
    let items = rows(data, "patterns");
    if json {
        let arr: Vec<serde_json::Value> = items
            .iter()
            .map(|r| {
                let participants: Vec<&str> = r
                    .get("participants")
                    .and_then(|v| v.as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_str()).collect())
                    .unwrap_or_default();
                serde_json::json!({
                    "kind": pattern_kind_kebab(s(r, "kind")),
                    "participants": participants,
                    "summary": s(r, "summary"),
                    "confidence": r.get("confidence").and_then(|v| v.as_f64()).unwrap_or(0.0),
                })
            })
            .collect();
        return format!("{}\n", serde_json::to_string(&arr).unwrap_or_default());
    }
    let mut buf = Vec::new();
    for r in items {
        let _ = writeln!(
            buf,
            "{}\t{}",
            pattern_kind_kebab(s(r, "kind")),
            s(r, "summary")
        );
    }
    String::from_utf8(buf).unwrap_or_default()
}

/// Filter the GraphQL `patterns` rows by the CLI `--kind` substring rule
/// (matching the direct-Corpus oracle and daemon path: exact, `-{kind}` suffix,
/// or `kind`-contains-kebab), returning the matched count. The kebab kind is
/// computed from the wire enum name. Used for `--count` and to pre-filter the
/// row set before [`render_list_patterns`].
pub(crate) fn filter_patterns_by_kind(data: &serde_json::Value, kind: &str) -> serde_json::Value {
    if kind.is_empty() {
        return data.clone();
    }
    let kept: Vec<serde_json::Value> = rows(data, "patterns")
        .iter()
        .filter(|r| {
            let kebab = pattern_kind_kebab(s(r, "kind"));
            kebab == kind || kebab.contains(&format!("-{}", kind)) || kind.contains(&kebab)
        })
        .cloned()
        .collect();
    serde_json::json!({ "patterns": kept })
}

// ── Renderers for `describe` subcommands (ADR-009 Lane U / U2) ───────────
//
// Each consumes the GraphQL `data` object (from the in-process executor) and
// reproduces the exact bytes the historical direct-Corpus path emitted, so one
// renderer drives the output (structural byte-parity with the oracle).

/// `mast describe stats` — the corpus statistics block, including the
/// governance summary. Status sub-keys are lowercased and sorted, matching the
/// direct-Corpus `run_query_stats` and the daemon path.
pub(crate) fn render_describe_stats(data: &serde_json::Value) -> String {
    let mut buf = Vec::new();
    let stats = data
        .get("stats")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let _ = writeln!(buf, "specs: {}", i(&stats, "specCount"));
    render_status_breakdown(&mut buf, &stats, "specsByStatus");
    let _ = writeln!(buf, "rules: {}", i(&stats, "ruleCount"));
    render_status_breakdown(&mut buf, &stats, "rulesByStatus");
    let _ = writeln!(buf, "refs: {}", i(&stats, "refCount"));
    let _ = writeln!(buf, "targets: {}", i(&stats, "targetCount"));
    let _ = writeln!(buf, "deps: {}", i(&stats, "depCount"));
    let _ = writeln!(buf, "defines: {}", i(&stats, "defCount"));
    let _ = writeln!(buf, "invariants: {}", i(&stats, "invCount"));
    let _ = writeln!(buf, "governance:");
    let _ = writeln!(
        buf,
        "  constitutions: {}",
        i(&stats, "governanceConstitutions")
    );
    let _ = writeln!(
        buf,
        "  governed_specs: {}",
        i(&stats, "governanceGovernedSpecs")
    );
    let _ = writeln!(
        buf,
        "  governed_specs_raw: {}",
        i(&stats, "governanceGovernedSpecsRaw")
    );
    let _ = writeln!(buf, "  compliance:");
    let _ = writeln!(buf, "    certified: {}", i(&stats, "governanceCertified"));
    let _ = writeln!(buf, "    pending: {}", i(&stats, "governancePending"));
    let _ = writeln!(buf, "    waived: {}", i(&stats, "governanceWaived"));
    String::from_utf8(buf).unwrap_or_default()
}

/// Render a `{status, count}` breakdown list (lowercased, sorted by status).
fn render_status_breakdown(buf: &mut Vec<u8>, stats: &serde_json::Value, key: &str) {
    let mut items: Vec<(String, i64)> = rows(stats, key)
        .iter()
        .map(|e| (s(e, "status").to_ascii_lowercase(), i(e, "count")))
        .collect();
    items.sort_by(|a, b| a.0.cmp(&b.0));
    for (st, c) in &items {
        let _ = writeln!(buf, "  {}: {}", st, c);
    }
}

/// `mast describe cited-by <name>` (the Define form, no cite-ref) — one spec
/// ID per line.
pub(crate) fn render_describe_cited_by(data: &serde_json::Value) -> String {
    let mut buf = Vec::new();
    if let Some(arr) = data.get("citedByDefine").and_then(|v| v.as_array()) {
        for id in arr {
            if let Some(s) = id.as_str() {
                let _ = writeln!(buf, "{}", s);
            }
        }
    }
    String::from_utf8(buf).unwrap_or_default()
}

/// `mast describe status <spec-ids...>` — one tab-delimited line per requested
/// spec. The caller has already validated that each ID exists. `full` and
/// `graduate` are computed from the pending-rule AND pending-invariant sets
/// exactly as the direct-Corpus `mast_inspect::status` projection does: a
/// `[pending]` rules-section invariant blocks `full` (and therefore `graduate`)
/// the same way a `[pending]` rule does, and appears in the `pending=[…]` list
/// as its `I<n>[.name]` label after the bare-numeric rule ids.
pub(crate) fn render_describe_status(data: &serde_json::Value, spec_ids: &[String]) -> String {
    let mut buf = Vec::new();
    let specs = rows(data, "specs");
    let pending = rows(data, "pendingRules");
    let pending_invs = pending_invariants_from_gql(data);
    for sid in spec_ids {
        let Some(spec) = specs.iter().find(|s2| s(s2, "id") == sid) else {
            continue;
        };
        let status = lifecycle_str(s(spec, "status"));
        let rule_count = i(spec, "ruleCount");
        let mut pending_ids: Vec<i64> = pending
            .iter()
            .filter(|p| s(p, "specId") == sid)
            .map(|p| i(p, "ruleId"))
            .collect();
        pending_ids.sort_unstable();
        // Invariant labels are already `(specId, invId)`-sorted; keep this spec's.
        let inv_labels: Vec<&str> = pending_invs
            .iter()
            .filter(|iv| iv.spec_id == sid)
            .map(|iv| iv.label.as_str())
            .collect();
        let mut items: Vec<String> = pending_ids.iter().map(|n| n.to_string()).collect();
        items.extend(inv_labels.iter().map(|l| l.to_string()));
        let pending_str = format!("[{}]", items.join(" "));
        let full = pending_ids.is_empty() && inv_labels.is_empty() && rule_count > 0;
        let graduate = full && status == "pending";
        let _ = writeln!(
            buf,
            "{}\tstatus={}\tpending={}\tfull={}\tgraduate={}",
            sid, status, pending_str, full, graduate
        );
    }
    String::from_utf8(buf).unwrap_or_default()
}

/// `mast describe component <domain>.<name>` — the multi-line `key: value`
/// projection. The caller has resolved the component object under `component`.
pub(crate) fn render_describe_component(comp: &serde_json::Value) -> String {
    let mut buf = Vec::new();
    let join_dotted = |key: &str| -> String {
        comp.get(key)
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .map(|c| format!("{}.{}", s(c, "domain"), s(c, "name")))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default()
    };
    let join_str = |key: &str| -> String {
        comp.get(key)
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default()
    };
    let extends = comp.get("extends").and_then(|v| v.as_str()).unwrap_or("");
    let _ = writeln!(buf, "domain_id: {}", s(comp, "domain"));
    let _ = writeln!(buf, "name: {}", s(comp, "name"));
    let _ = writeln!(buf, "component_kind: {}", s(comp, "componentKind"));
    let _ = writeln!(buf, "extends: {}", extends);
    let _ = writeln!(buf, "ports: {}", join_str("ports"));
    let _ = writeln!(buf, "exposes: {}", join_str("exposes"));
    let _ = writeln!(
        buf,
        "inbound_connections: {}",
        join_dotted("inboundConnections")
    );
    let _ = writeln!(
        buf,
        "outbound_connections: {}",
        join_dotted("outboundConnections")
    );
    String::from_utf8(buf).unwrap_or_default()
}

/// `mast describe attached <spec-id>` — the three-line attachment projection.
/// The caller has resolved the spec object under `spec`.
pub(crate) fn render_describe_attached(spec_id: &str, spec: &serde_json::Value) -> String {
    let attached_to: Vec<&str> = spec
        .get("attachedTo")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str()).collect())
        .unwrap_or_default();
    let (source, components) = if !attached_to.is_empty() {
        ("explicit", attached_to.join(", "))
    } else {
        let comps = spec
            .get("attachedComponents")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .map(|c| format!("{}.{}", s(c, "domain"), s(c, "name")))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        ("implicit", comps)
    };
    let mut buf = Vec::new();
    let _ = writeln!(buf, "spec_id:    {}", spec_id);
    let _ = writeln!(buf, "source:     {}", source);
    let _ = writeln!(buf, "components: {}", components);
    String::from_utf8(buf).unwrap_or_default()
}

/// `mast describe domain <id>` (ADR-009 Lane U / US-C). Renders the
/// `domain(args:{id:})` projection into the multi-line `key: value` shape,
/// byte-identical to the direct-Corpus `inspect::run_describe_domain` oracle.
/// The caller has resolved the domain object under `domain` (non-null —
/// existence is checked before this renderer runs). `components` are projected
/// to their bare names and sorted; `imports`/`importers` are domain-id arrays
/// the `DomainImports`/`DomainImporters` catalog entries return pre-sorted.
pub(crate) fn render_describe_domain(domain: &serde_json::Value) -> String {
    let mut comps: Vec<&str> = domain
        .get("components")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().map(|c| s(c, "name")).collect())
        .unwrap_or_default();
    comps.sort_unstable();
    let str_arr = |key: &str| -> Vec<&str> {
        domain
            .get(key)
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str()).collect())
            .unwrap_or_default()
    };
    let mut buf = Vec::new();
    let _ = writeln!(buf, "spec_id: {}", s(domain, "id"));
    let _ = writeln!(buf, "title: {}", s(domain, "title"));
    let _ = writeln!(buf, "status: {}", lifecycle_str(s(domain, "status")));
    let _ = writeln!(buf, "version: {}", i(domain, "version"));
    let _ = writeln!(buf, "file_path: {}", s(domain, "filePath"));
    let _ = writeln!(buf, "component_count: {}", i(domain, "componentCount"));
    let _ = writeln!(buf, "edge_count: {}", i(domain, "edgeCount"));
    let _ = writeln!(buf, "components: {}", comps.join(", "));
    let _ = writeln!(buf, "imports: {}", str_arr("imports").join(", "));
    let _ = writeln!(buf, "importers: {}", str_arr("importers").join(", "));
    String::from_utf8(buf).unwrap_or_default()
}

/// Format a sorted `[Int]` rule-id list as the `describe constitution` tier
/// cell: an empty string for no rules, `R{min}-R{max}` for a contiguous run,
/// else `R{a}, R{b}, …`. Mirrors `inspect::format_rule_ids` exactly (the input
/// here is the already-sorted `tiers[].rules` array from the projection).
fn format_rule_ids_sdl(rules: &[i64]) -> String {
    if rules.is_empty() {
        return String::new();
    }
    if rules.len() > 1 {
        let min = rules[0];
        let max = rules[rules.len() - 1];
        if (max - min + 1) as usize == rules.len() {
            return format!("R{}-R{}", min, max);
        }
    }
    rules
        .iter()
        .map(|id| format!("R{}", id))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Pull `tiers[].rules` (a JSON `[Int]`) for a tier object as a sorted `Vec<i64>`.
fn tier_rules(tier: &serde_json::Value) -> Vec<i64> {
    let mut v: Vec<i64> = tier
        .get("rules")
        .and_then(|x| x.as_array())
        .map(|a| a.iter().filter_map(|n| n.as_i64()).collect())
        .unwrap_or_default();
    v.sort_unstable();
    v
}

/// `mast describe constitution <id>` (ADR-009 Lane U / US-C), text and JSON.
/// The caller has resolved the matching `constitution` object (one element of
/// the `constitutions` projection). Byte-identical to the direct-Corpus
/// `inspect::run_describe_constitution` oracle.
///
/// Text shape:
/// `Constitution: {id} (v{version}, {status})`, blank, `Tiers:`, one
/// `  {name}: {rule-range}` per tier, blank, the
/// `DOMAIN\tTIER\tCERTIFIED\tPENDING\tWAIVED\tSTATUS` header + one row per
/// enforcing domain, blank, `Unenforced domains: {n}`.
///
/// JSON shape (pretty): `{id, status, version, tiers:[{name,position,rules}],
/// compliance_table:[{domain,tier,certified,pending,waived,status}],
/// unenforced_domains}` where each tier `rules` is the formatted range string.
pub(crate) fn render_describe_constitution(c: &serde_json::Value, json: bool) -> String {
    let id = s(c, "id");
    let version = i(c, "version");
    let status = s(c, "status");
    let empty: Vec<serde_json::Value> = Vec::new();
    let tiers = c.get("tiers").and_then(|v| v.as_array()).unwrap_or(&empty);
    let enforcing = c
        .get("enforcingDomains")
        .and_then(|v| v.as_array())
        .unwrap_or(&empty);
    let unenforced = i(c, "unenforcedDomains");

    if json {
        let tiers_json: Vec<serde_json::Value> = tiers
            .iter()
            .map(|t| {
                serde_json::json!({
                    "name": s(t, "name"),
                    "position": i(t, "position"),
                    "rules": format_rule_ids_sdl(&tier_rules(t)),
                })
            })
            .collect();
        let table: Vec<serde_json::Value> = enforcing
            .iter()
            .map(|e| {
                serde_json::json!({
                    "domain": s(e, "domain"),
                    "tier": s(e, "tier"),
                    "certified": s(e, "certified"),
                    "pending": i(e, "pending"),
                    "waived": i(e, "waived"),
                    "status": s(e, "status"),
                })
            })
            .collect();
        let obj = serde_json::json!({
            "id": id,
            "status": status,
            "version": version,
            "tiers": tiers_json,
            "compliance_table": table,
            "unenforced_domains": unenforced,
        });
        return format!(
            "{}\n",
            serde_json::to_string_pretty(&obj).unwrap_or_default()
        );
    }

    let mut buf = Vec::new();
    let _ = writeln!(buf, "Constitution: {} (v{}, {})", id, version, status);
    let _ = writeln!(buf);
    let _ = writeln!(buf, "Tiers:");
    for t in tiers {
        let _ = writeln!(
            buf,
            "  {}: {}",
            s(t, "name"),
            format_rule_ids_sdl(&tier_rules(t))
        );
    }
    let _ = writeln!(buf);
    let _ = writeln!(buf, "DOMAIN\tTIER\tCERTIFIED\tPENDING\tWAIVED\tSTATUS");
    for e in enforcing {
        let _ = writeln!(
            buf,
            "{}\t{}\t{}\t{}\t{}\t{}",
            s(e, "domain"),
            s(e, "tier"),
            s(e, "certified"),
            i(e, "pending"),
            i(e, "waived"),
            s(e, "status")
        );
    }
    let _ = writeln!(buf);
    let _ = writeln!(buf, "Unenforced domains: {}", unenforced);
    String::from_utf8(buf).unwrap_or_default()
}

/// The cite target's bare label used inside `describe inbound`'s `Cited by:`
/// section: `R<n>` for a rule cite, `I<n>.name` for an invariant cite. Mirrors
/// the direct-Corpus `write_cite_list` body — NO target-spec prefix (the
/// inbound report is already scoped to the cited spec). Reads the GraphQL
/// `Cite.targetKind` / `Cite.targetName` scalars (ADR-009 Lane U / US-B).
fn cite_inbound_target(c: &serde_json::Value) -> String {
    let n = i(c, "targetRule");
    match s(c, "targetKind") {
        "invariant" => format!("I{}.{}", n, s(c, "targetName")),
        // "rule" (and any unexpected value) renders the rule form.
        _ => format!("R{}", n),
    }
}

/// The cite target's fully-qualified label used by `describe cites` /
/// `describe cited-by <ref>` (and `list cites`): `spec.R<n>` for a rule cite,
/// `spec.I<n>.name` for an invariant cite. Mirrors
/// `text_row::CitePairRecord::from_cite` exactly, reading the GraphQL
/// `Cite.targetKind` / `Cite.targetName` scalars (ADR-009 Lane U / US-B).
fn cite_pair_to(c: &serde_json::Value) -> String {
    let spec = s(c, "targetSpec");
    let n = i(c, "targetRule");
    match s(c, "targetKind") {
        "invariant" => format!("{}.I{}.{}", spec, n, s(c, "targetName")),
        _ => format!("{}.R{}", spec, n),
    }
}

/// `{citingSpec}.R{citingRule}` — the `from` label shared by every cite-pair
/// wire shape (`CitePairRecord::from`).
fn cite_pair_from(c: &serde_json::Value) -> String {
    format!("{}.R{}", s(c, "citingSpec"), i(c, "citingRule"))
}

/// Render the `describe inbound` response into the multi-line inbound report
/// (ADR-009 Lane U / US-B). The caller has resolved the spec object under
/// `spec` (non-null — existence is checked before this renderer runs).
///
/// Byte-identical to `query::run_query_inbound`: a header line
/// (`{id}\t"{title}"\tstatus={status}\tv{version}\trules={n}\n` + blank line),
/// then five sections (`Depended on by:`, `Extended by:`, `Shares targets
/// with:`, `Referenced by:`, `Cited by:`) each separated by a blank line, with
/// `  (none)` for an empty section. The `Cited by:` rows render
/// `  {citingSpec}.R{citingRule} -> {target}` where `{target}` tracks the cite
/// kind via `cite_inbound_target`. The GraphQL `inbound` resolver returns the
/// same sorted groupings the oracle sorts, so row order matches.
pub(crate) fn render_describe_inbound(spec: &serde_json::Value) -> String {
    let mut buf = Vec::new();
    let id = s(spec, "id");
    let title = s(spec, "title");
    let status = lifecycle_str(s(spec, "status"));
    let version = i(spec, "version");
    let rule_count = i(spec, "ruleCount");
    // Oracle uses Rust's `{:?}` debug formatting on the title (a `String`),
    // which double-quotes and escapes; `SafeText` is NOT applied on this line.
    let _ = writeln!(
        buf,
        "{}\t{:?}\tstatus={}\tv{}\trules={}\n",
        id, title, status, version, rule_count
    );

    let inbound = spec
        .get("inbound")
        .cloned()
        .unwrap_or(serde_json::Value::Null);

    let id_list = |buf: &mut Vec<u8>, header: &str, key: &str| {
        let _ = writeln!(buf, "{}", header);
        let arr = inbound
            .get(key)
            .and_then(|v| v.as_array())
            .map(|a| a.as_slice())
            .unwrap_or(&[]);
        if arr.is_empty() {
            let _ = writeln!(buf, "  (none)");
        } else {
            for x in arr {
                if let Some(x) = x.as_str() {
                    let _ = writeln!(buf, "  {}", x);
                }
            }
        }
    };

    let file_groups = |buf: &mut Vec<u8>, header: &str, key: &str| {
        let _ = writeln!(buf, "{}", header);
        let arr = inbound
            .get(key)
            .and_then(|v| v.as_array())
            .map(|a| a.as_slice())
            .unwrap_or(&[]);
        if arr.is_empty() {
            let _ = writeln!(buf, "  (none)");
        } else {
            for g in arr {
                let path = s(g, "filePath");
                let ids: Vec<&str> = g
                    .get("specIds")
                    .and_then(|v| v.as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_str()).collect())
                    .unwrap_or_default();
                let _ = writeln!(buf, "  {}: {}", path, ids.join(", "));
            }
        }
    };

    id_list(&mut buf, "Depended on by:", "dependedOnBy");
    let _ = writeln!(buf);
    id_list(&mut buf, "Extended by:", "extendedBy");
    let _ = writeln!(buf);
    file_groups(&mut buf, "Shares targets with:", "sharedTargets");
    let _ = writeln!(buf);
    file_groups(&mut buf, "Referenced by:", "referencedBy");
    let _ = writeln!(buf);

    // Cited by: bare-target form (no target-spec prefix).
    let _ = writeln!(buf, "Cited by:");
    let cites = inbound
        .get("citedBy")
        .and_then(|v| v.as_array())
        .map(|a| a.as_slice())
        .unwrap_or(&[]);
    if cites.is_empty() {
        let _ = writeln!(buf, "  (none)");
    } else {
        for c in cites {
            let _ = writeln!(
                buf,
                "  {}.R{} -> {}",
                s(c, "citingSpec"),
                i(c, "citingRule"),
                cite_inbound_target(c)
            );
        }
    }
    String::from_utf8(buf).unwrap_or_default()
}

/// Render a cite-pair list (`describe cites <spec> R<n>` /
/// `describe cited-by <spec> R<n>`) in either text or JSON, byte-identical to
/// `query::render_cite_pairs` (ADR-009 Lane U / US-B). `cites` is the
/// `rule.cites` or `rule.citedBy` array. Text rows are `{from}\t→\t{to}`; JSON
/// is a *compact* (`to_string`, not pretty) array of `{from, to}` objects with
/// a trailing newline.
pub(crate) fn render_cite_pairs(cites: &[serde_json::Value], json: bool) -> String {
    if json {
        let arr: Vec<serde_json::Value> = cites
            .iter()
            .map(|c| {
                serde_json::json!({
                    "from": cite_pair_from(c),
                    "to": cite_pair_to(c),
                })
            })
            .collect();
        return format!("{}\n", serde_json::to_string(&arr).unwrap_or_default());
    }
    let mut buf = Vec::new();
    for c in cites {
        let _ = writeln!(buf, "{}\t\u{2192}\t{}", cite_pair_from(c), cite_pair_to(c));
    }
    String::from_utf8(buf).unwrap_or_default()
}

/// Render the `traverse` GraphQL response (`{ "traverse": ["id", ...] }`) into
/// the `mast graph ... --edge deps|extends|cites` text wire shape: one spec ID
/// per line, in resolver order (the resolver routes through the same
/// `Corpus` traversal the direct-Corpus oracle uses, so order is preserved).
/// Each ID passes through [`SafeText`], byte-identical to `TextRow for String`.
pub(crate) fn render_graph_traverse(data: &serde_json::Value) -> String {
    let mut buf = Vec::new();
    if let Some(ids) = data.get("traverse").and_then(|v| v.as_array()) {
        for id in ids {
            if let Some(id) = id.as_str() {
                let _ = writeln!(buf, "{}", SafeText(id));
            }
        }
    }
    String::from_utf8(buf).unwrap_or_default()
}

/// Render the `component.connected` GraphQL response into the
/// `mast graph <domain>.<component> --edge connects` text wire shape.
///
/// The projection (`Connected` catalog entry) emits each component ID as
/// `"<domain>/<name>"` (slash). The direct-Corpus oracle renders the canonical
/// **dotted** form `"<domain>.<name>"` via `node_id_to_dotted`, so this
/// renderer reconciles by splitting on the LAST `/` and rejoining with `.`
/// (lossless — domain IDs may themselves contain `.`, but never the `/`
/// separator the projection inserts between domain and component). Each
/// rendered ID passes through [`SafeText`], matching `TextRow for String`.
/// Render the `Component.connected` id list as one `<domain>.<name>` per line.
///
/// `is_resolved(domain, name)` reports whether a real `Component` declaration
/// backs each endpoint; an endpoint that returns `false` (a dangling `.march`
/// edge reached on a link-broken corpus) is suffixed ` (unresolved)` so it is
/// never presented as a real component. Callers with no corpus pass a resolver
/// that always returns `true`, leaving the output unchanged.
pub(crate) fn render_graph_connected(
    connected: &serde_json::Value,
    is_resolved: impl Fn(&str, &str) -> bool,
) -> String {
    let mut buf = Vec::new();
    if let Some(ids) = connected.as_array() {
        for id in ids {
            if let Some(id) = id.as_str() {
                let (dotted, resolved) = match id.rsplit_once('/') {
                    Some((domain, name)) => {
                        (format!("{}.{}", domain, name), is_resolved(domain, name))
                    }
                    None => (id.to_string(), true),
                };
                if resolved {
                    let _ = writeln!(buf, "{}", SafeText(dotted.as_str()));
                } else {
                    let _ = writeln!(buf, "{} (unresolved)", SafeText(dotted.as_str()));
                }
            }
        }
    }
    String::from_utf8(buf).unwrap_or_default()
}

// ── Mutation result renderers (write path) ────────────────────────────────────

/// Render the shared CAS (compare-and-swap) baseline-mismatch failure branch.
///
/// Every write/patch mutation result decoder surfaces a stale `--base-fingerprint`
/// the same byte-for-byte way: a non-null `baselineMismatch` object yields the
/// `baseline mismatch -- spec changed since read (expected …, found …)` diagnostic
/// on stderr and exit code 1. Factored out of the three decoders
/// ([`render_patch_spec_result`], [`render_typed_patch_result`], and `spec.rs`'s
/// `render_write_mutation_result`) so the diagnostic string lives in one place.
///
/// Returns `Some(1)` after writing the diagnostic when `baselineMismatch` is
/// present and non-null (`Some(Value::Null)` signals no real mismatch and is
/// treated as absent); returns `None` so the caller proceeds to its own
/// success/finding tail otherwise.
pub(crate) fn render_cas_mismatch(
    result: &serde_json::Value,
    prefix: &str,
    err: &mut dyn Write,
) -> Option<i32> {
    let mismatch = result.get("baselineMismatch").filter(|v| !v.is_null())?;
    let expected = mismatch
        .get("expected")
        .and_then(|v| v.as_str())
        .unwrap_or("?");
    let found = mismatch
        .get("found")
        .and_then(|v| v.as_str())
        .unwrap_or("?");
    writeln!(
        err,
        "{}: baseline mismatch -- spec changed since read (expected {}, found {})",
        prefix, expected, found
    )
    .ok();
    Some(1)
}

/// Render the `patchSpec` GraphQL mutation result to stdout + stderr, returning
/// the appropriate exit code.
///
/// On success: prints `baseFingerprint` on stdout (for CAS chaining). On
/// dry-run success: prints `formattedPreview` + `baseFingerprint`. On failure:
/// writes findings/message to stderr and returns 1 (or 2 for gate errors).
///
/// This renderer is the write-side peer of the read renderers above — same
/// design (one renderer per response shape, driven by `MutationResult`).
/// `result_field` is the GraphQL data field name: `"patchSpec"`, `"patchMarch"`, or `"patchMtypes"`.
pub(crate) fn render_patch_spec_result(
    data: &serde_json::Value,
    result_field: &str,
    prefix: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let result = match data.get(result_field) {
        Some(r) => r,
        None => {
            writeln!(
                err,
                "{}: unexpected response shape (no {} field)",
                prefix, result_field
            )
            .ok();
            return 1;
        }
    };

    let success = result
        .get("success")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    if success {
        // Dry-run: emit the formattedPreview if present.
        if let Some(preview) = result.get("formattedPreview").and_then(|v| v.as_str()) {
            if !preview.is_empty() {
                write!(out, "{}", preview).ok();
            }
        }
        // Always emit the baseFingerprint for CAS chaining (both dry-run and committed).
        if let Some(fp) = result.get("baseFingerprint").and_then(|v| v.as_str()) {
            if !fp.is_empty() {
                writeln!(out, "baseFingerprint: {}", fp).ok();
            }
        }
        // Emit any non-error findings as warnings.
        if let Some(findings) = result.get("findings").and_then(|v| v.as_array()) {
            for f in findings {
                let sev = f
                    .get("severity")
                    .and_then(|v| v.as_str())
                    .unwrap_or("warning");
                let msg = f.get("message").and_then(|v| v.as_str()).unwrap_or("");
                if sev != "error" {
                    writeln!(err, "{}: {}: {}", prefix, sev, msg).ok();
                }
            }
        }
        0
    } else {
        // Check for baseline mismatch (exit 1).
        // Gate the branch on the inner value being non-null: `Some(Value::Null)`
        // is truthy for `if let Some(…)` but signals no real mismatch (e.g. a
        // Gate/mask failure where the handler set `baseline_mismatch: None`).
        if let Some(code) = render_cas_mismatch(result, prefix, err) {
            return code;
        }

        // Emit error findings.
        if let Some(findings) = result.get("findings").and_then(|v| v.as_array()) {
            for f in findings {
                let sev = f
                    .get("severity")
                    .and_then(|v| v.as_str())
                    .unwrap_or("error");
                let msg = f.get("message").and_then(|v| v.as_str()).unwrap_or("");
                writeln!(err, "{}: {}: {}", prefix, sev, msg).ok();
            }
        } else if let Some(msg) = result.get("message").and_then(|v| v.as_str()) {
            writeln!(err, "{}: {}", prefix, msg).ok();
        }
        1
    }
}

/// Render a *typed* `patchSpec`/`patchMarch`/`patchMtypes` mutation result for
/// the 9 typed `run_patch` call sites (header / rule / boundary), Card D of
/// `docs/typed-patch-routing-design.md`.
///
/// Unlike [`render_patch_spec_result`] (the agent-facing mask path, which
/// prints `baseFingerprint:` for CAS chaining), this reproduces the byte-for-byte
/// stdout/stderr the legacy direct `mast_manager_core::write::patch_spec`
/// pipeline produced:
///
/// - SUCCESS → print the bare `<spec_id>.mspec` path (`success_path`) on stdout,
///   NOT `baseFingerprint:`. (r16 `spec_patch.rs` asserts `stdout.contains("my-spec.mspec")`.)
/// - FAILURE → take the first finding's `message`, STRIP the leading
///   `apply: ` / `parse: ` `GateError` prefix, and write the bare `<msg>` to
///   stderr (`<prefix>: <msg>`), returning exit 1. The existence-error messages
///   (`unknown rule R<n>`, `rule R<n> already exists`, `... does not match ...`)
///   thereby surface byte-identical to the old direct path.
///
/// A baseline mismatch (CAS `--base-fingerprint`) is still surfaced as the
/// dedicated diagnostic + exit 1, mirroring [`render_patch_spec_result`].
pub(crate) fn render_typed_patch_result(
    data: &serde_json::Value,
    result_field: &str,
    prefix: &str,
    success_path: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let result = match data.get(result_field) {
        Some(r) => r,
        None => {
            writeln!(
                err,
                "{}: unexpected response shape (no {} field)",
                prefix, result_field
            )
            .ok();
            return 1;
        }
    };

    let success = result
        .get("success")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    if success {
        // Byte-faithful to the direct pipeline: print the bare `.mspec` path.
        writeln!(out, "{}", success_path).ok();
        return 0;
    }

    // Baseline mismatch (CAS) takes precedence over a generic finding message.
    if let Some(code) = render_cas_mismatch(result, prefix, err) {
        return code;
    }

    // Surface error findings with the leading `apply: ` / `parse: ` GateError
    // prefix stripped, so existence errors read as the bare manager message.
    // Printing is byte-for-byte unchanged from the legacy path — only the
    // returned exit CODE is now classified per cli-api-contract R7, restoring
    // parity with `render_write_mutation_result` (`cli/src/spec.rs`) which
    // `spec write` already honors:
    //
    //   - `finding_path` (exit 2): validation rejections — lint findings
    //     (e.g. `self-cite`), parse errors, and non-ASCII rejections.
    //   - `user_path` (exit 1): existence / addressing errors — unknown rule,
    //     id-mismatch, collision, `--confirm` missing, core-field,
    //     kind-mismatch (all surfaced as `gate/apply` / structural gate codes
    //     whose message is not a validation rejection).
    //
    // The discriminator is per-finding: an error-severity finding is a
    // finding-path rejection unless it is a structural `gate/*` gate error
    // whose message is NOT itself a validation rejection. Lint findings carry
    // non-`gate/` codes; non-ASCII surfaces as a `gate/write-error` whose
    // message starts with `non-ascii content:` (and is therefore reclassified
    // as a finding via the shared message test below).
    //
    // TODO(tech-debt): share finding-exit classifier with render_write_mutation_result
    if let Some(findings) = result
        .get("findings")
        .and_then(|v| v.as_array())
        .filter(|a| !a.is_empty())
    {
        let mut finding_path = false;
        for f in findings {
            let sev = f
                .get("severity")
                .and_then(|v| v.as_str())
                .unwrap_or("ERROR");
            let code = f.get("code").and_then(|v| v.as_str()).unwrap_or("");
            let msg = f.get("message").and_then(|v| v.as_str()).unwrap_or("");
            // Error-severity finding-path test: a real validation finding
            // (non-`gate/` code) or a gate error whose message is itself a
            // validation rejection (lint / parse / non-ascii).
            if sev.eq_ignore_ascii_case("error")
                && (!code.starts_with("gate/") || is_finding_message(msg))
            {
                finding_path = true;
            }
            writeln!(err, "{}: {}", prefix, strip_gate_prefix(msg)).ok();
        }
        return if finding_path { 2 } else { 1 };
    }

    // No typed findings: classify by the flattened pipeline-error message. The
    // resolvers collapse parse/lint/non-ascii rejections to the stable typed
    // error strings, so the finding-path exit code is recovered by exact /
    // prefix matching (same set `render_write_mutation_result` matches).
    if let Some(msg) = result.get("message").and_then(|v| v.as_str()) {
        writeln!(err, "{}: {}", prefix, strip_gate_prefix(msg)).ok();
        if is_finding_message(msg) {
            return 2;
        }
    }
    1
}

/// Classify a flattened pipeline-error message as a `finding_path` rejection
/// (cli-api-contract R7): the `writeSpec`/`patchSpec` resolvers collapse
/// parse / lint / non-ASCII rejections to these stable typed-error strings, so
/// the finding-path exit code (2) is recovered by exact / prefix matching.
/// Mirrors the message test in `render_write_mutation_result` (`cli/src/spec.rs`).
///
/// TODO(tech-debt): share finding-exit classifier with render_write_mutation_result
fn is_finding_message(msg: &str) -> bool {
    msg == "lint error" || msg.starts_with("parse error") || msg.starts_with("non-ascii content:")
}

/// Strip a leading `GateError` discriminator prefix (`apply: ` or `parse: `)
/// from a finding message, leaving the bare underlying diagnostic. Returns the
/// message unchanged when no such prefix is present.
fn strip_gate_prefix(msg: &str) -> &str {
    msg.strip_prefix("apply: ")
        .or_else(|| msg.strip_prefix("parse: "))
        .unwrap_or(msg)
}

/// Render the `spec read --rule N --format json` isolated projection.
///
/// Emits `{"ruleText": "<escaped>", "specFingerprint": "<hex>"}` on stdout,
/// mirroring the `spec read --format json` shape for the whole-file case.
///
/// `rule_text` is the canonical formatted text of the single rule (as it
/// appears in the spec). `spec_fingerprint` is the FNV-1a hex fingerprint
/// of the full spec content (so the caller can feed it as `--base-fingerprint`
/// on the next `spec patch` call without a second `spec read`).
pub(crate) fn render_spec_read_rule_json(
    rule_text: &str,
    spec_fingerprint: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let obj = serde_json::json!({
        "ruleText": rule_text,
        "specFingerprint": spec_fingerprint,
    });
    match serde_json::to_string(&obj) {
        Ok(s) => {
            writeln!(out, "{}", s).ok();
            0
        }
        Err(e) => {
            writeln!(err, "spec read: json serialization failed: {}", e).ok();
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── render_patch_spec_result tests ────────────────────────────────────────

    /// Gate/mask failure: success=false, baselineMismatch=null, non-empty findings.
    /// MUST print the finding text, NOT "expected ?, found ?".
    /// MUST return non-zero exit code.
    #[test]
    fn render_patch_spec_result_gate_failure_prints_findings_not_mismatch() {
        let data = serde_json::json!({
            "patchSpec": {
                "success": false,
                "baselineMismatch": null,
                "findings": [
                    { "severity": "error", "message": "empty mask rejected by gate" }
                ]
            }
        });
        let mut out = Vec::<u8>::new();
        let mut err = Vec::<u8>::new();
        let code = render_patch_spec_result(&data, "patchSpec", "spec patch", &mut out, &mut err);
        let err_str = String::from_utf8(err).unwrap();
        // Must NOT show the mismatch placeholder text
        assert!(
            !err_str.contains("expected ?") && !err_str.contains("found ?"),
            "should not render ? placeholder but got: {:?}",
            err_str
        );
        // Must show the real finding message
        assert!(
            err_str.contains("empty mask rejected by gate"),
            "should render the real finding but got: {:?}",
            err_str
        );
        // Must return non-zero
        assert_ne!(code, 0, "gate failure must exit non-zero");
    }

    /// Genuine stale-CAS mismatch: success=false, baselineMismatch={expected, found}.
    /// MUST render the real hex fingerprints, NOT "?" placeholders.
    #[test]
    fn render_patch_spec_result_real_cas_mismatch_renders_hex() {
        let data = serde_json::json!({
            "patchSpec": {
                "success": false,
                "baselineMismatch": {
                    "expected": "aabbccdd",
                    "found": "11223344"
                },
                "findings": []
            }
        });
        let mut out = Vec::<u8>::new();
        let mut err = Vec::<u8>::new();
        let code = render_patch_spec_result(&data, "patchSpec", "spec patch", &mut out, &mut err);
        let err_str = String::from_utf8(err).unwrap();
        // Must show real hex values
        assert!(
            err_str.contains("aabbccdd"),
            "should render expected hex but got: {:?}",
            err_str
        );
        assert!(
            err_str.contains("11223344"),
            "should render found hex but got: {:?}",
            err_str
        );
        // Must NOT show ? placeholders for a real mismatch
        assert!(
            !err_str.contains("expected ?") && !err_str.contains("found ?"),
            "should not render ? placeholders for real mismatch but got: {:?}",
            err_str
        );
        // Must return non-zero
        assert_ne!(code, 0, "stale CAS must exit non-zero");
    }

    /// Success path: success=true, baseFingerprint present.
    /// MUST print fingerprint on stdout and return 0.
    #[test]
    fn render_patch_spec_result_success_prints_fingerprint() {
        let data = serde_json::json!({
            "patchSpec": {
                "success": true,
                "baseFingerprint": "deadbeef",
                "findings": []
            }
        });
        let mut out = Vec::<u8>::new();
        let mut err = Vec::<u8>::new();
        let code = render_patch_spec_result(&data, "patchSpec", "spec patch", &mut out, &mut err);
        let out_str = String::from_utf8(out).unwrap();
        assert!(
            out_str.contains("deadbeef"),
            "should print fingerprint on success but got: {:?}",
            out_str
        );
        assert_eq!(code, 0, "success must exit 0");
    }

    // ── existing list/count tests ─────────────────────────────────────────────

    #[test]
    fn render_specs_text_matches_record_shape() {
        let data = serde_json::json!({
            "listSpecs": [
                { "id": "alpha", "title": "Alpha", "status": "DRAFT", "version": 1, "ruleCount": 2 },
                { "id": "beta", "title": "Beta", "status": "ACTIVE", "version": 3, "ruleCount": 0 }
            ]
        });
        assert_eq!(
            render_list_specs(&data, false),
            "alpha\tAlpha\tstatus=draft\tv1\trules=2\nbeta\tBeta\tstatus=active\tv3\trules=0\n"
        );
    }

    #[test]
    fn render_specs_count() {
        let data = serde_json::json!({
            "listSpecs": [
                { "id": "a", "title": "A", "status": "NEW", "version": 1, "ruleCount": 0 }
            ]
        });
        assert_eq!(render_list_specs(&data, true), "1\n");
    }

    #[test]
    fn render_specs_empty_count() {
        let data = serde_json::json!({ "listSpecs": [] });
        assert_eq!(render_list_specs(&data, true), "0\n");
        assert_eq!(render_list_specs(&data, false), "");
    }

    // ── render_typed_patch_result exit-code classification (CARD FIX-1) ────────
    //
    // Drive the renderer with synthetic `patchSpec` envelopes that mirror the
    // real wire shapes captured from `mast_executor::run_in_process`, asserting
    // the cli-api-contract R7 split: validation findings (lint / parse /
    // non-ascii) → exit 2 (`finding_path`); existence errors → exit 1
    // (`user_path`). Stdout is empty on every failure branch and stderr carries
    // the prefix-stripped diagnostics.

    fn typed_patch(data: &serde_json::Value) -> (i32, String, String) {
        let mut out = Vec::<u8>::new();
        let mut err = Vec::<u8>::new();
        let code = render_typed_patch_result(
            data,
            "patchSpec",
            "spec patch",
            "x.mspec",
            &mut out,
            &mut err,
        );
        (
            code,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )
    }

    #[test]
    fn typed_patch_lint_finding_exits_2() {
        // A lint finding carries a non-`gate/` code + ERROR severity → finding path.
        let data = serde_json::json!({
            "patchSpec": {
                "success": false,
                "message": "self-citation: demo.R1 cites itself",
                "findings": [
                    { "code": "open-marker", "severity": "WARNING", "message": "open marker: tbd" },
                    { "code": "self-cite", "severity": "ERROR", "message": "self-citation: demo.R1 cites itself" }
                ],
                "baselineMismatch": null
            }
        });
        let (code, out, err) = typed_patch(&data);
        assert_eq!(code, 2, "lint finding is the R7 finding_path");
        assert!(out.is_empty());
        assert_eq!(
            err,
            "spec patch: open marker: tbd\nspec patch: self-citation: demo.R1 cites itself\n"
        );
    }

    #[test]
    fn typed_patch_non_ascii_finding_exits_2() {
        // Non-ascii surfaces as a `gate/write-error` finding whose message is a
        // `non-ascii content:` rejection → finding path despite the gate code.
        let data = serde_json::json!({
            "patchSpec": {
                "success": false,
                "message": "non-ascii content: non-ASCII byte 0xc3 at offset 78",
                "findings": [
                    { "code": "gate/write-error", "severity": "ERROR",
                      "message": "non-ascii content: non-ASCII byte 0xc3 at offset 78" }
                ],
                "baselineMismatch": null
            }
        });
        let (code, out, err) = typed_patch(&data);
        assert_eq!(code, 2, "non-ascii rejection is the R7 finding_path");
        assert!(out.is_empty());
        assert_eq!(
            err,
            "spec patch: non-ascii content: non-ASCII byte 0xc3 at offset 78\n"
        );
    }

    #[test]
    fn typed_patch_existence_error_stays_exit_1() {
        // `gate/apply` existence errors (unknown rule / collision / id-mismatch)
        // keep the R7 user_path exit 1, with the `apply: ` prefix stripped.
        for (msg, want_stderr) in [
            ("apply: unknown rule R9", "spec patch: unknown rule R9\n"),
            (
                "apply: rule R1 already exists",
                "spec patch: rule R1 already exists\n",
            ),
            (
                "apply: rule ID in body (R2) does not match argument (R1)",
                "spec patch: rule ID in body (R2) does not match argument (R1)\n",
            ),
        ] {
            let data = serde_json::json!({
                "patchSpec": {
                    "success": false,
                    "message": msg,
                    "findings": [ { "code": "gate/apply", "severity": "ERROR", "message": msg } ],
                    "baselineMismatch": null
                }
            });
            let (code, out, err) = typed_patch(&data);
            assert_eq!(code, 1, "existence error must stay user_path exit 1: {msg}");
            assert!(out.is_empty());
            assert_eq!(err, want_stderr);
        }
    }

    #[test]
    fn typed_patch_success_exits_0() {
        let data = serde_json::json!({
            "patchSpec": { "success": true, "findings": [], "baselineMismatch": null }
        });
        let (code, out, err) = typed_patch(&data);
        assert_eq!(code, 0);
        assert_eq!(out, "x.mspec\n");
        assert!(err.is_empty());
    }

    #[test]
    fn typed_patch_message_only_non_ascii_exits_2() {
        // Defensive: a future envelope that collapses non-ascii to the message
        // (empty findings) still recovers exit 2 via the message classifier.
        let data = serde_json::json!({
            "patchSpec": {
                "success": false,
                "message": "non-ascii content: bad byte",
                "findings": [],
                "baselineMismatch": null
            }
        });
        let (code, _out, err) = typed_patch(&data);
        assert_eq!(code, 2);
        assert_eq!(err, "spec patch: non-ascii content: bad byte\n");
    }
}

#![forbid(unsafe_code)]
use crate::{
    spec::{load_corpus_for_cli, report_load_issues},
    text_row::render,
};
use mast_lang_ast::{file_ref_path, Lifecycle};
use mast_store::{DomainEnforcementRecord, SpecId};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::Write;

/// Mirrors Go's RunInspectScope.
pub fn run_inspect_scope(
    root: &str,
    files: &[String],
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let (corpus, issues) = match load_corpus_for_cli(root, err) {
        Some(r) => r,
        None => return 1,
    };
    report_load_issues(&issues, err);
    let files_strs: Vec<&str> = files.iter().map(|s| s.as_str()).collect();
    let entries = mast_inspect::scope(&corpus, root, &files_strs);
    if count {
        writeln!(out, "{}", entries.len()).ok();
        return 0;
    }
    render(&entries, out, err)
}

/// Mirrors Go's RunInspectPending.
pub fn run_inspect_pending(
    root: &str,
    spec_ids: &[String],
    count: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let (corpus, issues) = match load_corpus_for_cli(root, err) {
        Some(r) => r,
        None => return 1,
    };
    report_load_issues(&issues, err);
    let mut missing = 0usize;
    // Pending rules render first (as `{spec}#R<n>`), then pending rules-section
    // invariants (`{spec}#I<n>[.name]`) — a `[pending]` invariant is spec-wide
    // work with no tooling surface otherwise. Both are walked in the same
    // lex-sorted spec order the GraphQL transport path uses so the two stay in
    // byte-parity (the U1 parity test compares this oracle against it).
    let mut all: Vec<mast_inspect::PendingRule> = Vec::new();
    let mut all_invs: Vec<mast_inspect::PendingInvariant> = Vec::new();
    if spec_ids.is_empty() {
        // No positional specs => corpus-wide (every pending rule/invariant),
        // matching the default-wide behavior of the other `list` subcommands.
        let mut spec_ids: Vec<SpecId> = corpus
            .all_specs()
            .iter()
            .map(|s| s.spec_id.clone())
            .collect();
        spec_ids.sort();
        for id in spec_ids {
            all.extend(mast_inspect::pending(id.as_str(), &corpus));
            all_invs.extend(mast_inspect::pending_invariants(id.as_str(), &corpus));
        }
    } else {
        for id in spec_ids {
            if corpus.spec_by_id(id).is_none() {
                writeln!(err, "inspect pending: unknown spec {:?}", id).ok();
                missing += 1;
                continue;
            }
            all.extend(mast_inspect::pending(id, &corpus));
            all_invs.extend(mast_inspect::pending_invariants(id, &corpus));
        }
    }
    if count {
        writeln!(out, "{}", all.len() + all_invs.len()).ok();
        return if missing > 0 { 1 } else { 0 };
    }
    let rc = render(&all, out, err);
    if rc != 0 {
        return rc;
    }
    let rc = render(&all_invs, out, err);
    if rc != 0 {
        return rc;
    }
    if missing > 0 {
        1
    } else {
        0
    }
}

/// Mirrors Go's RunInspectStatus.
pub fn run_inspect_status(
    root: &str,
    spec_ids: &[String],
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let (corpus, issues) = match load_corpus_for_cli(root, err) {
        Some(r) => r,
        None => return 1,
    };
    report_load_issues(&issues, err);
    let mut missing = 0usize;
    let mut all: Vec<mast_inspect::SpecStatus> = Vec::new();
    for id in spec_ids {
        if corpus.spec_by_id(id).is_none() {
            writeln!(err, "inspect status: unknown spec {:?}", id).ok();
            missing += 1;
            continue;
        }
        all.push(mast_inspect::status(id, &corpus));
    }
    let rc = render(&all, out, err);
    if rc != 0 {
        return rc;
    }
    if missing > 0 {
        1
    } else {
        0
    }
}

/// `mast describe component <domain>.<component>` — lang-march R14 `describe_component`.
///
/// Splits the dotted `<domain>.<component>` argument on the last `.` (same as
/// `run_graph_connects`). Returns a structured projection covering ports,
/// exposes, and inbound/outbound Connects neighbors. Emits a JSON object on
/// `--format json` (cli-api-contract R14 `describe_emits_object`) and a
/// multi-line key: value block on `--format text`. Exit code 1 on malformed
/// or unknown component (R7 `exit_user_error`).
pub fn run_describe_component(
    root: &str,
    id: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    // Split on the last `.` to support multi-segment domain IDs (e.g. `arch.user`).
    let Some(dot) = id.rfind('.') else {
        writeln!(
            err,
            "describe component: expected dotted <domain>.<component>; got {:?}",
            id
        )
        .ok();
        return 1;
    };
    let (domain_str, rest) = id.split_at(dot);
    let component_name = &rest[1..]; // strip the leading '.'
    if domain_str.is_empty() || component_name.is_empty() {
        writeln!(
            err,
            "describe component: expected dotted <domain>.<component>; got {:?}",
            id
        )
        .ok();
        return 1;
    }
    let (corpus, issues) = match load_corpus_for_cli(root, err) {
        Some(r) => r,
        None => return 1,
    };
    report_load_issues(&issues, err);
    let domain_spec = mast_store::SpecId::from(domain_str);
    let comp = match corpus
        .components_by_domain(&domain_spec)
        .into_iter()
        .find(|c| c.name == component_name)
    {
        Some(c) => c,
        None => {
            writeln!(err, "describe component: unknown component {:?}", id).ok();
            return 1;
        }
    };
    // Inbound connections: component IDs that connect TO this component.
    let inbound_nodes = corpus.connected_components(
        &domain_spec,
        component_name,
        mast_store::Direction::Inbound,
        None,
    );
    let inbound: Vec<String> = inbound_nodes
        .into_iter()
        .filter_map(node_id_to_dotted)
        .collect();
    // Outbound connections: component IDs this component connects TO.
    let outbound_nodes = corpus.connected_components(
        &domain_spec,
        component_name,
        mast_store::Direction::Outbound,
        None,
    );
    let outbound: Vec<String> = outbound_nodes
        .into_iter()
        .filter_map(node_id_to_dotted)
        .collect();
    writeln!(out, "domain_id: {}", comp.domain_id).ok();
    writeln!(out, "name: {}", comp.name).ok();
    writeln!(out, "component_kind: {}", comp.component_kind).ok();
    writeln!(out, "extends: {}", comp.extends.as_deref().unwrap_or("")).ok();
    writeln!(out, "ports: {}", comp.ports.join(", ")).ok();
    writeln!(out, "exposes: {}", comp.exposes.join(", ")).ok();
    writeln!(out, "inbound_connections: {}", inbound.join(", ")).ok();
    writeln!(out, "outbound_connections: {}", outbound.join(", ")).ok();
    0
}

/// `mast describe domain <id>` — lang-march R14 `describe_domain`.
///
/// `<id>` is the domain spec ID (the `spec:` value of a `.march` file). Returns
/// a structured projection covering domain metadata, component names, and
/// import/importer relationships. `imports` and `importers` are computed from
/// cross-domain Exposes edges where possible; v1 uses an empty list when there
/// are no outbound cross-domain Exposes edges to project. Exit code 1 on
/// unknown domain (R7 `exit_user_error`).
pub fn run_describe_domain(root: &str, id: &str, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let (corpus, issues) = match load_corpus_for_cli(root, err) {
        Some(r) => r,
        None => return 1,
    };
    report_load_issues(&issues, err);
    let domain = match corpus
        .domains()
        .into_iter()
        .find(|d| d.spec_id.as_str() == id)
    {
        Some(d) => d,
        None => {
            writeln!(err, "describe domain: unknown domain {:?}", id).ok();
            return 1;
        }
    };
    let my_spec_id = mast_store::SpecId::from(id);
    // Component names in this domain (sorted for determinism).
    let mut component_names: Vec<String> = corpus
        .components_by_domain(&my_spec_id)
        .into_iter()
        .map(|c| c.name)
        .collect();
    component_names.sort();
    // Imports: the `uses { component:X } from <domain>` clauses THIS domain
    // declares, rendered as `<source-domain> (component:<name>)`. Read directly
    // from the declared `uses` relationship via the corpus facet (not
    // reconstructed from resolved edges) so the projection matches what the
    // linker consumes for cross-domain resolution.
    let imports: Vec<String> = corpus
        .domain_imports(&my_spec_id)
        .into_iter()
        .map(|imp| format!("{} (component:{})", imp.source_domain, imp.component))
        .collect();
    // Importers: the domains that import one of THIS domain's components,
    // deduplicated to distinct domain IDs (the reverse `uses` view).
    let importers: Vec<String> = {
        let mut other_domains: BTreeSet<String> = BTreeSet::new();
        for imp in corpus.domain_importers(&my_spec_id) {
            other_domains.insert(imp.importer_domain.to_string());
        }
        other_domains.into_iter().collect()
    };
    writeln!(out, "spec_id: {}", domain.spec_id).ok();
    writeln!(out, "title: {}", domain.title).ok();
    writeln!(out, "status: {}", domain.status.as_str()).ok();
    writeln!(out, "version: {}", domain.version).ok();
    writeln!(out, "file_path: {}", domain.file_path).ok();
    writeln!(out, "component_count: {}", domain.component_count).ok();
    writeln!(out, "edge_count: {}", domain.edge_count).ok();
    writeln!(out, "components: {}", component_names.join(", ")).ok();
    writeln!(out, "imports: {}", imports.join(", ")).ok();
    writeln!(out, "importers: {}", importers.join(", ")).ok();
    0
}

/// `mast describe attached <spec-id>` — lang-march R15 `describe_subcommand`.
///
/// Returns the attachment set for a spec, derived from its
/// `uses { component:X } from <domain>` imports (mast/3 Phase 4a) via the pure
/// `mast_inspect::attachment_set` projection. Exit code 1 on unknown spec_id
/// (cli-api-contract R7 `exit_user_error`). Exit 0 when the component list is
/// empty — that is a valid (unattached) spec.
///
/// The `source` line is retained for output-shape stability; with the
/// `attached_to:` header retired it always reports `implicit` (uses-derived).
pub fn run_describe_attached(
    root: &str,
    spec_id: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let (corpus, issues) = match load_corpus_for_cli(root, err) {
        Some(r) => r,
        None => return 1,
    };
    report_load_issues(&issues, err);
    if corpus.spec_by_id(spec_id).is_none() {
        writeln!(err, "describe attached: unknown spec {:?}", spec_id).ok();
        return 1;
    }
    // mast/3 Phase 4a: the resolved component set is owned by the pure
    // `mast_inspect::attachment_set` projection (uses-derived). Attachment is
    // purely computed from `uses { component:X } from <domain>` imports — there
    // is no explicit `attached_to:` source anymore, so `source` is always
    // `implicit`.
    let components = mast_inspect::attachment_set(&corpus, spec_id);
    writeln!(out, "spec_id:    {}", spec_id).ok();
    writeln!(out, "source:     implicit").ok();
    writeln!(out, "components: {}", components.join(", ")).ok();
    0
}

/// Render a `NodeId::Child(ChildNodeId::Component(domain, name))` as the
/// canonical `<domain>.<name>` text form.
fn node_id_to_dotted(id: mast_store::NodeId) -> Option<String> {
    match id {
        mast_store::NodeId::Child(mast_store::ChildNodeId::Component(d, n)) => {
            Some(format!("{}.{}", d, n))
        }
        _ => None,
    }
}

// ─── governance subcommands ───────────────────────────────────────────────────

/// Compute the compliance status label per gov-cli R6 / R13 status_label.
///
/// - `CERTIFIED` when all tier rules are certified and none are waived
/// - `CERTIFIED WITH WAIVERS` when all non-waived rules are certified and at least one waived
/// - `CERTIFYING (N%)` when at least one rule is pending/uncertified
fn compliance_label(tier_rules: &HashSet<u32>, record: &DomainEnforcementRecord) -> String {
    if tier_rules.is_empty() {
        return "CERTIFYING (0%)".to_string();
    }
    let total = tier_rules.len();
    let certified_set: HashSet<u32> = record.certified.iter_u32().collect();
    let waived_set: HashSet<u32> = record.waived.iter_u32().collect();
    let certified_count = tier_rules
        .iter()
        .filter(|r| certified_set.contains(r))
        .count();
    let waived_count = tier_rules.iter().filter(|r| waived_set.contains(r)).count();
    let pending_count = tier_rules
        .iter()
        .filter(|r| !certified_set.contains(r) && !waived_set.contains(r))
        .count();

    if pending_count == 0 && waived_count == 0 {
        "CERTIFIED".to_string()
    } else if pending_count == 0 && waived_count > 0 {
        "CERTIFIED WITH WAIVERS".to_string()
    } else {
        let pct = (certified_count * 100) / total;
        format!("CERTIFYING ({}%)", pct)
    }
}

/// Format a sorted set of rule IDs as a compact range or comma list.
fn format_rule_ids(ids: &std::collections::HashSet<u32>) -> String {
    let mut sorted: Vec<u32> = ids.iter().copied().collect();
    sorted.sort_unstable();
    if sorted.is_empty() {
        return String::new();
    }
    // Try to form a contiguous range
    if sorted.len() > 1 {
        let min = *sorted.first().unwrap();
        let max = *sorted.last().unwrap();
        if (max - min + 1) as usize == sorted.len() {
            return format!("R{}-R{}", min, max);
        }
    }
    sorted
        .iter()
        .map(|id| format!("R{}", id))
        .collect::<Vec<_>>()
        .join(", ")
}

/// `mast describe governance <domain>` — gov-cli R4–R7.
pub fn run_describe_governance(
    root: &str,
    domain_id: &str,
    fmt: &crate::OutputFormat,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let (corpus, issues) = match load_corpus_for_cli(root, err) {
        Some(r) => r,
        None => return 1,
    };
    report_load_issues(&issues, err);

    let domain_spec_id = SpecId::new(domain_id);

    // Verify the domain exists
    if corpus.domain_by_id(domain_id).is_none() {
        writeln!(err, "describe governance: unknown domain {:?}", domain_id).ok();
        return 1;
    }

    let march_path = corpus
        .domain_by_id(domain_id)
        .map(|d| d.file_path.clone())
        .unwrap_or_default();

    let roots = corpus.domain_roots_for(&domain_spec_id);
    let enforcements = corpus.domain_enforcements_for(&domain_spec_id);

    // Collect active constitutions in corpus (sorted for determinism)
    let mut all_active_constitutions: Vec<String> = corpus
        .constitutions()
        .iter()
        .filter(|s| matches!(s.status, Lifecycle::Active))
        .map(|s| s.spec_id.as_str().to_string())
        .collect();
    all_active_constitutions.sort();

    // Enforced constitution IDs
    let enforced_ids: BTreeSet<&str> = enforcements
        .iter()
        .map(|e| e.constitution_id.as_str())
        .collect();

    // Count governed specs: specs whose Targets @file= paths prefix-match domain roots
    let governed_count = corpus
        .all_targets()
        .iter()
        .filter(|t| {
            let path = file_ref_path(&t.file_path);
            roots
                .iter()
                .any(|root_prefix| path.starts_with(root_prefix.as_str()))
        })
        .map(|t| t.spec_id.as_str().to_string())
        .collect::<BTreeSet<_>>()
        .len();

    if matches!(fmt, crate::OutputFormat::Json) {
        let mut enforcements_json = Vec::new();
        for record in &enforcements {
            let tier_rules =
                corpus.tier_rule_set(&SpecId::new(&record.constitution_id), &record.tier_name);
            let status = if let Some(ref rules) = tier_rules {
                compliance_label(rules, record)
            } else {
                "CERTIFYING (0%)".to_string()
            };
            enforcements_json.push(serde_json::json!({
                "constitution": record.constitution_id,
                "tier": record.tier_name,
                "certified": record.certified,
                "pending": record.pending,
                "waived": record.waived,
                "status": status,
            }));
        }
        let unenforced: Vec<&str> = all_active_constitutions
            .iter()
            .filter(|id| !enforced_ids.contains(id.as_str()))
            .map(|s| s.as_str())
            .collect();
        let obj = serde_json::json!({
            "domain": domain_id,
            "march_file": march_path,
            "roots": roots,
            "enforcements": enforcements_json,
            "unenforced_active_constitutions": unenforced,
            "governed_spec_count": governed_count,
        });
        writeln!(
            out,
            "{}",
            serde_json::to_string_pretty(&obj).unwrap_or_default()
        )
        .ok();
        return 0;
    }

    // Build the neutral view and render through the shared renderer so the
    // daemon path (cli/src/daemon.rs) emits byte-identical text (R7
    // one_renderer).
    let mut sorted_enforcements: Vec<&DomainEnforcementRecord> = enforcements.iter().collect();
    sorted_enforcements.sort_by_key(|e| e.constitution_id.as_str());

    let view_enforcements: Vec<GovernanceEnforcementView> = sorted_enforcements
        .iter()
        .map(|record| {
            let tier_rules =
                corpus.tier_rule_set(&SpecId::new(&record.constitution_id), &record.tier_name);
            let certified_set: HashSet<u32> = record.certified.iter_u32().collect();
            let waived_set: HashSet<u32> = record.waived.iter_u32().collect();
            let in_tier = |keep: &dyn Fn(&u32) -> bool| -> Vec<u32> {
                let mut v: Vec<u32> = tier_rules
                    .as_ref()
                    .map(|rules| rules.iter().copied().filter(|r| keep(r)).collect())
                    .unwrap_or_default();
                v.sort_unstable();
                v
            };
            let status = if let Some(ref rules) = tier_rules {
                compliance_label(rules, record)
            } else {
                "CERTIFYING (0%)".to_string()
            };
            GovernanceEnforcementView {
                constitution_id: record.constitution_id.clone(),
                tier_name: record.tier_name.clone(),
                certified_rules: in_tier(&|r| certified_set.contains(r)),
                pending_rules: in_tier(&|r| !certified_set.contains(r) && !waived_set.contains(r)),
                waived_rules: in_tier(&|r| waived_set.contains(r)),
                tier_total: tier_rules.as_ref().map(|r| r.len()).unwrap_or(0),
                status,
            }
        })
        .collect();

    let unenforced: Vec<String> = all_active_constitutions
        .iter()
        .filter(|id| !enforced_ids.contains(id.as_str()))
        .map(|s| s.to_string())
        .collect();

    let view = GovernanceDetailView {
        domain_id: domain_id.to_string(),
        march_file: march_path.to_string(),
        roots: roots.clone(),
        enforcements: view_enforcements,
        unenforced_active_constitutions: unenforced,
        governed_spec_count: governed_count,
    };
    render_governance_detail(&view, out);
    0
}

/// One enforcement row in a [`GovernanceDetailView`]: the in-tier rule-id sets,
/// the tier total, and the compliance status label.
pub(crate) struct GovernanceEnforcementView {
    pub constitution_id: String,
    pub tier_name: String,
    pub certified_rules: Vec<u32>,
    pub pending_rules: Vec<u32>,
    pub waived_rules: Vec<u32>,
    pub tier_total: usize,
    pub status: String,
}

/// Neutral input to [`render_governance_detail`] — the shared text shape for
/// `mast describe governance`. Both the in-process path
/// ([`run_describe_governance`]) and the daemon path build this from their
/// respective data sources so the rendered bytes are identical (R7).
pub(crate) struct GovernanceDetailView {
    pub domain_id: String,
    pub march_file: String,
    pub roots: Vec<String>,
    pub enforcements: Vec<GovernanceEnforcementView>,
    pub unenforced_active_constitutions: Vec<String>,
    pub governed_spec_count: usize,
}

/// The single text renderer for `mast describe governance` (R7 one_renderer).
pub(crate) fn render_governance_detail(view: &GovernanceDetailView, out: &mut dyn Write) {
    writeln!(out, "Domain: {}", view.domain_id).ok();
    writeln!(out, "March file: {}", view.march_file).ok();
    writeln!(out, "Roots: {}", view.roots.join(", ")).ok();
    writeln!(out).ok();

    for e in &view.enforcements {
        writeln!(out, "Constitution: {} [{}]", e.constitution_id, e.tier_name).ok();
        let cert: HashSet<u32> = e.certified_rules.iter().copied().collect();
        writeln!(
            out,
            "  Certified: {} ({}/{})",
            format_rule_ids(&cert),
            cert.len(),
            e.tier_total
        )
        .ok();
        if !e.pending_rules.is_empty() {
            let pend: HashSet<u32> = e.pending_rules.iter().copied().collect();
            writeln!(out, "  Pending: {}", format_rule_ids(&pend)).ok();
        }
        if !e.waived_rules.is_empty() {
            let waiv: HashSet<u32> = e.waived_rules.iter().copied().collect();
            writeln!(out, "  Waived: {}", format_rule_ids(&waiv)).ok();
        }
        writeln!(out, "  Status: {}", e.status).ok();
        writeln!(out).ok();
    }

    writeln!(out, "Unenforced active constitutions:").ok();
    if view.unenforced_active_constitutions.is_empty() {
        writeln!(out, "  (none)").ok();
    } else {
        for c in &view.unenforced_active_constitutions {
            writeln!(out, "  {}", c).ok();
        }
    }
    writeln!(out).ok();
    writeln!(out, "Governed spec count: {}", view.governed_spec_count).ok();
}

/// `mast describe governance-for <path>` — gov-cli R8–R11.
pub fn run_describe_governance_for(
    root: &str,
    path: &str,
    all: bool,
    fmt: &crate::OutputFormat,
    out: &mut dyn Write,
    _err: &mut dyn Write,
) -> i32 {
    let (corpus, issues) = match load_corpus_for_cli(root, _err) {
        Some(r) => r,
        None => return 1,
    };
    report_load_issues(&issues, _err);

    if all {
        // --all mode: show all domains with their roots
        let domains = corpus.domains();
        let mut domain_entries: Vec<(String, Vec<String>)> = domains
            .iter()
            .map(|d| {
                let roots = corpus.domain_roots_for(&d.spec_id);
                (d.spec_id.as_str().to_string(), roots)
            })
            .collect();
        domain_entries.sort_by(|a, b| a.0.cmp(&b.0));

        if matches!(fmt, crate::OutputFormat::Json) {
            let entries: Vec<serde_json::Value> = domain_entries
                .iter()
                .map(|(id, roots)| {
                    let march_path = corpus
                        .domain_by_id(id)
                        .map(|d| d.file_path.clone())
                        .unwrap_or_default();
                    serde_json::json!({
                        "domain": id,
                        "march_file": march_path,
                        "roots": roots,
                    })
                })
                .collect();

            let unclaimed: Vec<String> = Vec::new();

            let obj = serde_json::json!({
                "domains": entries,
                "unclaimed_paths": unclaimed,
            });
            writeln!(
                out,
                "{}",
                serde_json::to_string_pretty(&obj).unwrap_or_default()
            )
            .ok();
            return 0;
        }

        // Text table: DOMAIN  ROOTS
        writeln!(out, "DOMAIN\tROOTS").ok();
        for (id, roots) in &domain_entries {
            writeln!(out, "{}\t{}", id, roots.join(", ")).ok();
        }

        // Unclaimed top-level paths: collect path prefixes not covered by any root
        let all_roots: BTreeSet<String> = domain_entries
            .iter()
            .flat_map(|(_, roots)| roots.iter().cloned())
            .collect();
        let mut unclaimed_paths: BTreeSet<String> = BTreeSet::new();
        for t in &corpus.all_targets() {
            let fp = file_ref_path(&t.file_path);
            let covered = all_roots.iter().any(|r| fp.starts_with(r.as_str()));
            if !covered && !fp.is_empty() {
                let top = fp.split('/').next().unwrap_or(fp);
                if !top.is_empty() {
                    unclaimed_paths.insert(top.to_string());
                }
            }
        }
        if !unclaimed_paths.is_empty() {
            writeln!(
                out,
                "Unclaimed top-level paths: {}",
                unclaimed_paths.into_iter().collect::<Vec<_>>().join(", ")
            )
            .ok();
        }
        return 0;
    }

    // Single path resolution
    let domain_data_opt = corpus.governance_for(path);
    let domain_id_opt = domain_data_opt
        .as_ref()
        .map(|d| d.spec_id.as_str().to_string());

    let matching_root: Option<String> = domain_id_opt.as_ref().and_then(|did| {
        let roots = corpus.domain_roots_for(&SpecId::new(did));
        roots
            .iter()
            .filter(|r| path.starts_with(r.as_str()))
            .max_by_key(|r| r.len())
            .cloned()
    });

    if matches!(fmt, crate::OutputFormat::Json) {
        let obj = match &domain_id_opt {
            None => serde_json::json!({
                "file": path,
                "domain": null,
                "root": null,
                "enforced_constitutions": [],
            }),
            Some(did) => {
                let march_path = corpus
                    .domain_by_id(did)
                    .map(|d| d.file_path.clone())
                    .unwrap_or_default();
                let enforcements_list = corpus.domain_enforcements_for(&SpecId::new(did));
                let enforcements: Vec<serde_json::Value> = enforcements_list
                    .iter()
                    .map(|e| {
                        let tier_rules =
                            corpus.tier_rule_set(&SpecId::new(&e.constitution_id), &e.tier_name);
                        let rule_range =
                            tier_rules.map(|r| format_rule_ids(&r)).unwrap_or_default();
                        serde_json::json!({
                            "constitution": e.constitution_id,
                            "tier": e.tier_name,
                            "rule_range": rule_range,
                        })
                    })
                    .collect();
                serde_json::json!({
                    "file": path,
                    "domain": did,
                    "march_file": march_path,
                    "root": matching_root,
                    "enforced_constitutions": enforcements,
                })
            }
        };
        writeln!(
            out,
            "{}",
            serde_json::to_string_pretty(&obj).unwrap_or_default()
        )
        .ok();
        return 0;
    }

    // Text format
    writeln!(out, "File: {}", path).ok();
    let Some(did) = &domain_id_opt else {
        writeln!(out, "Domain: (none)").ok();
        return 0;
    };

    let march_path = corpus
        .domain_by_id(did)
        .map(|d| d.file_path.clone())
        .unwrap_or_default();

    writeln!(out, "Domain: {} ({})", did, march_path).ok();
    if let Some(r) = &matching_root {
        writeln!(out, "Root: {}", r).ok();
    }

    writeln!(out).ok();
    writeln!(out, "Enforced constitutions:").ok();
    let enforcements_list = corpus.domain_enforcements_for(&SpecId::new(did));
    let mut sorted_e: Vec<&DomainEnforcementRecord> = enforcements_list.iter().collect();
    sorted_e.sort_by_key(|e| e.constitution_id.as_str());
    for e in &sorted_e {
        let tier_rules = corpus.tier_rule_set(&SpecId::new(&e.constitution_id), &e.tier_name);
        let rule_range = tier_rules.as_ref().map(format_rule_ids).unwrap_or_default();
        writeln!(
            out,
            "  {} [{}] {}",
            e.constitution_id, e.tier_name, rule_range
        )
        .ok();
    }
    0
}

/// `mast describe constitution <id>` — gov-cli R12–R15.
pub fn run_describe_constitution(
    root: &str,
    id: &str,
    fmt: &crate::OutputFormat,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let (corpus, issues) = match load_corpus_for_cli(root, err) {
        Some(r) => r,
        None => return 1,
    };
    report_load_issues(&issues, err);

    let constitution_id = SpecId::new(id);

    // Verify the constitution exists and has tiers
    let tier_names = corpus.tier_names_for(&constitution_id);
    if tier_names.is_empty() {
        // Could be unknown or have no tiers block
        let spec = corpus.spec_by_id(id);
        if spec.is_none() {
            writeln!(err, "describe constitution: unknown constitution {:?}", id).ok();
            return 1;
        }
        // Spec exists but no tiers block — still report it
    }

    // Collect the spec's status and version
    let (status_str, version) = match corpus.spec_by_id(id) {
        Some(s) => (s.status.as_str().to_string(), s.version),
        None => ("unknown".to_string(), 0u32),
    };

    // Build sorted tier entries with position and resolved rules
    struct TierView {
        name: String,
        position: usize,
        resolved_rules: HashSet<u32>,
    }
    let sorted_tiers: Vec<TierView> = tier_names
        .iter()
        .enumerate()
        .map(|(pos, name)| {
            let rules = corpus
                .tier_rule_set(&constitution_id, name)
                .unwrap_or_default();
            TierView {
                name: name.clone(),
                position: pos,
                resolved_rules: rules,
            }
        })
        .collect();

    // Build per-domain compliance table using domains_enforcing facet
    let enforcing_pairs = corpus.domains_enforcing(&constitution_id);
    let mut enforcing_domains: BTreeMap<String, DomainEnforcementRecord> = BTreeMap::new();
    for (domain_id, _tier_name) in &enforcing_pairs {
        let records = corpus.domain_enforcements_for(&SpecId::new(domain_id));
        for record in records {
            if record.constitution_id == id {
                enforcing_domains.insert(domain_id.clone(), record);
            }
        }
    }
    let total_domains = corpus.domains().len();
    let unenforced_count = total_domains - enforcing_domains.len();

    if matches!(fmt, crate::OutputFormat::Json) {
        let tiers_json: Vec<serde_json::Value> = sorted_tiers
            .iter()
            .map(|t| {
                serde_json::json!({
                    "name": t.name,
                    "position": t.position,
                    "rules": format_rule_ids(&t.resolved_rules),
                })
            })
            .collect();
        let compliance_table: Vec<serde_json::Value> = enforcing_domains
            .iter()
            .map(|(domain_id, record)| {
                let tier_entry = sorted_tiers.iter().find(|t| t.name == record.tier_name);
                let tier_rules = tier_entry.map(|t| &t.resolved_rules);
                let certified_set: HashSet<u32> = record.certified.iter_u32().collect();
                let waived_set: HashSet<u32> = record.waived.iter_u32().collect();
                let certified_count = tier_rules
                    .map(|rules| rules.iter().filter(|r| certified_set.contains(r)).count())
                    .unwrap_or(0);
                let tier_total = tier_rules.map(|r| r.len()).unwrap_or(0);
                let pending_count = tier_rules
                    .map(|rules| {
                        rules
                            .iter()
                            .filter(|r| !certified_set.contains(r) && !waived_set.contains(r))
                            .count()
                    })
                    .unwrap_or(0);
                let waived_count = tier_rules
                    .map(|rules| rules.iter().filter(|r| waived_set.contains(r)).count())
                    .unwrap_or(0);
                let status = if let Some(rules) = tier_rules {
                    compliance_label(rules, record)
                } else {
                    "CERTIFYING (0%)".to_string()
                };
                serde_json::json!({
                    "domain": domain_id,
                    "tier": record.tier_name,
                    "certified": format!("{}/{}", certified_count, tier_total),
                    "pending": pending_count,
                    "waived": waived_count,
                    "status": status,
                })
            })
            .collect();
        let obj = serde_json::json!({
            "id": id,
            "status": status_str,
            "version": version,
            "tiers": tiers_json,
            "compliance_table": compliance_table,
            "unenforced_domains": unenforced_count,
        });
        writeln!(
            out,
            "{}",
            serde_json::to_string_pretty(&obj).unwrap_or_default()
        )
        .ok();
        return 0;
    }

    // Text format
    writeln!(out, "Constitution: {} (v{}, {})", id, version, status_str).ok();
    writeln!(out).ok();
    writeln!(out, "Tiers:").ok();
    for t in &sorted_tiers {
        writeln!(out, "  {}: {}", t.name, format_rule_ids(&t.resolved_rules)).ok();
    }
    writeln!(out).ok();

    // Compliance table header
    writeln!(out, "DOMAIN\tTIER\tCERTIFIED\tPENDING\tWAIVED\tSTATUS").ok();
    for (domain_id, record) in &enforcing_domains {
        let tier_entry = sorted_tiers.iter().find(|t| t.name == record.tier_name);
        let tier_rules = tier_entry.map(|t| &t.resolved_rules);
        let certified_set: HashSet<u32> = record.certified.iter_u32().collect();
        let waived_set: HashSet<u32> = record.waived.iter_u32().collect();
        let certified_count = tier_rules
            .map(|rules| rules.iter().filter(|r| certified_set.contains(r)).count())
            .unwrap_or(0);
        let tier_total = tier_rules.map(|r| r.len()).unwrap_or(0);
        let pending_count = tier_rules
            .map(|rules| {
                rules
                    .iter()
                    .filter(|r| !certified_set.contains(r) && !waived_set.contains(r))
                    .count()
            })
            .unwrap_or(0);
        let waived_count = tier_rules
            .map(|rules| rules.iter().filter(|r| waived_set.contains(r)).count())
            .unwrap_or(0);
        let status = if let Some(rules) = tier_rules {
            compliance_label(rules, record)
        } else {
            "CERTIFYING (0%)".to_string()
        };
        writeln!(
            out,
            "{}\t{}\t{}/{}\t{}\t{}\t{}",
            domain_id,
            record.tier_name,
            certified_count,
            tier_total,
            pending_count,
            waived_count,
            status
        )
        .ok();
    }
    writeln!(out).ok();
    writeln!(out, "Unenforced domains: {}", unenforced_count).ok();
    0
}

/// Parses anchor flags of the form "R<n>=symbol[,symbol...]".
pub(crate) fn parse_anchors(
    flags: &[String],
) -> Result<HashMap<mast_lang_ast::RuleId, Vec<String>>, String> {
    let mut out: HashMap<mast_lang_ast::RuleId, Vec<String>> = HashMap::new();
    for f in flags {
        let eq = match f.find('=') {
            None => {
                return Err(format!(
                    "inspect graduate: malformed --anchor {:?} (expected R<n>=symbol[,symbol])",
                    f
                ))
            }
            Some(i) => i,
        };
        if eq <= 1 || !f.starts_with('R') {
            return Err(format!(
                "inspect graduate: malformed --anchor {:?} (expected R<n>=symbol[,symbol])",
                f
            ));
        }
        let id_str = &f[1..eq];
        let id_u32: u32 = id_str.parse().map_err(|_| {
            format!(
                "inspect graduate: malformed --anchor {:?} (rule ID not a valid integer)",
                f
            )
        })?;
        if id_u32 == 0 {
            return Err(format!(
                "inspect graduate: rule ID must be positive in {:?}",
                f
            ));
        }
        let id = mast_lang_ast::RuleId::new(id_u32);
        let rhs = &f[eq + 1..];
        if rhs.is_empty() {
            return Err(format!("inspect graduate: empty anchor in {:?}", f));
        }
        let syms: Vec<&str> = rhs.split(',').collect();
        let entry = out.entry(id).or_default();
        let mut seen: std::collections::HashSet<String> = entry.iter().cloned().collect();
        for s in syms {
            if s.is_empty() {
                return Err(format!("inspect graduate: empty anchor in {:?}", f));
            }
            if !seen.insert(s.to_string()) {
                return Err(format!(
                    "inspect graduate: duplicate anchor {:?} for rule R{}",
                    s, id
                ));
            }
            entry.push(s.to_string());
        }
    }
    Ok(out)
}

#[cfg(test)]
mod render_tests {
    use super::*;

    // R7 one_renderer: render_governance_detail is the single text shape that
    // BOTH the in-process path (run_describe_governance) and the daemon path
    // (cli::daemon describe governance) build a view for and call. This pins
    // the exact bytes — rule-id lists on Certified/Pending/Waived, the
    // (certified/tier_total) denominator, and omission of empty Pending/Waived
    // lines — so the two paths cannot drift.
    #[test]
    fn governance_detail_renders_rule_id_lists_and_denominator() {
        let view = GovernanceDetailView {
            domain_id: "lang".to_string(),
            march_file: "specs/lang.march".to_string(),
            roots: vec!["lang/".to_string()],
            enforcements: vec![GovernanceEnforcementView {
                constitution_id: "gov-baseline".to_string(),
                tier_name: "full".to_string(),
                certified_rules: vec![1, 2, 3],
                pending_rules: vec![4],
                waived_rules: vec![],
                tier_total: 4,
                status: "CERTIFYING (75%)".to_string(),
            }],
            unenforced_active_constitutions: vec![],
            governed_spec_count: 2,
        };
        let mut out = Vec::new();
        render_governance_detail(&view, &mut out);
        let s = String::from_utf8(out).unwrap();
        let expected = "\
Domain: lang
March file: specs/lang.march
Roots: lang/

Constitution: gov-baseline [full]
  Certified: R1-R3 (3/4)
  Pending: R4
  Status: CERTIFYING (75%)

Unenforced active constitutions:
  (none)

Governed spec count: 2
";
        assert_eq!(s, expected);
        // Waived line is omitted (empty set); Pending line present (non-empty).
        assert!(
            !s.contains("Waived:"),
            "empty waived set must omit the line"
        );
    }
}

#![forbid(unsafe_code)]
//! `mast cite` subcommand implementation: `ack` and `list`.

use mast_lang_ast::{CiteEntry, CiteTarget, Lifecycle};
use mast_lint::{
    cite::{
        cite_hash, invariant_cite_hash, load_lockfile, lockfile_path, now_rfc3339, write_lockfile,
        LockRow, CITE_HASH_PREFIX,
    },
    link, SpecGraph,
};
use std::collections::{HashMap, HashSet};
use std::io::Write;

/// The lockfile `to` handle for a cite entry: `spec.R<n>` for a rule cite,
/// `spec.I<n>.name` for an invariant cite. A bare invariant cite (no `.name`)
/// has no stable handle, so it falls back to `spec.I<n>` — the linker rejects
/// it via `cite/invariant-needs-name` before any ack is meaningful.
fn cite_to_key(ce: &CiteEntry) -> String {
    match &ce.target {
        CiteTarget::Rule => format!("{}.R{}", ce.spec_id, ce.rule_id),
        CiteTarget::Invariant { name: Some(name) } => {
            format!("{}.I{}.{}", ce.spec_id, ce.rule_id, name)
        }
        CiteTarget::Invariant { name: None } => format!("{}.I{}", ce.spec_id, ce.rule_id),
    }
}

/// Recompute the content-pin hash of a cite's target, or `None` when the
/// target spec/rule/invariant is absent from the corpus (unknown-target).
fn cite_target_hash(graph: &SpecGraph, ce: &CiteEntry) -> Option<String> {
    let tgt = graph.specs.get(ce.spec_id.as_str())?;
    match &ce.target {
        CiteTarget::Rule => tgt
            .sf
            .rules
            .iter()
            .find(|r| r.rule_id.get() == ce.rule_id)
            .map(cite_hash),
        CiteTarget::Invariant { name: Some(name) } => tgt
            .sf
            .invariant_entries
            .iter()
            .find(|i| i.id.n == ce.rule_id && i.id.name.as_deref() == Some(name.as_str()))
            .map(invariant_cite_hash),
        // Bare invariant cite has no resolvable handle.
        CiteTarget::Invariant { name: None } => None,
    }
}

// ── Citation state ────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
enum CiteState {
    Fresh,
    Stale,
    /// Hash has an unrecognized prefix (forward-compat) or target not found.
    Unknown,
    /// No lockfile row exists for this citation.
    MissingLock,
}

impl CiteState {
    fn as_str(&self) -> &'static str {
        match self {
            CiteState::Fresh => "fresh",
            CiteState::Stale => "stale",
            CiteState::Unknown => "unknown",
            CiteState::MissingLock => "missing-lock",
        }
    }

    fn is_nonclean(&self) -> bool {
        !matches!(self, CiteState::Fresh)
    }

    /// R13: only `Unknown` and `MissingLock` map to error-severity linker
    /// findings; `Stale` maps to the warning-severity `stale_pin` finding.
    /// `--check` exits non-zero only for these error-severity states so that
    /// its exit code agrees with `mast lint ci` (which exits 0 for
    /// warning-only corpora per `CliOutcome::exit_code`).
    fn is_error_severity(&self) -> bool {
        matches!(self, CiteState::Unknown | CiteState::MissingLock)
    }
}

// ── Output record ─────────────────────────────────────────────────────────────

#[derive(Debug)]
struct CiteResult {
    from: String,
    to: String,
    state: String,
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// Parse `"<spec-id>.R<n>"` into `(spec_id, rule_id)`.
///
/// Returns `None` for anything that doesn't match the expected shape.
pub fn parse_rule_ref(s: &str) -> Option<(String, u32)> {
    let pos = s.rfind(".R")?;
    let spec_id = s[..pos].to_string();
    let n: u32 = s[pos + 2..].parse().ok()?;
    if spec_id.is_empty() || n == 0 {
        return None;
    }
    Some((spec_id, n))
}

/// Collect all live (from_key, to_key) pairs across the corpus.
///
/// Skips retired citing rules. Used for lockfile pruning.
fn collect_all_live(graph: &SpecGraph) -> HashSet<(String, String)> {
    let mut live = HashSet::new();
    let mut spec_ids: Vec<&str> = graph.specs.keys().map(|k| k.as_str()).collect();
    spec_ids.sort_unstable();
    for sid in spec_ids {
        // Cite-collection is L7-only — `.march` / `.mtypes` files do not
        // carry `Cites` clauses. The L7 `specs` registry is homogeneous
        // so no per-kind filter is needed.
        let spec = &graph.specs[sid];
        let sf = &spec.sf;
        let citing_spec = sf.spec_id.as_str();
        for rule in &sf.rules {
            if matches!(rule.rule_status, Lifecycle::Retired) {
                continue;
            }
            let from_key = format!("{}.R{}", citing_spec, rule.rule_id.get());
            for ce in &rule.cites {
                live.insert((from_key.clone(), cite_to_key(ce)));
            }
        }
    }
    live
}

/// One entry to process: (from_key, to_key, computed_hash_of_target).
///
/// `new_hash` is `None` when the target spec or rule is not in the corpus
/// (unknown-target case → state = `unknown`).
struct CiteWork {
    from: String,
    to: String,
    new_hash: Option<String>,
}

/// Collect citations to process, applying optional filters.
///
/// - `rule_filter`: `"spec.R<n>"` to restrict to one citing rule, `""` for all.
/// - `upstream_filter`: `"spec.R<n>"` to restrict to cites targeting that rule, `""` for all.
fn collect_work(graph: &SpecGraph, rule_filter: &str, upstream_filter: &str) -> Vec<CiteWork> {
    let rule_parsed: Option<(String, u32)> = if rule_filter.is_empty() {
        None
    } else {
        parse_rule_ref(rule_filter)
    };
    let upstream_parsed: Option<(String, u32)> = if upstream_filter.is_empty() {
        None
    } else {
        parse_rule_ref(upstream_filter)
    };

    let mut work = Vec::new();
    let mut spec_ids: Vec<&str> = graph.specs.keys().map(|k| k.as_str()).collect();
    spec_ids.sort_unstable();

    for sid in spec_ids {
        // Cite-work generation is L7-only — the L7 `specs` registry is
        // homogeneous so no per-kind filter is needed.
        let spec = &graph.specs[sid];
        let sf = &spec.sf;
        let citing_spec = sf.spec_id.as_str();
        for rule in &sf.rules {
            if matches!(rule.rule_status, Lifecycle::Retired) {
                continue;
            }
            let citing_rule_id = rule.rule_id.get();

            // Apply rule_filter
            if let Some((ref fs, fid)) = rule_parsed {
                if citing_spec != fs.as_str() || citing_rule_id != fid {
                    continue;
                }
            }

            let from_key = format!("{}.R{}", citing_spec, citing_rule_id);
            for ce in &rule.cites {
                // Apply upstream_filter
                if let Some((ref us, uid)) = upstream_parsed {
                    if ce.spec_id.as_str() != us.as_str() || ce.rule_id != uid {
                        continue;
                    }
                }

                let to_key = cite_to_key(ce);
                // Cites target an `.mspec` rule (`spec.R<n>`) or a rules-section
                // invariant (`spec.I<n>.name`); both live in the L7 `specs`
                // registry, so the lookup is the entire story.
                let new_hash = cite_target_hash(graph, ce);

                work.push(CiteWork {
                    from: from_key.clone(),
                    to: to_key,
                    new_hash,
                });
            }
        }
    }
    work
}

/// Compute citation state given a lockfile row map.
fn compute_state(
    key: &(String, String),
    new_hash: &Option<String>,
    row_map: &HashMap<(String, String), String>,
) -> CiteState {
    match new_hash {
        None => CiteState::Unknown,
        Some(h) => {
            if !h.starts_with(CITE_HASH_PREFIX) {
                return CiteState::Unknown;
            }
            match row_map.get(key) {
                None => CiteState::MissingLock,
                Some(stored) if stored == h => CiteState::Fresh,
                Some(_) => CiteState::Stale,
            }
        }
    }
}

// ── Public entry points ───────────────────────────────────────────────────────

/// Run `mast cite ack`.
///
/// Modes (mutually exclusive scope; `check` is a modifier):
/// - `rule`: single citing rule `"spec.R<n>"`
/// - `all`: all citing rules in corpus
/// - `upstream`: all cites pointing at `"spec.R<n>"`
/// - `check` alone (no scope): same as `all` but read-only
///
/// Auto-prunes dangling lockfile rows on every non-check write.
/// Help text surfaces the prune-during-ack behavior per R10 `prune_documentation`.
pub fn run_cite_ack(
    root: &str,
    rule: &str,
    all: bool,
    upstream: &str,
    check: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    // Validate scope
    let has_scope = !rule.is_empty() || all || !upstream.is_empty();
    if !has_scope && !check {
        writeln!(
            err,
            "cite ack: specify a rule (e.g. spec.R1), --all, --upstream <rule>, or --check"
        )
        .ok();
        return 1;
    }

    // Validate rule/upstream arg shapes
    if !rule.is_empty() && parse_rule_ref(rule).is_none() {
        writeln!(
            err,
            "cite ack: invalid rule reference '{}' (expected spec.R<n>)",
            rule
        )
        .ok();
        return 1;
    }
    if !upstream.is_empty() && parse_rule_ref(upstream).is_none() {
        writeln!(
            err,
            "cite ack: invalid upstream reference '{}' (expected spec.R<n>)",
            upstream
        )
        .ok();
        return 1;
    }

    // Load spec graph
    let graph = link(root);

    // Load config + lockfile
    let cfg = match mast_config::load(root) {
        Ok(c) => c,
        Err(e) => {
            writeln!(err, "cite ack: {}", e).ok();
            return 1;
        }
    };
    let lf_path = lockfile_path(&cfg);
    let existing_rows = match load_lockfile(&lf_path) {
        Ok(Some(lf)) => lf.rows,
        Ok(None) => vec![],
        Err(e) => {
            writeln!(err, "cite ack: {}", e).ok();
            return 1;
        }
    };

    // Build current row maps: (from, to) -> hash, and (from, to) -> acked_at.
    // The acked_at lookup powers `idempotent_write` (R9): a row whose hash
    // is unchanged retains its existing `acked_at` value verbatim instead of
    // being rewritten with `now_rfc3339()`.
    let row_map: HashMap<(String, String), String> = existing_rows
        .iter()
        .map(|r| ((r.from.clone(), r.to.clone()), r.hash.clone()))
        .collect();
    let acked_at_map: HashMap<(String, String), String> = existing_rows
        .iter()
        .map(|r| ((r.from.clone(), r.to.clone()), r.acked_at.clone()))
        .collect();

    // Collect work items
    let work = collect_work(&graph, rule, upstream);

    // Also collect all live pairs for pruning (needed in non-check mode)
    let all_live = if !check {
        collect_all_live(&graph)
    } else {
        HashSet::new()
    };

    // Process each cite
    let mut results: Vec<CiteResult> = Vec::new();
    let mut any_error = false;
    let mut new_rows_for_scope: Vec<LockRow> = Vec::new();
    let mut scope_keys: HashSet<(String, String)> = HashSet::new();

    for item in &work {
        let key = (item.from.clone(), item.to.clone());
        scope_keys.insert(key.clone());

        let state = compute_state(&key, &item.new_hash, &row_map);
        // R13: exit non-zero only for error-severity states (unknown, missing-lock);
        // stale is warning-severity and must not trigger a non-zero exit in --check mode.
        if state.is_error_severity() {
            any_error = true;
        }

        // Build new row for write mode (skip unknown-target cites).
        // R9 idempotent_write: reuse the existing `acked_at` when the hash
        // is unchanged so a no-op ack does not bump timestamps and produce
        // gratuitous PR diff churn.
        if !check {
            if let Some(ref new_hash) = item.new_hash {
                let acked_at = match acked_at_map.get(&key) {
                    Some(prev) if row_map.get(&key) == Some(new_hash) => prev.clone(),
                    _ => now_rfc3339(),
                };
                new_rows_for_scope.push(LockRow {
                    from: item.from.clone(),
                    to: item.to.clone(),
                    hash: new_hash.clone(),
                    acked_at,
                });
            }
        }

        // State label: show "acked" for non-fresh entries that we're updating
        let state_label = if !check && state.is_nonclean() && item.new_hash.is_some() {
            "acked".to_string()
        } else {
            state.as_str().to_string()
        };
        results.push(CiteResult {
            from: item.from.clone(),
            to: item.to.clone(),
            state: state_label,
        });
    }

    // Write lockfile (non-check mode only)
    if !check {
        // Containment gate: lockfile path must stay lexically within the
        // project root after normalization per R9 lockfile_within_root.
        // mast_config::load already validates `specs_dir` containment at
        // load time, so this is belt-and-suspenders against any future
        // code path that synthesizes a lockfile path some other way.
        // Note: this is a lexical check; symlink resolution is out of
        // scope (see `ensure_within_root` docs).
        if let Err(e) = mast_internal_utils::path::ensure_within_root(&cfg.root, &lf_path) {
            writeln!(err, "cite ack: {}", e).ok();
            return 1;
        }
        let mut merged: Vec<LockRow> = existing_rows
            .into_iter()
            .filter(|r| {
                let k = (r.from.clone(), r.to.clone());
                all_live.contains(&k) && !scope_keys.contains(&k)
            })
            .collect();
        merged.extend(new_rows_for_scope);
        if let Err(e) = write_lockfile(&lf_path, merged) {
            writeln!(err, "cite ack: {}", e).ok();
            return 1;
        }
    }

    // Render output
    for r in &results {
        writeln!(out, "{}  {}  {}", r.from, r.to, r.state).ok();
    }

    if check && any_error {
        1
    } else {
        0
    }
}

/// Run `mast cite list`.
///
/// Prints all citations in the corpus with their current state.
/// Pass `rule_filter = "spec.R<n>"` to restrict to citations on one rule.
/// States: `fresh`, `stale`, `unknown`, `missing-lock`.
pub fn run_cite_list(
    root: &str,
    rule_filter: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    if !rule_filter.is_empty() && parse_rule_ref(rule_filter).is_none() {
        writeln!(
            err,
            "cite list: invalid rule reference '{}' (expected spec.R<n>)",
            rule_filter
        )
        .ok();
        return 1;
    }

    let graph = link(root);

    let cfg = match mast_config::load(root) {
        Ok(c) => c,
        Err(e) => {
            writeln!(err, "cite list: {}", e).ok();
            return 1;
        }
    };
    let lf_path = lockfile_path(&cfg);
    let existing_rows = match load_lockfile(&lf_path) {
        Ok(Some(lf)) => lf.rows,
        Ok(None) => vec![],
        Err(e) => {
            writeln!(err, "cite list: {}", e).ok();
            return 1;
        }
    };

    let row_map: HashMap<(String, String), String> = existing_rows
        .iter()
        .map(|r| ((r.from.clone(), r.to.clone()), r.hash.clone()))
        .collect();

    let work = collect_work(&graph, rule_filter, "");

    let results: Vec<CiteResult> = work
        .iter()
        .map(|item| {
            let key = (item.from.clone(), item.to.clone());
            let state = compute_state(&key, &item.new_hash, &row_map);
            CiteResult {
                from: item.from.clone(),
                to: item.to.clone(),
                state: state.as_str().to_string(),
            }
        })
        .collect();

    for r in &results {
        writeln!(out, "{}  {}  {}", r.from, r.to, r.state).ok();
    }
    0
}

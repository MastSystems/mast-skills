#![forbid(unsafe_code)]

use mast_store::Corpus;
use std::collections::{HashMap, HashSet, VecDeque};

use crate::{Confidence, Participants, PatternKind, PatternMatch};

pub fn detect_three_phase_pipeline(corpus: &Corpus) -> Vec<PatternMatch> {
    use mast_lang_ast::SpecId;

    let connections = corpus.connections();
    let mut out: Vec<PatternMatch> = Vec::new();

    let mut domains = corpus.domains();
    domains.sort_unstable_by(|a, b| a.spec_id.cmp(&b.spec_id));

    for domain in &domains {
        // Build adjacency within this domain.
        let mut out_neighbors: HashMap<&str, Vec<&str>> = HashMap::new();
        let mut in_count: HashMap<&str, usize> = HashMap::new();

        for conn in connections.iter().filter(|c| c.domain_id == domain.spec_id) {
            out_neighbors
                .entry(conn.from.as_str())
                .or_default()
                .push(conn.to.as_str());
            *in_count.entry(conn.to.as_str()).or_insert(0) += 1;
            // Ensure the source is present in in_count so head detection works.
            in_count.entry(conn.from.as_str()).or_insert(0);
        }

        // Sort neighbor lists for deterministic walk order.
        for ns in out_neighbors.values_mut() {
            ns.sort_unstable();
        }

        // Heads: components with out-edges and zero in-edges within this domain.
        let mut heads: Vec<&str> = out_neighbors
            .keys()
            .copied()
            .filter(|&n| in_count.get(n).copied().unwrap_or(0) == 0)
            .collect();
        heads.sort_unstable();

        let mut emitted: HashSet<Vec<String>> = HashSet::new();

        for head in heads {
            let mut chain: Vec<String> = vec![head.to_string()];
            let mut current = head;

            while let Some(neighbors) = out_neighbors.get(current) {
                // Strict linear walk: exactly 1 outbound from current.
                if neighbors.len() != 1 {
                    break;
                }
                let next = neighbors[0];
                // Next must have exactly 1 inbound to stay linear.
                if in_count.get(next).copied().unwrap_or(0) != 1 {
                    break;
                }
                chain.push(next.to_string());
                current = next;
            }

            if chain.len() >= 3 && !emitted.contains(&chain) {
                emitted.insert(chain.clone());
                let domain_id: SpecId = domain.spec_id.clone();
                out.push(PatternMatch {
                    kind: PatternKind::ThreePhasePipeline,
                    participants: Participants::Chain {
                        domain: domain_id.clone(),
                        components: chain.clone(),
                    },
                    summary: format!(
                        "{}: linear pipeline {}",
                        domain_id.as_str(),
                        chain.join(" -> ")
                    ),
                    confidence: Confidence::structural(),
                });
            }
        }
    }

    out
}

pub fn detect_parent_catalog(corpus: &Corpus) -> Vec<PatternMatch> {
    use mast_lang_ast::SpecId;

    let mut by_parent: HashMap<SpecId, Vec<SpecId>> = HashMap::new();

    for ext in corpus.all_extends() {
        by_parent
            .entry(ext.parent_spec_id.clone())
            .or_default()
            .push(ext.child_spec_id.clone());
    }

    let mut parents: Vec<&SpecId> = by_parent
        .keys()
        .filter(|p| by_parent[*p].len() >= 2)
        .collect();
    parents.sort_unstable();

    parents
        .into_iter()
        .map(|parent| {
            let mut children = by_parent[parent].clone();
            children.sort_unstable();
            PatternMatch {
                kind: PatternKind::ParentCatalog,
                participants: Participants::Parent {
                    parent: parent.clone(),
                    children: children.clone(),
                },
                summary: format!(
                    "{} is extended by {} specs: {}",
                    parent.as_str(),
                    children.len(),
                    children
                        .iter()
                        .map(|c| c.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                confidence: Confidence::structural(),
            }
        })
        .collect()
}

pub fn detect_extension_chain(corpus: &Corpus) -> Vec<PatternMatch> {
    use mast_lang_ast::SpecId;

    let extends = corpus.all_extends();

    // child -> parent
    let child_to_parent: HashMap<SpecId, SpecId> = extends
        .iter()
        .map(|e| (e.child_spec_id.clone(), e.parent_spec_id.clone()))
        .collect();

    // Which specs serve as parents (non-leaf in the extends tree).
    let parent_ids: HashSet<&SpecId> = extends.iter().map(|e| &e.parent_spec_id).collect();

    // Leaves: specs that are children but not parents themselves.
    let mut leaves: Vec<&SpecId> = child_to_parent
        .keys()
        .filter(|id| !parent_ids.contains(*id))
        .collect();
    leaves.sort_unstable();

    let mut out: Vec<PatternMatch> = Vec::new();

    for leaf in leaves {
        let mut chain: Vec<SpecId> = vec![leaf.clone()];
        // visited guards against cycles in malformed input.
        let mut visited: HashSet<SpecId> = HashSet::new();
        visited.insert(leaf.clone());

        let mut current: &SpecId = leaf;
        while let Some(parent) = child_to_parent.get(current) {
            if visited.contains(parent) {
                break;
            }
            visited.insert(parent.clone());
            chain.push(parent.clone());
            current = parent;
        }

        // depth >= 2 means chain has at least 3 entries (leaf + child + grandparent).
        if chain.len() >= 3 {
            chain.reverse(); // present root-first
            out.push(PatternMatch {
                kind: PatternKind::ExtensionChain,
                participants: Participants::Lineage {
                    chain: chain.clone(),
                },
                summary: format!(
                    "extension chain of depth {}: {}",
                    chain.len() - 1,
                    chain
                        .iter()
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(" -> ")
                ),
                confidence: Confidence::structural(),
            });
        }
    }

    out
}

fn stddev_threshold(counts: &[usize]) -> usize {
    if counts.is_empty() {
        return 0;
    }
    let n = counts.len() as f64;
    let mean = counts.iter().sum::<usize>() as f64 / n;
    let variance = counts
        .iter()
        .map(|&c| (c as f64 - mean).powi(2))
        .sum::<f64>()
        / n;
    let threshold = mean + 2.0 * variance.sqrt();
    // Floor at 3 so trivially small corpora still produce meaningful results.
    (threshold.ceil() as usize).max(3)
}

pub fn detect_fan_out_hub(corpus: &Corpus, _threshold: usize) -> Vec<PatternMatch> {
    use mast_lang_ast::SpecId;

    let mut dependents_by_dep: HashMap<SpecId, Vec<SpecId>> = HashMap::new();

    for dep in corpus.all_deps() {
        dependents_by_dep
            .entry(dep.imported_spec_id.clone())
            .or_default()
            .push(dep.importer_spec_id.clone());
    }

    let counts: Vec<usize> = dependents_by_dep.values().map(|v| v.len()).collect();
    let threshold = stddev_threshold(&counts);

    let mut hubs: Vec<&SpecId> = dependents_by_dep
        .keys()
        .filter(|k| dependents_by_dep[*k].len() >= threshold)
        .collect();
    hubs.sort_unstable();

    hubs.into_iter()
        .map(|hub| {
            let mut dependents = dependents_by_dep[hub].clone();
            dependents.sort_unstable();
            PatternMatch {
                kind: PatternKind::FanOutHub,
                participants: Participants::Hub {
                    hub: hub.clone(),
                    dependents: dependents.clone(),
                },
                summary: format!(
                    "{} is depended on by {} specs (threshold: {})",
                    hub.as_str(),
                    dependents.len(),
                    threshold,
                ),
                confidence: Confidence::heuristic(0.9),
            }
        })
        .collect()
}

pub fn detect_spec_trio(corpus: &Corpus) -> Vec<PatternMatch> {
    use mast_store::SpecId;

    let deps = corpus.all_deps();
    let targets = corpus.all_targets();
    let extends = corpus.all_extends();

    let mut dep_degree: HashMap<SpecId, usize> = HashMap::new();
    for d in &deps {
        *dep_degree.entry(d.importer_spec_id.clone()).or_default() += 1;
        *dep_degree.entry(d.imported_spec_id.clone()).or_default() += 1;
    }
    let degree_counts: Vec<usize> = dep_degree.values().copied().collect();
    let hub_threshold = stddev_threshold(&degree_counts);
    let is_hub = |id: &SpecId| dep_degree.get(id).copied().unwrap_or(0) >= hub_threshold;

    // Small integer tags for relationship types avoid per-edge String alloc and
    // let us measure how many distinct types connect each trio.
    const TAG_DEP: u8 = 0;
    const TAG_TARGET: u8 = 1;
    const TAG_EXTENDS: u8 = 2;

    let mut adj: HashMap<SpecId, HashSet<SpecId>> = HashMap::new();
    let mut edge_tags: HashMap<(SpecId, SpecId), HashSet<u8>> = HashMap::new();

    let mut add_edge = |a: SpecId, b: SpecId, tag: u8| {
        if a == b {
            return;
        }
        let (lo, hi) = if a < b {
            (a.clone(), b.clone())
        } else {
            (b.clone(), a.clone())
        };
        adj.entry(lo.clone()).or_default().insert(hi.clone());
        adj.entry(hi.clone()).or_default().insert(lo.clone());
        edge_tags.entry((lo, hi)).or_default().insert(tag);
    };

    for d in &deps {
        if !is_hub(&d.importer_spec_id) && !is_hub(&d.imported_spec_id) {
            add_edge(
                d.importer_spec_id.clone(),
                d.imported_spec_id.clone(),
                TAG_DEP,
            );
        }
    }

    // Specs sharing a target file are treated as undirectedly related.
    let mut file_to_specs: HashMap<String, Vec<SpecId>> = HashMap::new();
    for t in &targets {
        file_to_specs
            .entry(t.file_path.clone())
            .or_default()
            .push(t.spec_id.clone());
    }
    for specs in file_to_specs.values() {
        for i in 0..specs.len() {
            for j in (i + 1)..specs.len() {
                let a = &specs[i];
                let b = &specs[j];
                if !is_hub(a) && !is_hub(b) {
                    add_edge(a.clone(), b.clone(), TAG_TARGET);
                }
            }
        }
    }

    for e in &extends {
        if !is_hub(&e.child_spec_id) && !is_hub(&e.parent_spec_id) {
            add_edge(
                e.child_spec_id.clone(),
                e.parent_spec_id.clone(),
                TAG_EXTENDS,
            );
        }
    }

    // Triangle enumeration: for each A, for each B in neighbours(A) where B > A,
    // for each C in neighbours(A) ∩ neighbours(B) where C > B.
    let mut all_spec_ids: Vec<SpecId> = adj.keys().cloned().collect();
    all_spec_ids.sort_unstable();

    let mut trios: Vec<([SpecId; 3], usize, usize)> = Vec::new();

    for a in &all_spec_ids {
        let neighbors_a = match adj.get(a) {
            Some(n) => n,
            None => continue,
        };
        let mut b_candidates: Vec<&SpecId> = neighbors_a.iter().filter(|b| *b > a).collect();
        b_candidates.sort_unstable();

        for b in b_candidates {
            let neighbors_b = match adj.get(b) {
                Some(n) => n,
                None => continue,
            };
            let mut c_candidates: Vec<&SpecId> = neighbors_a
                .iter()
                .filter(|c| *c > b && neighbors_b.contains(*c))
                .collect();
            c_candidates.sort_unstable();

            for c in c_candidates {
                let lo_ab = if a < b {
                    (a.clone(), b.clone())
                } else {
                    (b.clone(), a.clone())
                };
                let lo_ac = if a < c {
                    (a.clone(), c.clone())
                } else {
                    (c.clone(), a.clone())
                };
                let lo_bc = if b < c {
                    (b.clone(), c.clone())
                } else {
                    (c.clone(), b.clone())
                };

                let tags_ab = edge_tags.get(&lo_ab).map(|s| s.len()).unwrap_or(0);
                let tags_ac = edge_tags.get(&lo_ac).map(|s| s.len()).unwrap_or(0);
                let tags_bc = edge_tags.get(&lo_bc).map(|s| s.len()).unwrap_or(0);
                let edge_count = tags_ab + tags_ac + tags_bc;

                let mut all_tags: HashSet<u8> = HashSet::new();
                if let Some(s) = edge_tags.get(&lo_ab) {
                    all_tags.extend(s);
                }
                if let Some(s) = edge_tags.get(&lo_ac) {
                    all_tags.extend(s);
                }
                if let Some(s) = edge_tags.get(&lo_bc) {
                    all_tags.extend(s);
                }
                let type_count = all_tags.len();

                trios.push(([a.clone(), b.clone(), c.clone()], edge_count, type_count));
            }
        }
    }

    // Sort by edge_count descending for most-connected first; break ties by specs
    // ascending so output is deterministic.
    trios.sort_unstable_by(|x, y| y.1.cmp(&x.1).then_with(|| x.0.cmp(&y.0)));
    trios.truncate(20);

    trios
        .into_iter()
        .map(|(specs, edge_count, type_count)| {
            let confidence = if type_count >= 2 {
                Confidence::heuristic(0.8)
            } else {
                Confidence::heuristic(0.6)
            };
            let summary = format!(
                "spec trio: {} — {} — {} ({} edges, {} relationship type{})",
                specs[0],
                specs[1],
                specs[2],
                edge_count,
                type_count,
                if type_count == 1 { "" } else { "s" }
            );
            PatternMatch {
                kind: PatternKind::SpecTrio,
                participants: Participants::Trio { specs, edge_count },
                summary,
                confidence,
            }
        })
        .collect()
}

pub fn detect_shared_target_conflict(corpus: &Corpus) -> Vec<PatternMatch> {
    use mast_store::SpecId;

    // Group target file_paths by distinct specs that declare them.
    let mut file_to_specs: HashMap<String, Vec<SpecId>> = HashMap::new();
    for t in corpus.all_targets() {
        let specs = file_to_specs.entry(t.file_path.clone()).or_default();
        if !specs.contains(&t.spec_id) {
            specs.push(t.spec_id.clone());
        }
    }

    // Collect files claimed by 2+ distinct specs and sort for determinism.
    let mut conflicts: Vec<(String, Vec<SpecId>)> = file_to_specs
        .into_iter()
        .filter(|(_, specs)| specs.len() >= 2)
        .collect();
    conflicts.sort_unstable_by(|a, b| a.0.cmp(&b.0));

    conflicts
        .into_iter()
        .map(|(file_path, mut specs)| {
            specs.sort_unstable();
            let summary = format!(
                "shared target: {} claimed by {} specs ({})",
                file_path,
                specs.len(),
                specs
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            PatternMatch {
                kind: PatternKind::SharedTargetConflict,
                participants: Participants::SharedFile { file_path, specs },
                summary,
                confidence: Confidence::structural(),
            }
        })
        .collect()
}

pub fn detect_co_citation_cluster(corpus: &Corpus) -> Vec<PatternMatch> {
    use mast_lang_ast::RuleId;
    use mast_store::SpecId;

    // Group citations by (target_spec, target_rule) -> list of (citing_spec, citing_rule).
    let mut target_to_citers: HashMap<(SpecId, RuleId), Vec<(SpecId, RuleId)>> = HashMap::new();
    for cite in corpus.all_cites() {
        let entry = target_to_citers
            .entry((cite.target_spec_id.clone(), cite.target_rule_id))
            .or_default();
        // Deduplicate citing (spec, rule) pairs.
        let pair = (cite.citing_spec_id.clone(), cite.citing_rule_id);
        if !entry.contains(&pair) {
            entry.push(pair);
        }
    }

    // Keep only target rules cited from 2+ distinct specs.
    type CoCiteCluster = ((SpecId, RuleId), Vec<(SpecId, RuleId)>);
    let mut clusters: Vec<CoCiteCluster> = target_to_citers
        .into_iter()
        .filter(|(_, citers)| {
            let distinct_specs: HashSet<&SpecId> = citers.iter().map(|(s, _)| s).collect();
            distinct_specs.len() >= 2
        })
        .collect();

    // Sort by target spec then rule id for determinism.
    clusters.sort_unstable_by(|a, b| a.0 .0.cmp(&b.0 .0).then_with(|| a.0 .1.cmp(&b.0 .1)));

    clusters
        .into_iter()
        .map(|((target_spec, target_rule), mut citers)| {
            citers.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            let distinct_spec_count = citers
                .iter()
                .map(|(s, _)| s.as_str())
                .collect::<HashSet<_>>()
                .len();
            let summary = format!(
                "co-citation cluster: {}.R{} cited by {} rules across {} specs",
                target_spec,
                target_rule.get(),
                citers.len(),
                distinct_spec_count,
            );
            PatternMatch {
                kind: PatternKind::CoCitationCluster,
                participants: Participants::CitedRule {
                    target_spec,
                    target_rule,
                    citers,
                },
                summary,
                confidence: Confidence::structural(),
            }
        })
        .collect()
}

pub fn detect_l6_reciprocal_pair(corpus: &Corpus) -> Vec<PatternMatch> {
    let connections = corpus.connections();

    // Index: (domain_id, source, target) -> edge_type for quick reciprocal lookup.
    let mut conn_map: HashMap<(String, String, String), String> = HashMap::new();
    for c in &connections {
        let edge_type = c.edge_type.clone().unwrap_or_default();
        conn_map
            .entry((
                c.domain_id.as_str().to_string(),
                c.from.clone(),
                c.to.clone(),
            ))
            .or_insert(edge_type);
    }

    // For each connection (d, A, B) check whether (d, B, A) also exists;
    // use A < B (lex) to emit each pair exactly once.
    let mut seen: HashSet<(String, String, String)> = HashSet::new();
    let mut pairs: Vec<PatternMatch> = Vec::new();

    let mut sorted_connections: Vec<_> = connections.iter().collect();
    sorted_connections.sort_unstable_by(|a, b| {
        a.domain_id
            .cmp(&b.domain_id)
            .then_with(|| a.from.cmp(&b.from))
            .then_with(|| a.to.cmp(&b.to))
    });

    for c in &sorted_connections {
        let domain = c.domain_id.as_str().to_string();
        let a = &c.from;
        let b = &c.to;

        if a >= b {
            // Only process a < b to avoid emitting the same pair twice.
            continue;
        }

        let reverse_key = (domain.clone(), b.clone(), a.clone());
        if conn_map.contains_key(&reverse_key) {
            let dedup_key = (domain.clone(), a.clone(), b.clone());
            if seen.insert(dedup_key) {
                let a_to_b_edge_type = c.edge_type.clone().unwrap_or_default();
                let b_to_a_edge_type = conn_map.get(&reverse_key).cloned().unwrap_or_default();

                let summary = format!(
                    "L6 reciprocal pair in {}: {} ↔ {} ({} / {})",
                    domain, a, b, a_to_b_edge_type, b_to_a_edge_type
                );
                pairs.push(PatternMatch {
                    kind: PatternKind::L6ReciprocalPair,
                    participants: Participants::ReciprocalPair {
                        domain: c.domain_id.clone(),
                        a: a.clone(),
                        b: b.clone(),
                        a_to_b_edge_type,
                        b_to_a_edge_type,
                    },
                    summary,
                    confidence: Confidence::structural(),
                });
            }
        }
    }

    pairs
}

pub fn detect_skill_and_hook_footprint(corpus: &Corpus) -> Vec<PatternMatch> {
    let title_keywords = ["skill", "hook", "pretooluse", "plugin"];
    let def_keywords = ["skill.md", "hook_worker", "pretooluse"];
    let mut matching_specs = Vec::new();

    for spec in corpus.all_specs() {
        let title_lower = spec.title.to_lowercase();
        if title_keywords.iter().any(|kw| title_lower.contains(kw)) {
            matching_specs.push(spec.spec_id);
            continue;
        }

        for def in corpus.defs_by_spec(spec.spec_id.as_ref()) {
            let value_lower = def.value.to_lowercase();
            if def_keywords.iter().any(|kw| value_lower.contains(kw)) {
                matching_specs.push(spec.spec_id);
                break;
            }
        }
    }

    if matching_specs.is_empty() {
        return Vec::new();
    }

    matching_specs.sort_unstable();
    matching_specs.dedup();

    let summary = format!(
        "{} specs define skill/hook surface: {}",
        matching_specs.len(),
        matching_specs
            .iter()
            .map(|s| s.as_ref())
            .collect::<Vec<_>>()
            .join(", ")
    );

    vec![PatternMatch {
        kind: PatternKind::SkillAndHookFootprint,
        participants: Participants::Footprint {
            specs: matching_specs,
        },
        summary,
        confidence: Confidence::heuristic(0.9),
    }]
}

pub fn detect_circular_dependency(corpus: &Corpus) -> Vec<PatternMatch> {
    let all_deps = corpus.all_deps();
    let all_specs: HashSet<_> = corpus
        .all_specs()
        .iter()
        .map(|s| s.spec_id.clone())
        .collect();

    let mut out_edges: HashMap<String, Vec<String>> = HashMap::new();
    let mut in_degree: HashMap<String, usize> = HashMap::new();

    for spec_id in &all_specs {
        in_degree.insert(spec_id.as_ref().to_string(), 0);
        out_edges.insert(spec_id.as_ref().to_string(), Vec::new());
    }

    for dep in &all_deps {
        let from = dep.importer_spec_id.as_ref().to_string();
        let to = dep.imported_spec_id.as_ref().to_string();

        if all_specs.contains(to.as_str()) {
            out_edges.entry(from.clone()).or_default().push(to.clone());
            *in_degree.entry(to).or_insert(0) += 1;
        }
    }

    let mut queue: VecDeque<String> = in_degree
        .iter()
        .filter(|(_, &degree)| degree == 0)
        .map(|(id, _)| id.clone())
        .collect();

    let mut processed = HashSet::new();

    while let Some(node) = queue.pop_front() {
        processed.insert(node.clone());

        if let Some(edges) = out_edges.get(&node) {
            for target in edges {
                if let Some(degree) = in_degree.get_mut(target) {
                    *degree -= 1;
                    if *degree == 0 {
                        queue.push_back(target.clone());
                    }
                }
            }
        }
    }

    let mut result = Vec::new();

    for spec_id in &all_specs {
        let spec_str = spec_id.as_ref();
        if !processed.contains(spec_str) {
            let mut path = vec![spec_id.clone()];
            let mut visited = HashSet::new();
            visited.insert(spec_str.to_string());

            let mut current = spec_str.to_string();
            while let Some(edges) = out_edges.get(&current) {
                let mut found_next = false;
                for next in edges {
                    if !visited.contains(next) {
                        visited.insert(next.clone());
                        path.push(next.clone().into());
                        current = next.clone();
                        found_next = true;
                        break;
                    } else if path.iter().any(|p| p.as_ref() == next) {
                        path.push(next.clone().into());
                        found_next = true;
                        break;
                    }
                }
                if !found_next {
                    break;
                }
            }

            if path.len() > 1 {
                let summary = format!(
                    "Circular dependency: {}",
                    path.iter()
                        .map(|s| s.as_ref())
                        .collect::<Vec<_>>()
                        .join(" -> ")
                );

                result.push(PatternMatch {
                    kind: PatternKind::CircularDependency,
                    participants: Participants::Cycle { path },
                    summary,
                    confidence: Confidence::structural(),
                });
            }
        }
    }

    result
}

pub fn detect_boundary_breach(corpus: &Corpus) -> Vec<PatternMatch> {
    use mast_store::{ChildNodeId, NodeId};

    let cross_layer_links = corpus.cross_layer_links();

    // Collect ALL domain attachments per spec. Specs attached to multiple
    // domains are cross-cutting and should not be flagged.
    let mut spec_domains: HashMap<String, HashSet<String>> = HashMap::new();

    for link in &cross_layer_links {
        let domain_id = match &link.resolved_node_id {
            NodeId::Child(ChildNodeId::Component(domain, _))
            | NodeId::Child(ChildNodeId::Connection(domain, _)) => domain.as_ref().to_string(),
            _ => continue,
        };

        spec_domains
            .entry(link.importing_spec_id.as_ref().to_string())
            .or_default()
            .insert(domain_id);
    }

    // Only map specs with a single unambiguous domain attachment.
    let spec_to_domain: HashMap<String, String> = spec_domains
        .into_iter()
        .filter_map(|(spec, domains)| {
            if domains.len() == 1 {
                Some((spec, domains.into_iter().next().unwrap()))
            } else {
                None
            }
        })
        .collect();

    let mut layer_order = HashMap::new();
    layer_order.insert("lang", 0);
    layer_order.insert("lint", 1);
    layer_order.insert("store", 2);
    layer_order.insert("inspect", 3);
    layer_order.insert("cli", 4);

    let mut breaches = Vec::new();

    for dep in corpus.all_deps() {
        let importer_id = dep.importer_spec_id.as_ref();
        let imported_id = dep.imported_spec_id.as_ref();

        let importer_domain = spec_to_domain.get(importer_id);
        let imported_domain = spec_to_domain.get(imported_id);

        if let (Some(from_domain), Some(to_domain)) = (importer_domain, imported_domain) {
            if let (Some(&from_layer), Some(&to_layer)) = (
                layer_order.get(from_domain.as_str()),
                layer_order.get(to_domain.as_str()),
            ) {
                if from_layer < to_layer {
                    breaches.push((
                        dep.importer_spec_id.clone(),
                        dep.imported_spec_id.clone(),
                        from_domain.clone(),
                        to_domain.clone(),
                    ));
                }
            }
        }
    }

    breaches.sort_by(|a, b| {
        let cmp_domain = a.2.cmp(&b.2);
        if cmp_domain != std::cmp::Ordering::Equal {
            return cmp_domain;
        }
        let cmp_to_domain = a.3.cmp(&b.3);
        if cmp_to_domain != std::cmp::Ordering::Equal {
            return cmp_to_domain;
        }
        a.0.cmp(&b.0)
    });

    breaches
        .into_iter()
        .map(|(from_spec, to_spec, from_domain, to_domain)| {
            let summary = format!(
                "Layer boundary breach: {} (layer {}) imports {} (layer {})",
                from_domain,
                layer_order.get(from_domain.as_str()).unwrap_or(&99),
                to_domain,
                layer_order.get(to_domain.as_str()).unwrap_or(&99)
            );

            PatternMatch {
                kind: PatternKind::BoundaryBreach,
                participants: Participants::Breach {
                    from_spec,
                    to_spec,
                    from_domain,
                    to_domain,
                },
                summary,
                confidence: Confidence::heuristic(0.7),
            }
        })
        .collect()
}

pub fn detect_articulation_point(corpus: &Corpus) -> Vec<PatternMatch> {
    use mast_lang_ast::SpecId;

    let deps = corpus.all_deps();
    let all_specs: Vec<SpecId> = corpus.all_specs().into_iter().map(|s| s.spec_id).collect();

    if all_specs.len() < 3 {
        return Vec::new();
    }

    let mut adj: HashMap<String, HashSet<String>> = HashMap::new();
    for spec in &all_specs {
        adj.entry(spec.as_ref().to_string()).or_default();
    }
    for dep in &deps {
        let a = dep.importer_spec_id.as_ref().to_string();
        let b = dep.imported_spec_id.as_ref().to_string();
        adj.entry(a.clone()).or_default().insert(b.clone());
        adj.entry(b).or_default().insert(a);
    }

    // Tarjan's articulation point algorithm.
    let nodes: Vec<String> = {
        let mut v: Vec<String> = adj.keys().cloned().collect();
        v.sort_unstable();
        v
    };
    let idx_of: HashMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.as_str(), i))
        .collect();
    let n = nodes.len();

    let mut disc = vec![0usize; n];
    let mut low = vec![0usize; n];
    let mut visited = vec![false; n];
    let mut parent = vec![usize::MAX; n];
    let mut is_ap = vec![false; n];
    let mut timer = 1usize;

    // Iterative DFS to avoid stack overflow on large graphs.
    for start in 0..n {
        if visited[start] {
            continue;
        }

        // Stack entries: (node, neighbor_iterator_index, phase)
        // phase 0 = first visit, phase 1 = returning from child
        let mut stack: Vec<(usize, usize, usize)> = vec![(start, 0, 0)];
        visited[start] = true;
        disc[start] = timer;
        low[start] = timer;
        timer += 1;

        while let Some(&mut (u, ref mut ni, _)) = stack.last_mut() {
            let neighbors: Vec<usize> = adj[&nodes[u]]
                .iter()
                .filter_map(|nb| idx_of.get(nb.as_str()).copied())
                .collect();

            if *ni < neighbors.len() {
                let v = neighbors[*ni];
                *ni += 1;

                if !visited[v] {
                    visited[v] = true;
                    parent[v] = u;
                    disc[v] = timer;
                    low[v] = timer;
                    timer += 1;
                    stack.push((v, 0, 0));
                } else if v != parent[u] {
                    low[u] = low[u].min(disc[v]);
                }
            } else {
                let u_val = u;
                stack.pop();

                if let Some(&mut (pu, _, _)) = stack.last_mut() {
                    low[pu] = low[pu].min(low[u_val]);

                    if parent[u_val] == pu {
                        if parent[pu] == usize::MAX {
                            // Root: articulation point if it has 2+ children in DFS tree.
                            let child_count = (0..n).filter(|&c| parent[c] == pu).count();
                            if child_count >= 2 {
                                is_ap[pu] = true;
                            }
                        } else if low[u_val] >= disc[pu] {
                            is_ap[pu] = true;
                        }
                    }
                }
            }
        }
    }

    // Count connected components if each AP were removed.
    let mut results: Vec<PatternMatch> = Vec::new();
    for i in 0..n {
        if !is_ap[i] {
            continue;
        }
        let removed = &nodes[i];
        let mut component_count = 0usize;
        let mut seen: HashSet<&str> = HashSet::new();
        seen.insert(removed.as_str());

        for node in &nodes {
            if seen.contains(node.as_str()) {
                continue;
            }
            component_count += 1;
            let mut bfs: VecDeque<&str> = VecDeque::new();
            bfs.push_back(node.as_str());
            seen.insert(node.as_str());
            while let Some(cur) = bfs.pop_front() {
                if let Some(nbrs) = adj.get(cur) {
                    for nb in nbrs {
                        if !seen.contains(nb.as_str()) {
                            seen.insert(nb.as_str());
                            bfs.push_back(nb.as_str());
                        }
                    }
                }
            }
        }

        if component_count >= 2 {
            let spec_id: SpecId = nodes[i].as_str().into();
            results.push(PatternMatch {
                kind: PatternKind::ArticulationPoint,
                participants: Participants::Bridge {
                    spec: spec_id.clone(),
                    components_if_removed: component_count,
                },
                summary: format!(
                    "{} is a bridge spec: removing it splits the graph into {} components",
                    spec_id, component_count
                ),
                confidence: Confidence::structural(),
            });
        }
    }

    results.sort_by(|a, b| {
        let ac = match &a.participants {
            Participants::Bridge {
                components_if_removed,
                ..
            } => *components_if_removed,
            _ => 0,
        };
        let bc = match &b.participants {
            Participants::Bridge {
                components_if_removed,
                ..
            } => *components_if_removed,
            _ => 0,
        };
        bc.cmp(&ac)
    });

    results
}

pub fn detect_target_coverage_gap(corpus: &Corpus) -> Vec<PatternMatch> {
    let targets = corpus.all_targets();
    let refs = corpus.all_refs();
    let all_specs = corpus.all_specs();

    let mut governed_files: HashSet<String> = HashSet::new();
    for t in &targets {
        governed_files.insert(t.file_path.clone());
    }
    for r in &refs {
        governed_files.insert(r.file_path.clone());
    }

    let mut ungoverning_specs: Vec<String> = Vec::new();
    for spec in &all_specs {
        if spec.status == crate::Lifecycle::Retired {
            continue;
        }
        let has_targets = targets.iter().any(|t| t.spec_id == spec.spec_id);
        let has_refs = refs.iter().any(|r| r.spec_id == spec.spec_id);
        if !has_targets && !has_refs {
            ungoverning_specs.push(spec.spec_id.as_ref().to_string());
        }
    }

    if ungoverning_specs.is_empty() {
        return Vec::new();
    }

    ungoverning_specs.sort_unstable();

    let summary = format!(
        "{} specs have no target or reference anchors: {}",
        ungoverning_specs.len(),
        ungoverning_specs.join(", ")
    );

    vec![PatternMatch {
        kind: PatternKind::TargetCoverageGap,
        participants: Participants::Ungoverned {
            files: ungoverning_specs,
        },
        summary,
        confidence: Confidence::structural(),
    }]
}

pub fn detect_component_type_gravity(corpus: &Corpus) -> Vec<PatternMatch> {
    use mast_lang_ast::SpecId;

    let components = corpus.components();
    let mut by_domain: HashMap<SpecId, Vec<String>> = HashMap::new();

    for c in &components {
        by_domain
            .entry(c.domain_id.clone())
            .or_default()
            .push(c.component_kind.clone());
    }

    let mut results: Vec<PatternMatch> = Vec::new();

    let mut domains: Vec<SpecId> = by_domain.keys().cloned().collect();
    domains.sort_unstable();

    for domain in domains {
        let types = &by_domain[&domain];
        if types.len() < 4 {
            continue;
        }

        let mut counts: HashMap<&str, usize> = HashMap::new();
        for t in types {
            *counts.entry(t.as_str()).or_default() += 1;
        }

        let total = types.len();
        if let Some((&dominant, &count)) = counts.iter().max_by_key(|(_, &v)| v) {
            let share = count as f64 / total as f64;
            if share >= 0.6 {
                results.push(PatternMatch {
                    kind: PatternKind::ComponentTypeGravity,
                    participants: Participants::DominantType {
                        domain: domain.clone(),
                        dominant_type: dominant.to_string(),
                        count,
                        total,
                    },
                    summary: format!(
                        "{}: {} of {} components are type '{}' ({:.0}%)",
                        domain,
                        count,
                        total,
                        dominant,
                        share * 100.0
                    ),
                    confidence: Confidence::heuristic(0.8),
                });
            }
        }
    }

    results
}

pub fn detect_cross_domain_fan_in(corpus: &Corpus) -> Vec<PatternMatch> {
    use mast_lang_ast::SpecId;

    let components = corpus.components();
    let connections = corpus.connections();

    let mut comp_domain: HashMap<String, SpecId> = HashMap::new();
    for c in &components {
        comp_domain.insert(c.name.clone(), c.domain_id.clone());
    }

    // For each (domain, component), collect which other domains import it
    // by looking at connections where source is in a different domain than target.
    let mut importing_domains: HashMap<(SpecId, String), HashSet<SpecId>> = HashMap::new();

    for conn in &connections {
        let source_domain = comp_domain.get(&conn.from);
        let target_domain = comp_domain.get(&conn.to);

        if let (Some(sd), Some(td)) = (source_domain, target_domain) {
            if sd != td {
                importing_domains
                    .entry((td.clone(), conn.to.clone()))
                    .or_default()
                    .insert(sd.clone());
            }
        }
    }

    // Also check cross_layer_links for uses-imported components.
    let cross_links = corpus.cross_layer_links();
    for link in &cross_links {
        use mast_store::{ChildNodeId, NodeId};
        if let NodeId::Child(ChildNodeId::Component(target_domain, comp_name)) =
            &link.resolved_node_id
        {
            let comp_name_str: &str = comp_name.as_ref();
            let importing_spec_domain = comp_domain.get(comp_name_str);
            if let Some(isd) = importing_spec_domain {
                if isd != target_domain {
                    importing_domains
                        .entry((target_domain.clone(), comp_name_str.to_string()))
                        .or_default()
                        .insert(isd.clone());
                }
            }
        }
    }

    let mut results: Vec<PatternMatch> = Vec::new();
    let mut entries: Vec<_> = importing_domains.into_iter().collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    for ((domain, component), domains) in entries {
        if domains.len() >= 3 {
            let mut importing: Vec<SpecId> = domains.into_iter().collect();
            importing.sort_unstable();
            results.push(PatternMatch {
                kind: PatternKind::CrossDomainFanIn,
                participants: Participants::FanInComponent {
                    domain: domain.clone(),
                    component: component.clone(),
                    importing_domains: importing.clone(),
                },
                summary: format!(
                    "{}.{} is imported by {} domains: {}",
                    domain,
                    component,
                    importing.len(),
                    importing
                        .iter()
                        .map(|d| d.as_ref())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                confidence: Confidence::structural(),
            });
        }
    }

    results
}

pub fn detect_edge_type_monotony(corpus: &Corpus) -> Vec<PatternMatch> {
    use mast_lang_ast::SpecId;

    let connections = corpus.connections();
    let mut by_domain: HashMap<SpecId, HashMap<String, usize>> = HashMap::new();
    let mut domain_conn_count: HashMap<SpecId, usize> = HashMap::new();

    for conn in &connections {
        let edge_type = conn
            .edge_type
            .clone()
            .unwrap_or_else(|| "unknown".to_string());
        *by_domain
            .entry(conn.domain_id.clone())
            .or_default()
            .entry(edge_type)
            .or_default() += 1;
        *domain_conn_count.entry(conn.domain_id.clone()).or_default() += 1;
    }

    let mut results: Vec<PatternMatch> = Vec::new();
    let mut domains: Vec<SpecId> = by_domain.keys().cloned().collect();
    domains.sort_unstable();

    for domain in domains {
        let conn_count = domain_conn_count.get(&domain).copied().unwrap_or(0);
        if conn_count < 5 {
            continue;
        }

        let types = &by_domain[&domain];
        if types.len() == 1 {
            let (edge_type, _) = types.iter().next().unwrap();
            results.push(PatternMatch {
                kind: PatternKind::EdgeTypeMonotony,
                participants: Participants::MonotonousEdges {
                    domain: domain.clone(),
                    edge_type: edge_type.clone(),
                    connection_count: conn_count,
                },
                summary: format!(
                    "{}: all {} connections use edge type '{}'; consider differentiating Reads/Writes/Triggers",
                    domain, conn_count, edge_type
                ),
                confidence: Confidence::heuristic(0.7),
            });
        }
    }

    results
}

pub fn detect_l6_sink_cluster(corpus: &Corpus) -> Vec<PatternMatch> {
    use mast_lang_ast::SpecId;

    // Resolve every edge endpoint to its home domain through the same typed
    // graph `mast graph` walks. Degrees are computed over the GLOBAL edge set
    // keyed by (home_domain, component) — never by the consuming domain and the
    // raw endpoint string — so an imported component is attributed to its
    // declaring domain and its leafness reflects edges it owns in ANY domain.
    let resolved = corpus.resolved_connections();
    let components = corpus.components();

    // Candidate set: only locally-declared components. A phantom endpoint (an
    // edge naming an undeclared component) is never a real component and must
    // not be counted as a leaf.
    let mut out_degree: HashMap<(SpecId, String), usize> = HashMap::new();
    let mut in_degree: HashMap<(SpecId, String), usize> = HashMap::new();
    for c in &components {
        out_degree
            .entry((c.domain_id.clone(), c.name.clone()))
            .or_default();
        in_degree
            .entry((c.domain_id.clone(), c.name.clone()))
            .or_default();
    }

    for conn in &resolved {
        // A `*_resolved == false` endpoint has no Component node; skip it so it
        // is not synthesized as a real component of any domain.
        if conn.from_resolved {
            *out_degree
                .entry((conn.from_domain.clone(), conn.from_component.clone()))
                .or_default() += 1;
        }
        if conn.to_resolved {
            *in_degree
                .entry((conn.to_domain.clone(), conn.to_component.clone()))
                .or_default() += 1;
        }
    }

    // Sinks: in-degree > 0, out-degree == 0, computed over the global edge set.
    // Each component is attributed to a single home domain, so it can appear in
    // at most one domain's sink cluster.
    let mut sinks_by_domain: HashMap<SpecId, Vec<String>> = HashMap::new();
    for ((domain, component), &in_deg) in &in_degree {
        let out_deg = out_degree
            .get(&(domain.clone(), component.clone()))
            .copied()
            .unwrap_or(0);
        if in_deg > 0 && out_deg == 0 {
            sinks_by_domain
                .entry(domain.clone())
                .or_default()
                .push(component.clone());
        }
    }

    let mut results: Vec<PatternMatch> = Vec::new();
    let mut domains: Vec<SpecId> = sinks_by_domain.keys().cloned().collect();
    domains.sort_unstable();

    for domain in domains {
        let sinks = sinks_by_domain.get(&domain).unwrap();
        if sinks.len() < 2 {
            continue;
        }
        let mut sorted_sinks = sinks.clone();
        sorted_sinks.sort_unstable();

        results.push(PatternMatch {
            kind: PatternKind::L6SinkCluster,
            participants: Participants::Sinks {
                domain: domain.clone(),
                components: sorted_sinks.clone(),
            },
            summary: format!(
                "{}: {} leaf components (no outbound edges): {}",
                domain,
                sorted_sinks.len(),
                sorted_sinks.join(", ")
            ),
            confidence: Confidence::structural(),
        });
    }

    results
}

pub fn detect_all(corpus: &Corpus) -> Vec<PatternMatch> {
    let mut out = Vec::new();
    out.extend(detect_three_phase_pipeline(corpus));
    out.extend(detect_parent_catalog(corpus));
    out.extend(detect_extension_chain(corpus));
    out.extend(detect_fan_out_hub(corpus, 8));
    out.extend(detect_spec_trio(corpus));
    out.extend(detect_shared_target_conflict(corpus));
    out.extend(detect_co_citation_cluster(corpus));
    out.extend(detect_l6_reciprocal_pair(corpus));
    out.extend(detect_skill_and_hook_footprint(corpus));
    out.extend(detect_circular_dependency(corpus));
    out.extend(detect_boundary_breach(corpus));
    out.extend(detect_articulation_point(corpus));
    out.extend(detect_target_coverage_gap(corpus));
    out.extend(detect_component_type_gravity(corpus));
    out.extend(detect_cross_domain_fan_in(corpus));
    out.extend(detect_edge_type_monotony(corpus));
    out.extend(detect_l6_sink_cluster(corpus));
    out
}

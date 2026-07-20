// gov_verify.rs — governance linker verify phase (gov-linker-verify R1–R20)
//
// This module implements:
//   1. `compliance_severity_fn` — pure 3-axis severity modulation function
//      (gov-compliance R12, gov-linker-verify R20)
//   2. `GovernanceIndex` — transient struct built once at verify-phase start
//      (gov-linker-verify R1–R6)
//   3. Five verify sub-checks dispatched from `verify_governance`:
//      - `roots_overlap_check`           (gov-linker-verify R7)
//      - `enforces_target_valid_check`   (gov-linker-verify R8)
//      - `compliance_check`              (gov-linker-verify R9–R16)
//      - `structural_constraint_check`   (gov-linker-verify R11, stub pending engine)
//      - `coverage_check`                (gov-linker-verify R13, opt-in)
//
// All cross-spec analytics go through `SpecGraph` — no direct AST traversal.
// The index is transient (not persisted, not stored in Corpus).

#![forbid(unsafe_code)]

use crate::{FindingCode, LinkError, Severity, SpecGraph, SpecId};
use mast_lang_ast::{Lifecycle, Range, RuleId, RuleIdSet, SpecKind};
use std::collections::{HashMap, HashSet};

/// Compliance state for a single rule with respect to a domain's enforcement.
///
/// Aliased to the shared [`mast_lang_ast::ComplianceState`] ADT (the same enum
/// `store::ComplianceKind` aliases) so the lint linker verify phase, the data
/// plane, and the schema resolvers all classify per-rule compliance against ONE
/// total enum + ONE priority ladder. This crate's `compliance_state_for_rule`
/// folds `Unclaimed → Pending` (its `gov-compliance invariant.default_pending`
/// rule) so a value of `Unclaimed` never reaches the severity router below.
pub(crate) type ComplianceState = mast_lang_ast::ComplianceState;

// ── compliance_severity_fn ────────────────────────────────────────────────────
//
// Pure 3-axis severity modulation (gov-linker-verify R20, gov-compliance R12).
//
// Axis 1: compliance_state — Certified | Pending | Waived
// Axis 2: constitution_status — Draft | New | Active | Retired
// Axis 3: rule_chip — New | Active (other statuses treated as Active for caps)
//
// Evaluation order per R20:
//   1. Waived → Info (always)
//   2. Certified → Error (always, including draft constitutions per gov-compliance R9)
//   3. Draft constitution cap: pending/uncertified → Info ceiling
//   4. New rule chip cap: → Warning ceiling
//   5. Default: Warning

/// Compute the finding severity for a constitutional compliance violation.
///
/// Pure function: no filesystem access, no dynamic dispatch, no closures.
///
/// # Parameters
/// - `constitution_status`: lifecycle status of the constitution spec
/// - `rule_chip`: status chip on the individual constitutional rule
/// - `compliance`: the domain's compliance state for this rule
///
/// # Evaluation order (gov-linker-verify R20)
/// 1. Waived → Info
/// 2. Certified → Error (overrides all caps per gov-compliance R9)
/// 3. Draft constitution + non-certified → Info cap
/// 4. New rule chip → Warning cap
/// 5. Default: Warning
pub(crate) fn compliance_severity_fn(
    constitution_status: &Lifecycle,
    rule_chip: &Lifecycle,
    compliance: &ComplianceState,
) -> Severity {
    // Step 1: waived is always Info regardless of anything else
    if *compliance == ComplianceState::Waived {
        return Severity::Info;
    }
    // Step 2: certified is always Error — even for draft constitutions, the
    // domain has explicitly accepted error-severity consequences (gov-compliance R9)
    if *compliance == ComplianceState::Certified {
        return Severity::Error;
    }
    // Steps 3–5 apply to Pending/Uncertified only
    // Step 3: draft constitution caps non-certified at Info
    if matches!(constitution_status, Lifecycle::Draft) {
        return Severity::Info;
    }
    // Step 4: [pending] rule chip caps at Warning
    if matches!(rule_chip, Lifecycle::Pending) {
        return Severity::Warning;
    }
    // Step 5: default for non-certified violations
    Severity::Warning
}

// ── GovernanceIndex ───────────────────────────────────────────────────────────
//
// Transient struct built once at verify-phase start alongside the
// targets/references indices. Lives in VerifyCtx for the duration of the
// verify phase; never persisted. (gov-linker-verify R1, R6)

/// A single tier within a constitution view.
///
/// Per gov-linker-verify R4: carries the tier name, its ordinal position
/// (0 = least restrictive), and the fully-resolved rule set.
#[derive(Debug, Clone)]
#[allow(dead_code)] // Fields used in tests and via dyn LinkVerifier dispatch
pub(crate) struct TierEntry {
    pub name: String,
    /// Zero-based position in the Tiers block total order.
    pub position: usize,
    /// Resolved rule IDs for this tier.
    pub resolved_rules: HashSet<u32>,
}

/// A constitution's view within the GovernanceIndex.
///
/// Per gov-linker-verify R2: keyed by spec ID, carries ordered tiers, all
/// declared rule IDs, and the constitution's lifecycle status.
#[derive(Debug, Clone)]
pub(crate) struct ConstitutionView {
    pub tiers: Vec<TierEntry>,
    pub all_rule_ids: HashSet<u32>,
    pub status: Lifecycle,
    /// Per-rule status chip, keyed by rule ID. Read by `compliance_check` to
    /// route findings through [`compliance_severity_fn`] so a `[pending]` rule
    /// chip caps the finding at Warning (gov-linker-verify R20 `new_chip_cap`).
    pub rule_chips: HashMap<u32, Lifecycle>,
    /// `Invariant I<n>` IDs declared by the constitution's rules section.
    /// Per gov-compliance R17 (Decision D1, Option A) invariant violations are
    /// always error severity and are excluded from tier rule sets. Populated for
    /// the deferred R11 structural-constraint engine (a documented stub today);
    /// no production reader yet.
    #[allow(dead_code)]
    pub invariant_ids: HashSet<u32>,
}

/// One enforcement record: a single `enforces:` header line on a `.march` file.
///
/// Per gov-linker-verify R3: captures the constitution ID, tier name, and the
/// three compliance sets.
#[derive(Debug, Clone)]
#[allow(dead_code)] // Fields used via dyn LinkVerifier dispatch (VerifyGovernance -> compliance_check)
pub(crate) struct EnforcementRecord {
    pub constitution_id: String,
    pub tier_name: String,
    /// Rule IDs in `certify-<C>:` entries for this constitution.
    pub certified: RuleIdSet,
    /// Rule IDs in `pending-<C>:` entries for this constitution.
    pub pending: RuleIdSet,
    /// Rule IDs in `waive-<C>:` entries for this constitution.
    pub waived: RuleIdSet,
    /// Spec/domain ID this record is attributed to for binding-chain findings.
    /// `.march` domains attribute to the domain spec ID; mast/3 `.mspec`
    /// `Compliance` blocks attribute to the certifying `.mspec` ID.
    pub source_id: String,
}

/// One tier-less certification record sourced from a mast/3 `.mspec`
/// `Compliance <C>` block in the `MspecCertification` form (`certified: R1,
/// R2, ...` with no `enforces:` tier).
///
/// Unlike [`EnforcementRecord`], this form binds no tier — it asserts that the
/// listed rules of constitution `C` are honored by the certifying spec. The
/// only cross-spec validation is rule EXISTENCE in `C`'s declared rule set
/// (NOT the enclosing spec's own rules, and NOT a tier membership check).
/// `certified: yes` certifies every rule and so carries no specific IDs to
/// validate.
#[derive(Debug, Clone)]
pub(crate) struct MspecCertRecord {
    /// Constitution spec ID named after the `Compliance` keyword.
    pub constitution_id: String,
    /// Explicit rule IDs from `certified: R1, R2, ...`. Empty for the
    /// `certified: yes` shorthand (which certifies all rules — nothing to
    /// existence-check).
    pub certified: RuleIdSet,
    /// Rule IDs from `pending: R1, R2, ...`. Only the `PerRule` arm can carry
    /// these; `certified: yes` (`MspecCert::All`) has no pending by construction.
    pub pending: RuleIdSet,
    /// Rule IDs from `waive: R<n> "..."`, each existence-checked. Same `PerRule`
    /// constraint as `pending`.
    pub waived: RuleIdSet,
    /// The certifying `.mspec` ID, for finding attribution.
    pub source_id: String,
}

/// A domain's enforcement view within the GovernanceIndex.
///
/// Per gov-linker-verify R3: keyed by domain spec ID, carries roots prefixes
/// and enforcement records.
#[derive(Debug, Clone)]
pub(crate) struct DomainEnforcement {
    pub roots: Vec<String>,
    pub enforcements: Vec<EnforcementRecord>,
}

/// Transient governance index built once at verify-phase start.
///
/// Implements gov-linker-verify R1–R6. The index is passed by reference
/// through `VerifyCtx` to `verify_governance` which dispatches to the four
/// sub-checks.
#[derive(Debug, Clone, Default)]
pub(crate) struct GovernanceIndex {
    /// Constitution views keyed by spec ID.
    pub constitutions: HashMap<String, ConstitutionView>,
    /// Domain enforcement records keyed by domain spec ID.
    pub domains: HashMap<String, DomainEnforcement>,
    /// Enforcement records sourced from mast/3 `.mspec` `Compliance` blocks
    /// (the `MarchEnforcement` variant). Distinct from `.march` `domains`
    /// entries — these carry no `roots:` (the spec binds directly to a
    /// constitution tier) and participate only in the binding-chain check.
    pub spec_enforcements: Vec<EnforcementRecord>,
    /// Tier-less certification records sourced from mast/3 `.mspec` `Compliance`
    /// blocks in the `MspecCertification` form (`certified: R1, ...` with no
    /// `enforces:` tier). Validated for rule EXISTENCE in the enforced
    /// constitution only — they bind no tier.
    pub spec_certifications: Vec<MspecCertRecord>,
    /// Roots prefix inverted index sorted longest-first for O(1) longest-prefix lookup.
    /// Maps normalized prefix → domain spec ID.
    pub roots_prefix_index: Vec<(String, String)>,
}

impl GovernanceIndex {
    /// Build the governance index from the fully-linked `SpecGraph`.
    ///
    /// Per gov-linker-verify R1: built once alongside targets/references
    /// indices at the start of the verify phase. Absent when the corpus has
    /// no `.march` files with governance headers.
    pub(crate) fn build(graph: &SpecGraph) -> Self {
        let mut idx = GovernanceIndex::default();

        // ── Collect constitution views from L7 specs ──────────────────────
        //
        // Mirrors corpus.constitutions(): filter graph.specs for SpecKind::Constitution.
        // The `all_rule_ids` set is fixed at spec-declared rules (mirrors what
        // corpus.constitutions() returns as spec metadata) and is NOT expanded with
        // tier-resolved rules, consistent with corpus.tier_rule_set() which keeps
        // per-tier resolved sets separate from the spec's declared rule set.
        //
        // Tier resolution mirrors corpus.tier_rule_set(): parse_tier_value_rules is
        // called for each tier in document order, threading preceding tiers through
        // for composition (`base + R1, R2` form). No mutation of all_rule_ids after
        // initialization.
        for (id, spec) in &graph.specs {
            let sf = &spec.sf;
            if SpecKind::from_spec(&sf.header_fields) != SpecKind::Constitution {
                continue;
            }
            let Some(tiers_block) = &sf.tiers else {
                continue;
            };
            // Collect all rule IDs declared in the spec. Fixed set used for R*
            // wildcard expansion (gov-constitution R15: R* expands to all rules
            // in the spec). Not mutated after this point, consistent with
            // corpus.tier_rule_set() which pre-computes tiers against the
            // immutable spec-declared rule set.
            let all_rule_ids: HashSet<u32> = sf.rules.iter().map(|r| r.rule_id.get()).collect();
            // Per-rule status chips, used by compliance_check to apply the
            // gov-linker-verify R20 `new_chip_cap` ceiling.
            let rule_chips: HashMap<u32, Lifecycle> = sf
                .rules
                .iter()
                .map(|r| (r.rule_id.get(), r.rule_status.clone()))
                .collect();
            // Constitution-declared invariants (gov-compliance R17 / Decision D1):
            // excluded from tier rule sets, always-error on violation.
            let invariant_ids: HashSet<u32> =
                sf.invariant_entries.iter().map(|iv| iv.id.n).collect();

            let mut tiers = Vec::new();
            for (pos, te) in tiers_block.entries.iter().enumerate() {
                // Resolve tier value via resolve_tier_value, using the structured
                // TierValue enum from the AST. No string re-parsing needed.
                let resolved = resolve_tier_value(&te.value, &tiers, &all_rule_ids);
                tiers.push(TierEntry {
                    name: te.name.clone(),
                    position: pos,
                    resolved_rules: resolved,
                });
            }
            idx.constitutions.insert(
                id.as_str().to_string(),
                ConstitutionView {
                    tiers,
                    all_rule_ids,
                    status: sf.status.clone(),
                    rule_chips,
                    invariant_ids,
                },
            );
        }

        // ── Collect domain enforcement records from L6 archs ─────────────
        //
        // Enforcement is read from the mast/3 `Compliance <C>` block
        // (`mf.compliance`, the `MarchEnforcement` variant) — the SAME source as
        // the L7 `.mspec` path below. The legacy `enforces:` /
        // `certify-/pending-/waive-` header sourcing was removed in the corpus
        // migration; both consumers now read the block via the shared
        // `enforcement_record_from_block` helper. `roots:` stays a header.
        for (id, arch) in &graph.archs {
            let mf = &arch.mf;
            let roots: Vec<String> = mf
                .header_fields
                .iter()
                .filter(|hf| hf.key == "roots")
                .map(|hf| hf.value.trim().to_string())
                .collect();

            let enforcements: Vec<EnforcementRecord> = mf
                .compliance
                .iter()
                .filter_map(|block| enforcement_record_from_block(block, id.as_str()))
                .collect();

            if !roots.is_empty() || !enforcements.is_empty() {
                idx.domains.insert(
                    id.as_str().to_string(),
                    DomainEnforcement {
                        roots,
                        enforcements,
                    },
                );
            }
        }

        // ── Collect enforcement records from mast/3 `.mspec` Compliance blocks ─
        //
        // PR6b: a `.mspec` (L7) may carry a `Compliance <C>` block. The
        // parser produces a `MarchEnforcement` variant when the block declares
        // an `enforces:` tier (mirroring the legacy `.march` ComplianceHeaders
        // form) and `MspecCertification` otherwise.
        //
        // - `MarchEnforcement` binds a tier and participates in the full
        //   governance binding chain (rule-in-tier AND rule-exists).
        // - `MspecCertification` binds NO tier; it certifies named rules of the
        //   constitution `C`. Its only cross-spec obligation is that each listed
        //   rule EXISTS in `C`'s declared rule set (constitution rules — NOT the
        //   enclosing spec's own rules, which was the earlier false-positive).
        for (id, spec) in &graph.specs {
            for block in &spec.sf.compliance {
                match &block.attr {
                    mast_lang_ast::ComplianceAttr::MarchEnforcement { .. } => {
                        if let Some(record) = enforcement_record_from_block(block, id.as_str()) {
                            idx.spec_enforcements.push(record);
                        }
                    }
                    mast_lang_ast::ComplianceAttr::MspecCertification(cert) => {
                        // `certified: yes` (`All`) certifies every rule — no
                        // specific IDs to existence-check, and no pending/waive.
                        // The `PerRule` form yields the listed certified/pending/
                        // waived IDs (all existence-checked).
                        let (certified, pending, waived) = match cert {
                            mast_lang_ast::MspecCert::All => (
                                RuleIdSet::default(),
                                RuleIdSet::default(),
                                RuleIdSet::default(),
                            ),
                            mast_lang_ast::MspecCert::PerRule {
                                certified,
                                pending,
                                waived,
                            } => (
                                certified.iter().copied().collect(),
                                pending.iter().copied().collect(),
                                waived.iter().map(|(r, _)| *r).collect(),
                            ),
                        };
                        idx.spec_certifications.push(MspecCertRecord {
                            constitution_id: block.constitution.clone(),
                            certified,
                            pending,
                            waived,
                            source_id: id.as_str().to_string(),
                        });
                    }
                }
            }
        }

        // ── Build roots prefix inverted index sorted longest-first ────────
        let mut pairs: Vec<(String, String)> = Vec::new();
        for (domain_id, de) in &idx.domains {
            for root in &de.roots {
                pairs.push((root.clone(), domain_id.clone()));
            }
        }
        // Sort longest prefix first (gov-linker-verify R5)
        pairs.sort_by_key(|b| std::cmp::Reverse(b.0.len()));
        idx.roots_prefix_index = pairs;

        idx
    }

    /// Determine the compliance state for a given rule ID under an enforcement record.
    ///
    /// Per gov-compliance invariant.default_pending: rules not listed in any
    /// compliance entry default to Pending.
    pub(crate) fn compliance_state_for_rule(
        record: &EnforcementRecord,
        rule_id: u32,
    ) -> ComplianceState {
        // Shared per-rule ladder (waived > certified > pending > unclaimed),
        // then fold Unclaimed → Pending per `gov-compliance
        // invariant.default_pending`: a rule absent from every compliance entry
        // is pending, not unclaimed, for the lint verify phase.
        //
        // The record now carries `RuleIdSet`s directly — no per-call
        // `HashSet → Vec` round-trip to feed `derive` (round-2 review fix).
        ComplianceState::derive(
            RuleId::new(rule_id),
            false,
            &record.certified,
            &record.pending,
            &record.waived,
        )
        .or_pending_default()
    }
}

// ── helpers ───────────────────────────────────────────────────────────────────

/// Map a `Compliance <C>` block carrying the `MarchEnforcement` variant into an
/// [`EnforcementRecord`], attributed to `source_id`. Returns `None` for
/// `MspecCertification` blocks (no tier — they flow through the per-spec
/// certification path).
///
/// This is the SINGLE shared mapping used by both governance enforcement
/// consumers: the L6 `.march` domain loop and the L7 `.mspec` `Compliance`
/// loop both call it, so the two paths can never drift (the bug this fixes was
/// exactly such a drift — the `.march` path read removed `enforces:` headers).
fn enforcement_record_from_block(
    block: &mast_lang_ast::ComplianceBlock,
    source_id: &str,
) -> Option<EnforcementRecord> {
    let view = block.as_march_enforcement()?;
    // Single shared block → rule-id-set projection (lang-ast). The projection
    // already yields `RuleIdSet`s, so they move straight into the record — same
    // representation across both layers, no conversion.
    let sets = view.rule_id_sets();
    Some(EnforcementRecord {
        constitution_id: view.constitution_id.to_string(),
        tier_name: view.tier.to_string(),
        certified: sets.certified,
        pending: sets.pending,
        waived: sets.waived,
        source_id: source_id.to_string(),
    })
}

/// Normalize a `@file=path#Symbol` or `@file=path:Method` reference to just
/// the path component. Mirrors lint-linker-verify R8 `file_ref_path_normalization`.
pub(crate) fn normalize_file_ref(file_ref: &str) -> &str {
    let s = file_ref.strip_prefix("@file=").unwrap_or(file_ref);
    if let Some(pos) = s.find(['#', ':']) {
        &s[..pos]
    } else {
        s
    }
}

/// Resolve a structured `TierValue` from the AST into the set of rule IDs
/// it represents.
///
/// Uses the structured `TierValue` enum directly — no string re-parsing.
fn resolve_tier_value(
    value: &mast_lang_ast::TierValue,
    preceding_tiers: &[TierEntry],
    all_spec_rule_ids: &HashSet<u32>,
) -> HashSet<u32> {
    match value {
        mast_lang_ast::TierValue::Wildcard => all_spec_rule_ids.clone(),
        mast_lang_ast::TierValue::RuleList(ids) => ids.iter().copied().collect(),
        mast_lang_ast::TierValue::Additive {
            base_tier,
            extra_rules,
        } => {
            let mut base: HashSet<u32> = preceding_tiers
                .iter()
                .find(|t| t.name == *base_tier)
                .map(|t| t.resolved_rules.clone())
                .unwrap_or_default();
            base.extend(extra_rules.iter().copied());
            base
        }
    }
}

// ── verify sub-checks ─────────────────────────────────────────────────────────

/// `roots_overlap_check` — gov-linker-verify R7, gov-domain-enforcement R14.
///
/// Emits Error when two `.march` files declare `roots:` values where one is a
/// string prefix of the other or they are identical. Enforces the
/// disjoint-ownership invariant.
pub(crate) fn roots_overlap_check(idx: &GovernanceIndex) -> Vec<LinkError> {
    let mut errs = Vec::new();
    // Collect all (prefix, domain_id) pairs
    let all_roots: Vec<(&str, &str)> = idx
        .domains
        .iter()
        .flat_map(|(domain_id, de)| {
            de.roots
                .iter()
                .map(move |r| (r.as_str(), domain_id.as_str()))
        })
        .collect();

    // Pairwise check: O(n^2) but corpus is small
    for i in 0..all_roots.len() {
        for j in (i + 1)..all_roots.len() {
            let (prefix_a, domain_a) = all_roots[i];
            let (prefix_b, domain_b) = all_roots[j];
            if domain_a == domain_b {
                // Within the same .march file — skip (pairwise across files only)
                continue;
            }
            let overlap = prefix_a == prefix_b
                || prefix_a.starts_with(prefix_b)
                || prefix_b.starts_with(prefix_a);
            if overlap {
                errs.push(LinkError {
                    spec_id: SpecId::from(domain_a),
                    line: 0,
                    severity: Severity::Error,
                    code: FindingCode::RootsOverlap,
                    message: format!(
                        "roots overlap: domain `{}` declares `roots: {}` which overlaps with \
                         domain `{}`'s `roots: {}`; each source file must map to at most one domain",
                        domain_a, prefix_a, domain_b, prefix_b
                    ),
                    range: Range::default(),
                    hint: None,
                });
            }
        }
    }
    errs
}

/// `enforces_target_valid_check` — gov-linker-verify R8, gov-domain-enforcement R9.
///
/// Validates every `enforces:` header reference in the corpus against the
/// GovernanceIndex: constitution must exist, must be `kind: constitution`, and
/// the tier must be declared in the constitution's Tiers block.
pub(crate) fn enforces_target_valid_check(idx: &GovernanceIndex) -> Vec<LinkError> {
    let mut errs = Vec::new();
    for (domain_id, de) in &idx.domains {
        for record in &de.enforcements {
            let Some(constitution_view) = idx.constitutions.get(&record.constitution_id) else {
                errs.push(LinkError {
                    spec_id: SpecId::from(domain_id.as_str()),
                    line: 0,
                    severity: Severity::Error,
                    code: FindingCode::EnforcesUnknownConstitution,
                    message: format!(
                        "enforces: references unknown or non-constitution spec `{}`",
                        record.constitution_id
                    ),
                    range: Range::default(),
                    hint: None,
                });
                continue;
            };
            // Check tier exists
            let tier_exists = constitution_view
                .tiers
                .iter()
                .any(|t| t.name == record.tier_name);
            if !tier_exists {
                errs.push(LinkError {
                    spec_id: SpecId::from(domain_id.as_str()),
                    line: 0,
                    severity: Severity::Error,
                    code: FindingCode::EnforcesUnknownConstitution,
                    message: format!(
                        "enforces: tier `{}` is not declared in constitution `{}`",
                        record.tier_name, record.constitution_id
                    ),
                    range: Range::default(),
                    hint: None,
                });
            }
        }
    }
    errs
}

/// `compliance_binding_check` — gov-compliance R13 (`enforces/compliance-valid`).
///
/// Validates the governance binding chain for EVERY enforcement record in the
/// index, regardless of whether it originated from a legacy `.march`
/// `ComplianceHeaders` form (`idx.domains`) or a mast/3 `.mspec` `Compliance`
/// block (`idx.spec_enforcements`). For each record:
///
///   - the referenced constitution must exist and be `kind: constitution`
///     (already covered by `enforces_target_valid_check` for `.march`; re-checked
///     here so `.mspec`-sourced records are not silently skipped), and
///   - every rule ID in `certified` / `pending` / `waived` must be a member of
///     the enforced tier's resolved rule set. A rule that exists in the
///     constitution but is not in the enforced tier — or does not exist at all —
///     is rejected per gov-compliance R13 `rule_in_tier` / `rule_exists`.
///
/// One Error finding per offending rule ID (R13 `per_entry`). Findings are
/// attributed to the record's `source_id` (the `.march` domain or the
/// certifying `.mspec`).
pub(crate) fn compliance_binding_check(idx: &GovernanceIndex) -> Vec<LinkError> {
    let mut errs = Vec::new();

    // Flatten all enforcement records: `.march` domains + `.mspec` blocks.
    let records = idx
        .domains
        .values()
        .flat_map(|de| de.enforcements.iter())
        .chain(idx.spec_enforcements.iter());

    for record in records {
        let Some(cv) = idx.constitutions.get(&record.constitution_id) else {
            // Unknown constitution: `.march` records are covered by
            // enforces_target_valid_check; for `.mspec`-sourced records, emit
            // here so the binding gap is not silent.
            errs.push(LinkError {
                spec_id: SpecId::from(record.source_id.as_str()),
                line: 0,
                severity: Severity::Error,
                code: FindingCode::EnforcesUnknownConstitution,
                message: format!(
                    "Compliance block references unknown or non-constitution spec `{}`",
                    record.constitution_id
                ),
                range: Range::default(),
                hint: None,
            });
            continue;
        };
        // Resolve the enforced tier's rule set. A missing tier is reported by
        // enforces_target_valid_check (for `.march`); skip binding here.
        let Some(tier_entry) = cv.tiers.iter().find(|t| t.name == record.tier_name) else {
            continue;
        };

        // Check each compliance-listed rule ID against the tier's rule set.
        // `RuleIdSet::iter_u32` is the wire/boundary lowering; each set is
        // already sorted+deduped, so the merged list just needs a final pass.
        let mut all_listed: Vec<u32> = record
            .certified
            .iter_u32()
            .chain(record.pending.iter_u32())
            .chain(record.waived.iter_u32())
            .collect();
        all_listed.sort_unstable();
        all_listed.dedup();
        for rule_id in all_listed {
            if !tier_entry.resolved_rules.contains(&rule_id) {
                let exists = cv.all_rule_ids.contains(&rule_id);
                let reason = if exists {
                    format!(
                        "exists in `{}` but is not in tier `{}`",
                        record.constitution_id, record.tier_name
                    )
                } else {
                    format!(
                        "does not exist in constitution `{}`",
                        record.constitution_id
                    )
                };
                errs.push(LinkError {
                    spec_id: SpecId::from(record.source_id.as_str()),
                    line: 0,
                    severity: Severity::Error,
                    code: FindingCode::ComplianceUnknownRule,
                    message: format!(
                        "Compliance binding for `{}` at tier `{}`: rule R{} {}",
                        record.constitution_id, record.tier_name, rule_id, reason
                    ),
                    range: Range::default(),
                    hint: None,
                });
            }
        }
    }

    // ── Tier-less `.mspec` certifications (MspecCertification) ──────────────
    //
    // A `.mspec` `Compliance <C>` block in the `certified: R1, R2` form binds
    // no tier, so there is no rule-in-tier check — only rule EXISTENCE in `C`'s
    // declared rule set (constitution rules, NOT the certifying spec's own
    // rules). Emit `ComplianceUnknownRule` per offending rule (gov-compliance
    // R13 `rule_exists`). An unknown constitution is reported once per cert.
    for cert in &idx.spec_certifications {
        let Some(cv) = idx.constitutions.get(&cert.constitution_id) else {
            errs.push(LinkError {
                spec_id: SpecId::from(cert.source_id.as_str()),
                line: 0,
                severity: Severity::Error,
                code: FindingCode::EnforcesUnknownConstitution,
                message: format!(
                    "Compliance block references unknown or non-constitution spec `{}`",
                    cert.constitution_id
                ),
                range: Range::default(),
                hint: None,
            });
            continue;
        };
        // Rule EXISTENCE: every certified/pending/waived rule must exist in the
        // constitution's declared rule set. Walk all three lists (dedup first).
        let mut listed: Vec<u32> = cert
            .certified
            .iter_u32()
            .chain(cert.pending.iter_u32())
            .chain(cert.waived.iter_u32())
            .collect();
        listed.sort_unstable();
        listed.dedup();
        for rule_id in &listed {
            if !cv.all_rule_ids.contains(rule_id) {
                errs.push(LinkError {
                    spec_id: SpecId::from(cert.source_id.as_str()),
                    line: 0,
                    severity: Severity::Error,
                    code: FindingCode::ComplianceUnknownRule,
                    message: format!(
                        "Compliance certification for `{}`: rule R{} does not exist in \
                         constitution `{}`",
                        cert.constitution_id, rule_id, cert.constitution_id
                    ),
                    range: Range::default(),
                    hint: None,
                });
            }
        }

        // DISJOINTNESS: each rule appears in at most one state. A rule listed in
        // two of certified/pending/waived is an authoring error (gov-compliance
        // R4 ratchet — a rule cannot be simultaneously honored and deferred).
        let cset: HashSet<u32> = cert.certified.iter_u32().collect();
        let pset: HashSet<u32> = cert.pending.iter_u32().collect();
        let wset: HashSet<u32> = cert.waived.iter_u32().collect();
        let mut overlaps: Vec<u32> = cset
            .intersection(&pset)
            .chain(cset.intersection(&wset))
            .chain(pset.intersection(&wset))
            .copied()
            .collect();
        overlaps.sort_unstable();
        overlaps.dedup();
        for rule_id in overlaps {
            errs.push(LinkError {
                spec_id: SpecId::from(cert.source_id.as_str()),
                line: 0,
                severity: Severity::Error,
                code: FindingCode::ComplianceUnknownRule,
                message: format!(
                    "Compliance block for `{}`: rule R{} appears in more than one \
                     state (certified/pending/waived must be disjoint)",
                    cert.constitution_id, rule_id
                ),
                range: Range::default(),
                hint: None,
            });
        }
    }

    errs
}

/// `compliance_check` — gov-linker-verify R9–R16, gov-compliance R16.
///
/// For each (domain, enforcement) pair: collect governed specs via Targets path
/// matching against the roots prefix index, then evaluate compliance for each
/// rule in the enforced tier.
///
/// Severity is modulated by `compliance_severity_fn` per gov-linker-verify R20.
pub(crate) fn compliance_check(idx: &GovernanceIndex, graph: &SpecGraph) -> Vec<LinkError> {
    let mut errs = Vec::new();

    for (domain_id, de) in &idx.domains {
        for record in &de.enforcements {
            // Look up the constitution view — skip if not found (enforces_target_valid_check covers this)
            let Some(constitution_view) = idx.constitutions.get(&record.constitution_id) else {
                continue;
            };

            // Find the tier entry
            let Some(tier_entry) = constitution_view
                .tiers
                .iter()
                .find(|t| t.name == record.tier_name)
            else {
                continue;
            };

            if tier_entry.resolved_rules.is_empty() {
                continue;
            }

            // Collect governed specs: specs whose Targets @file= paths prefix-match
            // any of this domain's roots (gov-linker-verify R9, R10)
            for (spec_id, spec) in &graph.specs {
                let sf = &spec.sf;
                // Check if any Targets @file= path is governed by this domain
                let governed = sf.targets.iter().any(|t| {
                    let path = normalize_file_ref(&t.file_ref);
                    de.roots.iter().any(|root| path.starts_with(root.as_str()))
                });
                if !governed {
                    continue;
                }

                // For each rule in the tier, check compliance
                // In a real implementation we would validate per-rule constraints.
                // For the structural compliance check (per-spec attestation), we check
                // that rules with compliance state are properly categorized.
                // This implements the domain-level attestation strategy (gov-linker-verify R12).
                //
                // The per-spec enforcement (R11) and domain-level attestation (R12) are
                // equivalent here: we emit a finding for each rule in the tier that would
                // produce a violation, modulated by compliance state.
                //
                // Since we don't have a rule-level constraint evaluator yet (that belongs
                // to a future phase), we emit attestation-level findings for the certify/
                // pending/waive structure only when rules explicitly demand structural checks.
                // For now: check that rules listed as certified actually exist in the constitution.
                for &rule_id in &tier_entry.resolved_rules {
                    let compliance = GovernanceIndex::compliance_state_for_rule(record, rule_id);

                    // Check that certified rules actually exist in the constitution
                    if compliance == ComplianceState::Certified
                        && !constitution_view.all_rule_ids.contains(&rule_id)
                    {
                        // Modulate severity per gov-linker-verify R20: thread the
                        // constitution status, the per-rule chip (defaulting to
                        // Active when the rule is absent), and the compliance
                        // state through compliance_severity_fn. Certified
                        // short-circuits to Error.
                        let rule_chip = constitution_view
                            .rule_chips
                            .get(&rule_id)
                            .cloned()
                            .unwrap_or(Lifecycle::Active);
                        let severity = compliance_severity_fn(
                            &constitution_view.status,
                            &rule_chip,
                            &compliance,
                        );
                        errs.push(LinkError {
                            spec_id: spec_id.clone(),
                            line: 0,
                            severity,
                            code: FindingCode::ComplianceViolation,
                            message: format!(
                                "spec `{}` is governed by domain `{}` enforcing constitution `{}` \
                                 at tier `{}`: rule R{} is certified but does not exist in the \
                                 constitution",
                                spec_id,
                                domain_id,
                                record.constitution_id,
                                record.tier_name,
                                rule_id
                            ),
                            range: Range::default(),
                            hint: None,
                        });
                    }
                }
            }

            // Cross-domain tier resolution (gov-linker-verify R14):
            // when multiple domains govern the same spec at the same constitution,
            // the highest tier wins. This is handled implicitly by iterating all
            // enforcement records — the spec sees all applicable rules from all tiers.
        }
    }
    errs
}

/// `coverage_check` — gov-linker-verify R13. Opt-in warning.
///
/// Warns when a domain does not enforce an active constitution. This check is
/// opt-in (not part of default `mast lint ci .`) and is provided as a
/// separate function for when `--strict` mode is active.
pub(crate) fn coverage_check(idx: &GovernanceIndex) -> Vec<LinkError> {
    let mut errs = Vec::new();

    // Find all active constitutions
    let active_constitutions: Vec<&str> = idx
        .constitutions
        .iter()
        .filter(|(_, view)| matches!(view.status, Lifecycle::Active))
        .map(|(id, _)| id.as_str())
        .collect();

    for (domain_id, de) in &idx.domains {
        for constitution_id in &active_constitutions {
            let already_enforces = de
                .enforcements
                .iter()
                .any(|r| &r.constitution_id.as_str() == constitution_id);
            if !already_enforces {
                errs.push(LinkError {
                    spec_id: SpecId::from(domain_id.as_str()),
                    line: 0,
                    severity: Severity::Warning,
                    code: FindingCode::CoverageGap,
                    message: format!(
                        "domain `{}` does not enforce active constitution `{}`; \
                         add `enforces: {}[<tier>]` to declare compliance intent",
                        domain_id, constitution_id, constitution_id
                    ),
                    range: Range::default(),
                    hint: None,
                });
            }
        }
    }
    errs
}

/// `structural_constraint_check` — gov-linker-verify R11.
///
/// Applies structural checks on governed specs for rules that constrain
/// per-crate or per-component properties. Per R11:
///   - Only rules in the enforced tier's resolved rule set are checked
///     (`MUST tier_scoped`).
///   - Severity is determined by `compliance_severity_fn`
///     (`MUST compliance_aware`).
///
/// # Design note — TODO(gov-linker-verify R11): full structural evaluation engine
///
/// The `MUST structural_checks` constraint requires a per-rule structural
/// predicate engine: a component that interprets what each constitutional rule
/// *demands* of governed specs in terms of required blocks, headers, or Targets
/// entries. This is a multi-spec semantic interpretation problem.
///
/// Specifically, implementing the full check requires one of:
///   1. A per-rule structural predicate registry mapping constitution rule IDs
///      to Rust closures that evaluate a governed `SpecFile`, or
///   2. A spec-language DSL for expressing structural requirements within the
///      constitution's rule text (e.g. a machine-readable `requires:` field
///      in each constitutional rule's header), or
///   3. A constitutional meta-rule convention encoding demands in a structured
///      format within the Tiers block or rule constraints.
///
/// None of these exist yet. This function returns `vec![]` so that R11's
/// tier-scoping and compliance-awareness invariants are documented and wired
/// into the dispatch without emitting false positives.
///
/// The `FindingCode::StructuralConstraintViolation` variant is the designated
/// landing zone for findings produced by the full implementation.
pub(crate) fn structural_constraint_check(
    _idx: &GovernanceIndex,
    _graph: &SpecGraph,
) -> Vec<LinkError> {
    // TODO(gov-linker-verify R11): implement per-rule structural evaluation.
    //
    // When the rule evaluation engine lands, this function should:
    //   1. Iterate (domain, enforcement) pairs per gov-linker-verify R17
    //      (enforcement-driven outer loop, not spec-driven).
    //   2. For each governed spec collected via the roots_prefix_index (R9/R10):
    //      a. Walk tier_entry.resolved_rules (tier-scoped, R11 MUST tier_scoped).
    //      b. Evaluate each rule's structural predicate against the governed spec.
    //      c. Determine compliance via GovernanceIndex::compliance_state_for_rule.
    //      d. Compute severity via compliance_severity_fn (R11 MUST compliance_aware).
    //      e. Emit FindingCode::StructuralConstraintViolation on failure.
    vec![]
}

/// Entry point for all governance verify sub-checks (gov-linker-verify R16).
///
/// Dispatches internally to the four existing sub-checks plus the R11
/// structural constraint check. The `enable_coverage_check` flag controls
/// the opt-in `coverage_check` (gov-linker-verify R13).
pub(crate) fn verify_governance(
    idx: &GovernanceIndex,
    graph: &SpecGraph,
    enable_coverage_check: bool,
) -> Vec<LinkError> {
    let mut errs = Vec::new();
    errs.extend(roots_overlap_check(idx));
    errs.extend(enforces_target_valid_check(idx));
    errs.extend(compliance_binding_check(idx));
    errs.extend(compliance_check(idx, graph));
    // TODO(gov-linker-verify R11): structural_constraint_check is a documented
    // stub — it returns vec![] until the rule evaluation engine is built.
    // See structural_constraint_check's design note for the full design.
    errs.extend(structural_constraint_check(idx, graph));
    if enable_coverage_check {
        errs.extend(coverage_check(idx));
    }
    errs
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── Severity modulation table tests ──────────────────────────────────────
    //
    // Exhaustive table covering the semantically distinct cells in the
    // 3-axis severity matrix (gov-linker-verify R20, gov-compliance R12).

    #[test]
    fn severity_waived_is_always_info() {
        // Waived → Info regardless of constitution status or rule chip
        for status in [
            Lifecycle::Draft,
            Lifecycle::Pending,
            Lifecycle::Active,
            Lifecycle::Retired,
        ] {
            for chip in [Lifecycle::Pending, Lifecycle::Active] {
                let s = compliance_severity_fn(&status, &chip, &ComplianceState::Waived);
                assert_eq!(
                    s,
                    Severity::Info,
                    "Waived must always be Info (status={:?}, chip={:?})",
                    status,
                    chip
                );
            }
        }
    }

    #[test]
    fn severity_certified_is_always_error() {
        // Certified → Error regardless of constitution status or rule chip
        for status in [
            Lifecycle::Draft,
            Lifecycle::Pending,
            Lifecycle::Active,
            Lifecycle::Retired,
        ] {
            for chip in [Lifecycle::Pending, Lifecycle::Active] {
                let s = compliance_severity_fn(&status, &chip, &ComplianceState::Certified);
                assert_eq!(
                    s,
                    Severity::Error,
                    "Certified must always be Error (status={:?}, chip={:?})",
                    status,
                    chip
                );
            }
        }
    }

    #[test]
    fn severity_draft_caps_pending_at_info() {
        // Draft constitution caps non-certified at Info (gov-compliance R12 draft_cap)
        let s = compliance_severity_fn(
            &Lifecycle::Draft,
            &Lifecycle::Active,
            &ComplianceState::Pending,
        );
        assert_eq!(s, Severity::Info, "Draft + Pending must be Info");
    }

    #[test]
    fn severity_new_chip_caps_pending_at_warning() {
        // [pending] rule chip caps at Warning (gov-compliance R12 new_chip_cap)
        // Active constitution + new chip + pending = Warning
        let s = compliance_severity_fn(
            &Lifecycle::Active,
            &Lifecycle::Pending,
            &ComplianceState::Pending,
        );
        assert_eq!(
            s,
            Severity::Warning,
            "Active + Pending chip + Pending must be Warning"
        );
    }

    #[test]
    fn severity_active_constitution_active_chip_pending_is_warning() {
        // Active constitution + active chip + pending → Warning (default)
        let s = compliance_severity_fn(
            &Lifecycle::Active,
            &Lifecycle::Active,
            &ComplianceState::Pending,
        );
        assert_eq!(
            s,
            Severity::Warning,
            "Active + Active chip + Pending must be Warning"
        );
    }

    #[test]
    fn severity_new_constitution_pending_is_warning() {
        // New constitution + pending → Warning (new constitution cap is same as default)
        let s = compliance_severity_fn(
            &Lifecycle::Pending,
            &Lifecycle::Active,
            &ComplianceState::Pending,
        );
        assert_eq!(
            s,
            Severity::Warning,
            "New constitution + Pending must be Warning"
        );
    }

    #[test]
    fn severity_retired_constitution_pending_is_warning() {
        // Retired constitution: no special cap — falls through to Warning default
        let s = compliance_severity_fn(
            &Lifecycle::Retired,
            &Lifecycle::Active,
            &ComplianceState::Pending,
        );
        assert_eq!(
            s,
            Severity::Warning,
            "Retired constitution + Pending must be Warning"
        );
    }

    #[test]
    fn severity_draft_cap_precedence_over_new_chip() {
        // Draft cap (Info) takes precedence over new chip cap (Warning)
        // per gov-compliance R12: "draft_cap takes precedence over new_chip_cap"
        let s = compliance_severity_fn(
            &Lifecycle::Draft,
            &Lifecycle::Pending,
            &ComplianceState::Pending,
        );
        assert_eq!(
            s,
            Severity::Info,
            "Draft cap must take precedence over new chip cap"
        );
    }

    #[test]
    fn severity_draft_certified_is_error_override() {
        // Certified in a draft constitution still produces Error (gov-compliance R9)
        let s = compliance_severity_fn(
            &Lifecycle::Draft,
            &Lifecycle::Active,
            &ComplianceState::Certified,
        );
        assert_eq!(
            s,
            Severity::Error,
            "Certified must override draft cap and remain Error"
        );
    }

    // ── GovernanceIndex build tests ──────────────────────────────────────────

    #[test]
    fn governance_index_empty_for_empty_graph() {
        use mast_lint_export::SpecGraph;
        let graph = SpecGraph {
            specs: Default::default(),
            archs: Default::default(),
            vocabs: Default::default(),
            order: Default::default(),
            cross_layer_links: Default::default(),
            errors: Default::default(),
        };
        let idx = GovernanceIndex::build(&graph);
        assert!(idx.constitutions.is_empty());
        assert!(idx.domains.is_empty());
        assert!(idx.roots_prefix_index.is_empty());
    }

    // ── roots_overlap_check unit tests ───────────────────────────────────────

    #[test]
    fn roots_overlap_disjoint_no_finding() {
        let mut idx = GovernanceIndex::default();
        idx.domains.insert(
            "domain-a".to_string(),
            DomainEnforcement {
                roots: vec!["lang/".to_string()],
                enforcements: vec![],
            },
        );
        idx.domains.insert(
            "domain-b".to_string(),
            DomainEnforcement {
                roots: vec!["store/".to_string()],
                enforcements: vec![],
            },
        );
        let errs = roots_overlap_check(&idx);
        assert!(
            errs.is_empty(),
            "disjoint roots should not produce findings: {errs:?}"
        );
    }

    #[test]
    fn roots_overlap_prefix_relationship_emits_error() {
        let mut idx = GovernanceIndex::default();
        idx.domains.insert(
            "domain-a".to_string(),
            DomainEnforcement {
                roots: vec!["lang/".to_string()],
                enforcements: vec![],
            },
        );
        idx.domains.insert(
            "domain-b".to_string(),
            DomainEnforcement {
                roots: vec!["lang/parser/".to_string()],
                enforcements: vec![],
            },
        );
        let errs = roots_overlap_check(&idx);
        assert_eq!(
            errs.len(),
            1,
            "prefix overlap should produce one finding: {errs:?}"
        );
        assert_eq!(errs[0].code, FindingCode::RootsOverlap);
        assert_eq!(errs[0].severity, Severity::Error);
    }

    #[test]
    fn roots_overlap_identical_emits_error() {
        let mut idx = GovernanceIndex::default();
        idx.domains.insert(
            "domain-a".to_string(),
            DomainEnforcement {
                roots: vec!["store/".to_string()],
                enforcements: vec![],
            },
        );
        idx.domains.insert(
            "domain-b".to_string(),
            DomainEnforcement {
                roots: vec!["store/".to_string()],
                enforcements: vec![],
            },
        );
        let errs = roots_overlap_check(&idx);
        assert_eq!(
            errs.len(),
            1,
            "identical roots should produce one finding: {errs:?}"
        );
        assert_eq!(errs[0].code, FindingCode::RootsOverlap);
    }

    // ── enforces_target_valid_check unit tests ───────────────────────────────

    #[test]
    fn enforces_target_valid_unknown_constitution_emits_error() {
        let mut idx = GovernanceIndex::default();
        // No constitutions in index
        idx.domains.insert(
            "my-domain".to_string(),
            DomainEnforcement {
                roots: vec!["src/".to_string()],
                enforcements: vec![EnforcementRecord {
                    constitution_id: "nonexistent-constitution".to_string(),
                    tier_name: "baseline".to_string(),
                    certified: RuleIdSet::default(),
                    pending: RuleIdSet::default(),
                    waived: RuleIdSet::default(),
                    source_id: String::new(),
                }],
            },
        );
        let errs = enforces_target_valid_check(&idx);
        assert!(
            !errs.is_empty(),
            "unknown constitution should produce error"
        );
        assert!(errs
            .iter()
            .all(|e| e.code == FindingCode::EnforcesUnknownConstitution));
    }

    #[test]
    fn enforces_target_valid_unknown_tier_emits_error() {
        let mut idx = GovernanceIndex::default();
        // Constitution exists but tier does not
        idx.constitutions.insert(
            "my-constitution".to_string(),
            ConstitutionView {
                tiers: vec![TierEntry {
                    name: "baseline".to_string(),
                    position: 0,
                    resolved_rules: [1, 2].into_iter().collect(),
                }],
                all_rule_ids: [1, 2].into_iter().collect(),
                status: Lifecycle::Active,
                rule_chips: HashMap::new(),
                invariant_ids: HashSet::new(),
            },
        );
        idx.domains.insert(
            "my-domain".to_string(),
            DomainEnforcement {
                roots: vec!["src/".to_string()],
                enforcements: vec![EnforcementRecord {
                    constitution_id: "my-constitution".to_string(),
                    tier_name: "nonexistent-tier".to_string(),
                    certified: RuleIdSet::default(),
                    pending: RuleIdSet::default(),
                    waived: RuleIdSet::default(),
                    source_id: String::new(),
                }],
            },
        );
        let errs = enforces_target_valid_check(&idx);
        assert!(!errs.is_empty(), "unknown tier should produce error");
        assert!(errs
            .iter()
            .all(|e| e.code == FindingCode::EnforcesUnknownConstitution));
    }

    #[test]
    fn enforces_target_valid_known_constitution_and_tier_no_finding() {
        let mut idx = GovernanceIndex::default();
        idx.constitutions.insert(
            "my-constitution".to_string(),
            ConstitutionView {
                tiers: vec![TierEntry {
                    name: "baseline".to_string(),
                    position: 0,
                    resolved_rules: [1, 2].into_iter().collect(),
                }],
                all_rule_ids: [1, 2].into_iter().collect(),
                status: Lifecycle::Active,
                rule_chips: HashMap::new(),
                invariant_ids: HashSet::new(),
            },
        );
        idx.domains.insert(
            "my-domain".to_string(),
            DomainEnforcement {
                roots: vec!["src/".to_string()],
                enforcements: vec![EnforcementRecord {
                    constitution_id: "my-constitution".to_string(),
                    tier_name: "baseline".to_string(),
                    certified: RuleIdSet::default(),
                    pending: RuleIdSet::default(),
                    waived: RuleIdSet::default(),
                    source_id: String::new(),
                }],
            },
        );
        let errs = enforces_target_valid_check(&idx);
        assert!(
            errs.is_empty(),
            "valid enforcement should produce no findings: {errs:?}"
        );
    }

    // ── normalize_file_ref tests ──────────────────────────────────────────────

    #[test]
    fn normalize_strips_at_file_prefix_and_fragment() {
        assert_eq!(
            normalize_file_ref("@file=lint/src/lib.rs#verify_graph"),
            "lint/src/lib.rs"
        );
        assert_eq!(
            normalize_file_ref("@file=store/src/lib.rs"),
            "store/src/lib.rs"
        );
        assert_eq!(
            normalize_file_ref("@file=cli/src/lib.rs:method"),
            "cli/src/lib.rs"
        );
        assert_eq!(normalize_file_ref("plain/path.rs"), "plain/path.rs");
    }

    // ── R* wildcard expansion tests (gov-constitution R15 / RT1) ────────────

    #[test]
    fn resolve_tier_value_rstar_expands_to_all_spec_rules() {
        let all_rules: HashSet<u32> = [1, 2, 3, 4, 5].into_iter().collect();
        let preceding: Vec<TierEntry> = vec![];
        let resolved =
            resolve_tier_value(&mast_lang_ast::TierValue::Wildcard, &preceding, &all_rules);
        assert_eq!(
            resolved, all_rules,
            "R* must expand to all rule IDs in the spec"
        );
    }

    #[test]
    fn resolve_tier_value_explicit_list() {
        let all_rules: HashSet<u32> = [1, 2, 3, 4, 5].into_iter().collect();
        let preceding: Vec<TierEntry> = vec![];
        let resolved = resolve_tier_value(
            &mast_lang_ast::TierValue::RuleList(vec![1, 2, 3]),
            &preceding,
            &all_rules,
        );
        assert_eq!(resolved, [1, 2, 3].into_iter().collect::<HashSet<u32>>());
    }

    #[test]
    fn resolve_tier_value_ref_plus_list() {
        let all_rules: HashSet<u32> = [1, 2, 3, 4, 5].into_iter().collect();
        let preceding = vec![TierEntry {
            name: "base".to_string(),
            position: 0,
            resolved_rules: [1, 2].into_iter().collect(),
        }];
        let resolved = resolve_tier_value(
            &mast_lang_ast::TierValue::Additive {
                base_tier: "base".to_string(),
                extra_rules: vec![3, 4],
            },
            &preceding,
            &all_rules,
        );
        assert_eq!(
            resolved,
            [1, 2, 3, 4].into_iter().collect::<HashSet<u32>>(),
            "tier ref + list must union the base tier's rules with the new ones"
        );
    }

    // ── RT1: Tier monotonic chain breach detection ──────────────────────────
    //
    // When tier B is missing a rule from tier A (non-strict-superset), the
    // GovernanceIndex still builds — the per-file linter is responsible for
    // rejecting this at R14. But the resolved sets must be accurately computed
    // so the linker can detect the gap.

    #[test]
    fn tier_monotonic_chain_non_superset_detected_in_resolved_rules() {
        // Tier A: R1, R2, R9.  Tier B: R1, R2, R4, R5 (missing R9).
        // B is NOT a superset of A — the per-file linter would flag this.
        // Here we verify the resolved sets are computed correctly so the
        // linter has accurate data.
        let all_rules: HashSet<u32> = [1, 2, 4, 5, 9].into_iter().collect();
        let tier_a_rules = resolve_tier_value(
            &mast_lang_ast::TierValue::RuleList(vec![1, 2, 9]),
            &[],
            &all_rules,
        );
        let preceding_a = vec![TierEntry {
            name: "tier-a".to_string(),
            position: 0,
            resolved_rules: tier_a_rules.clone(),
        }];
        let tier_b_rules = resolve_tier_value(
            &mast_lang_ast::TierValue::RuleList(vec![1, 2, 4, 5]),
            &preceding_a,
            &all_rules,
        );

        // Verify tier_a contains R9
        assert!(tier_a_rules.contains(&9), "tier A should contain R9");
        // Verify tier_b does NOT contain R9 (the monotonicity breach)
        assert!(
            !tier_b_rules.contains(&9),
            "tier B should NOT contain R9 — this is the monotonicity gap"
        );
        // Verify tier_b is NOT a superset of tier_a
        assert!(
            !tier_a_rules.is_subset(&tier_b_rules),
            "tier B must NOT be a superset of tier A when R9 is missing"
        );
    }

    // ── RT2: Complete 12-cell severity modulation matrix ────────────────────
    //
    // The three compliance states (Certified, Pending, Waived) crossed with
    // four constitution statuses (Draft, Pending, Active, Retired) gives 12 cells.
    // We verify each one.

    #[test]
    fn severity_matrix_all_12_cells() {
        use Lifecycle::*;
        let cases: Vec<(Lifecycle, Lifecycle, ComplianceState, Severity)> = vec![
            // Certified × all statuses → always Error
            (Draft, Active, ComplianceState::Certified, Severity::Error),
            (Pending, Active, ComplianceState::Certified, Severity::Error),
            (Active, Active, ComplianceState::Certified, Severity::Error),
            (Retired, Active, ComplianceState::Certified, Severity::Error),
            // Waived × all statuses → always Info
            (Draft, Active, ComplianceState::Waived, Severity::Info),
            (Pending, Active, ComplianceState::Waived, Severity::Info),
            (Active, Active, ComplianceState::Waived, Severity::Info),
            (Retired, Active, ComplianceState::Waived, Severity::Info),
            // Pending × statuses: Draft→Info, New→Warning, Active→Warning, Retired→Warning
            (Draft, Active, ComplianceState::Pending, Severity::Info),
            (Pending, Active, ComplianceState::Pending, Severity::Warning),
            (Active, Active, ComplianceState::Pending, Severity::Warning),
            (Retired, Active, ComplianceState::Pending, Severity::Warning),
        ];

        for (i, (c_status, r_chip, compliance, expected)) in cases.iter().enumerate() {
            let actual = compliance_severity_fn(c_status, r_chip, compliance);
            assert_eq!(
                actual, *expected,
                "cell {i}: constitution={c_status:?}, chip={r_chip:?}, compliance={compliance:?} \
                 → expected {expected:?}, got {actual:?}"
            );
        }
    }

    // Also test the new-chip cap axis (R12 new_chip_cap):
    // Active constitution + [pending] chip + Pending → Warning (capped)
    // Draft constitution + [pending] chip + Pending → Info (draft cap takes precedence)
    #[test]
    fn severity_matrix_new_chip_axis() {
        // Active + [pending] chip + Pending → Warning
        assert_eq!(
            compliance_severity_fn(
                &Lifecycle::Active,
                &Lifecycle::Pending,
                &ComplianceState::Pending
            ),
            Severity::Warning,
        );
        // Draft + [pending] chip + Pending → Info (draft cap > new chip cap)
        assert_eq!(
            compliance_severity_fn(
                &Lifecycle::Draft,
                &Lifecycle::Pending,
                &ComplianceState::Pending
            ),
            Severity::Info,
        );
        // Pending constitution + [pending] chip + Pending → Warning
        assert_eq!(
            compliance_severity_fn(
                &Lifecycle::Pending,
                &Lifecycle::Pending,
                &ComplianceState::Pending
            ),
            Severity::Warning,
        );
        // Any + [pending] chip + Certified → Error (certified always wins)
        assert_eq!(
            compliance_severity_fn(
                &Lifecycle::Active,
                &Lifecycle::Pending,
                &ComplianceState::Certified
            ),
            Severity::Error,
        );
        // Any + [pending] chip + Waived → Info (waived always wins)
        assert_eq!(
            compliance_severity_fn(
                &Lifecycle::Active,
                &Lifecycle::Pending,
                &ComplianceState::Waived
            ),
            Severity::Info,
        );
    }

    // ── RT4: Roots prefix overlap — identity and subset ─────────────────────

    #[test]
    fn roots_overlap_identity_between_same_march_file_skipped() {
        // Two roots in the SAME domain should not trigger overlap
        let mut idx = GovernanceIndex::default();
        idx.domains.insert(
            "my-domain".to_string(),
            DomainEnforcement {
                roots: vec!["src/".to_string(), "src/".to_string()],
                enforcements: vec![],
            },
        );
        let errs = roots_overlap_check(&idx);
        // Same domain → pairwise check skips (domain_a == domain_b)
        assert!(
            errs.is_empty(),
            "roots within same domain should not trigger overlap; got: {errs:?}"
        );
    }

    #[test]
    fn roots_overlap_subset_across_domains_emits_error() {
        // src/ in domain-a + src/lib/ in domain-b → overlap
        let mut idx = GovernanceIndex::default();
        idx.domains.insert(
            "domain-a".to_string(),
            DomainEnforcement {
                roots: vec!["src/".to_string()],
                enforcements: vec![],
            },
        );
        idx.domains.insert(
            "domain-b".to_string(),
            DomainEnforcement {
                roots: vec!["src/lib/".to_string()],
                enforcements: vec![],
            },
        );
        let errs = roots_overlap_check(&idx);
        assert_eq!(
            errs.len(),
            1,
            "subset prefix overlap across domains should emit error; got: {errs:?}"
        );
        assert_eq!(errs[0].severity, Severity::Error);
        assert_eq!(errs[0].code, FindingCode::RootsOverlap);
    }

    // ── compliance_state_for_rule tests ─────────────────────────────────────

    #[test]
    fn compliance_state_defaults_to_pending() {
        let record = EnforcementRecord {
            constitution_id: "test".to_string(),
            tier_name: "base".to_string(),
            certified: [1].into_iter().collect(),
            pending: RuleIdSet::default(),
            waived: [3].into_iter().collect(),
            source_id: "test".to_string(),
        };
        // Rule 1 is certified
        assert_eq!(
            GovernanceIndex::compliance_state_for_rule(&record, 1),
            ComplianceState::Certified,
        );
        // Rule 3 is waived
        assert_eq!(
            GovernanceIndex::compliance_state_for_rule(&record, 3),
            ComplianceState::Waived,
        );
        // Rule 99 is not listed → defaults to Pending (invariant.default_pending)
        assert_eq!(
            GovernanceIndex::compliance_state_for_rule(&record, 99),
            ComplianceState::Pending,
        );
    }

    // ── QA-Item-3: Cross-domain spec governed by 2 domains (gov-linker-verify R14) ──
    //
    // When two domains both enforce the same constitution but at different tiers,
    // each domain's rules apply independently over the spec. The spec sees all
    // rules from all applicable enforcement records (highest coverage wins by
    // accumulation). This test verifies that the GovernanceIndex correctly
    // captures enforcement records from both domains when they have distinct
    // but non-overlapping roots.

    #[test]
    fn cross_domain_two_domains_with_same_constitution_different_tiers() {
        // Two domains claim different paths:
        //   domain-alpha: src/alpha/ → enforces my-const at baseline (R1, R2)
        //   domain-beta:  src/beta/  → enforces my-const at extended (R1, R2, R3)
        // Max tier position: extended (position 1) > baseline (position 0).
        // Each domain independently certifies its own rules.
        let mut idx = GovernanceIndex::default();
        idx.constitutions.insert(
            "my-const".to_string(),
            ConstitutionView {
                tiers: vec![
                    TierEntry {
                        name: "baseline".to_string(),
                        position: 0,
                        resolved_rules: [1, 2].into_iter().collect(),
                    },
                    TierEntry {
                        name: "extended".to_string(),
                        position: 1,
                        resolved_rules: [1, 2, 3].into_iter().collect(),
                    },
                ],
                all_rule_ids: [1, 2, 3].into_iter().collect(),
                status: Lifecycle::Active,
                rule_chips: HashMap::new(),
                invariant_ids: HashSet::new(),
            },
        );
        // domain-alpha at baseline tier: certified R1, R2
        idx.domains.insert(
            "domain-alpha".to_string(),
            DomainEnforcement {
                roots: vec!["src/alpha/".to_string()],
                enforcements: vec![EnforcementRecord {
                    constitution_id: "my-const".to_string(),
                    tier_name: "baseline".to_string(),
                    certified: [1, 2].into_iter().collect(),
                    pending: RuleIdSet::default(),
                    waived: RuleIdSet::default(),
                    source_id: String::new(),
                }],
            },
        );
        // domain-beta at extended tier: certified R1, R2, R3
        idx.domains.insert(
            "domain-beta".to_string(),
            DomainEnforcement {
                roots: vec!["src/beta/".to_string()],
                enforcements: vec![EnforcementRecord {
                    constitution_id: "my-const".to_string(),
                    tier_name: "extended".to_string(),
                    certified: [1, 2, 3].into_iter().collect(),
                    pending: RuleIdSet::default(),
                    waived: RuleIdSet::default(),
                    source_id: String::new(),
                }],
            },
        );
        // Roots are disjoint — no overlap error
        let overlap_errs = roots_overlap_check(&idx);
        assert!(
            overlap_errs.is_empty(),
            "disjoint roots src/alpha/ and src/beta/ must not overlap; got: {overlap_errs:?}"
        );
        // enforces_target_valid_check: both domains reference a valid constitution and tier
        let enforces_errs = enforces_target_valid_check(&idx);
        assert!(
            enforces_errs.is_empty(),
            "both domains reference known constitution and tiers; got: {enforces_errs:?}"
        );
        // The tier with higher position (extended, pos=1) has more rules than baseline (pos=0),
        // confirming the index correctly tracks tier positions for max-position resolution.
        let cv = idx.constitutions.get("my-const").unwrap();
        let baseline_pos = cv
            .tiers
            .iter()
            .find(|t| t.name == "baseline")
            .unwrap()
            .position;
        let extended_pos = cv
            .tiers
            .iter()
            .find(|t| t.name == "extended")
            .unwrap()
            .position;
        assert!(
            extended_pos > baseline_pos,
            "extended (pos={extended_pos}) must have higher position than baseline (pos={baseline_pos})"
        );
        // domain-beta at extended tier certifies R3 which is not in baseline
        let alpha_record = &idx.domains["domain-alpha"].enforcements[0];
        let beta_record = &idx.domains["domain-beta"].enforcements[0];
        assert!(
            !alpha_record.certified.contains(RuleId::new(3)),
            "alpha (baseline) must not have R3 certified"
        );
        assert!(
            beta_record.certified.contains(RuleId::new(3)),
            "beta (extended) must have R3 certified"
        );
    }

    // ── QA-Item-8: Unclaimed path → opt-in coverage warning (gov-linker-verify R13) ──
    //
    // coverage_check emits a Warning (CoverageGap) for each domain that does not
    // enforce an active constitution. The check is opt-in: verify_governance only
    // includes it when enable_coverage_check=true.

    #[test]
    fn coverage_check_emits_warning_for_domain_not_enforcing_active_constitution() {
        let mut idx = GovernanceIndex::default();
        // An active constitution
        idx.constitutions.insert(
            "active-const".to_string(),
            ConstitutionView {
                tiers: vec![TierEntry {
                    name: "baseline".to_string(),
                    position: 0,
                    resolved_rules: [1].into_iter().collect(),
                }],
                all_rule_ids: [1].into_iter().collect(),
                status: Lifecycle::Active,
                rule_chips: HashMap::new(),
                invariant_ids: HashSet::new(),
            },
        );
        // A domain that does NOT enforce the active constitution
        idx.domains.insert(
            "uncovered-domain".to_string(),
            DomainEnforcement {
                roots: vec!["src/".to_string()],
                enforcements: vec![], // no enforces: header
            },
        );
        let errs = coverage_check(&idx);
        assert_eq!(
            errs.len(),
            1,
            "one CoverageGap warning expected for domain not enforcing active constitution; got: {errs:?}"
        );
        assert_eq!(errs[0].code, FindingCode::CoverageGap);
        assert_eq!(
            errs[0].severity,
            Severity::Warning,
            "CoverageGap must be Warning severity (opt-in check)"
        );
        assert!(
            errs[0].spec_id.as_str() == "uncovered-domain",
            "finding must be attributed to the uncovered domain"
        );
        assert!(
            errs[0].message.contains("active-const"),
            "message must name the uncovered constitution; got: {:?}",
            errs[0].message
        );
    }

    #[test]
    fn coverage_check_no_warning_when_domain_enforces_active_constitution() {
        let mut idx = GovernanceIndex::default();
        idx.constitutions.insert(
            "active-const".to_string(),
            ConstitutionView {
                tiers: vec![TierEntry {
                    name: "baseline".to_string(),
                    position: 0,
                    resolved_rules: [1].into_iter().collect(),
                }],
                all_rule_ids: [1].into_iter().collect(),
                status: Lifecycle::Active,
                rule_chips: HashMap::new(),
                invariant_ids: HashSet::new(),
            },
        );
        // A domain that DOES enforce the active constitution
        idx.domains.insert(
            "covered-domain".to_string(),
            DomainEnforcement {
                roots: vec!["src/".to_string()],
                enforcements: vec![EnforcementRecord {
                    constitution_id: "active-const".to_string(),
                    tier_name: "baseline".to_string(),
                    certified: RuleIdSet::default(),
                    pending: RuleIdSet::default(),
                    waived: RuleIdSet::default(),
                    source_id: String::new(),
                }],
            },
        );
        let errs = coverage_check(&idx);
        assert!(
            errs.is_empty(),
            "domain enforcing the active constitution must not produce CoverageGap; got: {errs:?}"
        );
    }

    #[test]
    fn coverage_check_no_warning_for_draft_constitution() {
        // A draft constitution does not trigger coverage warnings (only active ones)
        let mut idx = GovernanceIndex::default();
        idx.constitutions.insert(
            "draft-const".to_string(),
            ConstitutionView {
                tiers: vec![TierEntry {
                    name: "baseline".to_string(),
                    position: 0,
                    resolved_rules: [1].into_iter().collect(),
                }],
                all_rule_ids: [1].into_iter().collect(),
                status: Lifecycle::Draft,
                rule_chips: HashMap::new(),
                invariant_ids: HashSet::new(),
            },
        );
        idx.domains.insert(
            "any-domain".to_string(),
            DomainEnforcement {
                roots: vec!["src/".to_string()],
                enforcements: vec![],
            },
        );
        let errs = coverage_check(&idx);
        assert!(
            errs.is_empty(),
            "draft constitution must not trigger CoverageGap warning; got: {errs:?}"
        );
    }

    #[test]
    fn verify_governance_coverage_check_disabled_by_default_flag() {
        // verify_governance with enable_coverage_check=false must NOT call coverage_check
        // even when a domain fails to enforce an active constitution.
        use mast_lint_export::SpecGraph;
        let mut idx = GovernanceIndex::default();
        idx.constitutions.insert(
            "active-const".to_string(),
            ConstitutionView {
                tiers: vec![TierEntry {
                    name: "baseline".to_string(),
                    position: 0,
                    resolved_rules: [1].into_iter().collect(),
                }],
                all_rule_ids: [1].into_iter().collect(),
                status: Lifecycle::Active,
                rule_chips: HashMap::new(),
                invariant_ids: HashSet::new(),
            },
        );
        idx.domains.insert(
            "uncovered-domain".to_string(),
            DomainEnforcement {
                roots: vec!["src/".to_string()],
                enforcements: vec![],
            },
        );
        let graph = SpecGraph {
            specs: Default::default(),
            archs: Default::default(),
            vocabs: Default::default(),
            order: Default::default(),
            cross_layer_links: Default::default(),
            errors: Default::default(),
        };
        let errs = verify_governance(&idx, &graph, false);
        let coverage_gaps: Vec<_> = errs
            .iter()
            .filter(|e| e.code == FindingCode::CoverageGap)
            .collect();
        assert!(
            coverage_gaps.is_empty(),
            "CoverageGap must NOT appear when enable_coverage_check=false; got: {errs:?}"
        );
    }

    // ── Tier-less `.mspec` MspecCertification: rule-exists-in-constitution ──
    //
    // A `.mspec` `Compliance <C>` block in the `certified: R1, R2` form binds
    // no tier; its only cross-spec obligation is that each listed rule EXISTS
    // in `C`'s declared rule set (constitution rules, NOT the certifying
    // spec's own rules — the earlier false-positive). compliance_binding_check
    // emits ComplianceUnknownRule for a cert listing a rule C does not declare.

    /// Build a single-constitution index declaring `rule_ids`, for cert tests.
    fn const_index_with_rules(const_id: &str, rule_ids: &[u32]) -> GovernanceIndex {
        let mut idx = GovernanceIndex::default();
        idx.constitutions.insert(
            const_id.to_string(),
            ConstitutionView {
                tiers: vec![TierEntry {
                    name: "baseline".to_string(),
                    position: 0,
                    resolved_rules: rule_ids.iter().copied().collect(),
                }],
                all_rule_ids: rule_ids.iter().copied().collect(),
                status: Lifecycle::Active,
                rule_chips: HashMap::new(),
                invariant_ids: HashSet::new(),
            },
        );
        idx
    }

    #[test]
    fn mspec_certification_unknown_rule_is_flagged() {
        // Constitution declares R1 only; a `.mspec` certifies R1, R99.
        let mut idx = const_index_with_rules("mast-governance", &[1]);
        idx.spec_certifications.push(MspecCertRecord {
            constitution_id: "mast-governance".to_string(),
            certified: [1, 99].into_iter().collect(),
            pending: RuleIdSet::default(),
            waived: RuleIdSet::default(),
            source_id: "persist-layer".to_string(),
        });
        let errs = compliance_binding_check(&idx);
        let unknown: Vec<_> = errs
            .iter()
            .filter(|e| e.code == FindingCode::ComplianceUnknownRule)
            .collect();
        assert_eq!(
            unknown.len(),
            1,
            "exactly one ComplianceUnknownRule for R99 (R1 exists); got: {errs:?}"
        );
        assert_eq!(unknown[0].severity, Severity::Error);
        assert_eq!(
            unknown[0].spec_id.as_str(),
            "persist-layer",
            "finding attributed to the certifying spec"
        );
        assert!(
            unknown[0].message.contains("R99") && unknown[0].message.contains("mast-governance"),
            "message must name the missing rule and the constitution; got: {:?}",
            unknown[0].message
        );
    }

    #[test]
    fn mspec_certification_known_rule_is_clean() {
        // Constitution declares R1..R12; a `.mspec` certifies R1 (exists).
        let all: Vec<u32> = (1..=12).collect();
        let mut idx = const_index_with_rules("mast-governance", &all);
        idx.spec_certifications.push(MspecCertRecord {
            constitution_id: "mast-governance".to_string(),
            certified: [1].into_iter().collect(),
            pending: RuleIdSet::default(),
            waived: RuleIdSet::default(),
            source_id: "persist-layer".to_string(),
        });
        let errs = compliance_binding_check(&idx);
        assert!(
            errs.is_empty(),
            "certifying an existing rule must be clean; got: {errs:?}"
        );
    }

    #[test]
    fn mspec_certification_validates_against_constitution_not_own_rules() {
        // Regression guard for the earlier false-positive: even though the
        // certifying spec is irrelevant here, the rule set checked is the
        // CONSTITUTION's (R1..R12). Certifying the full constitution rule set
        // is clean regardless of the certifying spec's own rule count.
        let all: Vec<u32> = (1..=12).collect();
        let mut idx = const_index_with_rules("mast-governance", &all);
        idx.spec_certifications.push(MspecCertRecord {
            constitution_id: "mast-governance".to_string(),
            certified: all.iter().copied().collect(),
            pending: RuleIdSet::default(),
            waived: RuleIdSet::default(),
            source_id: "persist-layer".to_string(),
        });
        let errs = compliance_binding_check(&idx);
        assert!(
            errs.is_empty(),
            "certifying R1..R12 (all declared by the constitution) must be clean; got: {errs:?}"
        );
    }

    #[test]
    fn mspec_certification_unknown_constitution_is_flagged_once() {
        // `Compliance no-such-const / certified: R1` → one
        // EnforcesUnknownConstitution finding (the constitution does not exist).
        let mut idx = const_index_with_rules("mast-governance", &[1]);
        idx.spec_certifications.push(MspecCertRecord {
            constitution_id: "no-such-const".to_string(),
            certified: [1].into_iter().collect(),
            pending: RuleIdSet::default(),
            waived: RuleIdSet::default(),
            source_id: "persist-layer".to_string(),
        });
        let errs = compliance_binding_check(&idx);
        assert_eq!(
            errs.len(),
            1,
            "one finding for the unknown constitution; got: {errs:?}"
        );
        assert_eq!(errs[0].code, FindingCode::EnforcesUnknownConstitution);
        assert_eq!(errs[0].spec_id.as_str(), "persist-layer");
    }

    #[test]
    fn mspec_certification_yes_shorthand_has_no_rules_to_check() {
        // `certified: yes` certifies all rules → no specific IDs, so nothing to
        // existence-check, regardless of the constitution's rule set.
        let mut idx = const_index_with_rules("mast-governance", &[1, 2, 3]);
        idx.spec_certifications.push(MspecCertRecord {
            constitution_id: "mast-governance".to_string(),
            certified: RuleIdSet::default(), // MspecCert::All maps to empty at collect time
            pending: RuleIdSet::default(),
            waived: RuleIdSet::default(),
            source_id: "persist-layer".to_string(),
        });
        let errs = compliance_binding_check(&idx);
        assert!(
            errs.is_empty(),
            "`certified: yes` carries no specific rule IDs to check; got: {errs:?}"
        );
    }
}

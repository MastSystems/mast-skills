// gov_constitution_validators.rs — per-file validators for constitution specs
//
// Implements `gov-constitution` R12–R20 per-file checks for specs with
// `kind: constitution`. These validators run as Phase 2 (kind-specific)
// validators via `CONSTITUTION_VALIDATORS` in `lint/src/lib.rs`.
//
// Three validators:
//   1. `TierCountValidator`        — R19: at least one tier required
//   2. `TierSyntaxValidator`       — R12: tier value must match the mini-grammar
//   3. `TierMonotonicityValidator` — R14/R15: strict superset chain + R* placement

#![forbid(unsafe_code)]

use crate::{error_at_range, FindingCode, Range, Result, Validator};
use mast_lang_ast::{SpecFile, SpecKind, TierValue};
use mast_lint_schema as schema;
use std::collections::HashSet;

// ── helper: resolve a structured TierValue into a resolved rule set ──────────

/// Resolved rule set for a single tier entry, computed from the structured
/// `TierValue`.
///
/// `preceding_tiers` is a slice of `(name, resolved_set)` pairs for all tiers
/// that appear before this one in document order. Used to resolve tier refs
/// in `Additive` expressions.
fn resolve_tier_rules(
    value: &TierValue,
    preceding_tiers: &[(&str, HashSet<u32>)],
    all_spec_rule_ids: &HashSet<u32>,
) -> HashSet<u32> {
    match value {
        TierValue::Wildcard => all_spec_rule_ids.clone(),
        TierValue::RuleList(ids) => ids.iter().copied().collect(),
        TierValue::Additive {
            base_tier,
            extra_rules,
        } => {
            let base: HashSet<u32> = preceding_tiers
                .iter()
                .find(|(name, _)| *name == base_tier.as_str())
                .map(|(_, set)| set.clone())
                .unwrap_or_default();
            let mut result = base;
            result.extend(extra_rules.iter().copied());
            result
        }
    }
}

// ── Validator 1: TierCountValidator ──────────────────────────────────────────

pub(crate) struct TierCountValidator;

impl Validator for TierCountValidator {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        // Only applies to constitution specs
        let kind = SpecKind::from_spec(&spec.header_fields);
        if kind != SpecKind::Constitution {
            return Vec::new();
        }

        let Some(tiers_block) = &spec.tiers else {
            // Missing Tiers block entirely — R19: constitution requires Tiers
            return vec![error_at_range(
                FindingCode::TierCountZero,
                Range::point(
                    spec.header_fields
                        .first()
                        .map(|hf| hf.pos.clone())
                        .unwrap_or_default(),
                ),
                "spec with `kind: constitution` must declare a Tiers block with at least one tier"
                    .to_string(),
            )];
        };

        if tiers_block.entries.is_empty() {
            // Tiers block present but empty
            return vec![error_at_range(
                FindingCode::TierCountZero,
                Range::point(tiers_block.pos.clone()),
                "constitution Tiers block must have at least one tier entry".to_string(),
            )];
        }

        Vec::new()
    }

    fn name(&self) -> &'static str {
        "tier-count"
    }
}

// ── Validator 2: TierSyntaxValidator ─────────────────────────────────────────

pub(crate) struct TierSyntaxValidator;

impl Validator for TierSyntaxValidator {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        let kind = SpecKind::from_spec(&spec.header_fields);
        if kind != SpecKind::Constitution {
            return Vec::new();
        }
        let Some(tiers_block) = &spec.tiers else {
            return Vec::new(); // TierCountValidator handles missing block
        };
        if tiers_block.entries.is_empty() {
            return Vec::new(); // TierCountValidator handles empty block
        }

        let mut results = Vec::new();
        let mut preceding_names: Vec<&str> = Vec::new();

        for entry in &tiers_block.entries {
            // Validate empty name
            if entry.name.is_empty() {
                results.push(error_at_range(
                    FindingCode::TierSyntaxInvalid,
                    Range::point(entry.pos.clone()),
                    "tier entry must have a non-empty name".to_string(),
                ));
                preceding_names.push(&entry.name);
                continue;
            }

            // With structured TierValue, the parser has already validated the
            // three-form syntax. What remains is checking that Additive
            // base_tier references are valid (not a forward reference).
            if let TierValue::Additive { base_tier, .. } = &entry.value {
                if !preceding_names.contains(&base_tier.as_str()) {
                    results.push(error_at_range(
                        FindingCode::TierSyntaxInvalid,
                        Range::point(entry.pos.clone()),
                        format!(
                            "tier `{}` references unknown or forward-declared tier `{}`; \
                             base tier must appear earlier in the Tiers block",
                            entry.name, base_tier,
                        ),
                    ));
                }
            }

            preceding_names.push(&entry.name);
        }

        results
    }

    fn name(&self) -> &'static str {
        "tier-syntax"
    }
}

// ── Validator 3: TierMonotonicityValidator ────────────────────────────────────

pub(crate) struct TierMonotonicityValidator;

impl Validator for TierMonotonicityValidator {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        let kind = SpecKind::from_spec(&spec.header_fields);
        if kind != SpecKind::Constitution {
            return Vec::new();
        }
        let Some(tiers_block) = &spec.tiers else {
            return Vec::new();
        };
        if tiers_block.entries.is_empty() {
            return Vec::new();
        }

        // Collect all rule IDs in the spec for R* expansion
        let all_spec_rule_ids: HashSet<u32> = spec.rules.iter().map(|r| r.rule_id.get()).collect();

        let mut results = Vec::new();
        // Build resolved sets in order, accumulating as we go
        let mut resolved_tiers: Vec<(&str, HashSet<u32>)> = Vec::new();
        let last_idx = tiers_block.entries.len() - 1;

        for (idx, entry) in tiers_block.entries.iter().enumerate() {
            // R15: R* must only appear on the final tier
            if matches!(entry.value, TierValue::Wildcard) && idx != last_idx {
                results.push(error_at_range(
                    FindingCode::RStarNotInFinalTier,
                    Range::point(entry.pos.clone()),
                    format!(
                        "tier `{}` uses `R*` but is not the last tier; `R*` (all rules) may only \
                         appear on the final tier entry",
                        entry.name
                    ),
                ));
                // Still compute the resolved set to avoid cascading errors
                let resolved =
                    resolve_tier_rules(&entry.value, &resolved_tiers, &all_spec_rule_ids);
                resolved_tiers.push((&entry.name, resolved));
                continue;
            }

            let resolved = resolve_tier_rules(&entry.value, &resolved_tiers, &all_spec_rule_ids);

            // R14: each tier must be a strict superset of the previous tier.
            //
            // When the tier value is `Wildcard`, we skip the superset check because `R*`
            // semantically expands to "all current AND future rules" — it is always >=
            // every preceding tier by definition. The `RStarNotInFinalTier` check (above)
            // already prevents R* misuse on non-final tiers.
            if !matches!(entry.value, TierValue::Wildcard) {
                if let Some((prev_name, prev_rules)) = resolved_tiers.last() {
                    // strict superset: prev_rules is a subset of resolved AND resolved has more
                    if !prev_rules.is_subset(&resolved) {
                        // Find what's missing
                        let missing: Vec<u32> = {
                            let mut m: Vec<u32> =
                                prev_rules.difference(&resolved).copied().collect();
                            m.sort_unstable();
                            m
                        };
                        let missing_str: Vec<String> =
                            missing.iter().map(|n| format!("R{n}")).collect();
                        results.push(error_at_range(
                            FindingCode::TierNotMonotonic,
                            Range::point(entry.pos.clone()),
                            format!(
                                "tier `{}` is not a strict superset of tier `{}`; \
                                 missing from `{}`: {}",
                                entry.name,
                                prev_name,
                                entry.name,
                                missing_str.join(", "),
                            ),
                        ));
                    } else if resolved == *prev_rules {
                        // Equal sets — not a strict superset (zero delta)
                        results.push(error_at_range(
                            FindingCode::TierNotMonotonic,
                            Range::point(entry.pos.clone()),
                            format!(
                                "tier `{}` adds no rules beyond tier `{}`; \
                                 each tier must include at least one additional rule",
                                entry.name, prev_name,
                            ),
                        ));
                    }
                }
            }

            resolved_tiers.push((&entry.name, resolved));
        }

        results
    }

    fn name(&self) -> &'static str {
        "tier-monotonicity"
    }
}

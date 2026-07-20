//! Integration tests for governance linker verify phase (gov-linker-verify R1–R20).
//!
//! These tests exercise the full `check()` pipeline via TempProject fixtures
//! to verify that governance linker checks fire correctly through the
//! integrated pipeline. Unit tests for the GovernanceIndex and its sub-checks
//! live in `lint/src/gov_verify.rs::tests`.

use mast_lang_testutil::{write_file, TempProject};
use mast_lint::{check, FindingCode, Severity};

// ── RT1: Tier monotonic chain — R* wildcard expansion ───────────────────────
//
// A constitution whose most restrictive tier uses R* must resolve to all
// rules in the spec. A domain enforcing that tier should have all rules
// in scope. This test verifies the linker's GovernanceIndex resolves R*
// correctly after the fix to parse_tier_value_rules.

#[test]
fn rstar_tier_resolves_all_rules_in_governance_index() {
    let p = TempProject::new();

    // Constitution with R* on the most restrictive tier
    write_file(
        &p.path,
        "my-constitution.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: my-constitution\n",
            "title: Test Constitution\n",
            "status: active\n",
            "version: 1\n",
            "kind: constitution\n",
            "\n",
            "Tiers\n",
            "  base: R1, R2\n",
            "  full: R*\n",
            "\n",
            "Rule R1 [active]\n",
            "  Given something\n",
            "  Then it holds\n",
            "    MUST a: first rule\n",
            "\n",
            "Rule R2 [active]\n",
            "  Given something\n",
            "  Then it holds\n",
            "    MUST b: second rule\n",
            "\n",
            "Rule R3 [active]\n",
            "  Given something\n",
            "  Then it holds\n",
            "    MUST c: third rule\n",
        ),
    );

    // Domain enforcing at the "full" (R*) tier
    write_file(
        &p.path,
        "my-domain.march",
        concat!(
            "lang: march/1\n",
            "spec: my-domain\n",
            "title: My Domain\n",
            "status: active\n",
            "version: 1\n",
            "roots: src/\n",
            "enforces: my-constitution[full]\n",
            "certify-my-constitution: R1, R2, R3\n",
        ),
    );

    // Governed spec with targets inside the domain
    write_file(
        &p.path,
        "governed-spec.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: governed-spec\n",
            "title: Governed Spec\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "Targets\n",
            "  $impl @file=src/lib.rs\n",
        ),
    );

    let results = check(&p.path, None);

    // The linker should successfully build the GovernanceIndex with R*
    // resolving to {R1, R2, R3}. Since all three are certified, no
    // compliance violations should appear.
    let gov_errors: Vec<_> = results
        .iter()
        .filter(|r| {
            r.code == FindingCode::ComplianceViolation
                || r.code == FindingCode::EnforcesUnknownConstitution
        })
        .collect();
    assert!(
        gov_errors.is_empty(),
        "R* tier with all rules certified should produce no governance errors; got: {gov_errors:?}"
    );
}

// ── RT4: Roots overlap integration ─────────────────────────────────────────
//
// Two .march files with overlapping roots: the linker should emit
// roots/overlap errors.

#[test]
fn roots_overlap_detected_through_check_pipeline() {
    let p = TempProject::new();

    write_file(
        &p.path,
        "domain-a.march",
        concat!(
            "lang: march/1\n",
            "spec: domain-a\n",
            "title: Domain A\n",
            "status: active\n",
            "version: 1\n",
            "roots: src/\n",
        ),
    );

    write_file(
        &p.path,
        "domain-b.march",
        concat!(
            "lang: march/1\n",
            "spec: domain-b\n",
            "title: Domain B\n",
            "status: active\n",
            "version: 1\n",
            "roots: src/\n",
        ),
    );

    let results = check(&p.path, None);
    let overlap_findings: Vec<_> = results
        .iter()
        .filter(|r| r.code == FindingCode::RootsOverlap)
        .collect();
    assert_eq!(
        overlap_findings.len(),
        1,
        "identical roots across two domains should produce one overlap finding; full: {results:?}"
    );
    assert_eq!(overlap_findings[0].severity, Severity::Error);
}

#[test]
fn roots_subset_overlap_detected_through_check_pipeline() {
    let p = TempProject::new();

    write_file(
        &p.path,
        "domain-parent.march",
        concat!(
            "lang: march/1\n",
            "spec: domain-parent\n",
            "title: Domain Parent\n",
            "status: active\n",
            "version: 1\n",
            "roots: src/\n",
        ),
    );

    write_file(
        &p.path,
        "domain-child.march",
        concat!(
            "lang: march/1\n",
            "spec: domain-child\n",
            "title: Domain Child\n",
            "status: active\n",
            "version: 1\n",
            "roots: src/lib/\n",
        ),
    );

    let results = check(&p.path, None);
    let overlap_findings: Vec<_> = results
        .iter()
        .filter(|r| r.code == FindingCode::RootsOverlap)
        .collect();
    assert_eq!(
        overlap_findings.len(),
        1,
        "subset prefix overlap should produce one overlap finding; full: {results:?}"
    );
    assert_eq!(overlap_findings[0].severity, Severity::Error);
}

// ── RT6: governance-for resolution precedence via check ─────────────────────
//
// Test that when a domain claims a root, specs targeting that root are
// governed and the enforces/unknown-constitution check fires for invalid
// constitution references.

#[test]
fn enforces_unknown_constitution_detected_through_linker() {
    let p = TempProject::new();

    write_file(
        &p.path,
        "bad-domain.march",
        concat!(
            "lang: march/1\n",
            "spec: bad-domain\n",
            "title: Bad Domain\n",
            "status: active\n",
            "version: 1\n",
            "roots: src/\n",
            "\n",
            "Compliance nonexistent-constitution\n",
            "  enforces: strict\n",
        ),
    );

    let results = check(&p.path, None);
    let unknown_findings: Vec<_> = results
        .iter()
        .filter(|r| r.code == FindingCode::EnforcesUnknownConstitution)
        .collect();
    assert!(
        !unknown_findings.is_empty(),
        "enforcing a nonexistent constitution should produce an error; full results: {results:?}"
    );
    assert!(unknown_findings
        .iter()
        .all(|f| f.severity == Severity::Error));
}

#[test]
fn enforces_unknown_tier_detected_through_linker() {
    let p = TempProject::new();

    // Valid constitution
    write_file(
        &p.path,
        "my-const.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: my-const\n",
            "title: My Constitution\n",
            "status: active\n",
            "version: 1\n",
            "kind: constitution\n",
            "\n",
            "Tiers\n",
            "  baseline: R1\n",
            "\n",
            "Rule R1 [active]\n",
            "  Given something\n",
            "  Then it holds\n",
            "    MUST a: rule\n",
        ),
    );

    // Domain referencing a non-existent tier
    write_file(
        &p.path,
        "my-domain.march",
        concat!(
            "lang: march/1\n",
            "spec: my-domain\n",
            "title: My Domain\n",
            "status: active\n",
            "version: 1\n",
            "roots: src/\n",
            "\n",
            "Compliance my-const\n",
            "  enforces: nonexistent-tier\n",
        ),
    );

    let results = check(&p.path, None);
    let tier_findings: Vec<_> = results
        .iter()
        .filter(|r| {
            r.code == FindingCode::EnforcesUnknownConstitution && r.message.contains("tier")
        })
        .collect();
    assert!(
        !tier_findings.is_empty(),
        "referencing a nonexistent tier should produce an error; full results: {results:?}"
    );
}

// ── R11: structural_constraint_check dispatch stub ───────────────────────────
//
// gov-linker-verify R11 requires per_spec_enforcement to apply structural
// checks on governed specs. The full evaluation engine is not yet implemented
// (see the design note in structural_constraint_check). These tests verify:
//   1. The stub is wired into verify_governance and does not panic.
//   2. No spurious StructuralConstraintViolation findings are emitted.
//   3. The FindingCode::StructuralConstraintViolation variant has a wire string.

#[test]
fn structural_constraint_check_produces_no_spurious_findings() {
    // A fully governed spec setup with a valid constitution and domain.
    // The structural_constraint_check stub must not emit any findings even
    // when the governance index is fully populated and rules are in scope.
    let p = TempProject::new();

    write_file(
        &p.path,
        "my-constitution.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: my-constitution\n",
            "title: Structural Check Constitution\n",
            "status: active\n",
            "version: 1\n",
            "kind: constitution\n",
            "\n",
            "Tiers\n",
            "  base: R1\n",
            "  full: R*\n",
            "\n",
            "Rule R1 [active]\n",
            "  Given a governed spec exists\n",
            "  Then required blocks are present\n",
            "    MUST has_targets: spec must have a Targets block\n",
            "\n",
            "Rule R2 [active]\n",
            "  Given a governed spec exists\n",
            "  Then structural properties hold\n",
            "    MUST has_invariants: spec should declare invariants\n",
        ),
    );

    write_file(
        &p.path,
        "my-domain.march",
        concat!(
            "lang: march/1\n",
            "spec: my-domain\n",
            "title: Structural Check Domain\n",
            "status: active\n",
            "version: 1\n",
            "roots: src/\n",
            "enforces: my-constitution[full]\n",
            "pending-my-constitution: R*\n",
        ),
    );

    // Governed spec: has Targets pointing inside the domain's roots.
    write_file(
        &p.path,
        "governed-spec.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: governed-spec\n",
            "title: Governed Spec\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "Targets\n",
            "  $impl @file=src/lib.rs\n",
        ),
    );

    let results = check(&p.path, None);

    // The structural_constraint_check stub must not emit any
    // StructuralConstraintViolation findings regardless of governance setup.
    let structural_findings: Vec<_> = results
        .iter()
        .filter(|r| r.code == FindingCode::StructuralConstraintViolation)
        .collect();
    assert!(
        structural_findings.is_empty(),
        "structural_constraint_check stub must not emit findings; got: {structural_findings:?}"
    );
}

#[test]
fn structural_constraint_violation_code_has_wire_string() {
    // Verify the FindingCode variant has a stable wire string for round-trips.
    let code = FindingCode::StructuralConstraintViolation;
    assert_eq!(
        code.as_str(),
        "enforces/structural-constraint",
        "StructuralConstraintViolation must have the wire string 'enforces/structural-constraint'"
    );
}

// ── QA-Item-9: All gov-linker-verify rules pass against a minimal fixture corpus ──
//
// Exercises the full verify_governance path with a well-formed governance fixture:
// one constitution (3 tiers, monotonic), two domains with disjoint roots,
// each enforcing the constitution at valid tiers with full certifications.
// No governance findings must be produced.
//
// This serves as the canonical "all gov-linker-verify rules pass against fixture
// corpus" gate for Phase 2-QA.

#[test]
fn all_gov_linker_verify_rules_pass_against_fixture_corpus() {
    let p = TempProject::new();

    // 3-tier monotonic constitution (baseline ⊂ standard ⊂ extended = R*)
    write_file(
        &p.path,
        "fixture-constitution.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: fixture-constitution\n",
            "title: Fixture Governance Constitution\n",
            "status: active\n",
            "version: 1\n",
            "kind: constitution\n",
            "\n",
            "Tiers\n",
            "  baseline: R1, R2, R3\n",
            "  standard: baseline + R4, R5\n",
            "  extended: R*\n",
            "\n",
            "Rule R1 [active]\n",
            "  Given a governed spec exists\n",
            "  Then it must have a spec: header\n",
            "    MUST has_spec: spec ID is present\n",
            "\n",
            "Rule R2 [active]\n",
            "  Given a governed spec exists\n",
            "  Then it must have a title: header\n",
            "    MUST has_title: title is present\n",
            "\n",
            "Rule R3 [active]\n",
            "  Given a governed spec exists\n",
            "  Then it must have a status: header\n",
            "    MUST has_status: status is present\n",
            "\n",
            "Rule R4 [active]\n",
            "  Given a governed spec exists\n",
            "  Then it must have a version: header\n",
            "    MUST has_version: version is present\n",
            "\n",
            "Rule R5 [active]\n",
            "  Given a governed spec exists\n",
            "  Then it must declare at least one rule\n",
            "    MUST has_rules: at least one rule is present\n",
            "\n",
            "Rule R6 [active]\n",
            "  Given a governed spec has rules\n",
            "  Then all rules must have a Given clause\n",
            "    MUST given_clause: Given clause is present in every rule\n",
        ),
    );

    // Domain A: claims src/alpha/, enforces at baseline tier, certifies R1-R3
    write_file(
        &p.path,
        "domain-alpha.march",
        concat!(
            "lang: march/1\n",
            "spec: domain-alpha\n",
            "title: Alpha Domain\n",
            "status: active\n",
            "version: 1\n",
            "roots: src/alpha/\n",
            "enforces: fixture-constitution[baseline]\n",
            "certify-fixture-constitution: R1, R2, R3\n",
        ),
    );

    // Domain B: claims src/beta/, enforces at standard tier, certifies R1-R5
    write_file(
        &p.path,
        "domain-beta.march",
        concat!(
            "lang: march/1\n",
            "spec: domain-beta\n",
            "title: Beta Domain\n",
            "status: active\n",
            "version: 1\n",
            "roots: src/beta/\n",
            "enforces: fixture-constitution[standard]\n",
            "certify-fixture-constitution: R1, R2, R3, R4, R5\n",
        ),
    );

    // Governed spec A: targets inside alpha's roots
    write_file(
        &p.path,
        "alpha-spec.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: alpha-spec\n",
            "title: Alpha Governed Spec\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "Targets\n",
            "  $impl @file=src/alpha/lib.rs\n",
        ),
    );

    // Governed spec B: targets inside beta's roots
    write_file(
        &p.path,
        "beta-spec.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: beta-spec\n",
            "title: Beta Governed Spec\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "Targets\n",
            "  $impl @file=src/beta/lib.rs\n",
        ),
    );

    let results = check(&p.path, None);

    // No governance errors must be present: no overlap, no unknown constitution/tier,
    // no compliance violations (all rules are certified).
    let gov_errors: Vec<_> = results
        .iter()
        .filter(|r| {
            matches!(
                r.code,
                FindingCode::RootsOverlap
                    | FindingCode::EnforcesUnknownConstitution
                    | FindingCode::ComplianceViolation
                    | FindingCode::StructuralConstraintViolation
                    | FindingCode::CoverageGap
            )
        })
        .collect();
    assert!(
        gov_errors.is_empty(),
        "all gov-linker-verify rules must pass against the fixture corpus; got governance errors: {gov_errors:?}"
    );
}

// ── QA-Item-3: Cross-domain, max tier position wins (integration) ────────────
//
// When a spec is governed by two domains enforcing the same constitution at
// different tiers, both enforcement records apply independently. The spec
// must satisfy the requirements from both domains — the linker iterates all
// enforcement records, and full certification under both tiers produces no
// compliance violation.

#[test]
fn cross_domain_spec_governed_by_two_domains_both_satisfied_no_violation() {
    let p = TempProject::new();

    // Constitution with two tiers: low (R1) and high (R1, R2)
    write_file(
        &p.path,
        "cross-const.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: cross-const\n",
            "title: Cross Domain Constitution\n",
            "status: active\n",
            "version: 1\n",
            "kind: constitution\n",
            "\n",
            "Tiers\n",
            "  low: R1\n",
            "  high: R*\n",
            "\n",
            "Rule R1 [active]\n",
            "  Given something\n",
            "  Then it holds\n",
            "    MUST a: first rule\n",
            "\n",
            "Rule R2 [active]\n",
            "  Given something\n",
            "  Then it also holds\n",
            "    MUST b: second rule\n",
        ),
    );

    // Domain X at low tier (R1), owns src/x/
    write_file(
        &p.path,
        "domain-x.march",
        concat!(
            "lang: march/1\n",
            "spec: domain-x\n",
            "title: Domain X\n",
            "status: active\n",
            "version: 1\n",
            "roots: src/x/\n",
            "enforces: cross-const[low]\n",
            "certify-cross-const: R1\n",
        ),
    );

    // Domain Y at high tier (R1, R2), owns src/y/
    write_file(
        &p.path,
        "domain-y.march",
        concat!(
            "lang: march/1\n",
            "spec: domain-y\n",
            "title: Domain Y\n",
            "status: active\n",
            "version: 1\n",
            "roots: src/y/\n",
            "enforces: cross-const[high]\n",
            "certify-cross-const: R1, R2\n",
        ),
    );

    // Spec X governed only by domain-x
    write_file(
        &p.path,
        "spec-x.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: spec-x\n",
            "title: Spec X\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "Targets\n",
            "  $impl @file=src/x/lib.rs\n",
        ),
    );

    // Spec Y governed only by domain-y
    write_file(
        &p.path,
        "spec-y.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: spec-y\n",
            "title: Spec Y\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "Targets\n",
            "  $impl @file=src/y/lib.rs\n",
        ),
    );

    let results = check(&p.path, None);

    // Both domains fully certify their tier's rules → no compliance violations
    let gov_errors: Vec<_> = results
        .iter()
        .filter(|r| {
            r.code == FindingCode::ComplianceViolation
                || r.code == FindingCode::RootsOverlap
                || r.code == FindingCode::EnforcesUnknownConstitution
        })
        .collect();
    assert!(
        gov_errors.is_empty(),
        "cross-domain spec fully certified at each tier must produce no governance errors; got: {gov_errors:?}"
    );
}

// ── PR6b: governance binding via mast/3 `.mspec` Compliance block ────────────
//
// A `.mspec` may carry a `Compliance <C>` block with an `enforces:` tier
// (MarchEnforcement variant). The linker folds it into the GovernanceIndex
// alongside the legacy `.march` ComplianceHeaders form and validates the
// binding chain: certified/pending/waived rule IDs MUST be in the enforced
// constitution tier's resolved rule set (gov-compliance R13).

fn constitution_fixture(p: &TempProject) {
    write_file(
        &p.path,
        "my-constitution.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: my-constitution\n",
            "title: Test Constitution\n",
            "status: active\n",
            "version: 1\n",
            "kind: constitution\n",
            "\n",
            "Tiers\n",
            "  base: R1, R2\n",
            "\n",
            "Rule R1 [active]\n",
            "  Given something\n",
            "  Then it holds\n",
            "    MUST a: first rule\n",
            "\n",
            "Rule R2 [active]\n",
            "  Given something\n",
            "  Then it holds\n",
            "    MUST b: second rule\n",
            "\n",
            "Rule R3 [active]\n",
            "  Given something\n",
            "  Then it holds\n",
            "    MUST c: third rule\n",
        ),
    );
}

/// Happy path: a `.mspec` Compliance block certifying R1 (in tier `base`)
/// produces no binding error.
#[test]
fn mspec_compliance_block_certify_in_tier_ok() {
    let p = TempProject::new();
    constitution_fixture(&p);
    write_file(
        &p.path,
        "enforcing-spec.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: enforcing-spec\n",
            "title: Enforcing Spec\n",
            "status: active\n",
            "version: 1\n",
            "Compliance my-constitution\n",
            "  enforces: base\n",
            "  certified: R1\n",
        ),
    );
    let results = check(&p.path, None);
    let binding_errs: Vec<_> = results
        .iter()
        .filter(|r| r.code == FindingCode::ComplianceUnknownRule)
        .collect();
    assert!(
        binding_errs.is_empty(),
        "certifying R1 (in tier base) must not produce a binding error; got: {binding_errs:?}"
    );
}

/// Unhappy path: a `.mspec` Compliance block certifying R3 (exists in the
/// constitution but NOT in tier `base`) emits ComplianceUnknownRule.
#[test]
fn mspec_compliance_block_certify_rule_not_in_tier_errors() {
    let p = TempProject::new();
    constitution_fixture(&p);
    write_file(
        &p.path,
        "enforcing-spec.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: enforcing-spec\n",
            "title: Enforcing Spec\n",
            "status: active\n",
            "version: 1\n",
            "Compliance my-constitution\n",
            "  enforces: base\n",
            "  certified: R1, R3\n",
        ),
    );
    let results = check(&p.path, None);
    let binding_errs: Vec<_> = results
        .iter()
        .filter(|r| r.code == FindingCode::ComplianceUnknownRule)
        .collect();
    assert_eq!(
        binding_errs.len(),
        1,
        "certifying R3 (not in tier base) must produce one binding error; got: {binding_errs:?}"
    );
    assert_eq!(binding_errs[0].severity, Severity::Error);
}

/// Preserved unhappy path: certifying R99 (which does not exist in the
/// constitution at all, so a fortiori not in tier `base`) is caught by the
/// LINKER's `compliance_binding_check`, not the per-file validator. This is the
/// coverage that moved out of `check_compliance_block` when it stopped checking
/// certified rule IDs against the enclosing spec's own rules.
#[test]
fn mspec_compliance_block_certify_nonexistent_rule_errors() {
    let p = TempProject::new();
    constitution_fixture(&p);
    write_file(
        &p.path,
        "enforcing-spec.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: enforcing-spec\n",
            "title: Enforcing Spec\n",
            "status: active\n",
            "version: 1\n",
            "Compliance my-constitution\n",
            "  enforces: base\n",
            "  certified: R1, R99\n",
        ),
    );
    let results = check(&p.path, None);
    let binding_errs: Vec<_> = results
        .iter()
        .filter(|r| r.code == FindingCode::ComplianceUnknownRule)
        .collect();
    assert_eq!(
        binding_errs.len(),
        1,
        "certifying R99 (not in constitution) must produce one linker binding error; got: {binding_errs:?}"
    );
    assert_eq!(binding_errs[0].severity, Severity::Error);
}

/// A `.march` `Compliance` block is validated by the binding check the same
/// way the `.mspec` block is: certifying R3 (not in tier base) emits
/// ComplianceUnknownRule. (Migrated from the retired `certify-<C>:` header form.)
#[test]
fn march_compliance_block_certify_rule_not_in_tier_errors() {
    let p = TempProject::new();
    constitution_fixture(&p);
    write_file(
        &p.path,
        "my-domain.march",
        concat!(
            "lang: march/1\n",
            "spec: my-domain\n",
            "title: My Domain\n",
            "status: active\n",
            "version: 1\n",
            "roots: src/\n",
            "\n",
            "Compliance my-constitution\n",
            "  enforces: base\n",
            "  certified: R3\n",
        ),
    );
    let results = check(&p.path, None);
    let binding_errs: Vec<_> = results
        .iter()
        .filter(|r| r.code == FindingCode::ComplianceUnknownRule)
        .collect();
    assert_eq!(
        binding_errs.len(),
        1,
        ".march block certifying R3 (not in tier base) must produce a binding error; got: {binding_errs:?}"
    );
}

/// Negative fixture proving the rerouted `.march` block path keeps the
/// rule-exists validation LIVE: a `.march` `Compliance` block certifying a
/// rule that does not exist in the constitution at all (R99) MUST fire the
/// binding finding. If the `.march` enforcement were still sourced from the
/// removed `certify-<C>:` headers (the bug), the block would be ignored and NO
/// finding would fire — the silent no-op this fix eliminates.
#[test]
fn march_compliance_block_certify_nonexistent_rule_errors() {
    let p = TempProject::new();
    constitution_fixture(&p);
    write_file(
        &p.path,
        "my-domain.march",
        concat!(
            "lang: march/1\n",
            "spec: my-domain\n",
            "title: My Domain\n",
            "status: active\n",
            "version: 1\n",
            "roots: src/\n",
            "\n",
            "Compliance my-constitution\n",
            "  enforces: base\n",
            "  certified: R1, R99\n",
        ),
    );
    let results = check(&p.path, None);
    let binding_errs: Vec<_> = results
        .iter()
        .filter(|r| r.code == FindingCode::ComplianceUnknownRule)
        .collect();
    assert_eq!(
        binding_errs.len(),
        1,
        ".march block certifying R99 (not in constitution) must produce one binding error; \
         got: {binding_errs:?}"
    );
    assert_eq!(binding_errs[0].severity, Severity::Error);
}

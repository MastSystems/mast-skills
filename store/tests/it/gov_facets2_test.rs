//! Tests for the three new governance facet methods added in this PR:
//! - `governance_for(path)` — longest-prefix match on `roots:` headers
//! - `tier_position(constitution_id, tier_name)` — 0-based ordinal in tier order
//! - `compliance_state(spec_id, constitution_id, rule_id)` — ComplianceKind enum

use mast_lang_ast::SpecId;
use mast_lang_testutil::{write_file, TempProject};
use mast_store::ComplianceKind;

// ── Fixture content ───────────────────────────────────────────────────────────

/// A `.march` file for the `lang` domain that owns `lang/` paths.
const LANG_DOMAIN_MARCH: &str = "\
lang: march/1
spec: lang-domain
title: Lang Domain
status: active
version: 1
roots: lang/

component Lexer
  port: lex
";

/// A `.march` file for the `store` domain that owns `store/` paths.
const STORE_DOMAIN_MARCH: &str = "\
lang: march/1
spec: store-domain
title: Store Domain
status: active
version: 1
roots: store/

component Corpus
  port: query
";

/// A `.march` file for the `lang/parser` sub-domain that is more specific.
const PARSER_DOMAIN_MARCH: &str = "\
lang: march/1
spec: parser-domain
title: Parser Domain
status: active
version: 1
roots: lang/parser/

component Parser
  port: parse
";

/// A `.march` file with multiple `roots:` declarations.
const MULTI_ROOT_MARCH: &str = "\
lang: march/1
spec: multi-root-domain
title: Multi Root Domain
status: active
version: 1
roots: cmd/
roots: config/

component Entrypoint
  port: run
";

/// A `.march` file with no `roots:` header.
const NO_ROOTS_MARCH: &str = "\
lang: march/1
spec: no-roots-domain
title: No Roots Domain
status: active
version: 1

component Widget
  port: render
";

/// A constitution spec with a three-tier total order.
const THREE_TIER_CONSTITUTION: &str = "\
lang: mast/2
spec: three-tier-const
title: Three Tier Constitution
status: active
version: 1
kind: constitution

Tiers
  alpha: R1
  beta: alpha + R2
  gamma: beta + R3

Rule R1 [active]
  Given a spec is governed
  Then it must have a title
    MUST title: spec has a title

Rule R2 [active]
  Given a spec is governed
  Then it must have a version
    MUST version: spec has a version

Rule R3 [active]
  Given a spec is governed
  Then it must have rules
    MUST rules: spec has at least one rule
";

/// A spec with full certification of one constitution and per-rule pending/
/// waive states against another, expressed via mast/3 `Compliance` BLOCKS
/// (the block-era replacement for the legacy `certify-`/`pending-`/`waive-`
/// headers). `certified: yes` is the full-certification shorthand; the
/// `pending:`/`waive:` lines are the per-rule states.
const COMPLIANCE_SPEC: &str = "\
lang: mast/2
spec: compliance-target
title: Compliance Target
status: active
version: 1

Compliance full-cert-const
  certified: yes

Compliance three-tier-const
  pending: R3
  waive: R2 \"deferred for this release\"

Rule R1 [active]
  Given something
  Then something happens
    MUST happens: something occurs
";

/// A plain spec with no compliance headers.
const PLAIN_SPEC: &str = "\
lang: mast/2
spec: plain-spec
title: Plain Spec
status: active
version: 1

Rule R1 [active]
  Given something
  Then something happens
    MUST happens: something occurs
";

// ── governance_for() ──────────────────────────────────────────────────────────

#[test]
fn governance_for_returns_domain_whose_root_is_prefix_of_path() {
    let project = TempProject::new();
    write_file(&project.path, "lang-domain.march", LANG_DOMAIN_MARCH);
    write_file(&project.path, "store-domain.march", STORE_DOMAIN_MARCH);
    write_file(&project.path, "plain-spec.mspec", PLAIN_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let result = corpus.governance_for("lang/lexer/src/lib.rs");
    assert!(
        result.is_some(),
        "lang/lexer/src/lib.rs should be governed by lang-domain"
    );
    assert_eq!(result.unwrap().spec_id.as_str(), "lang-domain");
}

#[test]
fn governance_for_returns_none_when_path_not_under_any_root() {
    let project = TempProject::new();
    write_file(&project.path, "lang-domain.march", LANG_DOMAIN_MARCH);
    write_file(&project.path, "plain-spec.mspec", PLAIN_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let result = corpus.governance_for("internal/utils/src/lib.rs");
    assert!(
        result.is_none(),
        "path under no known root should return None"
    );
}

#[test]
fn governance_for_longest_prefix_wins_over_shorter_match() {
    let project = TempProject::new();
    write_file(&project.path, "lang-domain.march", LANG_DOMAIN_MARCH);
    write_file(&project.path, "parser-domain.march", PARSER_DOMAIN_MARCH);
    write_file(&project.path, "plain-spec.mspec", PLAIN_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    // "lang/parser/" prefix is longer than "lang/" — parser-domain should win.
    let result = corpus.governance_for("lang/parser/src/lib.rs");
    assert!(
        result.is_some(),
        "lang/parser/src/lib.rs should have a governing domain"
    );
    assert_eq!(
        result.unwrap().spec_id.as_str(),
        "parser-domain",
        "longer prefix (lang/parser/) wins over shorter (lang/)"
    );

    // "lang/lexer/" only matches "lang/" — lang-domain should win.
    let result2 = corpus.governance_for("lang/lexer/src/lib.rs");
    assert!(result2.is_some());
    assert_eq!(result2.unwrap().spec_id.as_str(), "lang-domain");
}

#[test]
fn governance_for_none_for_ambiguous_identical_prefix_in_two_domains() {
    // Two domains with the same `roots:` value → ambiguous → None.
    let domain_a = "\
lang: march/1
spec: domain-a
title: Domain A
status: active
version: 1
roots: shared/

component A
  port: a
";
    let domain_b = "\
lang: march/1
spec: domain-b
title: Domain B
status: active
version: 1
roots: shared/

component B
  port: b
";
    let project = TempProject::new();
    write_file(&project.path, "domain-a.march", domain_a);
    write_file(&project.path, "domain-b.march", domain_b);
    write_file(&project.path, "plain-spec.mspec", PLAIN_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let result = corpus.governance_for("shared/foo.rs");
    assert!(
        result.is_none(),
        "identical roots in two domains should be ambiguous and return None"
    );
}

#[test]
fn governance_for_multi_root_domain_matches_either_prefix() {
    let project = TempProject::new();
    write_file(&project.path, "multi-root-domain.march", MULTI_ROOT_MARCH);
    write_file(&project.path, "plain-spec.mspec", PLAIN_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    // Both cmd/ and config/ are claimed by multi-root-domain.
    let r1 = corpus.governance_for("cmd/mast/src/main.rs");
    assert!(r1.is_some(), "cmd/ path should match multi-root-domain");
    assert_eq!(r1.unwrap().spec_id.as_str(), "multi-root-domain");

    let r2 = corpus.governance_for("config/src/lib.rs");
    assert!(r2.is_some(), "config/ path should match multi-root-domain");
    assert_eq!(r2.unwrap().spec_id.as_str(), "multi-root-domain");
}

#[test]
fn governance_for_none_when_no_domain_has_roots() {
    let project = TempProject::new();
    write_file(&project.path, "no-roots-domain.march", NO_ROOTS_MARCH);
    write_file(&project.path, "plain-spec.mspec", PLAIN_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let result = corpus.governance_for("anything/src/lib.rs");
    assert!(result.is_none(), "no domain has roots, should return None");
}

// ── tier_position() ────────────────────────────────────────────────────────────

#[test]
fn tier_position_returns_zero_based_ordinal() {
    let project = TempProject::new();
    write_file(
        &project.path,
        "three-tier-const.mspec",
        THREE_TIER_CONSTITUTION,
    );
    write_file(&project.path, "plain-spec.mspec", PLAIN_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let cid = SpecId::new("three-tier-const");
    assert_eq!(corpus.tier_position(&cid, "alpha"), Some(0));
    assert_eq!(corpus.tier_position(&cid, "beta"), Some(1));
    assert_eq!(corpus.tier_position(&cid, "gamma"), Some(2));
}

#[test]
fn tier_position_none_for_unknown_tier_name() {
    let project = TempProject::new();
    write_file(
        &project.path,
        "three-tier-const.mspec",
        THREE_TIER_CONSTITUTION,
    );
    write_file(&project.path, "plain-spec.mspec", PLAIN_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let cid = SpecId::new("three-tier-const");
    assert_eq!(
        corpus.tier_position(&cid, "delta"),
        None,
        "unknown tier name must return None"
    );
}

#[test]
fn tier_position_none_for_unknown_constitution() {
    let project = TempProject::new();
    write_file(&project.path, "plain-spec.mspec", PLAIN_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let cid = SpecId::new("nonexistent");
    assert_eq!(
        corpus.tier_position(&cid, "alpha"),
        None,
        "unknown constitution must return None"
    );
}

#[test]
fn tier_position_none_for_non_constitution_spec() {
    let project = TempProject::new();
    write_file(&project.path, "plain-spec.mspec", PLAIN_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let cid = SpecId::new("plain-spec");
    assert_eq!(
        corpus.tier_position(&cid, "alpha"),
        None,
        "non-constitution spec must return None for tier position"
    );
}

// ── compliance_state() ────────────────────────────────────────────────────────

#[test]
fn compliance_state_certified_when_certify_key_present() {
    let project = TempProject::new();
    write_file(&project.path, "compliance-target.mspec", COMPLIANCE_SPEC);
    write_file(
        &project.path,
        "three-tier-const.mspec",
        THREE_TIER_CONSTITUTION,
    );

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let sid = SpecId::new("compliance-target");
    let cid = SpecId::new("full-cert-const");
    // `Compliance full-cert-const / certified: yes` — all rules Certified regardless of rule_id
    assert_eq!(
        corpus.compliance_state(&sid, &cid, 1),
        ComplianceKind::Certified
    );
    assert_eq!(
        corpus.compliance_state(&sid, &cid, 99),
        ComplianceKind::Certified
    );
}

#[test]
fn compliance_state_pending_when_rule_id_in_pending_list() {
    let project = TempProject::new();
    write_file(&project.path, "compliance-target.mspec", COMPLIANCE_SPEC);
    write_file(
        &project.path,
        "three-tier-const.mspec",
        THREE_TIER_CONSTITUTION,
    );

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let sid = SpecId::new("compliance-target");
    let cid = SpecId::new("three-tier-const");
    // Compliance three-tier-const / pending: R3 — rule 3 is Pending
    assert_eq!(
        corpus.compliance_state(&sid, &cid, 3),
        ComplianceKind::Pending
    );
}

#[test]
fn compliance_state_waived_when_rule_id_in_waive_list() {
    let project = TempProject::new();
    write_file(&project.path, "compliance-target.mspec", COMPLIANCE_SPEC);
    write_file(
        &project.path,
        "three-tier-const.mspec",
        THREE_TIER_CONSTITUTION,
    );

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let sid = SpecId::new("compliance-target");
    let cid = SpecId::new("three-tier-const");
    // Compliance three-tier-const / waive: R2 "..." — rule 2 is Waived
    assert_eq!(
        corpus.compliance_state(&sid, &cid, 2),
        ComplianceKind::Waived
    );
}

#[test]
fn compliance_state_unclaimed_when_no_matching_declaration() {
    let project = TempProject::new();
    write_file(&project.path, "compliance-target.mspec", COMPLIANCE_SPEC);
    write_file(
        &project.path,
        "three-tier-const.mspec",
        THREE_TIER_CONSTITUTION,
    );

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let sid = SpecId::new("compliance-target");
    let cid = SpecId::new("three-tier-const");
    // R1 is not in pending or waive for three-tier-const
    assert_eq!(
        corpus.compliance_state(&sid, &cid, 1),
        ComplianceKind::Unclaimed
    );
}

#[test]
fn compliance_state_unclaimed_for_unknown_spec() {
    let project = TempProject::new();
    write_file(
        &project.path,
        "three-tier-const.mspec",
        THREE_TIER_CONSTITUTION,
    );

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let sid = SpecId::new("nonexistent-spec");
    let cid = SpecId::new("three-tier-const");
    assert_eq!(
        corpus.compliance_state(&sid, &cid, 1),
        ComplianceKind::Unclaimed,
        "unknown spec should return Unclaimed"
    );
}

#[test]
fn compliance_state_unclaimed_for_spec_with_no_compliance_headers() {
    let project = TempProject::new();
    write_file(&project.path, "plain-spec.mspec", PLAIN_SPEC);
    write_file(
        &project.path,
        "three-tier-const.mspec",
        THREE_TIER_CONSTITUTION,
    );

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let sid = SpecId::new("plain-spec");
    let cid = SpecId::new("three-tier-const");
    assert_eq!(
        corpus.compliance_state(&sid, &cid, 1),
        ComplianceKind::Unclaimed
    );
}

// ── constitution_compliance() rollup facet ──────────────────────────────────

#[test]
fn constitution_compliance_buckets_partial_cert_as_unclaimed() {
    // compliance-target governs three-tier-const (block present) but only
    // declares pending: R3 / waive: R2 — R1 is unclaimed, no rule certified.
    // Distinct tier rules are R1, R2, R3. No rule is Certified → the spec is
    // bucketed `unclaimed`; rule instances are pending=1 (R3), waived=1 (R2).
    let project = TempProject::new();
    write_file(&project.path, "compliance-target.mspec", COMPLIANCE_SPEC);
    write_file(
        &project.path,
        "three-tier-const.mspec",
        THREE_TIER_CONSTITUTION,
    );

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let cid = SpecId::new("three-tier-const");
    let rollup = corpus.constitution_compliance(&cid);

    assert_eq!(rollup.governed, 1, "compliance-target governs the const");
    assert_eq!(rollup.certified, 0);
    assert_eq!(rollup.certifying, 0);
    assert_eq!(rollup.unclaimed, 1, "no rule certified -> unclaimed bucket");
    assert_eq!(rollup.certified_rules, 0);
    assert_eq!(rollup.pending_rules, 1, "R3 pending");
    assert_eq!(rollup.waived_rules, 1, "R2 waived");
}

#[test]
fn constitution_compliance_empty_for_ungoverned_constitution() {
    // No spec governs three-tier-const -> all-zero rollup.
    let project = TempProject::new();
    write_file(&project.path, "plain-spec.mspec", PLAIN_SPEC);
    write_file(
        &project.path,
        "three-tier-const.mspec",
        THREE_TIER_CONSTITUTION,
    );

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let rollup = corpus.constitution_compliance(&SpecId::new("three-tier-const"));
    assert_eq!(rollup, mast_store::ComplianceRollup::default());
}

#[test]
fn constitution_compliance_full_cert_buckets_certified() {
    // A spec that certifies every distinct tier rule (R1..R3) of a constitution
    // via an explicit per-rule list is bucketed `certified` (full).
    const FULL_CERT_TARGET: &str = "\
lang: mast/2
spec: full-cert-target
title: Full Cert Target
status: active
version: 1

Compliance three-tier-const
  certified: R1, R2, R3

Rule R1 [active]
  Given something
  Then something happens
    MUST happens: something occurs
";
    let project = TempProject::new();
    write_file(&project.path, "full-cert-target.mspec", FULL_CERT_TARGET);
    write_file(
        &project.path,
        "three-tier-const.mspec",
        THREE_TIER_CONSTITUTION,
    );

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let rollup = corpus.constitution_compliance(&SpecId::new("three-tier-const"));
    assert_eq!(rollup.governed, 1);
    assert_eq!(rollup.certified, 1, "all tier rules certified -> certified");
    assert_eq!(rollup.certifying, 0);
    assert_eq!(rollup.unclaimed, 0);
    assert_eq!(rollup.certified_rules, 3);
    assert_eq!(rollup.pending_rules, 0);
}

#[test]
fn constitution_compliance_partial_cert_buckets_certifying() {
    // Certifies R1, R2 but not R3 -> partial -> `certifying`.
    const PARTIAL_TARGET: &str = "\
lang: mast/2
spec: partial-target
title: Partial Target
status: active
version: 1

Compliance three-tier-const
  certified: R1, R2

Rule R1 [active]
  Given something
  Then something happens
    MUST happens: something occurs
";
    let project = TempProject::new();
    write_file(&project.path, "partial-target.mspec", PARTIAL_TARGET);
    write_file(
        &project.path,
        "three-tier-const.mspec",
        THREE_TIER_CONSTITUTION,
    );

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let rollup = corpus.constitution_compliance(&SpecId::new("three-tier-const"));
    assert_eq!(rollup.governed, 1);
    assert_eq!(rollup.certified, 0);
    assert_eq!(
        rollup.certifying, 1,
        "R1,R2 certified but R3 not -> certifying"
    );
    assert_eq!(rollup.unclaimed, 0);
    assert_eq!(rollup.certified_rules, 2);
}

//! Tests for the three governance query facets on `Corpus<Indexed>`:
//! - `constitutions()` — returns specs with `kind: constitution`
//! - `governed_specs_for()` — returns specs with compliance entries for a constitution
//! - `tier_rule_set()` — resolves a named tier to its rule ID set

use mast_lang_ast::SpecId;
use mast_lang_testutil::{write_file, TempProject};
use std::collections::HashSet;

/// A minimal constitution spec with a Tiers block.
const CONSTITUTION_SPEC: &str = "\
lang: mast/2
spec: my-constitution
title: My Constitution
status: active
version: 1
kind: constitution

Tiers
  baseline: R1, R2
  strict: baseline + R3, R4

Rule R1 [active]
  Given a governed spec exists
  Then it must have a title
    MUST title: the spec declares a title header

Rule R2 [active]
  Given a governed spec exists
  Then it must have a version
    MUST version: the spec declares a version header

Rule R3 [active]
  Given a governed spec exists
  Then it must have at least one rule
    MUST rules: the spec contains at least one Rule block

Rule R4 [active]
  Given a governed spec exists
  Then it must have a target
    MUST target: the spec declares at least one Targets entry
";

/// A wildcard-tier constitution.
const WILDCARD_CONSTITUTION: &str = "\
lang: mast/2
spec: wildcard-constitution
title: Wildcard Constitution
status: active
version: 1
kind: constitution

Tiers
  all: R*

Rule R1 [active]
  Given a spec is governed
  Then it must comply
    MUST comply: the spec satisfies all rules

Rule R2 [active]
  Given a spec is governed
  Then it must be documented
    MUST documented: the spec has a title
";

/// A non-constitution spec (default kind: feature).
const FEATURE_SPEC: &str = "\
lang: mast/2
spec: some-feature
title: Some Feature
status: active
version: 1

Rule R1 [active]
  Given something
  Then something happens
    MUST happens: something occurs
";

/// A spec with compliance headers referencing my-constitution.
const GOVERNED_SPEC: &str = "\
lang: mast/2
spec: governed-spec
title: Governed Spec
status: active
version: 1

Compliance my-constitution
  certified: R1
  pending: R3

Rule R1 [active]
  Given a call arrives
  Then it is handled
    MUST handle: the call is processed
";

/// A spec with a `Compliance` block referencing a different constitution.
const OTHER_GOVERNED_SPEC: &str = "\
lang: mast/2
spec: other-governed
title: Other Governed Spec
status: active
version: 1

Compliance other-constitution
  certified: R1

Rule R1 [active]
  Given a request arrives
  Then it is served
    MUST serve: the request is served
";

/// A mast/3-migrated spec that certifies my-constitution via a `Compliance`
/// block with the `certified: yes` shorthand.
const BLOCK_CERTIFY_YES_SPEC: &str = "\
lang: mast/2
spec: block-yes
title: Block Certify Yes
status: active
version: 1

Compliance my-constitution
  certified: yes

Rule R1 [active]
  Given a call arrives
  Then it is handled
    MUST handle: the call is processed
";

/// A mast/3-migrated spec that certifies my-constitution via a `Compliance`
/// block with an explicit rule list.
const BLOCK_CERTIFY_LIST_SPEC: &str = "\
lang: mast/2
spec: block-list
title: Block Certify List
status: active
version: 1

Compliance my-constitution
  certified: R1

Rule R1 [active]
  Given a request arrives
  Then it is served
    MUST serve: the request is served
";

// ── constitutions() ───────────────────────────────────────────────────────────

#[test]
fn constitutions_returns_only_constitution_kind_specs() {
    let project = TempProject::new();
    write_file(&project.path, "my-constitution.mspec", CONSTITUTION_SPEC);
    write_file(&project.path, "some-feature.mspec", FEATURE_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let consts = corpus.constitutions();
    assert_eq!(
        consts.len(),
        1,
        "only one spec has kind: constitution; got: {:?}",
        consts
            .iter()
            .map(|s| s.spec_id.as_str())
            .collect::<Vec<_>>()
    );
    assert_eq!(consts[0].spec_id.as_str(), "my-constitution");
}

#[test]
fn constitutions_empty_when_no_constitution_specs() {
    let project = TempProject::new();
    write_file(&project.path, "some-feature.mspec", FEATURE_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let consts = corpus.constitutions();
    assert!(
        consts.is_empty(),
        "no constitution specs; expected empty, got: {:?}",
        consts
            .iter()
            .map(|s| s.spec_id.as_str())
            .collect::<Vec<_>>()
    );
}

#[test]
fn constitutions_returns_multiple_sorted_by_spec_id() {
    let project = TempProject::new();
    write_file(&project.path, "my-constitution.mspec", CONSTITUTION_SPEC);
    write_file(
        &project.path,
        "wildcard-constitution.mspec",
        WILDCARD_CONSTITUTION,
    );
    write_file(&project.path, "some-feature.mspec", FEATURE_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let consts = corpus.constitutions();
    assert_eq!(
        consts.len(),
        2,
        "two constitution specs; got: {:?}",
        consts
            .iter()
            .map(|s| s.spec_id.as_str())
            .collect::<Vec<_>>()
    );
    // Sorted by spec_id: "my-constitution" < "wildcard-constitution"
    assert_eq!(consts[0].spec_id.as_str(), "my-constitution");
    assert_eq!(consts[1].spec_id.as_str(), "wildcard-constitution");
}

// ── governed_specs_for() ─────────────────────────────────────────────────────

#[test]
fn governed_specs_for_returns_specs_with_compliance_entries() {
    let project = TempProject::new();
    write_file(&project.path, "my-constitution.mspec", CONSTITUTION_SPEC);
    write_file(&project.path, "governed-spec.mspec", GOVERNED_SPEC);
    write_file(&project.path, "some-feature.mspec", FEATURE_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let cid = SpecId::new("my-constitution");
    let governed = corpus.governed_specs_for(&cid);
    assert_eq!(
        governed.len(),
        1,
        "one spec has compliance entries for my-constitution; got: {:?}",
        governed
            .iter()
            .map(|s| s.spec_id.as_str())
            .collect::<Vec<_>>()
    );
    assert_eq!(governed[0].spec_id.as_str(), "governed-spec");
}

#[test]
fn governed_specs_for_empty_when_no_matching_compliance_entries() {
    let project = TempProject::new();
    write_file(&project.path, "my-constitution.mspec", CONSTITUTION_SPEC);
    write_file(&project.path, "some-feature.mspec", FEATURE_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let cid = SpecId::new("my-constitution");
    let governed = corpus.governed_specs_for(&cid);
    assert!(
        governed.is_empty(),
        "no spec has compliance entries for my-constitution; got: {:?}",
        governed
            .iter()
            .map(|s| s.spec_id.as_str())
            .collect::<Vec<_>>()
    );
}

#[test]
fn governed_specs_for_filters_by_constitution_id() {
    let project = TempProject::new();
    write_file(&project.path, "my-constitution.mspec", CONSTITUTION_SPEC);
    write_file(&project.path, "governed-spec.mspec", GOVERNED_SPEC);
    write_file(&project.path, "other-governed.mspec", OTHER_GOVERNED_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let cid = SpecId::new("my-constitution");
    let governed = corpus.governed_specs_for(&cid);
    assert_eq!(
        governed.len(),
        1,
        "only governed-spec has entries for my-constitution; got: {:?}",
        governed
            .iter()
            .map(|s| s.spec_id.as_str())
            .collect::<Vec<_>>()
    );
    assert_eq!(governed[0].spec_id.as_str(), "governed-spec");

    let other_cid = SpecId::new("other-constitution");
    let other_governed = corpus.governed_specs_for(&other_cid);
    assert_eq!(
        other_governed.len(),
        1,
        "only other-governed has entries for other-constitution; got: {:?}",
        other_governed
            .iter()
            .map(|s| s.spec_id.as_str())
            .collect::<Vec<_>>()
    );
    assert_eq!(other_governed[0].spec_id.as_str(), "other-governed");
}

#[test]
fn governed_specs_for_unknown_constitution_returns_empty() {
    let project = TempProject::new();
    write_file(&project.path, "some-feature.mspec", FEATURE_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let cid = SpecId::new("nonexistent-constitution");
    let governed = corpus.governed_specs_for(&cid);
    assert!(
        governed.is_empty(),
        "no compliance entries for nonexistent constitution; got: {:?}",
        governed
            .iter()
            .map(|s| s.spec_id.as_str())
            .collect::<Vec<_>>()
    );
}

// ── tier_rule_set() ───────────────────────────────────────────────────────────

#[test]
fn tier_rule_set_explicit_list_tier() {
    let project = TempProject::new();
    write_file(&project.path, "my-constitution.mspec", CONSTITUTION_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let cid = SpecId::new("my-constitution");
    let rules: HashSet<u32> = corpus
        .tier_rule_set(&cid, "baseline")
        .expect("baseline tier must exist");
    assert_eq!(rules, [1u32, 2].into_iter().collect::<HashSet<u32>>());
}

#[test]
fn tier_rule_set_additive_tier_includes_base() {
    let project = TempProject::new();
    write_file(&project.path, "my-constitution.mspec", CONSTITUTION_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let cid = SpecId::new("my-constitution");
    let rules: HashSet<u32> = corpus
        .tier_rule_set(&cid, "strict")
        .expect("strict tier must exist");
    // strict = baseline (R1, R2) + R3, R4
    assert_eq!(rules, [1u32, 2, 3, 4].into_iter().collect::<HashSet<u32>>());
}

#[test]
fn tier_rule_set_wildcard_expands_to_all_rules() {
    let project = TempProject::new();
    write_file(
        &project.path,
        "wildcard-constitution.mspec",
        WILDCARD_CONSTITUTION,
    );

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let cid = SpecId::new("wildcard-constitution");
    let rules: HashSet<u32> = corpus
        .tier_rule_set(&cid, "all")
        .expect("all tier must exist");
    // wildcard-constitution has R1 and R2
    assert_eq!(rules, [1u32, 2].into_iter().collect::<HashSet<u32>>());
}

#[test]
fn tier_rule_set_none_for_unknown_constitution() {
    let project = TempProject::new();
    write_file(&project.path, "some-feature.mspec", FEATURE_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let cid = SpecId::new("nonexistent-constitution");
    assert!(
        corpus.tier_rule_set(&cid, "baseline").is_none(),
        "unknown constitution must return None"
    );
}

#[test]
fn tier_rule_set_none_for_unknown_tier_name() {
    let project = TempProject::new();
    write_file(&project.path, "my-constitution.mspec", CONSTITUTION_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let cid = SpecId::new("my-constitution");
    assert!(
        corpus.tier_rule_set(&cid, "nonexistent-tier").is_none(),
        "unknown tier name must return None"
    );
}

#[test]
fn tier_rule_set_none_for_non_constitution_spec() {
    let project = TempProject::new();
    write_file(&project.path, "some-feature.mspec", FEATURE_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    // some-feature has no Tiers block and is not a constitution
    let cid = SpecId::new("some-feature");
    assert!(
        corpus.tier_rule_set(&cid, "baseline").is_none(),
        "non-constitution spec must return None for tier lookup"
    );
}

// ── governed_specs_for(): mast/3 Compliance blocks ───────────────────────────

#[test]
fn governed_specs_for_includes_compliance_block_certifiers() {
    // All `.mspec` certification now flows through `Compliance` blocks. The
    // three certifiers (explicit list, `certified: yes`, and a per-rule
    // certified/pending block) must all be governed by my-constitution.
    let project = TempProject::new();
    write_file(&project.path, "my-constitution.mspec", CONSTITUTION_SPEC);
    write_file(&project.path, "block-yes.mspec", BLOCK_CERTIFY_YES_SPEC);
    write_file(&project.path, "block-list.mspec", BLOCK_CERTIFY_LIST_SPEC);
    write_file(&project.path, "governed-spec.mspec", GOVERNED_SPEC);
    write_file(&project.path, "some-feature.mspec", FEATURE_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let cid = SpecId::new("my-constitution");
    let governed: Vec<String> = corpus
        .governed_specs_for(&cid)
        .iter()
        .map(|s| s.spec_id.as_str().to_string())
        .collect();

    // block-list (explicit list), block-yes (certified: yes), governed-spec
    // (certified + pending) — all sorted by spec ID.
    assert_eq!(
        governed,
        vec![
            "block-list".to_string(),
            "block-yes".to_string(),
            "governed-spec".to_string(),
        ],
        "every block-form certifier of my-constitution must be governed"
    );
}

#[test]
fn governed_specs_for_block_certifier_only_matches_named_constitution() {
    // A `Compliance my-constitution` block must NOT make the spec a governed
    // spec of some other constitution.
    let project = TempProject::new();
    write_file(&project.path, "my-constitution.mspec", CONSTITUTION_SPEC);
    write_file(
        &project.path,
        "wildcard-constitution.mspec",
        WILDCARD_CONSTITUTION,
    );
    write_file(&project.path, "block-yes.mspec", BLOCK_CERTIFY_YES_SPEC);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus should load");

    let other = SpecId::new("wildcard-constitution");
    assert!(
        corpus.governed_specs_for(&other).is_empty(),
        "block certifying my-constitution must not appear under wildcard-constitution"
    );
}

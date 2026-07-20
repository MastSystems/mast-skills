//! Unit tests for the corpus plumbing widened by commits `5677f42`
//! (graph-core widens `SpecData`/`RuleData`/`DefineData`/`InvariantData`)
//! and `52c816f` (the schema resolves those fields from the corpus).
//!
//! Each test pins one of the four ingestion paths through
//! `crate::load_corpus` / `ingest_spec`:
//!
//! * `archetype:` extension header → `SpecData.archetype`.
//! * Rule constraints with MUST and MUST NOT → `RuleData.normative_prefixes`
//!   (canonical longest-first order) and `RuleData.normative_prefix`
//!   (`None` when constraints disagree on a prefix).
//! * Single-prefix rule → `RuleData.normative_prefix == Some("MUST")`.
//! * Define entry → `DefineData.pos.line > 0`.
//! * Invariant entry → `InvariantData.pos.line > 0`.
//!
//! The fixtures live inline as raw strings so the test names line up
//! 1:1 with the assertions a future reader would scan for.

use mast_lang_testutil::{write_file, TempProject};

const SPEC_WITH_ARCHETYPE: &str = "\
lang: mast/2
spec: foo
title: foo spec with archetype header
status: active
version: 1
archetype: feature

Rule R1 [active]
  Given a caller
  Then the caller acts
    MUST acts: the caller performs the action
";

const SPEC_MIXED_PREFIX: &str = "\
lang: mast/2
spec: mixed
title: mixed-prefix rule
status: active
version: 1

Rule R1 [active]
  Given a caller
  Then the caller behaves
    MUST do: the caller does the thing
    MUST NOT skip: the caller does not skip the thing
";

const SPEC_SINGLE_PREFIX: &str = "\
lang: mast/2
spec: single
title: single-prefix rule
status: active
version: 1

Rule R1 [active]
  Given a caller
  Then the caller behaves
    MUST do: the caller does the thing
    MUST also: the caller also does the other thing
";

const SPEC_WITH_DEFINE_AND_INVARIANT: &str = "\
lang: mast/2
spec: defs
title: spec with on-disk Define and Invariant entries
status: active
version: 1

Define
  greeting: the standard hello phrase used by the system

Invariant I1.greeted [active]
  every interaction begins with a {greeting}

Rule R1 [active]
  Given a session
  Then the system says {greeting}
    MUST says: the response contains the {greeting}
";

#[test]
fn archetype_header_lands_on_spec_data() {
    let project = TempProject::new();
    write_file(&project.path, "foo.mspec", SPEC_WITH_ARCHETYPE);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus loads");
    let spec = corpus.spec_by_id("foo").expect("foo spec exists");
    assert_eq!(
        spec.archetype, "feature",
        "SpecData.archetype must mirror the `archetype:` extension header; \
         got {:?}",
        spec.archetype
    );
}

#[test]
fn mixed_prefix_rule_populates_normative_prefixes_and_clears_normative_prefix() {
    let project = TempProject::new();
    write_file(&project.path, "mixed.mspec", SPEC_MIXED_PREFIX);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus loads");
    let rules = corpus.rules_by_spec("mixed");
    assert_eq!(rules.len(), 1, "expected one rule; got {}", rules.len());
    let rule = &rules[0];
    // Canonical longest-first order per `RuleData.normative_prefixes`
    // doc-comment: `MUST NOT` comes before `MUST` because the longer
    // literal sorts first in `mast_lang_ast::NORMATIVE_PREFIXES`.
    assert_eq!(
        rule.normative_prefixes,
        vec!["MUST NOT".to_string(), "MUST".to_string()],
        "expected canonical longest-first prefix order; got {:?}",
        rule.normative_prefixes
    );
    // Mixed-prefix rule: `normative_prefix` is None because the rule
    // does NOT have a single shared prefix.
    assert!(
        rule.normative_prefix.is_none(),
        "mixed-prefix rule must have `normative_prefix == None`; got {:?}",
        rule.normative_prefix
    );
}

#[test]
fn single_prefix_rule_populates_normative_prefix() {
    let project = TempProject::new();
    write_file(&project.path, "single.mspec", SPEC_SINGLE_PREFIX);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus loads");
    let rules = corpus.rules_by_spec("single");
    assert_eq!(rules.len(), 1, "expected one rule; got {}", rules.len());
    let rule = &rules[0];
    assert_eq!(
        rule.normative_prefix,
        Some("MUST".to_string()),
        "single-prefix rule with two MUST constraints must report \
         `normative_prefix == Some(\"MUST\")`; got {:?}",
        rule.normative_prefix
    );
    assert_eq!(
        rule.normative_prefixes,
        vec!["MUST".to_string()],
        "single-prefix rule must carry exactly one normative prefix; \
         got {:?}",
        rule.normative_prefixes
    );
}

#[test]
fn define_entry_carries_non_zero_pos() {
    let project = TempProject::new();
    write_file(&project.path, "defs.mspec", SPEC_WITH_DEFINE_AND_INVARIANT);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus loads");
    let defs = corpus.defs_by_spec("defs");
    assert_eq!(
        defs.len(),
        1,
        "expected one Define entry; got {}",
        defs.len()
    );
    let def = &defs[0];
    assert_eq!(def.name, "greeting");
    assert!(
        def.pos.line > 0,
        "Define entry read from disk must carry a non-zero `pos.line`; \
         got {:?}",
        def.pos
    );
}

#[test]
fn invariant_entry_carries_non_zero_pos() {
    let project = TempProject::new();
    write_file(&project.path, "defs.mspec", SPEC_WITH_DEFINE_AND_INVARIANT);

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus loads");
    let invs = corpus.invs_by_spec("defs");
    assert_eq!(
        invs.len(),
        1,
        "expected one Invariant entry; got {}",
        invs.len()
    );
    let inv = &invs[0];
    assert!(
        inv.pos.line > 0,
        "Invariant entry read from disk must carry a non-zero `pos.line`; \
         got {:?}",
        inv.pos
    );
}

// ── PR5b: rules-section `Invariant I<n>` entries flow into the corpus ──────────

const SPEC_WITH_RULES_SECTION_INVARIANT: &str = "\
lang: mast/2
spec: invspec
title: invspec with rules-section invariant
status: active
version: 1

Rule R1 [active $sym]
  Given a caller
  Then it acts
    MUST acts: the caller performs the action

Invariant I1.single-source [active]
  the store is the single source of truth
    MUST holds: the corpus is authoritative
";

#[test]
fn rules_section_invariant_entry_populates_facet() {
    let project = TempProject::new();
    write_file(
        &project.path,
        "invspec.mspec",
        SPEC_WITH_RULES_SECTION_INVARIANT,
    );

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus loads");
    let invs = corpus.invs_by_spec("invspec");
    assert_eq!(
        invs.len(),
        1,
        "expected the rules-section Invariant I1 entry in the invariants facet; \
         got {} records",
        invs.len()
    );
    let inv = &invs[0];
    assert_eq!(inv.inv_id, 1, "I-number should be 1");
    assert_eq!(
        inv.name.as_deref(),
        Some("single-source"),
        "name suffix should carry through"
    );
    assert_eq!(
        inv.status,
        mast_lang_ast::Lifecycle::Active,
        "status should be active"
    );
    assert!(
        inv.text.contains("single source of truth"),
        "prose text should carry through; got {:?}",
        inv.text
    );
    assert!(
        inv.pos.line > 0,
        "entry must carry a non-zero pos.line; got {:?}",
        inv.pos
    );
}

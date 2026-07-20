use mast_lang_testutil::{write_file, TempProject};
use mast_store::Corpus;

// ─── Corpus fixtures ──────────────────────────────────────────────────────────

const SPEC_BASE: &str = r#"lang: mast/2
spec: base
title: Base spec
status: pending
version: 1

References
  $lint @file=lint.go#Lint

Targets
  $impl @file=base.go

Exports
  greeting

Define
  greeting: a standard hello message
  farewell: a standard goodbye message

Invariant I1.no_panic [active]
  no input causes a {greeting} handler to panic

Rule R1 [pending]
  Given a caller sends a {greeting}
  Then the system acknowledges the {greeting}
    MUST ack: the response contains the original {greeting} text

Rule R2 [pending]
  Given a caller sends a {farewell}
  Then the system closes the session
    MUST close: the session is terminated within 1 second
"#;

const SPEC_CHILD: &str = r#"lang: mast/2
spec: child
title: Child spec
status: active
version: 2

extends: base >= 1

Targets
  $child_impl @file=child.go

Define
  farewell: goodbye

Rule R1 [active $child_impl]
  Given a {farewell} is sent
  Then acknowledge it
    MUST respond: the response is sent within 500 milliseconds
"#;

const SPEC_HELPER: &str = r#"lang: mast/2
spec: helper
title: Helper
status: active
version: 1

Targets
  $helper @file=helper.go

Define
  util: a utility concept

Rule R1 [active $helper]
  Given a {util} is available
  Then use it
"#;

const SPEC_DEP_CHILD: &str = r#"lang: mast/2
spec: dep-child
title: Dep child
status: active
version: 1

Depends on
  helper >= 1

Targets
  $dc @file=dc.go

Define
  util: local override

Rule R1 [active $dc]
  Given a {util} is needed
  Then provide it
"#;

fn write_corpus(dir: &str) {
    write_file(dir, "base.mspec", SPEC_BASE);
    write_file(dir, "child.mspec", SPEC_CHILD);
    write_file(dir, "base.go", "package base\nfunc Impl() {}\n");
    write_file(dir, "child.go", "package child\nfunc Impl() {}\n");
    write_file(dir, "lint.go", "package lint\nfunc Lint() {}\n");
}

fn load_corpus(dir: &str) -> Corpus {
    let (c, _) = crate::load_corpus(dir).expect("crate::load_corpus failed");
    c
}

// ─── Construction ─────────────────────────────────────────────────────────────

#[test]
fn test_load_returns_corpus() {
    let p = TempProject::new();
    write_corpus(&p.path);

    let (corpus, issues) = crate::load_corpus(&p.path).expect("load failed");

    let specs = corpus.all_specs();
    assert_eq!(specs.len(), 2, "expected 2 specs");
    // Sorted by spec ID: base before child.
    assert_eq!(specs[0].spec_id, "base", "first spec should be base");
    assert_eq!(specs[1].spec_id, "child", "second spec should be child");

    let base = &specs[0];
    assert_eq!(base.title, "Base spec");
    assert_eq!(base.status, mast_store::Lifecycle::Pending);
    assert_eq!(base.version, 1);
    assert_eq!(base.rule_count, 2);
    assert_eq!(base.ref_count, 1);
    assert_eq!(base.target_count, 1);
    assert_eq!(base.dep_count, 0);
    assert_eq!(base.def_count, 2);
    assert_eq!(base.inv_count, 1);

    let child = &specs[1];
    assert_eq!(child.extends_id, "base");
    assert_eq!(child.version, 2);

    // Issues must be non-nil (empty vec is fine for clean corpus).
    let _ = issues; // always a Vec, never nil in Rust
}

#[test]
fn test_load_rules() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let rules = corpus.all_rules();
    assert_eq!(rules.len(), 3, "expected 3 rules");
    // Sorted by spec ID then rule ID.
    assert_eq!(rules[0].spec_id, "base");
    assert_eq!(rules[0].rule_id, 1);
    assert_eq!(rules[1].spec_id, "base");
    assert_eq!(rules[1].rule_id, 2);
    assert_eq!(rules[2].spec_id, "child");
    assert_eq!(rules[2].rule_id, 1);

    assert_eq!(
        rules[0].status,
        mast_store::Lifecycle::Pending,
        "base R1 should be pending"
    );
    assert_eq!(
        rules[2].status,
        mast_store::Lifecycle::Active,
        "child R1 should be active"
    );
    assert_eq!(rules[0].constraint_count, 1, "base R1 has 1 constraint");
}

#[test]
fn test_load_refs_and_targets() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let refs = corpus.all_refs();
    assert_eq!(refs.len(), 1, "expected 1 ref");
    assert_eq!(refs[0].symbol, "lint");
    assert_eq!(refs[0].spec_id, "base");
    assert_eq!(refs[0].file_path, "lint.go");
    assert_eq!(refs[0].method, "Lint");

    let targets = corpus.all_targets();
    assert_eq!(targets.len(), 2, "expected 2 targets");
    // Sorted by spec ID then symbol.
    assert_eq!(targets[0].spec_id, "base");
    assert_eq!(targets[0].symbol, "impl");
    assert_eq!(targets[1].spec_id, "child");
    assert_eq!(targets[1].symbol, "child_impl");
}

#[test]
fn test_load_deps() {
    let p = TempProject::new();
    write_file(&p.path, "helper.mspec", SPEC_HELPER);
    write_file(&p.path, "dc.mspec", SPEC_DEP_CHILD);
    write_file(&p.path, "helper.go", "package helper\n");
    write_file(&p.path, "dc.go", "package dc\n");
    let corpus = load_corpus(&p.path);

    let deps = corpus.all_deps();
    assert_eq!(deps.len(), 1, "expected 1 dep");
    assert_eq!(deps[0].importer_spec_id, "dep-child");
    assert_eq!(deps[0].imported_spec_id, "helper");
    assert_eq!(deps[0].min_version, 1);
}

#[test]
fn test_load_defs() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let defs = corpus.all_defs();
    assert_eq!(defs.len(), 3, "expected 3 defs");

    let mut found = std::collections::HashMap::new();
    for d in &defs {
        found.insert(format!("{}:{}", d.spec_id, d.name), d.clone());
    }
    assert!(found.contains_key("base:farewell"), "missing base:farewell");
    assert!(found.contains_key("base:greeting"), "missing base:greeting");
    assert!(
        found.contains_key("child:farewell"),
        "missing child:farewell"
    );

    // greeting is in Exports block → exported.
    assert!(
        found["base:greeting"].exported,
        "base greeting should be exported"
    );
    // farewell is NOT in Exports block → not exported.
    assert!(
        !found["base:farewell"].exported,
        "base farewell should NOT be exported"
    );
}

#[test]
fn test_load_invariants() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let invs = corpus.all_invs();
    assert_eq!(invs.len(), 1, "expected 1 invariant");
    assert_eq!(invs[0].spec_id, "base");
    assert_eq!(invs[0].ordinal, 0);
    assert!(
        !invs[0].text.is_empty(),
        "invariant text should not be empty"
    );
}

#[test]
fn test_load_fresh_slices() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let mut s1 = corpus.all_specs();
    let s2 = corpus.all_specs();
    assert!(!s1.is_empty(), "expected non-empty specs");
    s1[0].spec_id = mast_store::SpecId::from("mutated");
    assert_ne!(
        s2[0].spec_id, "mutated",
        "all_specs must return fresh copies"
    );
}

#[test]
fn test_load_empty_dir() {
    let p = TempProject::new();
    let (corpus, issues) = crate::load_corpus(&p.path).expect("load failed");
    assert_eq!(corpus.all_specs().len(), 0, "expected 0 specs");
    let _ = issues;
}

// ─── Custom fields ────────────────────────────────────────────────────────────

const SPEC_WITH_EXTENSION_FIELDS: &str = r#"lang: mast/2
spec: cf-ext
title: Custom field spec
status: active
version: 3
layer: lang
teams: a, b, c

Targets
  $impl @file=cf.go

Rule R1 [active $impl]
  Given a caller does a thing
  Then the system reacts
    MUST reacts: the system reacts
"#;

const SPEC_WITHOUT_EXTENSION_FIELDS: &str = r#"lang: mast/2
spec: cf-none
title: No custom fields
status: active
version: 1

Targets
  $impl @file=none.go

Rule R1 [active $impl]
  Given a caller does a thing
  Then the system reacts
    MUST reacts: the system reacts
"#;

fn write_custom_field_corpus(dir: &str) {
    write_file(dir, "cf_ext.mspec", SPEC_WITH_EXTENSION_FIELDS);
    write_file(dir, "cf_none.mspec", SPEC_WITHOUT_EXTENSION_FIELDS);
    write_file(dir, "cf.go", "package cf\n");
    write_file(dir, "none.go", "package none\n");
}

#[test]
fn test_custom_fields_populated() {
    let p = TempProject::new();
    write_custom_field_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let sr = corpus.spec_by_id("cf-ext").expect("cf-ext not found");
    assert_eq!(
        sr.custom_fields.get("layer").map(|s| s.as_str()),
        Some("lang")
    );
    assert_eq!(
        sr.custom_fields.get("teams").map(|s| s.as_str()),
        Some("a, b, c")
    );
    assert_eq!(sr.custom_fields.len(), 2, "only 2 extension fields");
}

#[test]
fn test_custom_fields_filters_core_keys() {
    let p = TempProject::new();
    write_custom_field_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let sr = corpus.spec_by_id("cf-ext").expect("cf-ext not found");
    for key in &["lang", "spec", "title", "status", "version", "extends"] {
        assert!(
            !sr.custom_fields.contains_key(*key),
            "core key {key} must NOT appear in custom_fields"
        );
    }
}

#[test]
fn test_custom_fields_empty_when_absent() {
    let p = TempProject::new();
    write_custom_field_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let sr = corpus.spec_by_id("cf-none").expect("cf-none not found");
    assert!(
        sr.custom_fields.is_empty(),
        "CustomFields must be empty when spec has no extension fields"
    );
}

#[test]
fn test_specs_by_custom_field_single_match() {
    let p = TempProject::new();
    write_custom_field_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let got = corpus.specs_by_custom_field("layer", "lang");
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].spec_id, "cf-ext");
}

#[test]
fn test_specs_by_custom_field_multi_element() {
    let p = TempProject::new();
    write_custom_field_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    for elem in &["a", "b", "c"] {
        let got = corpus.specs_by_custom_field("teams", elem);
        assert_eq!(got.len(), 1, "expected match for teams={elem}");
        assert_eq!(got[0].spec_id, "cf-ext");
    }
}

#[test]
fn test_specs_by_custom_field_no_match() {
    let p = TempProject::new();
    write_custom_field_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let got = corpus.specs_by_custom_field("teams", "z");
    assert_eq!(got.len(), 0);
    let got2 = corpus.specs_by_custom_field("nonexistent", "anything");
    assert_eq!(got2.len(), 0);
}

#[test]
fn test_specs_by_custom_field_fresh_copies() {
    let p = TempProject::new();
    write_custom_field_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let mut first = corpus.specs_by_custom_field("layer", "lang");
    assert_eq!(first.len(), 1);
    first[0].spec_id = mast_store::SpecId::from("mutated");
    first[0]
        .custom_fields
        .insert("layer".to_string(), "poisoned".to_string());

    let second = corpus.specs_by_custom_field("layer", "lang");
    assert_eq!(second.len(), 1);
    assert_eq!(
        second[0].spec_id, "cf-ext",
        "spec_id was mutated through shared ref"
    );
    assert_eq!(
        second[0].custom_fields.get("layer").map(|s| s.as_str()),
        Some("lang"),
        "custom_fields map was mutated through shared ref"
    );

    // spec_by_id must also return fresh copies.
    let mut sr1 = corpus.spec_by_id("cf-ext").unwrap();
    sr1.custom_fields
        .insert("layer".to_string(), "poisoned".to_string());
    let sr2 = corpus.spec_by_id("cf-ext").unwrap();
    assert_eq!(
        sr2.custom_fields.get("layer").map(|s| s.as_str()),
        Some("lang"),
        "spec_by_id returned aliased map"
    );
}

// ─── Per-spec methods ─────────────────────────────────────────────────────────

#[test]
fn test_spec_by_id() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let sr = corpus.spec_by_id("base").expect("base not found");
    assert_eq!(sr.title, "Base spec");
    assert!(corpus.spec_by_id("nonexistent").is_none());
}

#[test]
fn test_rules_by_spec() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let rules = corpus.rules_by_spec("base");
    assert_eq!(rules.len(), 2);
    assert_eq!(rules[0].rule_id, 1);
    assert_eq!(rules[1].rule_id, 2);

    let empty = corpus.rules_by_spec("nonexistent");
    assert_eq!(empty.len(), 0, "unknown spec must return empty slice");
}

#[test]
fn test_refs_by_spec() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let refs = corpus.refs_by_spec("base");
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0].symbol, "lint");

    assert_eq!(corpus.refs_by_spec("child").len(), 0);
}

#[test]
fn test_targets_by_spec() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let targets = corpus.targets_by_spec("child");
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].symbol, "child_impl");
}

#[test]
fn test_deps_by_spec() {
    let p = TempProject::new();
    write_file(&p.path, "helper.mspec", SPEC_HELPER);
    write_file(&p.path, "dc.mspec", SPEC_DEP_CHILD);
    write_file(&p.path, "helper.go", "package helper\n");
    write_file(&p.path, "dc.go", "package dc\n");
    let corpus = load_corpus(&p.path);

    let deps = corpus.deps_by_spec("dep-child");
    assert_eq!(deps.len(), 1);
    assert_eq!(deps[0].imported_spec_id, "helper");

    assert_eq!(corpus.deps_by_spec("helper").len(), 0);
}

#[test]
fn test_defs_by_spec() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let defs = corpus.defs_by_spec("base");
    assert_eq!(defs.len(), 2);
    // Sorted by name.
    assert_eq!(defs[0].name, "farewell");
    assert_eq!(defs[1].name, "greeting");
}

#[test]
fn test_defs_by_name() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    // "farewell" appears in both base and child.
    let defs = corpus.defs_by_name("farewell");
    assert_eq!(defs.len(), 2);
    // Sorted by spec ID.
    assert_eq!(defs[0].spec_id, "base");
    assert_eq!(defs[1].spec_id, "child");

    assert_eq!(corpus.defs_by_name("greeting").len(), 1);
    assert_eq!(corpus.defs_by_name("nonexistent").len(), 0);
}

#[test]
fn test_invs_by_spec() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    assert_eq!(corpus.invs_by_spec("base").len(), 1);
    assert_eq!(corpus.invs_by_spec("child").len(), 0);
}

// ─── CitedBy ─────────────────────────────────────────────────────────────────

#[test]
fn test_cited_by() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let cited = corpus.cited_by("greeting");
    assert!(!cited.is_empty(), "expected citations for 'greeting'");
    assert!(
        cited.contains(&"base:R1".to_string()),
        "expected base:R1 in citations"
    );

    assert_eq!(corpus.cited_by("nonexistent").len(), 0);
}

// ─── File index ───────────────────────────────────────────────────────────────

#[test]
fn test_specs_by_file() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let ids = corpus.specs_by_file("base.go");
    assert_eq!(ids, vec!["base"]);

    let ids2 = corpus.specs_by_file("lint.go");
    assert_eq!(ids2, vec!["base"]);

    assert_eq!(corpus.specs_by_file("nonexistent.go").len(), 0);
}

#[test]
fn test_specs_targeting_file() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let ids = corpus.specs_targeting_file("base.go");
    assert_eq!(ids, vec!["base"]);

    // lint.go is referenced (not targeted).
    assert_eq!(corpus.specs_targeting_file("lint.go").len(), 0);
}

#[test]
fn test_specs_by_file_prefix() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    // Empty prefix → all specs with any file reference.
    let all = corpus.specs_by_file_prefix("");
    assert_eq!(
        all.len(),
        2,
        "expected 2 specs for empty prefix, got {:?}",
        all
    );

    // Prefix "child" → child.go → child.
    let ids = corpus.specs_by_file_prefix("child");
    assert_eq!(ids, vec!["child"]);

    assert_eq!(corpus.specs_by_file_prefix("zzz").len(), 0);
}

// ─── Symbol index ─────────────────────────────────────────────────────────────

#[test]
fn test_specs_by_symbol() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    assert_eq!(corpus.specs_by_symbol("lint"), vec!["base"]);
    assert_eq!(corpus.specs_by_symbol("child_impl"), vec!["child"]);
    assert_eq!(corpus.specs_by_symbol("nonexistent").len(), 0);
}

#[test]
fn test_specs_by_symbol_prefix() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    // "impl" → base's $impl symbol.
    assert_eq!(corpus.specs_by_symbol_prefix("impl"), vec!["base"]);
    // "child" → child_impl.
    assert_eq!(corpus.specs_by_symbol_prefix("child"), vec!["child"]);
}

// ─── Lifecycle ────────────────────────────────────────────────────────────────

#[test]
fn test_specs_by_status() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let pending_specs = corpus.specs_by_status("pending");
    assert_eq!(pending_specs.len(), 1);
    assert_eq!(pending_specs[0].spec_id, "base");

    let active_specs = corpus.specs_by_status("active");
    assert_eq!(active_specs.len(), 1);
    assert_eq!(active_specs[0].spec_id, "child");

    assert_eq!(corpus.specs_by_status("retired").len(), 0);
}

#[test]
fn test_rules_by_status() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let pending_rules = corpus.rules_by_status("pending");
    assert_eq!(pending_rules.len(), 2);
    assert_eq!(pending_rules[0].spec_id, "base");
    assert_eq!(pending_rules[0].rule_id, 1);

    let active_rules = corpus.rules_by_status("active");
    assert_eq!(active_rules.len(), 1);
    assert_eq!(active_rules[0].spec_id, "child");
}

#[test]
fn test_pending_rules() {
    // R22 `public_method_removed` — `Corpus::pending_rules` is `pub(crate)`
    // in mast-store as of v3 and no longer reachable from this integration
    // test. The same shape is preserved by the underlying
    // `rules_by_status("pending")` facet, which the now-private helper just
    // delegated to; this test continues to exercise that path so coverage
    // of the underlying index is not lost when the canonical Pending
    // surface (the `mast_inspect::catalog::Pending` entry) is itself
    // tested at the `mast-inspect` layer.
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let pending = corpus.rules_by_status("pending");
    assert_eq!(pending.len(), 2);
    assert_eq!(pending[0].spec_id, "base");
    assert_eq!(pending[0].rule_id, 1);
}

// ─── Graph traversal ─────────────────────────────────────────────────────────

#[test]
fn test_ancestors() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let ancestors = corpus.ancestors("child");
    assert_eq!(ancestors, vec!["base"]);

    assert_eq!(corpus.ancestors("base").len(), 0);
    assert_eq!(corpus.ancestors("nonexistent").len(), 0);
}

#[test]
fn test_descendants() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    assert_eq!(corpus.descendants("base"), vec!["child"]);
    assert_eq!(corpus.descendants("child").len(), 0);
}

#[test]
fn test_importers() {
    let p = TempProject::new();
    write_file(&p.path, "helper.mspec", SPEC_HELPER);
    write_file(&p.path, "dc.mspec", SPEC_DEP_CHILD);
    write_file(&p.path, "helper.go", "package helper\n");
    write_file(&p.path, "dc.go", "package dc\n");
    let corpus = load_corpus(&p.path);

    assert_eq!(corpus.importers("helper"), vec!["dep-child"]);
}

#[test]
fn test_importees() {
    let p = TempProject::new();
    write_file(&p.path, "helper.mspec", SPEC_HELPER);
    write_file(&p.path, "dc.mspec", SPEC_DEP_CHILD);
    write_file(&p.path, "helper.go", "package helper\n");
    write_file(&p.path, "dc.go", "package dc\n");
    let corpus = load_corpus(&p.path);

    assert_eq!(corpus.importees("dep-child"), vec!["helper"]);
}

// ─── Text search ─────────────────────────────────────────────────────────────

#[test]
fn test_search_specs() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let r = corpus.search_specs("base");
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].spec_id, "base");

    // Case-insensitive.
    let r2 = corpus.search_specs("CHILD");
    assert_eq!(r2.len(), 1);
    assert_eq!(r2[0].spec_id, "child");

    assert_eq!(corpus.search_specs("zzzzz").len(), 0);
}

#[test]
fn test_search_defs() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    // "greeting" value is "a standard hello message" → "hello" matches.
    let r = corpus.search_defs("hello");
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].name, "greeting");

    assert_eq!(corpus.search_defs("zzzzz").len(), 0);
}

#[test]
fn test_search_refs() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let r = corpus.search_refs("lint");
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].symbol, "lint");
}

#[test]
fn test_search_targets() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let r = corpus.search_targets("impl");
    assert_eq!(r.len(), 2, "expected 2 targets containing 'impl'");
}

// ─── Stats ────────────────────────────────────────────────────────────────────

#[test]
fn test_stats() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let stats = corpus.stats();
    assert_eq!(stats.spec_count, 2);
    assert_eq!(stats.rule_count, 3);
    assert_eq!(stats.ref_count, 1);
    assert_eq!(stats.target_count, 2);
    assert_eq!(stats.def_count, 3);
    assert_eq!(stats.inv_count, 1);
    assert_eq!(
        stats
            .specs_by_status
            .get(&mast_store::Lifecycle::Pending)
            .copied()
            .unwrap_or(0),
        1
    );
    assert_eq!(
        stats
            .specs_by_status
            .get(&mast_store::Lifecycle::Active)
            .copied()
            .unwrap_or(0),
        1
    );
    assert_eq!(
        stats
            .rules_by_status
            .get(&mast_store::Lifecycle::Pending)
            .copied()
            .unwrap_or(0),
        2
    );
    assert_eq!(
        stats
            .rules_by_status
            .get(&mast_store::Lifecycle::Active)
            .copied()
            .unwrap_or(0),
        1
    );
}

// ─── Bounded BFS (ImporteesWithin / ImportersWithin / DescendantsWithin) ──────

// 4-spec dep chain: d → c → b → a; extends chain: d extends c extends b.
fn load_chain_corpus() -> (Corpus, TempProject) {
    let p = TempProject::new();
    write_file(&p.path, "a.go", "package a\n");
    write_file(&p.path, "b.go", "package b\n");
    write_file(&p.path, "c.go", "package c\n");
    write_file(&p.path, "d.go", "package d\n");
    write_file(
        &p.path,
        "a.mspec",
        r#"lang: mast/2
spec: a
title: A
status: active
version: 1

Targets
  $a @file=a.go

Define
  thing: a thing

Rule R1 [active $a]
  Given a {thing}
  Then done
"#,
    );
    write_file(
        &p.path,
        "b.mspec",
        r#"lang: mast/2
spec: b
title: B
status: active
version: 1

Depends on
  a >= 1

Targets
  $b @file=b.go

Define
  thing: a thing

Rule R1 [active $b]
  Given a {thing}
  Then done
"#,
    );
    write_file(
        &p.path,
        "c.mspec",
        r#"lang: mast/2
spec: c
title: C
status: active
version: 1

extends: b >= 1

Depends on
  b >= 1

Targets
  $c @file=c.go

Define
  thing: a thing

Rule R1 [active $c]
  Given a {thing}
  Then done
"#,
    );
    write_file(
        &p.path,
        "d.mspec",
        r#"lang: mast/2
spec: d
title: D
status: active
version: 1

extends: c >= 1

Depends on
  c >= 1

Targets
  $d @file=d.go

Define
  thing: a thing

Rule R1 [active $d]
  Given a {thing}
  Then done
"#,
    );
    let corpus = load_corpus(&p.path);
    (corpus, p)
}

#[test]
fn test_importees_within() {
    let (corpus, _p) = load_chain_corpus();

    // Depth 1: d directly imports c.
    let got = corpus.importees_within("d", 1);
    assert_eq!(got, vec!["c"]);

    // Depth 2: d → c → b.
    let mut got2 = corpus.importees_within("d", 2);
    got2.sort();
    assert_eq!(got2, vec!["b", "c"]);

    // Depth 3: full chain.
    let mut got3 = corpus.importees_within("d", 3);
    got3.sort();
    assert_eq!(got3, vec!["a", "b", "c"]);

    // Depth 0: empty.
    assert_eq!(corpus.importees_within("d", 0).len(), 0);
    // Negative depth: empty.
    assert_eq!(corpus.importees_within("d", -1).len(), 0);
    // Unknown spec: empty.
    assert_eq!(corpus.importees_within("nonexistent", 5).len(), 0);
}

#[test]
fn test_importers_within() {
    let (corpus, _p) = load_chain_corpus();

    // Depth 1 from a: only b.
    assert_eq!(corpus.importers_within("a", 1), vec!["b"]);

    // Depth 2: b and c.
    let mut got = corpus.importers_within("a", 2);
    got.sort();
    assert_eq!(got, vec!["b", "c"]);

    // Depth 3: full chain.
    let mut got3 = corpus.importers_within("a", 3);
    got3.sort();
    assert_eq!(got3.len(), 3);
}

#[test]
fn test_descendants_within() {
    let (corpus, _p) = load_chain_corpus();

    // Depth 1 from b: only c.
    assert_eq!(corpus.descendants_within("b", 1), vec!["c"]);

    // Depth 2: c and d.
    let mut got = corpus.descendants_within("b", 2);
    got.sort();
    assert_eq!(got, vec!["c", "d"]);

    // Depth 0: empty.
    assert_eq!(corpus.descendants_within("b", 0).len(), 0);
}

#[test]
fn test_graph_methods_return_non_nil() {
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    // All graph methods must return (possibly empty but allocated) Vecs.
    let _ = corpus.ancestors("nonexistent");
    let _ = corpus.descendants("nonexistent");
    let _ = corpus.importers("nonexistent");
    let _ = corpus.importees("nonexistent");
    let _ = corpus.ancestors("base");
    let _ = corpus.descendants("base"); // base has no ancestors but child as descendant
}

// ─── FacetSel dispatch (M18 / synthesis-notes.md §6.1 Move 9) ─────────────────

#[test]
fn facet_sel_all_returns_unfiltered() {
    use mast_store::FacetSel;
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    // FacetSel::All must return the full slice for every entity kind.
    assert_eq!(corpus.specs(&FacetSel::All).len(), corpus.all_specs().len());
    assert_eq!(corpus.rules(&FacetSel::All).len(), corpus.all_rules().len());
    assert_eq!(corpus.refs(&FacetSel::All).len(), corpus.all_refs().len());
    assert_eq!(
        corpus.targets(&FacetSel::All).len(),
        corpus.all_targets().len()
    );
    assert_eq!(corpus.deps(&FacetSel::All).len(), corpus.all_deps().len());
    assert_eq!(
        corpus.defines(&FacetSel::All).len(),
        corpus.all_defs().len()
    );
    assert_eq!(
        corpus.invariants(&FacetSel::All).len(),
        corpus.all_invs().len()
    );
}

#[test]
fn facet_sel_by_spec_returns_one_or_zero() {
    use mast_store::FacetSel;
    use mast_store::SpecId;
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    // BySpec on a known ID returns exactly one SpecRecord (when via specs()).
    let known = corpus.specs(&FacetSel::BySpec(SpecId::from("base")));
    assert_eq!(known.len(), 1);
    assert_eq!(known[0].spec_id.as_str(), "base");

    // BySpec on an unknown ID returns zero.
    let unknown = corpus.specs(&FacetSel::BySpec(SpecId::from("does-not-exist")));
    assert_eq!(unknown.len(), 0);

    // BySpec for rules: returns the rules for that spec (count match — record
    // types don't implement PartialEq, so compare via length + spec_id).
    let r_known = corpus.rules(&FacetSel::BySpec(SpecId::from("base")));
    let r_helper = corpus.rules_by_spec("base");
    assert_eq!(r_known.len(), r_helper.len());
    for (a, b) in r_known.iter().zip(r_helper.iter()) {
        assert_eq!(a.spec_id.as_str(), b.spec_id.as_str());
        assert_eq!(a.rule_id, b.rule_id);
    }
}

#[test]
fn facet_sel_by_status_filters_correctly() {
    use mast_store::FacetSel;
    use mast_store::Lifecycle;
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    // ByStatus(New) for specs: must equal the typed-key facet helper.
    let by_status = corpus.specs(&FacetSel::ByStatus(Lifecycle::Pending));
    assert_eq!(by_status.len(), corpus.specs_by_status("pending").len());

    // Unknown status returns empty.
    let unknown = corpus.specs(&FacetSel::ByStatus(Lifecycle::Active));
    // There may or may not be active specs in this corpus — but the result must
    // equal the same-key helper to confirm the typed dispatch is consistent.
    assert_eq!(unknown.len(), corpus.specs_by_status("active").len());
}

#[test]
fn facet_sel_search_matches_search_helper() {
    use mast_store::FacetSel;
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    // Search must return the same as the underlying search_* helper.
    let q = "Lint";
    let by_facet = corpus.refs(&FacetSel::Search(q.to_string()));
    let by_helper = corpus.search_refs(q);
    assert_eq!(by_facet.len(), by_helper.len());
    for (a, b) in by_facet.iter().zip(by_helper.iter()) {
        assert_eq!(a.symbol, b.symbol);
    }
}

#[test]
fn filter_error_display_byte_matches_go_oracle() {
    use mast_store::FilterError;

    // Two-flag form: "<sub>: <a> and <b> are mutually exclusive"
    let two = FilterError::MutuallyExclusive {
        subcommand: "query rules",
        flags: vec!["--spec", "--status"],
    };
    assert_eq!(
        two.to_string(),
        "query rules: --spec and --status are mutually exclusive"
    );

    // Three-flag form: "<sub>: <a>, <b>, and <c> are mutually exclusive"
    let three = FilterError::MutuallyExclusive {
        subcommand: "query defines",
        flags: vec!["--spec", "--name", "--search"],
    };
    assert_eq!(
        three.to_string(),
        "query defines: --spec, --name, and --search are mutually exclusive"
    );

    // Four-flag form: "<sub>: <a>, <b>, <c>, and <d> are mutually exclusive"
    let four = FilterError::MutuallyExclusive {
        subcommand: "query specs",
        flags: vec!["--status", "--file", "--file-prefix", "--search"],
    };
    assert_eq!(
        four.to_string(),
        "query specs: --status, --file, --file-prefix, and --search are mutually exclusive"
    );
}

// ─── M24: Corpus<Empty|Loaded|Indexed> typestate (synthesis-notes.md §6.3 T4) ─

#[test]
fn corpus_indexed_facet_methods_compile() {
    // Smoke test for the M24 typestate: `crate::load_corpus` returns `Corpus<Indexed>`
    // and the seven generic facet methods + by-ID lookups + graph traversals
    // all compile against it. The bare name `Corpus` resolves to
    // `Corpus<Indexed>` via the `S = Indexed` default type parameter, so this
    // signature reads identically pre- and post-M24.
    use mast_store::FacetSel;
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus: Corpus = load_corpus(&p.path);

    // Facet dispatchers (all seven kinds).
    let _: Vec<_> = corpus.specs(&FacetSel::All);
    let _: Vec<_> = corpus.rules(&FacetSel::All);
    let _: Vec<_> = corpus.refs(&FacetSel::All);
    let _: Vec<_> = corpus.targets(&FacetSel::All);
    let _: Vec<_> = corpus.deps(&FacetSel::All);
    let _: Vec<_> = corpus.defines(&FacetSel::All);
    let _: Vec<_> = corpus.invariants(&FacetSel::All);

    // Phase-agnostic accessors (callable in any phase).
    assert!(!corpus.root().is_empty());
    let _: &str = corpus.specs_dir();

    // By-ID lookup + stats are gated to Indexed.
    let _ = corpus.spec_by_id("base");
    let _ = corpus.stats();
}

#[test]
fn corpus_empty_default_constructs_zero_state() {
    // `Corpus::<Empty>::default()` and `Corpus::<Empty>::new()` produce a
    // zero-state corpus. Both spellings are explicit: the user is required
    // to name `Empty` to acknowledge that no records have been ingested.
    use mast_store::{Corpus, Empty};

    let c1: Corpus<Empty> = Corpus::<Empty>::default();
    let c2: Corpus<Empty> = Corpus::<Empty>::new();

    // Phase-agnostic accessors are still available (root/specs_dir).
    assert_eq!(c1.root(), "");
    assert_eq!(c1.specs_dir(), "");
    assert_eq!(c2.root(), "");
}

// Compile-fail invariant (documented, not directly testable without trybuild):
//
//   let c: Corpus<Empty> = Corpus::<Empty>::new();
//   let _ = c.specs(&FacetSel::All);  // ERROR: no method `specs` on `Corpus<Empty>`
//
// `Corpus<Empty>` has no facet methods. Calling `corpus.specs(&sel)` on the
// zero-state corpus is rejected at compile time — the whole point of the M24
// typestate is to prevent the silent-empty-results misuse pattern that pre-
// M24's `#[derive(Default)] pub struct Corpus` allowed.

#[test]
fn from_specs_returns_indexed_phase() {
    // Type-level assertion: `Corpus::from_specs` returns `Corpus<Indexed>`.
    // We bind the result to a fully-qualified `Corpus<Indexed>` and call a
    // facet method to prove the phase parameter at compile time.
    use mast_store::{Corpus, FacetSel, Indexed};
    let p = TempProject::new();
    write_corpus(&p.path);

    let cfg = mast_config::load(&p.path).expect("config load");
    let root = cfg.root.to_string_lossy().into_owned();
    let specs_dir = cfg.specs_dir.to_string_lossy().into_owned();
    let (graph, _issues) = mast_lint::load(&root);

    let corpus: Corpus<Indexed> = Corpus::from_specs(&graph, &root, &specs_dir);
    let specs = corpus.specs(&FacetSel::All);
    assert_eq!(specs.len(), 2, "expected base + child specs");
}

// ─── Walk-engine edge cases (T1-T5) ──────────────────────────────────────────

#[test]
fn walk_depth_zero_returns_empty() {
    // T1: depth=Some(0) short-circuits to an empty Vec, exercised via the
    // *_within(0, ...) public wrappers (which pass Some(0) per depth_from_i32).
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);
    assert!(corpus.descendants_within("base", 0).is_empty());
    assert!(corpus.importees_within("child", 0).is_empty());
    assert!(corpus.importers_within("base", 0).is_empty());
    assert!(corpus.ancestors_within("child", 0).is_empty());
}

#[test]
fn walk_unknown_start_returns_empty() {
    // T2: an unknown start node (not in node_by_id) is dropped from the seed
    // set per invariant.unknown_id_safe. Validate every traversal entry point.
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);
    assert!(corpus.ancestors("does-not-exist").is_empty());
    assert!(corpus.descendants("does-not-exist").is_empty());
    assert!(corpus.importers("does-not-exist").is_empty());
    assert!(corpus.importees("does-not-exist").is_empty());
    assert!(corpus.cites_outbound("does-not-exist", -1).is_empty());
    assert!(corpus.cites_inbound("does-not-exist", -1).is_empty());
}

#[test]
fn cites_walk_tolerates_dangling_target() {
    // T3: a Cites edge can point at a Rule node that was never ingested
    // (cross-spec citation to an unknown spec). Walk must not panic and
    // returns the dangling target (or omits it) without disturbing the
    // rest of the result set.
    let p = TempProject::new();
    write_file(
        &p.path,
        "citer.mspec",
        "lang: mast/2\nspec: citer\nstatus: pending\nversion: 1\n\nRule R1 [pending]\n  Cites missing.R7\n  Given a citer condition\n  Then something follows\n",
    );
    let (corpus, _issues) = crate::load_corpus(&p.path).expect("corpus load");

    // cites_outbound must complete and emit the dangling target as a label.
    let out = corpus.cites_outbound("citer", -1);
    assert!(out.contains(&"missing.R7".to_string()), "got {out:?}");

    // Both cites_by_rule and rule_cited_by index by string, so the dangling
    // edge still surfaces through the per-rule citation accessors.
    assert_eq!(corpus.cites_by_rule("citer", 1).len(), 1);
}

#[test]
fn extends_by_spec_no_duplicates_for_symmetric_node() {
    // T4: each Extends edge has from=child, to=parent, so out_adj[spec] and
    // in_adj[spec] never share an edge index for the same spec — but exercise
    // both endpoints to lock the no-dup contract in regression form.
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let from_child = corpus.extends_by_spec("child");
    let from_parent = corpus.extends_by_spec("base");

    assert_eq!(from_child.len(), 1);
    assert_eq!(from_parent.len(), 1);
    assert_eq!(from_child[0].child_spec_id.as_str(), "child");
    assert_eq!(from_child[0].parent_spec_id.as_str(), "base");
    assert_eq!(from_parent[0].child_spec_id.as_str(), "child");
    assert_eq!(from_parent[0].parent_spec_id.as_str(), "base");
}

#[test]
fn materialize_spec_data_byte_parity_after_payload_passthrough() {
    // T5: locks the byte-parity claim that the P2 payload pass-through rests
    // on. The pre-P2 implementation recomputed every count by re-scanning
    // `by_kind` / `out_adj`; the post-P2 implementation trusts the payload
    // populated at ingestion. Cross-check `all_specs()` counts against the
    // independent per-spec accessors (which iterate the same indices) — if
    // any future ingestion path miscounts an entity collection, the payload
    // diverges from reality and this assertion fails before the wire shape
    // goes out of sync.
    let p = TempProject::new();
    write_corpus(&p.path);
    let corpus = load_corpus(&p.path);

    let specs = corpus.all_specs();
    assert_eq!(specs.len(), 2);
    for s in &specs {
        let sid = s.spec_id.as_str();
        assert_eq!(s.rule_count, corpus.rules_by_spec(sid).len(), "rule {sid}");
        assert_eq!(s.ref_count, corpus.refs_by_spec(sid).len(), "ref {sid}");
        assert_eq!(
            s.target_count,
            corpus.targets_by_spec(sid).len(),
            "tgt {sid}"
        );
        assert_eq!(s.dep_count, corpus.deps_by_spec(sid).len(), "dep {sid}");
        assert_eq!(s.def_count, corpus.defs_by_spec(sid).len(), "def {sid}");
        assert_eq!(s.inv_count, corpus.invs_by_spec(sid).len(), "inv {sid}");
    }
    // Pin the captured golden for `base`: this is the byte-parity oracle the
    // pre-P2 recompute path used to enforce.
    let base = specs
        .iter()
        .find(|s| s.spec_id.as_str() == "base")
        .expect("base spec present");
    assert_eq!(base.rule_count, 2);
    assert_eq!(base.ref_count, 1);
    assert_eq!(base.target_count, 1);
    assert_eq!(base.dep_count, 0);
    assert_eq!(base.def_count, 2);
    assert_eq!(base.inv_count, 1);
}

#[test]
fn cites_by_rule_and_rule_cited_by() {
    let p = TempProject::new();
    write_file(
        &p.path,
        "cited.mspec",
        "lang: mast/2\nspec: cited\nstatus: pending\nversion: 1\n\nRule R1 [pending]\n  Given a base condition\n  Then something happens\n",
    );
    write_file(
        &p.path,
        "citer.mspec",
        "lang: mast/2\nspec: citer\nstatus: pending\nversion: 1\n\nRule R1 [pending]\n  Cites cited.R1\n  Given a citer condition\n  Then something follows\n",
    );
    let (corpus, _issues) = crate::load_corpus(&p.path).expect("corpus load");

    // cites_by_rule: what citer.R1 cites → cited.R1
    let outbound = corpus.cites_by_rule("citer", 1);
    assert_eq!(outbound.len(), 1);
    assert_eq!(outbound[0].citing_spec_id.as_str(), "citer");
    assert_eq!(outbound[0].citing_rule_id.get(), 1);
    assert_eq!(outbound[0].target_spec_id.as_str(), "cited");
    assert_eq!(outbound[0].target_rule_id.get(), 1);

    // rule_cited_by: who cites cited.R1 → citer.R1
    let inbound = corpus.rule_cited_by("cited", 1);
    assert_eq!(inbound.len(), 1);
    assert_eq!(inbound[0].citing_spec_id.as_str(), "citer");
    assert_eq!(inbound[0].citing_rule_id.get(), 1);
    assert_eq!(inbound[0].target_spec_id.as_str(), "cited");
    assert_eq!(inbound[0].target_rule_id.get(), 1);

    // empty returns for rules that neither cite nor are cited
    assert!(corpus.cites_by_rule("cited", 1).is_empty());
    assert!(corpus.rule_cited_by("citer", 1).is_empty());
    assert!(corpus.cites_by_rule("citer", 99).is_empty());
}

#[test]
fn invariant_cite_indexed_as_invariant_and_no_dangling_rule_edge() {
    // mast/3 4c read surface: a `Cites b.I1.zero-deps` invariant citation must
    // index under the invariant key (b.I1.zero-deps), NOT a fabricated b.R1
    // rule key, and must NOT create a dangling rule-node Cites edge.
    let p = TempProject::new();
    write_file(
        &p.path,
        "b.mspec",
        "lang: mast/2\nspec: b\ntitle: B\nstatus: active\nversion: 3\n\nInvariant I1.zero-deps [active]\n  the store carries zero third-party dependencies\n\nRule R1 [active]\n  Given a base condition\n  Then something happens\n",
    );
    write_file(
        &p.path,
        "a.mspec",
        "lang: mast/2\nspec: a\ntitle: A\nstatus: active\nversion: 3\n\nDepends on\n  b >= 1\n\nRule R5 [active]\n  Cites b.I1.zero-deps\n  Given a citer condition\n  Then something follows\n",
    );
    let (corpus, _issues) = crate::load_corpus(&p.path).expect("corpus load");

    // invariant_cited_by(b, I1.zero-deps) resolves to a.R5.
    let inbound = corpus.invariant_cited_by("b", 1, "zero-deps");
    assert_eq!(inbound.len(), 1, "one citer of b.I1.zero-deps");
    assert_eq!(inbound[0].citing_spec_id.as_str(), "a");
    assert_eq!(inbound[0].citing_rule_id.get(), 5);
    assert_eq!(inbound[0].target_spec_id.as_str(), "b");

    // The invariant cite must NOT be mislabeled under the rule key b.R1.
    assert!(
        corpus.rule_cited_by("b", 1).is_empty(),
        "invariant cite must not surface as a rule cite under b.R1"
    );

    // cites_by_rule(a, 5) returns the invariant cite (outbound view).
    let outbound = corpus.cites_by_rule("a", 5);
    assert_eq!(outbound.len(), 1, "a.R5 cites one target");
    assert_eq!(outbound[0].target_spec_id.as_str(), "b");

    // No dangling rule-node Cites edge: the citation walk must NOT emit a
    // fabricated b.R1 label (the invariant target is not a rule node).
    let walked = corpus.cites_outbound("a", -1);
    assert!(
        !walked.contains(&"b.R1".to_string()),
        "invariant cite must not produce a dangling b.R1 rule edge, got {walked:?}"
    );
}

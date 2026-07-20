use mast_inspect::{
    attachment_set, graduate, pending, pending_invariants, scope, Reason, ScopeEntry, SpecStatus,
};
use mast_lang_testutil::{write_file, TempProject};
use mast_store::Corpus;
use std::collections::HashMap;

fn load_corpus(proj: &TempProject) -> Corpus {
    let (graph, _issues, root_str, specs_dir_str) =
        mast_lint::load_corpus_inputs(&proj.path).expect("load corpus inputs");
    Corpus::from_specs(&graph, &root_str, &specs_dir_str)
}

// ─── scope ───────────────────────────────────────────────────────────────────

#[test]
fn scope_spec_touched() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: alpha\ntitle: A\nstatus: draft\nversion: 1\n",
    );
    let corpus = load_corpus(&proj);

    let got = scope(&corpus, &proj.path, &["a.mspec"]);
    assert_eq!(got.len(), 1, "want 1 scope entry, got {:?}", got);
    assert_eq!(got[0].spec_id().as_str(), "alpha");
    assert_eq!(got[0].reason(), Reason::SpecTouched);
}

#[test]
fn scope_target_touched() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: alpha\ntitle: A\nstatus: pending\nversion: 1\n\n\
         Targets\n  $impl @file=src/handler.go\n\n\
         Define\n  thing: a thing\n\n\
         Rule R1 [pending]\n  Given a {thing}\n  Then it happens\n    MUST do: the thing happens\n",
    );
    let corpus = load_corpus(&proj);

    let got = scope(&corpus, &proj.path, &["src/handler.go"]);
    assert_eq!(got.len(), 1, "want 1 scope entry, got {:?}", got);
    assert_eq!(got[0].reason(), Reason::TargetTouched);
    assert_eq!(got[0].target_path(), Some("src/handler.go"));
}

#[test]
fn scope_deterministic_sorted_and_deduped() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: alpha\ntitle: A\nstatus: pending\nversion: 1\n\n\
         Targets\n  $s @file=shared.go\n\n\
         Define\n  t: t\n\nRule R1 [pending]\n  Given {t}\n  Then x\n    MUST k: v\n",
    );
    write_file(
        &proj.path,
        "b.mspec",
        "lang: mast/2\nspec: beta\ntitle: B\nstatus: pending\nversion: 1\n\n\
         Targets\n  $s @file=shared.go\n\n\
         Define\n  t: t\n\nRule R1 [pending]\n  Given {t}\n  Then x\n    MUST k: v\n",
    );
    let corpus = load_corpus(&proj);

    // "shared.go" targeted by both specs; "a.mspec" also spec-touches alpha
    let got = scope(&corpus, &proj.path, &["shared.go", "a.mspec", "shared.go"]);
    assert_eq!(got.len(), 2, "want 2 (deduped) entries, got {:?}", got);
    assert_eq!(got[0].spec_id().as_str(), "alpha");
    assert_eq!(got[1].spec_id().as_str(), "beta");
    // spec-touched wins over target-touched for alpha
    assert_eq!(
        got[0].reason(),
        Reason::SpecTouched,
        "alpha: spec-touched must win"
    );
}

#[test]
fn scope_empty_changed_files() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: alpha\ntitle: A\nstatus: draft\nversion: 1\n",
    );
    let corpus = load_corpus(&proj);

    let got = scope(&corpus, &proj.path, &[]);
    assert!(
        got.is_empty(),
        "want empty scope for no changed files, got {:?}",
        got
    );
}

// ─── pending ─────────────────────────────────────────────────────────────────

#[test]
fn pending_all_new() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: alpha\ntitle: A\nstatus: pending\nversion: 1\n\n\
         Targets\n  $s @file=x.go\n\nDefine\n  t: t\n\n\
         Rule R1 [pending]\n  Given {t}\n  Then x\n    MUST a: b\n\n\
         Rule R2 [pending]\n  Given {t}\n  Then x\n    MUST a: b\n",
    );
    let corpus = load_corpus(&proj);

    let got = pending("alpha", &corpus);
    assert_eq!(got.len(), 2, "want 2 pending rules, got {:?}", got);
    assert_eq!(got[0].rule_id, 1);
    assert_eq!(got[1].rule_id, 2);
    assert_eq!(got[0].spec_id, "alpha");
}

#[test]
fn pending_none_when_all_active() {
    let proj = TempProject::new();
    write_file(&proj.path, "x.go", "package x\nfunc Handler() {}\n");
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: alpha\ntitle: A\nstatus: active\nversion: 1\n\n\
         Targets\n  $s @file=x.go#Handler\n\nDefine\n  t: t\n\n\
         Rule R1 [active $s]\n  Given {t}\n  Then x\n    MUST a: b\n",
    );
    let corpus = load_corpus(&proj);

    let got = pending("alpha", &corpus);
    assert!(got.is_empty(), "want no pending rules, got {:?}", got);
}

// ─── status ──────────────────────────────────────────────────────────────────

#[test]
fn status_new_spec_pending_rules() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: alpha\ntitle: A\nstatus: pending\nversion: 1\n\n\
         Targets\n  $s @file=x.go\n\nDefine\n  t: t\n\n\
         Rule R1 [pending]\n  Given {t}\n  Then x\n    MUST a: b\n",
    );
    let corpus = load_corpus(&proj);

    let got: SpecStatus = mast_inspect::status("alpha", &corpus);
    assert_eq!(got.status, mast_lang_ast::Lifecycle::Pending);
    assert_eq!(got.pending_rule_ids, vec![1]);
    assert!(!got.fully_implemented, "want not fully implemented");
    assert!(!got.graduation_eligible, "want not eligible");
}

#[test]
fn status_graduation_eligible() {
    let proj = TempProject::new();
    write_file(&proj.path, "x.go", "package x\nfunc Handler() {}\n");
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: alpha\ntitle: A\nstatus: pending\nversion: 1\n\n\
         Targets\n  $s @file=x.go#Handler\n\nDefine\n  t: t\n\n\
         Rule R1 [active $s]\n  Given {t}\n  Then x\n    MUST a: b\n",
    );
    let corpus = load_corpus(&proj);

    let got = mast_inspect::status("alpha", &corpus);
    assert!(got.fully_implemented, "want fully implemented");
    assert!(got.graduation_eligible, "want graduation eligible");
}

#[test]
fn status_already_active() {
    let proj = TempProject::new();
    write_file(&proj.path, "x.go", "package x\nfunc Handler() {}\n");
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: alpha\ntitle: A\nstatus: active\nversion: 1\n\n\
         Targets\n  $s @file=x.go#Handler\n\nDefine\n  t: t\n\n\
         Rule R1 [active $s]\n  Given {t}\n  Then x\n    MUST a: b\n",
    );
    let corpus = load_corpus(&proj);

    let got = mast_inspect::status("alpha", &corpus);
    assert!(
        got.fully_implemented,
        "want fully implemented for active spec"
    );
    assert!(
        !got.graduation_eligible,
        "want not eligible for already-active spec"
    );
}

// ─── pending invariants (mast/3 rules-section Invariant chips) ────────────────

#[test]
fn pending_invariants_surfaced() {
    let proj = TempProject::new();
    write_file(&proj.path, "x.go", "package x\nfunc Handler() {}\n");
    write_file(
        &proj.path,
        "a.mspec",
        "spec: alpha\ntitle: A\nstatus: active\nversion: 1\n\n\
         Targets\n  $s @file=x.go#Handler\n\n\
         Rule R1.basic [active $s]\n  Given a\n  Then x\n    MUST a: b\n\n\
         Invariant I1.single-source [pending]\n  | The single source of truth holds.\n",
    );
    let corpus = load_corpus(&proj);

    let got = pending_invariants("alpha", &corpus);
    assert_eq!(got.len(), 1, "want 1 pending invariant, got {:?}", got);
    assert_eq!(got[0].inv_id, 1);
    assert_eq!(got[0].name.as_deref(), Some("single-source"));
    assert_eq!(got[0].label(), "I1.single-source");
    assert_eq!(got[0].spec_id, "alpha");
}

#[test]
fn status_pending_invariant_blocks_full() {
    let proj = TempProject::new();
    write_file(&proj.path, "x.go", "package x\nfunc Handler() {}\n");
    // Every numbered rule is active, but a rules-section invariant is [pending]:
    // the spec must NOT read as fully implemented / graduation eligible.
    write_file(
        &proj.path,
        "a.mspec",
        "spec: alpha\ntitle: A\nstatus: pending\nversion: 1\n\n\
         Targets\n  $s @file=x.go#Handler\n\n\
         Rule R1.basic [active $s]\n  Given a\n  Then x\n    MUST a: b\n\n\
         Invariant I1.single-source [pending]\n  | The single source of truth holds.\n",
    );
    let corpus = load_corpus(&proj);

    let got = mast_inspect::status("alpha", &corpus);
    assert!(
        got.pending_rule_ids.is_empty(),
        "no pending rules expected, got {:?}",
        got.pending_rule_ids
    );
    assert_eq!(
        got.pending_invariant_ids,
        vec!["I1.single-source".to_string()],
        "pending invariant must be surfaced"
    );
    assert!(
        !got.fully_implemented,
        "pending invariant must block full implementation"
    );
    assert!(
        !got.graduation_eligible,
        "pending invariant must block graduation eligibility"
    );
}

#[test]
fn status_active_invariant_unchanged() {
    let proj = TempProject::new();
    write_file(&proj.path, "x.go", "package x\nfunc Handler() {}\n");
    // All rules AND all invariants active on a pending spec -> fully implemented
    // and graduation eligible, exactly as before the invariant-surfacing change.
    write_file(
        &proj.path,
        "a.mspec",
        "spec: alpha\ntitle: A\nstatus: pending\nversion: 1\n\n\
         Targets\n  $s @file=x.go#Handler\n\n\
         Rule R1.basic [active $s]\n  Given a\n  Then x\n    MUST a: b\n\n\
         Invariant I1.single-source [active]\n  | The single source of truth holds.\n",
    );
    let corpus = load_corpus(&proj);

    let got = mast_inspect::status("alpha", &corpus);
    assert!(
        pending_invariants("alpha", &corpus).is_empty(),
        "no pending invariants expected"
    );
    assert!(
        got.pending_invariant_ids.is_empty(),
        "no pending invariant ids expected, got {:?}",
        got.pending_invariant_ids
    );
    assert!(got.fully_implemented, "want fully implemented");
    assert!(got.graduation_eligible, "want graduation eligible");
}

// ─── graduate ────────────────────────────────────────────────────────────────

#[test]
fn graduate_happy_path() {
    let proj = TempProject::new();
    write_file(&proj.path, "x.go", "package x\nfunc Handler() {}\n");
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: alpha\ntitle: A\nstatus: pending\nversion: 1\n\n\
         Targets\n  $s @file=x.go#Handler\n\nDefine\n  t: t\n\n\
         Rule R1 [pending]\n  Given {t}\n  Then x\n    MUST a: b\n",
    );
    let graph = mast_lint::link(&proj.path);
    let linked = graph.specs.get("alpha").expect("alpha not in graph");

    let mut anchors: HashMap<mast_lang_ast::RuleId, Vec<String>> = HashMap::new();
    anchors.insert(mast_lang_ast::RuleId::new(1), vec!["s".to_string()]);

    let res = graduate(linked, &anchors).expect("graduate failed");
    assert_eq!(res.spec_id, "alpha");
    assert!(
        res.canonical_text.contains("status: active"),
        "want 'status: active' in output:\n{}",
        res.canonical_text
    );
    assert!(
        res.canonical_text.contains("[active $s]"),
        "want '[active $s]' chip in output:\n{}",
        res.canonical_text
    );
    assert_eq!(res.graduated_ids, vec![mast_lang_ast::RuleId::new(1)]);
}

#[test]
fn graduate_missing_anchor_reported() {
    let proj = TempProject::new();
    write_file(&proj.path, "x.go", "package x\nfunc Handler() {}\n");
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: alpha\ntitle: A\nstatus: pending\nversion: 1\n\n\
         Targets\n  $s @file=x.go#Handler\n\nDefine\n  t: t\n\n\
         Rule R1 [pending]\n  Given {t}\n  Then x\n    MUST a: b\n",
    );
    let graph = mast_lint::link(&proj.path);
    let linked = graph.specs.get("alpha").expect("alpha not in graph");

    let anchors: HashMap<mast_lang_ast::RuleId, Vec<String>> = HashMap::new();
    let err = graduate(linked, &anchors).expect_err("want error when anchors missing");
    let msg = err.to_string();
    assert!(msg.contains("R1"), "want 'R1' in error: {}", msg);
}

#[test]
fn graduate_rejects_anchor_not_declared() {
    let proj = TempProject::new();
    write_file(&proj.path, "x.go", "package x\nfunc Handler() {}\n");
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: alpha\ntitle: A\nstatus: pending\nversion: 1\n\n\
         Targets\n  $s @file=x.go#Handler\n\nDefine\n  t: t\n\n\
         Rule R1 [pending]\n  Given {t}\n  Then x\n    MUST a: b\n",
    );
    let graph = mast_lint::link(&proj.path);
    let linked = graph.specs.get("alpha").expect("alpha not in graph");

    let mut anchors: HashMap<mast_lang_ast::RuleId, Vec<String>> = HashMap::new();
    anchors.insert(mast_lang_ast::RuleId::new(1), vec!["bogus".to_string()]);
    let err = graduate(linked, &anchors).expect_err("want error for undeclared anchor");
    let msg = err.to_string();
    assert!(msg.contains("bogus"), "want 'bogus' in error: {}", msg);
}

#[test]
fn graduate_skips_already_active_rule() {
    let proj = TempProject::new();
    write_file(
        &proj.path,
        "x.go",
        "package x\nfunc H1() {}\nfunc H2() {}\n",
    );
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: alpha\ntitle: A\nstatus: pending\nversion: 1\n\n\
         Targets\n  $s1 @file=x.go#H1\n  $s2 @file=x.go#H2\n\n\
         Define\n  t: t\n\n\
         Rule R1 [active $s1]\n  Given {t}\n  Then x\n    MUST a: b\n\n\
         Rule R2 [pending]\n  Given {t}\n  Then x\n    MUST a: b\n",
    );
    let graph = mast_lint::link(&proj.path);
    let linked = graph.specs.get("alpha").expect("alpha not in graph");

    let mut anchors: HashMap<mast_lang_ast::RuleId, Vec<String>> = HashMap::new();
    anchors.insert(mast_lang_ast::RuleId::new(2), vec!["s2".to_string()]);

    let res = graduate(linked, &anchors).expect("graduate failed");
    assert_eq!(res.graduated_ids, vec![mast_lang_ast::RuleId::new(2)]);
    assert!(
        res.canonical_text.contains("[active $s1]"),
        "want untouched R1 chip:\n{}",
        res.canonical_text
    );
    assert!(
        res.canonical_text.contains("[active $s2]"),
        "want graduated R2 chip:\n{}",
        res.canonical_text
    );
}

// ─── M26 typestate invariants ────────────────────────────────────────────────

// Sum-of-products discipline: only `TargetTouched` carries `target_path`.
// `SpecTouched` cannot, by construction.
#[test]
fn scope_entry_target_touched_has_target_path() {
    let e = ScopeEntry::TargetTouched {
        spec_id: mast_lang_ast::SpecId::from("foo"),
        spec_path: "specs/foo.mspec".to_string(),
        target_path: "src/handler.go".to_string(),
    };
    match &e {
        ScopeEntry::TargetTouched { target_path, .. } => {
            assert_eq!(target_path, "src/handler.go");
        }
        ScopeEntry::SpecTouched { .. } => panic!("constructed TargetTouched"),
    }
    assert_eq!(e.target_path(), Some("src/handler.go"));
    assert_eq!(e.reason(), Reason::TargetTouched);
}

#[test]
fn scope_entry_spec_touched_has_no_target_path() {
    let e = ScopeEntry::SpecTouched {
        spec_id: mast_lang_ast::SpecId::from("foo"),
        path: "specs/foo.mspec".to_string(),
    };
    match &e {
        ScopeEntry::SpecTouched { path, .. } => {
            // `SpecTouched` carries `path` and no `target_path`. Attempting
            // to access a `target_path` field is a compile error.
            assert_eq!(path, "specs/foo.mspec");
        }
        ScopeEntry::TargetTouched { .. } => panic!("constructed SpecTouched"),
    }
    assert_eq!(e.target_path(), None);
    assert_eq!(e.reason(), Reason::SpecTouched);
}

#[test]
fn scope_entry_serialize_byte_matches_legacy_flat_shape() {
    use serde_json::{json, to_value};
    // M26 byte-parity: post-M26 wire shape MUST equal Go's flat
    // jsonScopeEntry shape — `{spec_id, path, reason}`. The internal
    // `target_path` on `TargetTouched` is deliberately omitted.
    let e1 = ScopeEntry::SpecTouched {
        spec_id: mast_lang_ast::SpecId::from("alpha"),
        path: "specs/alpha.mspec".to_string(),
    };
    assert_eq!(
        to_value(&e1).unwrap(),
        json!({
            "spec_id": "alpha",
            "path": "specs/alpha.mspec",
            "reason": "spec-touched"
        })
    );
    let e2 = ScopeEntry::TargetTouched {
        spec_id: mast_lang_ast::SpecId::from("beta"),
        spec_path: "specs/beta.mspec".to_string(),
        target_path: "src/handler.go".to_string(),
    };
    assert_eq!(
        to_value(&e2).unwrap(),
        json!({
            "spec_id": "beta",
            "path": "specs/beta.mspec",
            "reason": "target-touched"
        })
    );
}

// ─── attachment_set (lang-march R15 explicit_wins / implicit_fallback) ─────────

/// A `.march` declaring the components the specs below resolve against.
const ARCH_MARCH: &str = "lang: march/1\n\
                          spec: arch\n\
                          title: Architecture fixture\n\
                          status: pending\n\
                          version: 1\n\
                          \n\
                          component UserService\n  \
                          port: list_users\n";

/// mast/3 Phase 4a: a spec declaring a `uses { component:X } from <domain>`
/// import resolves to that `<domain>.<Component>` in the attachment set, even
/// with no `{Component}` placeholder referencing it — the import IS the
/// attachment-scope declaration.
#[test]
fn attachment_set_uses_import_is_attachment() {
    let proj = TempProject::new();
    write_file(&proj.path, "arch.march", ARCH_MARCH);
    write_file(
        &proj.path,
        "feature-y.mspec",
        "lang: mast/2\n\
         spec: feature-y\n\
         title: Feature Y\n\
         status: pending\n\
         version: 1\n\
         \n\
         uses { component:UserService } from arch\n",
    );
    let corpus = load_corpus(&proj);

    let got = attachment_set(&corpus, "feature-y");
    assert_eq!(got, vec!["arch.UserService".to_string()]);
}

/// R15 `implicit_fallback`: a spec with no `attached_to:` header but an
/// implicit `{Component}` placeholder (bound via a `uses` statement to an L6
/// component) returns the resolved `<domain>.<component>` set.
#[test]
fn attachment_set_implicit_returns_resolved_components() {
    let proj = TempProject::new();
    write_file(&proj.path, "arch.march", ARCH_MARCH);
    write_file(
        &proj.path,
        "feature-impl.mspec",
        "lang: mast/2\n\
         spec: feature-impl\n\
         title: Feature Impl\n\
         status: pending\n\
         version: 1\n\
         \n\
         uses { component:UserService } from arch\n\
         \n\
         Define\n  \
         scope: a description\n\
         \n\
         Rule R1 [pending]\n  \
         Given a {UserService}\n  \
         Then it works\n    \
         MUST works: it works\n",
    );
    let corpus = load_corpus(&proj);

    let got = attachment_set(&corpus, "feature-impl");
    assert_eq!(got, vec!["arch.UserService".to_string()]);
}

/// Unknown spec IDs yield an empty set (the `unknown_id_safe` invariant).
#[test]
fn attachment_set_unknown_spec_is_empty() {
    let proj = TempProject::new();
    write_file(&proj.path, "arch.march", ARCH_MARCH);
    let corpus = load_corpus(&proj);

    assert!(attachment_set(&corpus, "nonexistent").is_empty());
}

// ─── PR5b: graduate participation for `Invariant I<n>` entries ─────────────────

#[test]
fn graduate_flips_new_invariant_entry_to_active() {
    let proj = TempProject::new();
    write_file(&proj.path, "x.go", "package x\nfunc Handler() {}\n");
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: alpha\ntitle: A\nstatus: active\nversion: 1\n\n\
         Targets\n  $s @file=x.go#Handler\n\nDefine\n  t: t\n\n\
         Rule R1 [active $s]\n  Given {t}\n  Then x\n    MUST a: b\n\n\
         Invariant I1.single-source [pending]\n  the store is the single source\n",
    );
    let graph = mast_lint::link(&proj.path);
    let linked = graph.specs.get("alpha").expect("alpha not in graph");

    let mut anchors: HashMap<mast_lang_ast::RuleId, Vec<String>> = HashMap::new();
    anchors.insert(mast_lang_ast::RuleId::new(1), vec!["s".to_string()]);

    let res = graduate(linked, &anchors).expect("graduate failed");
    assert!(
        res.canonical_text
            .contains("Invariant I1.single-source [active]"),
        "want graduated invariant chip in output:\n{}",
        res.canonical_text
    );
}

#[test]
fn graduate_leaves_already_active_invariant_untouched() {
    // An already-[active] invariant stays put; a [pending] sibling graduates.
    let proj = TempProject::new();
    write_file(&proj.path, "x.go", "package x\nfunc Handler() {}\n");
    write_file(
        &proj.path,
        "a.mspec",
        "lang: mast/2\nspec: alpha\ntitle: A\nstatus: active\nversion: 1\n\n\
         Targets\n  $s @file=x.go#Handler\n\nDefine\n  t: t\n\n\
         Rule R1 [active $s]\n  Given {t}\n  Then x\n    MUST a: b\n\n\
         Invariant I1.already [active]\n  prose\n\n\
         Invariant I2.fresh [pending]\n  prose\n",
    );
    let graph = mast_lint::link(&proj.path);
    let linked = graph.specs.get("alpha").expect("alpha not in graph");

    let anchors: HashMap<mast_lang_ast::RuleId, Vec<String>> = HashMap::new();
    let res = graduate(linked, &anchors).expect("graduate failed");
    assert!(
        res.canonical_text.contains("Invariant I1.already [active]"),
        "already-active invariant should be untouched:\n{}",
        res.canonical_text
    );
    assert!(
        res.canonical_text.contains("Invariant I2.fresh [active]"),
        "new invariant should graduate to active:\n{}",
        res.canonical_text
    );
}

// ─── format_text (Card 1.1b) ─────────────────────────────────────────────────

// A clean `.mspec` that parses without error. Indentation/spacing is
// deliberately non-canonical-free so the formatter has work to do.
const FT_MSPEC: &str = concat!(
    "lang: mast/2\n",
    "spec: ft-sample\n",
    "title: Format-text sample\n",
    "status: active\n",
    "version: 1\n",
    "\n",
    "Define\n",
    "  thing: a sample thing\n",
    "\n",
    "Rule R1 [pending]\n",
    "  Given a {thing}\n",
    "  Then it is handled\n",
    "    MUST handled: the thing is handled\n",
);

// A clean `.march` (L6 architecture) file. Mirrors the on-disk corpus
// `.march` surface (`specs/config.march`): a `spec:` header, then a
// `scanner` component with `port:` / `expose:` lines.
const FT_MARCH: &str = concat!(
    "spec: ft-arch\n",
    "title: Format-text arch sample\n",
    "status: pending\n",
    "version: 1\n",
    "roots: cfg/\n",
    "\n",
    "scanner Widget\n",
    "  port: load\n",
    "  expose: load\n",
);

// A clean `.mtypes` (L5 edge-type vocabulary) file. Mirrors the on-disk
// corpus `.mtypes` surface (`specs/arch.mtypes`): a `spec:` header, a
// `default-edge-type`, then an `EdgeTypes` block with one `edge-type`.
const FT_MTYPES: &str = concat!(
    "spec: ft-types\n",
    "title: Format-text types sample\n",
    "status: pending\n",
    "version: 1\n",
    "default-edge-type: Connects\n",
    "\n",
    "EdgeTypes\n",
    "  edge-type Connects\n",
    "    semantics: a generic dependency edge\n",
);

/// `format_text` is byte-identical to the underlying
/// `mast_lang_format::format_with_width` pipeline for the SAME `(text, kind,
/// width)` triple — across all three file kinds and at a configurable width,
/// over text that is NOT a corpus member.
fn assert_format_text_matches_pipeline(
    text: &str,
    kind: mast_inspect::FormatKind,
    file_kind: mast_lang_ast::FileKind,
    width: usize,
) {
    let buf = mast_lang_ast::AsciiBuffer::parse(text.to_string()).expect("ascii");
    let (ast, errs) = mast_lang_parser::parse_str(&buf, file_kind);
    assert!(errs.is_empty(), "fixture must parse clean: {errs:?}");
    let expected = mast_lang_format::format_with_width(&ast, width);

    let got = mast_inspect::format_text(text, kind, width).expect("format_text ok");
    assert_eq!(
        got, expected,
        "format_text output must be byte-identical to format_with_width for kind {kind:?} width {width}"
    );
}

#[test]
fn format_text_mspec_matches_pipeline_at_widths() {
    for width in [0usize, 80, 100] {
        assert_format_text_matches_pipeline(
            FT_MSPEC,
            mast_inspect::FormatKind::Mspec,
            mast_lang_ast::FileKind::Mspec,
            width,
        );
    }
}

#[test]
fn format_text_march_matches_pipeline_at_widths() {
    for width in [0usize, 80, 100] {
        assert_format_text_matches_pipeline(
            FT_MARCH,
            mast_inspect::FormatKind::March,
            mast_lang_ast::FileKind::March,
            width,
        );
    }
}

#[test]
fn format_text_mtypes_matches_pipeline_at_widths() {
    for width in [0usize, 80, 100] {
        assert_format_text_matches_pipeline(
            FT_MTYPES,
            mast_inspect::FormatKind::Mtypes,
            mast_lang_ast::FileKind::MarchTypes,
            width,
        );
    }
}

#[test]
fn format_text_handles_all_three_kinds_for_non_corpus_text() {
    // No corpus, no Corpus::load, no filesystem read — pure in-memory text.
    let m =
        mast_inspect::format_text(FT_MSPEC, mast_inspect::FormatKind::Mspec, 0).expect("mspec ok");
    assert!(m.contains("spec: ft-sample"), "got:\n{m}");
    let a =
        mast_inspect::format_text(FT_MARCH, mast_inspect::FormatKind::March, 0).expect("march ok");
    assert!(a.contains("spec: ft-arch"), "got:\n{a}");
    assert!(a.contains("scanner Widget"), "got:\n{a}");
    let t = mast_inspect::format_text(FT_MTYPES, mast_inspect::FormatKind::Mtypes, 0)
        .expect("mtypes ok");
    assert!(t.contains("spec: ft-types"), "got:\n{t}");
    assert!(t.contains("edge-type Connects"), "got:\n{t}");
}

#[test]
fn format_text_is_idempotent() {
    let once = mast_inspect::format_text(FT_MSPEC, mast_inspect::FormatKind::Mspec, 80)
        .expect("first pass");
    let twice =
        mast_inspect::format_text(&once, mast_inspect::FormatKind::Mspec, 80).expect("second pass");
    assert_eq!(once, twice, "format_text must be idempotent");
}

#[test]
fn format_text_rejects_unparseable_text() {
    // A garbage header that the parser rejects.
    let err = mast_inspect::format_text(
        "lang: mast/2\nnot a real header line\n",
        mast_inspect::FormatKind::Mspec,
        0,
    )
    .expect_err("garbage must not format");
    match err {
        mast_inspect::FormatTextError::Parse(_) => {}
        other => panic!("expected Parse error, got {other:?}"),
    }
}

// ─── format_rule_text (Card F2) ──────────────────────────────────────────────

// A clean `.mspec` carrying two rules so single-rule extraction is observable.
const FRT_MSPEC: &str = concat!(
    "lang: mast/2\n",
    "spec: frt-sample\n",
    "title: Format-rule-text sample\n",
    "status: active\n",
    "version: 1\n",
    "\n",
    "Define\n",
    "  thing: a sample thing\n",
    "\n",
    "Rule R1 [pending]\n",
    "  Given a {thing}\n",
    "  Then it is handled\n",
    "    MUST handled: the thing is handled\n",
    "\n",
    "Rule R2 [active]\n",
    "  Given another {thing}\n",
    "  Then it is also handled\n",
);

/// `format_rule_text` is byte-identical to `mast_lang_format::format_rule` for
/// the SAME parsed AST + rule id — over text that is NOT a corpus member.
fn assert_format_rule_text_matches_format_rule(text: &str, rule_id: u32) {
    let buf = mast_lang_ast::AsciiBuffer::parse(text.to_string()).expect("ascii");
    let (ast, errs) = mast_lang_parser::parse_str(&buf, mast_lang_ast::FileKind::Mspec);
    assert!(errs.is_empty(), "fixture must parse clean: {errs:?}");
    let expected = mast_lang_format::format_rule(&ast, mast_lang_ast::RuleId::new(rule_id))
        .expect("fixture must carry the rule");

    let got = mast_inspect::format_rule_text(text, rule_id).expect("format_rule_text ok");
    assert_eq!(
        got, expected,
        "format_rule_text output must be byte-identical to format_rule for rule R{rule_id}"
    );
}

#[test]
fn format_rule_text_matches_format_rule_for_each_rule() {
    assert_format_rule_text_matches_format_rule(FRT_MSPEC, 1);
    assert_format_rule_text_matches_format_rule(FRT_MSPEC, 2);
}

#[test]
fn format_rule_text_extracts_only_the_requested_rule() {
    // No corpus, no Corpus::load, no filesystem read — pure in-memory text.
    let r1 = mast_inspect::format_rule_text(FRT_MSPEC, 1).expect("R1 ok");
    assert!(r1.starts_with("Rule R1"), "got:\n{r1}");
    assert!(!r1.contains("Rule R2"), "R1 block must not bleed R2:\n{r1}");

    let r2 = mast_inspect::format_rule_text(FRT_MSPEC, 2).expect("R2 ok");
    assert!(r2.starts_with("Rule R2"), "got:\n{r2}");
    assert!(!r2.contains("Rule R1"), "R2 block must not bleed R1:\n{r2}");
}

#[test]
fn format_rule_text_rejects_unknown_rule_id() {
    let err = mast_inspect::format_rule_text(FRT_MSPEC, 99).expect_err("no R99");
    match err {
        mast_inspect::FormatRuleTextError::UnknownRule(99) => {}
        other => panic!("expected UnknownRule(99), got {other:?}"),
    }
}

#[test]
fn format_rule_text_rejects_unparseable_text() {
    let err = mast_inspect::format_rule_text("lang: mast/2\nnot a real header line\n", 1)
        .expect_err("garbage must not format");
    match err {
        mast_inspect::FormatRuleTextError::Parse(_) => {}
        other => panic!("expected Parse error, got {other:?}"),
    }
}

#[test]
fn format_rule_text_rejects_non_mspec_text() {
    // `.march` text has no rules; parsing it under Mspec yields no rule R1,
    // so the resolver rejects it via the UnknownRule arm (never panics).
    let err = mast_inspect::format_rule_text(FT_MARCH, 1).expect_err("march has no rules");
    match err {
        mast_inspect::FormatRuleTextError::UnknownRule(1)
        | mast_inspect::FormatRuleTextError::Parse(_) => {}
        other => panic!("expected UnknownRule(1) or Parse, got {other:?}"),
    }
}

// ─── inbound: used_by (uses importers) ────────────────────────────────────────

const IB_MTYPES: &str = "spec: types\ntitle: Vocab\nstatus: active\nversion: 1\ndefault-edge-type: Connects\n\nEdgeTypes\n  edge-type Connects\n    transport: in-process\n    direction: directed\n    description: in-process call\n";
const IB_PLATFORM_MARCH: &str = "spec: platform\ntitle: Platform\nstatus: active\nversion: 1\nroots: src/platform/\n\ncomponent Gateway\n";
const IB_WEB_MARCH: &str = "spec: web\ntitle: Web\nstatus: active\nversion: 1\nroots: src/web/\n\nuses { component:Gateway } from platform\n\ncomponent Frontend\n\nEdges\n  edge e1: Frontend -[Connects]-> Gateway\n";

#[test]
fn inbound_used_by_lists_uses_importers_for_a_domain() {
    let proj = TempProject::new();
    write_file(&proj.path, "types.mtypes", IB_MTYPES);
    write_file(&proj.path, "platform.march", IB_PLATFORM_MARCH);
    write_file(&proj.path, "web.march", IB_WEB_MARCH);
    let corpus = load_corpus(&proj);

    // platform's Gateway is imported by web → used_by carries (web, Gateway).
    let plat = mast_inspect::inbound("platform", &corpus);
    assert_eq!(plat.used_by.len(), 1, "one importer: {:?}", plat.used_by);
    assert_eq!(plat.used_by[0].importer_domain.as_str(), "web");
    assert_eq!(plat.used_by[0].component, "Gateway");
}

#[test]
fn inbound_used_by_empty_for_importer_and_unknown() {
    let proj = TempProject::new();
    write_file(&proj.path, "types.mtypes", IB_MTYPES);
    write_file(&proj.path, "platform.march", IB_PLATFORM_MARCH);
    write_file(&proj.path, "web.march", IB_WEB_MARCH);
    let corpus = load_corpus(&proj);

    // web imports FROM platform but nobody imports web → used_by empty.
    assert!(
        mast_inspect::inbound("web", &corpus).used_by.is_empty(),
        "web is used by nobody"
    );
    // Unknown / non-domain spec IDs are safe (empty).
    assert!(mast_inspect::inbound("no-such-spec", &corpus)
        .used_by
        .is_empty());
}

/// R2: lang/ast — field-for-field parity with Go's ast package.
///
/// Tests cover the three MUST constraints:
///   MUST types        — all named node types are pub and constructible
///   MUST spec-file-fields — SpecFile carries every required field
///   MUST direction    — Direction::In / Direction::Out match Go's constants
use mast_lang_ast::{
    BoundaryEntry, Constraint, DefineEntry, Dependency, Direction, ExportEntry, HeaderField,
    Lifecycle, OpenMarker, Pos, RefEntry, Rule, RuleSegment, SegmentKind, SpecFile,
    CORE_HEADER_KEYS,
};

// ── MUST types: all node types are pub and constructible ─────────────────────

#[test]
fn pos_default_is_zero() {
    let p = Pos::default();
    assert_eq!(p.line, 0);
    assert_eq!(p.col, 0);
}

#[test]
fn header_field_fields() {
    let hf = HeaderField {
        key: "lang".into(),
        value: "mast/2".to_string(),
        pos: Pos::default(),
        ..Default::default()
    };
    assert_eq!(hf.key, "lang");
    assert_eq!(hf.value, "mast/2");
}

#[test]
fn ref_entry_fields() {
    let r = RefEntry {
        symbol: "go_ast".into(),
        file_ref: "@file=lang/ast/ast.go#SpecFile".into(),
        method: "SpecFile".into(),
        pos: Pos { line: 1, col: 3 },
        ..Default::default()
    };
    assert_eq!(r.symbol, "go_ast");
    assert_eq!(r.method, "SpecFile");
}

#[test]
fn dependency_fields() {
    let d = Dependency {
        spec_id: "core".into(),
        min_version: 1,
        pos: Pos::default(),
        ..Default::default()
    };
    assert_eq!(d.spec_id, "core");
    assert_eq!(d.min_version, 1);
}

#[test]
fn export_entry_fields() {
    let e = ExportEntry {
        name: "port_wave".into(),
        pos: Pos::default(),
        ..Default::default()
    };
    assert_eq!(e.name, "port_wave");
}

#[test]
fn define_entry_fields() {
    let d = DefineEntry {
        name: "oracle".into(),
        value: "the Go mast binary".to_string(),
        pos: Pos::default(),
        multiline: false,
        ..Default::default()
    };
    assert_eq!(d.name, "oracle");
}

#[test]
fn boundary_entry_fields() {
    let b = BoundaryEntry {
        direction: Direction::In,
        text: "HTTP request".into(),
        pos: Pos::default(),
        multiline: false,
        ..Default::default()
    };
    assert_eq!(b.text, "HTTP request");
}

#[test]
fn rule_segment_kinds() {
    let text = RuleSegment::text("hello", 1);
    let ph = RuleSegment::placeholder("name", 0);
    assert_eq!(text.kind(), SegmentKind::Text);
    assert_eq!(ph.kind(), SegmentKind::Placeholder);

    // M26 sum-of-products invariant: variants carry only the data they use.
    // Pattern-match exposes shape; impossible-state (e.g. Placeholder with
    // text value) cannot be constructed.
    match &text {
        RuleSegment::Text { value, gap } => {
            assert_eq!(value, "hello");
            assert_eq!(*gap, 1);
        }
        other => panic!("expected text variant, got {:?}", other),
    }
    match &ph {
        RuleSegment::Placeholder { name, gap } => {
            assert_eq!(name, "name");
            assert_eq!(*gap, 0);
        }
        other => panic!("expected placeholder variant, got {:?}", other),
    }
}

#[test]
fn constraint_fields() {
    let c = Constraint {
        key: "kinds".into(),
        value: vec![RuleSegment::text("Type enum", 0)],
        normative: mast_lang_ast::Normative::Must,
        multiline: false,
        pos: Pos::default(),
        ..Default::default()
    };
    assert_eq!(c.normative, mast_lang_ast::Normative::Must);
    assert!(!c.multiline);
}

#[test]
fn open_marker_fields() {
    let m = OpenMarker {
        value: "tracking issue #42".to_string(),
        pos: Pos::default(),
    };
    assert_eq!(m.value, "tracking issue #42");
}

#[test]
fn rule_default_zero() {
    let r = Rule::default();
    assert_eq!(r.rule_id, 0);
    assert!(r.given.is_empty());
    assert!(r.then.is_empty());
    assert!(r.constraints.is_empty());
    assert!(r.open_markers.is_empty());
}

// ── MUST spec-file-fields ─────────────────────────────────────────────────────

#[test]
fn spec_file_carries_all_required_fields() {
    let sf = SpecFile {
        lang: "mast/2".into(),
        spec_id: "rust-rewrite".into(),
        spec_title: "Full-parity Rust port".into(),
        status: "draft".into(),
        version: Some(1),
        extends: None,
        header_fields: vec![],
        rules: vec![],
        references: vec![],
        uses: vec![],
        targets: vec![],
        deps: vec![],
        exports: vec![],
        exports_pos: None,
        defines: vec![],
        boundary: vec![],
        invariant_entries: vec![],
        compliance: vec![],
        lang_pos: Pos { line: 1, col: 1 },
        spec_id_pos: Pos { line: 2, col: 1 },
        status_pos: Pos { line: 3, col: 1 },
        version_pos: Pos { line: 4, col: 1 },
        references_pos: Pos::default(),
        targets_pos: Pos::default(),
        depends_pos: Pos::default(),
        define_pos: Pos::default(),
        boundary_pos: Pos::default(),
        tiers: None,
    };
    assert_eq!(sf.lang, "mast/2");
    assert_eq!(sf.spec_id, "rust-rewrite");
    assert_eq!(sf.version, Some(1));
    assert_eq!(sf.lang_pos.line, 1);
    assert_eq!(sf.spec_id_pos.line, 2);
}

#[test]
fn spec_file_default_is_empty() {
    let sf = SpecFile::default();
    assert!(sf.lang.is_empty());
    assert!(sf.rules.is_empty());
    assert!(sf.version.is_none());
    assert!(sf.extends.is_none());
    assert!(sf.exports_pos.is_none());
}

// ── MUST direction ────────────────────────────────────────────────────────────

#[test]
fn direction_in_variant() {
    let d = Direction::In;
    assert_eq!(d, Direction::In);
    assert_ne!(d, Direction::Out);
}

#[test]
fn direction_out_variant() {
    let d = Direction::Out;
    assert_eq!(d, Direction::Out);
    assert_ne!(d, Direction::In);
}

#[test]
fn direction_match_exhaustive() {
    for dir in [
        Direction::In,
        Direction::Out,
        Direction::Unknown("inbound".to_string()),
    ] {
        let s = match &dir {
            Direction::In => "in",
            Direction::Out => "out",
            Direction::Unknown(s) => s.as_str(),
        };
        assert!(!s.is_empty());
    }
}

// ── MUST partial-AST contract: Unknown(literal) preserves bad parser input ────

#[test]
fn direction_unknown_preserves_literal() {
    // `Direction::Unknown(literal)` is the parser's escape hatch for any
    // direction string other than `in`/`out`. The stored literal is what the
    // lint validator (`check_boundary_directions`) emits in the finding
    // message. Mirrors Go's `type Direction string` shape — see
    // synthesis-notes.md §8.1.
    let d = Direction::Unknown("inbound".to_string());
    assert_eq!(d.as_str(), "inbound");
    assert_ne!(d, Direction::In);
    assert_ne!(d, Direction::Out);
}

#[test]
fn direction_from_literal_dispatch() {
    assert_eq!(Direction::from_literal("in"), Direction::In);
    assert_eq!(Direction::from_literal("out"), Direction::Out);
    assert_eq!(
        Direction::from_literal("inbound"),
        Direction::Unknown("inbound".to_string())
    );
    assert_eq!(
        Direction::from_literal(""),
        Direction::Unknown(String::new())
    );
}

// ── Lifecycle (M6 / §8.1) ─────────────────────────────────────────────────────

#[test]
fn lifecycle_default_is_unset() {
    let lc = Lifecycle::default();
    assert_eq!(lc, Lifecycle::Unset);
    assert_eq!(lc.as_str(), "");
}

#[test]
fn lifecycle_known_variants_render_lowercase() {
    assert_eq!(Lifecycle::Active.as_str(), "active");
    assert_eq!(Lifecycle::Amended.as_str(), "amended");
    assert_eq!(Lifecycle::Draft.as_str(), "draft");
    assert_eq!(Lifecycle::Pending.as_str(), "pending");
    assert_eq!(Lifecycle::Queued.as_str(), "queued");
    assert_eq!(Lifecycle::Retired.as_str(), "retired");
}

#[test]
fn lifecycle_unknown_preserves_literal() {
    // Mirrors `direction_unknown_preserves_literal` from M1. The §8.1 contract:
    // the parser must produce a partial AST on invalid input, so the lint
    // validator (`check_header_fields` for spec status, `check_rule_status`
    // for rule status) needs the bad literal to emit a finding matching Go's
    // `validStatuses[s]`/`validRuleStatuses[s]` behavior.
    let lc = Lifecycle::Unknown("shipped".to_string());
    assert_eq!(lc.as_str(), "shipped");
    assert_ne!(lc, Lifecycle::Pending);
    assert_ne!(lc, Lifecycle::Active);
    assert!(!lc.is_known());
    assert!(Lifecycle::Active.is_known());
    assert!(Lifecycle::Unset.is_known()); // Unset is the legitimate empty case
}

#[test]
fn lifecycle_from_literal_dispatch() {
    assert_eq!(Lifecycle::from_literal(""), Lifecycle::Unset);
    assert_eq!(Lifecycle::from_literal("active"), Lifecycle::Active);
    assert_eq!(Lifecycle::from_literal("amended"), Lifecycle::Amended);
    assert_eq!(Lifecycle::from_literal("draft"), Lifecycle::Draft);
    assert_eq!(Lifecycle::from_literal("pending"), Lifecycle::Pending);
    assert_eq!(Lifecycle::from_literal("queued"), Lifecycle::Queued);
    assert_eq!(Lifecycle::from_literal("retired"), Lifecycle::Retired);
    assert_eq!(
        Lifecycle::from_literal("new"),
        Lifecycle::Unknown("new".to_string())
    );
    assert_eq!(
        Lifecycle::from_literal("WIP"),
        Lifecycle::Unknown("WIP".to_string())
    );
}

#[test]
fn lifecycle_queued_round_trips_through_literal_and_as_str() {
    // R3 (lint-per-file): `queued` is a first-class spec status alongside
    // `new`. The literal must round-trip through both halves of the
    // Display/from_literal pair so wire bytes and parser input agree.
    let lc = Lifecycle::from_literal("queued");
    assert_eq!(lc, Lifecycle::Queued);
    assert_eq!(lc.as_str(), "queued");
    assert_eq!(format!("{}", lc), "queued");
    assert!(lc.is_known());
}

#[test]
fn lifecycle_from_str_round_trip() {
    use std::str::FromStr;
    // FromStr is infallible — Unknown variant is the safety net.
    for s in &[
        "", "active", "amended", "draft", "pending", "queued", "retired", "weird",
    ] {
        let lc: Lifecycle = Lifecycle::from_str(s).expect("from_str is Infallible");
        // Display round-trips to the original string.
        assert_eq!(format!("{}", lc), *s, "round-trip on {:?}", s);
    }
}

#[test]
fn lifecycle_match_exhaustive_on_all_variants() {
    // Compile-time guarantee: any consumer of `Lifecycle` must handle the
    // `Unknown(_)` variant. This test enumerates every variant including
    // `Unknown` so a future variant addition fails to compile here.
    for lc in [
        Lifecycle::Unset,
        Lifecycle::Active,
        Lifecycle::Amended,
        Lifecycle::Draft,
        Lifecycle::Pending,
        Lifecycle::Queued,
        Lifecycle::Retired,
        Lifecycle::Unknown("foo".to_string()),
    ] {
        let s = match &lc {
            Lifecycle::Unset => "",
            Lifecycle::Active => "active",
            Lifecycle::Amended => "amended",
            Lifecycle::Draft => "draft",
            Lifecycle::Pending => "pending",
            Lifecycle::Queued => "queued",
            Lifecycle::Retired => "retired",
            Lifecycle::Unknown(s) => s.as_str(),
        };
        assert_eq!(s, lc.as_str());
    }
}

#[test]
fn lifecycle_into_from_string_and_str() {
    // Ergonomic conversions for callers that have a `String` or `&str`.
    let from_string: Lifecycle = "active".to_string().into();
    assert_eq!(from_string, Lifecycle::Active);
    let from_str: Lifecycle = "draft".into();
    assert_eq!(from_str, Lifecycle::Draft);
    let from_unknown: Lifecycle = "wip".into();
    assert_eq!(from_unknown, Lifecycle::Unknown("wip".to_string()));
}

// ── file_ref_path helper ──────────────────────────────────────────────────────

#[test]
fn file_ref_path_strips_hash_fragment() {
    assert_eq!(
        mast_lang_ast::file_ref_path("@file=lang/ast/ast.go#SpecFile"),
        "lang/ast/ast.go"
    );
}

#[test]
fn file_ref_path_strips_colon_fragment() {
    assert_eq!(
        mast_lang_ast::file_ref_path("@file=src/handler.go:HandleRequest"),
        "src/handler.go"
    );
}

#[test]
fn file_ref_path_bare_file() {
    assert_eq!(
        mast_lang_ast::file_ref_path("@file=grammar/spec.ebnf"),
        "grammar/spec.ebnf"
    );
}

#[test]
fn file_ref_path_strips_leading_dot_slash() {
    assert_eq!(
        mast_lang_ast::file_ref_path("@file=./AGENTS.md"),
        "AGENTS.md"
    );
    assert_eq!(
        mast_lang_ast::file_ref_path("@file=./lang/parser/lib.rs"),
        "lang/parser/lib.rs"
    );
}

#[test]
fn file_ref_path_strips_repeated_dot_slash() {
    assert_eq!(
        mast_lang_ast::file_ref_path("@file=././lint/lib.rs"),
        "lint/lib.rs"
    );
}

#[test]
fn file_ref_path_lone_dot_becomes_empty() {
    assert_eq!(mast_lang_ast::file_ref_path("@file=."), "");
    assert_eq!(mast_lang_ast::file_ref_path("@file=./"), "");
}

#[test]
fn file_ref_path_dot_slash_with_fragment() {
    // Fragment strip runs before dot-slash strip, but both should compose.
    assert_eq!(
        mast_lang_ast::file_ref_path("@file=./foo.rs#Symbol"),
        "foo.rs"
    );
    assert_eq!(
        mast_lang_ast::file_ref_path("@file=./foo.rs:Method"),
        "foo.rs"
    );
}

#[test]
fn file_ref_path_preserves_parent_segments() {
    // `..` must pass through so the linker's FileRefPath::TraversesUp
    // variant continues to reject it. We only canonicalize `./`, not `..`.
    assert_eq!(mast_lang_ast::file_ref_path("@file=../foo.rs"), "../foo.rs");
}

#[test]
fn file_ref_path_passthrough_without_prefix() {
    // Inputs without `@file=` (e.g., raw query prefixes) still get the
    // dot-slash and fragment normalization, so callers can feed prefixes
    // through this single function and get the canonical form back.
    assert_eq!(mast_lang_ast::file_ref_path("./lint/"), "lint/");
    assert_eq!(mast_lang_ast::file_ref_path("lint/"), "lint/");
    assert_eq!(mast_lang_ast::file_ref_path("."), "");
}

// ── is_core_header_key ────────────────────────────────────────────────────────

#[test]
fn core_header_keys_set() {
    for k in ["lang", "spec", "title", "status", "version", "extends"] {
        assert!(mast_lang_ast::is_core_header_key(k), "{k} should be core");
    }
    assert!(!mast_lang_ast::is_core_header_key("archetype"));
    assert!(!mast_lang_ast::is_core_header_key("milestone"));
}

#[test]
fn core_header_keys_slice_matches() {
    assert_eq!(
        CORE_HEADER_KEYS,
        &["lang", "spec", "title", "status", "version", "extends"]
    );
}

// ── M7 / synthesis-notes.md §1.1 + §2 Move 3 + §8.1 ────────────────────────
// SpecId / RuleId newtypes — permissive constructor + ergonomic Borrow<str>.

#[test]
fn spec_id_accepts_invalid_literal() {
    // §8.1: the constructor MUST accept any String. Validation is lint-time,
    // not parse-time. Mirrors the Direction::Unknown / Lifecycle::Unknown
    // permissive contract.
    let bad = mast_lang_ast::SpecId::from("invalid spec id with spaces");
    assert_eq!(bad.as_str(), "invalid spec id with spaces");

    let weird = mast_lang_ast::SpecId::from("UPPERCASE_AND_!@#");
    assert_eq!(weird.as_str(), "UPPERCASE_AND_!@#");

    let empty = mast_lang_ast::SpecId::default();
    assert!(empty.is_empty());
    assert_eq!(empty.as_str(), "");
}

#[test]
fn spec_id_display_and_fromstr_round_trip() {
    let id = mast_lang_ast::SpecId::new("my-spec");
    assert_eq!(format!("{id}"), "my-spec");

    let from_str: mast_lang_ast::SpecId = "another-spec".parse().unwrap();
    assert_eq!(from_str.as_str(), "another-spec");

    // FromStr on SpecId is infallible (Err = Infallible).
    let any: Result<mast_lang_ast::SpecId, _> = "literal-anything 123 !@#".parse();
    assert!(any.is_ok());
}

#[test]
fn spec_id_borrow_enables_str_keyed_lookup() {
    // The Borrow<str> impl is the ergonomic load-bearing trick: it lets
    // HashMap<SpecId, V>::get(&str) work without allocating a fresh SpecId
    // for every lookup.
    use std::collections::HashMap;
    let mut m: HashMap<mast_lang_ast::SpecId, u32> = HashMap::new();
    m.insert(mast_lang_ast::SpecId::from("alpha"), 1);
    m.insert(mast_lang_ast::SpecId::from("beta"), 2);

    // Lookup with &str — would not compile without `impl Borrow<str> for SpecId`.
    assert_eq!(m.get("alpha"), Some(&1));
    assert_eq!(m.get("beta"), Some(&2));
    assert_eq!(m.get("missing"), None);
}

#[test]
fn rule_id_accepts_any_u32_and_compiles_separately_from_min_version() {
    // §8.1: RuleId is permissive — accepts any u32. Numeric validation
    // ("must be positive") lives in `check_rule_ids`, not at construction.
    let zero = mast_lang_ast::RuleId::new(0);
    let big = mast_lang_ast::RuleId::new(u32::MAX);
    assert_eq!(zero.get(), 0);
    assert_eq!(big.get(), u32::MAX);

    // Argument-swap protection: RuleId and `min_version: u32` are now
    // distinct types. The compiler rejects passing min_version where a
    // RuleId is expected. We can't test compile-fail without trybuild, so
    // assert the runtime equivalence is structural-only.
    let rule_id = mast_lang_ast::RuleId::new(7);
    let min_version: u32 = 7;
    assert_eq!(rule_id.get(), min_version);
    // `rule_id == min_version` works because of `impl PartialEq<u32>`.
    assert_eq!(rule_id, 7u32);
}

#[test]
fn rule_id_fromstr_parses_integer_or_errors() {
    let ok: mast_lang_ast::RuleId = "42".parse().unwrap();
    assert_eq!(ok.get(), 42);

    // Unlike SpecId, RuleId's FromStr is fallible — the underlying integer
    // parse can fail. Matches `u32::from_str` semantics directly.
    let err: Result<mast_lang_ast::RuleId, _> = "not a number".parse();
    assert!(err.is_err());
}

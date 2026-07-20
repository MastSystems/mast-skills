//! `lang-march` Task 2.4: regression tests for the `.march` and `.mtypes`
//! body productions (R4 `parses_components` / `parses_edges_block`, R6
//! component declaration shape, R7 `Edges` block, R8 ARROW token wiring,
//! R9 `EdgeTypes` block).
//!
//! The shared front-end is exercised by `parse_tokens_test.rs`; this file
//! focuses on the body-only productions that fork on `FileKind`.

use mast_lang_ast::{AsciiBuffer, Ast, FileKind};
use mast_lang_lexer::Lexer;
use mast_lang_parser::parse_tokens;

fn parse_march(input: &str) -> (mast_lang_ast::MarchFile, Vec<mast_lang_parser::ParseError>) {
    let buf = AsciiBuffer::parse(input.to_string()).expect("test fixture is ASCII");
    let mut tokens = Lexer::new(&buf);
    let (ast, errs) = parse_tokens(&mut tokens, FileKind::March);
    let march = match ast {
        Ast::March(m) => m,
        other => panic!("expected Ast::March, got kind {:?}", other.kind()),
    };
    (march, errs)
}

fn parse_mtypes(input: &str) -> (mast_lang_ast::MtypesFile, Vec<mast_lang_parser::ParseError>) {
    let buf = AsciiBuffer::parse(input.to_string()).expect("test fixture is ASCII");
    let mut tokens = Lexer::new(&buf);
    let (ast, errs) = parse_tokens(&mut tokens, FileKind::MarchTypes);
    let mtypes = match ast {
        Ast::MarchTypes(m) => m,
        other => panic!("expected Ast::MarchTypes, got kind {:?}", other.kind()),
    };
    (mtypes, errs)
}

const MARCH_HEADER: &str = "lang: march/1
spec: foo
title: x
status: pending
version: 1
";

const MTYPES_HEADER: &str = "lang: march-types/1
spec: edges
title: x
status: pending
version: 1
";

// ── R6: component declarations ──────────────────────────────────────────────

#[test]
fn component_minimal_with_empty_edges_block() {
    let input = format!("{}\ncomponent Web\n\nEdges\n", MARCH_HEADER);
    let (march, errs) = parse_march(&input);
    assert!(errs.is_empty(), "unexpected errors: {:?}", errs);
    assert_eq!(march.components.len(), 1, "one component expected");
    assert_eq!(march.components[0].name, "Web");
    assert_eq!(march.components[0].component_kind.as_str(), "component");
    assert!(march.components[0].component_type.is_none());
    assert!(march.components[0].extends.is_none());
    assert!(march.components[0].ports.is_empty());
    assert!(march.components[0].exposes.is_empty());
    assert!(march.components[0].composes.is_empty());
    assert!(
        march.edges.is_empty(),
        "empty Edges block yields zero edges"
    );
}

#[test]
fn component_with_kind_keyword_and_extends_clause() {
    let input = format!("{}\nrepository Web extends BaseComponent\n", MARCH_HEADER);
    let (march, errs) = parse_march(&input);
    assert!(errs.is_empty(), "unexpected errors: {:?}", errs);
    assert_eq!(march.components.len(), 1);
    let c = &march.components[0];
    assert_eq!(c.name, "Web");
    assert_eq!(c.component_kind.as_str(), "repository");
    assert!(c.component_type.is_none());
    assert_eq!(c.extends.as_deref(), Some("BaseComponent"));
}

#[test]
fn component_type_suffix_is_parse_error() {
    // march-typing removes the `: TypeName` suffix; kind belongs in keyword
    // position.
    let input = format!(
        "{}\ncomponent Web : HttpService extends BaseComponent\n",
        MARCH_HEADER
    );
    let (_march, errs) = parse_march(&input);
    assert!(!errs.is_empty(), "type suffix should be a parse error");
}

#[test]
fn component_unknown_attribute_is_teaching_parse_error() {
    // Bug-2 regression (M1 finding): `description:` (or any key outside the
    // closed `port` / `expose` / `composes` set) has no home in the
    // `Component` AST node, so pre-fix the parser silently dropped the line
    // — `spec write` + `spec read` lost data with no diagnostic. The parser
    // must now emit a teaching error naming the supported attribute set,
    // while still producing the partial AST (known attrs kept) per R1.
    let input = format!(
        "{}\nservice Analytics\n  description: aggregates usage events into daily rollups\n  port: ingest\n",
        MARCH_HEADER
    );
    let (march, errs) = parse_march(&input);
    assert_eq!(errs.len(), 1, "exactly one teaching error: {:?}", errs);
    let msg = errs[0].to_string();
    assert!(
        msg.contains("unknown key \"description\""),
        "error names the offending key, got: {msg}"
    );
    assert!(
        msg.contains("`port:`") && msg.contains("`expose:`") && msg.contains("`composes:`"),
        "error teaches the supported attribute set, got: {msg}"
    );
    // Partial AST: the component and its known attributes survive.
    assert_eq!(march.components.len(), 1);
    assert_eq!(march.components[0].name, "Analytics");
    assert_eq!(march.components[0].ports, vec!["ingest".to_string()]);
}

#[test]
fn component_port_lines_accumulate() {
    // R6 `port_attribute`: multiple `port:` lines append to `ports`.
    let input = format!(
        "{}\ncomponent Web\n  port: req\n  port: resp\n",
        MARCH_HEADER
    );
    let (march, errs) = parse_march(&input);
    assert!(errs.is_empty(), "unexpected errors: {:?}", errs);
    assert_eq!(march.components.len(), 1);
    assert_eq!(
        march.components[0].ports,
        vec!["req".to_string(), "resp".to_string()]
    );
}

#[test]
fn component_expose_lines_accumulate() {
    // R6 `expose_attribute`: `expose: <component>.<port>` stored verbatim.
    let input = format!(
        "{}\ncomponent Web\n  expose: Other.port_name\n",
        MARCH_HEADER
    );
    let (march, errs) = parse_march(&input);
    assert!(errs.is_empty(), "unexpected errors: {:?}", errs);
    assert_eq!(
        march.components[0].exposes,
        vec!["Other.port_name".to_string()]
    );
}

#[test]
fn component_composes_attribute_parses() {
    let input = format!(
        "{}\ncomponent Web\n  composes: RateLimiter, AuthMiddleware\n",
        MARCH_HEADER
    );
    let (march, errs) = parse_march(&input);
    assert!(errs.is_empty(), "unexpected errors: {:?}", errs);
    let refs: Vec<&str> = march.components[0]
        .composes
        .iter()
        .map(|r| r.as_str())
        .collect();
    assert_eq!(refs, vec!["RateLimiter", "AuthMiddleware"]);
}

// ── R7: Edges block ─────────────────────────────────────────────────────────

#[test]
fn edge_with_named_type_parses() {
    // R7: `edge <id>: <from> -[Type]-> <to>` with a single edge-type name.
    let input = format!(
        "{}\ncomponent Web\ncomponent Db\nEdges\n  edge e1: Web -[HTTP]-> Db\n",
        MARCH_HEADER
    );
    let (march, errs) = parse_march(&input);
    assert!(errs.is_empty(), "unexpected errors: {:?}", errs);
    assert_eq!(march.edges.len(), 1);
    let e = &march.edges[0];
    assert_eq!(e.id, "e1");
    assert_eq!(e.from, "Web");
    assert_eq!(e.to, "Db");
    assert_eq!(e.edge_type.as_deref(), Some("HTTP"));
}

#[test]
fn edge_with_empty_brackets_parses_as_none_type() {
    // R7 `empty_bracket_requires_default`: `-[]->` parses with
    // `edge_type: None`; default-edge-type resolution is the linker's job.
    let input = format!("{}\nEdges\n  edge e2: A -[]-> B\n", MARCH_HEADER);
    let (march, errs) = parse_march(&input);
    assert!(errs.is_empty(), "unexpected errors: {:?}", errs);
    assert_eq!(march.edges.len(), 1);
    assert_eq!(march.edges[0].edge_type, None);
}

#[test]
fn edge_missing_id_is_parse_error() {
    // R7 `required_edge_id`: a line without `edge <id>:` is rejected.
    let input = format!("{}\nEdges\n  A -[HTTP]-> B\n", MARCH_HEADER);
    let (_march, errs) = parse_march(&input);
    assert!(!errs.is_empty(), "missing edge id should be a parse error");
}

#[test]
fn edge_bidirectional_arrow_is_parse_error() {
    // R7 `NOT bidirectional`: `<-[..]->` is rejected in v1.
    let input = format!("{}\nEdges\n  edge e3: A <-[HTTP]-> B\n", MARCH_HEADER);
    let (_march, errs) = parse_march(&input);
    assert!(
        !errs.is_empty(),
        "bidirectional arrow should be a parse error"
    );
}

#[test]
fn edge_multi_name_bracket_is_parse_error() {
    // R7 `single_name_or_empty`: multi-name space-separated chains are
    // rejected.
    let input = format!("{}\nEdges\n  edge e4: A -[X Y]-> B\n", MARCH_HEADER);
    let (_march, errs) = parse_march(&input);
    assert!(
        !errs.is_empty(),
        "multi-name bracket should be a parse error"
    );
}

// ── R23: edge proof / note (issue #53) ──────────────────────────────────────

#[test]
fn edge_with_file_ref_proof_parses() {
    // R23 `edge_proof`: trailing `@file=...` proof is captured as
    // `EdgeProof::FileRef`.
    let input = format!(
        "{}\nEdges\n  edge e1: A -[T]-> B @file=lint/src/lib.rs#run_lint\n",
        MARCH_HEADER
    );
    let (march, errs) = parse_march(&input);
    assert!(errs.is_empty(), "unexpected errors: {:?}", errs);
    assert_eq!(march.edges.len(), 1);
    let e = &march.edges[0];
    match &e.proof {
        Some(mast_lang_ast::EdgeProof::FileRef(s)) => {
            assert_eq!(s, "@file=lint/src/lib.rs#run_lint")
        }
        other => panic!("expected EdgeProof::FileRef, got {:?}", other),
    }
}

#[test]
fn edge_with_note_parses() {
    // R23 `edge_proof`: trailing `note: <text>` justification is captured
    // as `EdgeProof::Note`.
    let input = format!(
        "{}\nEdges\n  edge e1: A -[T]-> B note: real but outside the codebase\n",
        MARCH_HEADER
    );
    let (march, errs) = parse_march(&input);
    assert!(errs.is_empty(), "unexpected errors: {:?}", errs);
    assert_eq!(march.edges.len(), 1);
    let e = &march.edges[0];
    match &e.proof {
        Some(mast_lang_ast::EdgeProof::Note(text)) => {
            assert_eq!(text, "real but outside the codebase")
        }
        other => panic!("expected EdgeProof::Note, got {:?}", other),
    }
}

#[test]
fn edge_without_proof_parses_unproven() {
    // R23 `edge_proof`: `proof: None` — the parser accepts the structurally
    // valid edge and the linter emits `edge-unproven`.
    let input = format!("{}\nEdges\n  edge e1: A -[T]-> B\n", MARCH_HEADER);
    let (march, errs) = parse_march(&input);
    assert!(errs.is_empty(), "unexpected errors: {:?}", errs);
    assert_eq!(march.edges.len(), 1);
    let e = &march.edges[0];
    assert!(e.proof.is_none());
}

#[test]
fn edge_with_empty_note_is_parse_error() {
    // R23 `edge_proof`: `note:` MUST have a non-empty value.
    let input = format!("{}\nEdges\n  edge e1: A -[T]-> B note:\n", MARCH_HEADER);
    let (_march, errs) = parse_march(&input);
    assert!(!errs.is_empty(), "empty note: should be a parse error");
}

// ── mast/3 PR13: edge-debt annotations (`!<type>[(status)]`) ────────────────

#[test]
fn edge_with_debt_type_and_status_and_reason_parses() {
    // `!dep-inversion(pending)` after a `@file=` proof, plus a `reason:`
    // continuation at the body indent, parses into the EdgeDebt AST shape.
    let input = format!(
        "{}\nEdges\n  edge e5: Lint -[Imports]-> Parser @file=lint/src/lib.rs !dep-inversion(pending)\n    reason: Lint imports Parser against the intended flow\n",
        MARCH_HEADER
    );
    let (march, errs) = parse_march(&input);
    assert!(errs.is_empty(), "unexpected errors: {:?}", errs);
    assert_eq!(march.edges.len(), 1);
    let e = &march.edges[0];
    assert_eq!(e.debt.len(), 1);
    assert_eq!(e.debt[0].kind, mast_lang_ast::DebtType::DepInversion);
    assert_eq!(e.debt[0].status, mast_lang_ast::DebtStatus::Pending);
    assert_eq!(
        e.reason.as_deref(),
        Some("Lint imports Parser against the intended flow")
    );
}

#[test]
fn edge_debt_defaults_status_to_ack_when_parens_omitted() {
    // `!bypass` without parens defaults the status to `ack`.
    let input = format!(
        "{}\nEdges\n  edge e6: Store -[Reads]-> Config !bypass\n",
        MARCH_HEADER
    );
    let (march, errs) = parse_march(&input);
    assert!(errs.is_empty(), "unexpected errors: {:?}", errs);
    assert_eq!(march.edges.len(), 1);
    let e = &march.edges[0];
    assert_eq!(e.debt.len(), 1);
    assert_eq!(e.debt[0].kind, mast_lang_ast::DebtType::Bypass);
    assert_eq!(e.debt[0].status, mast_lang_ast::DebtStatus::Ack);
    assert!(e.reason.is_none());
}

#[test]
fn edge_with_note_proof_then_debt_parses() {
    // The spec example: `note:...` proof followed by `!bypass(pending)`. The
    // note text must stop at the `!`, not swallow the debt token.
    let input = format!(
        "{}\nEdges\n  edge e6: Store -[Reads]-> Config note: fallback path !bypass(pending)\n",
        MARCH_HEADER
    );
    let (march, errs) = parse_march(&input);
    assert!(errs.is_empty(), "unexpected errors: {:?}", errs);
    assert_eq!(march.edges.len(), 1);
    let e = &march.edges[0];
    match &e.proof {
        Some(mast_lang_ast::EdgeProof::Note(t)) => assert_eq!(t, "fallback path"),
        other => panic!("expected EdgeProof::Note, got {:?}", other),
    }
    assert_eq!(e.debt.len(), 1);
    assert_eq!(e.debt[0].kind, mast_lang_ast::DebtType::Bypass);
    assert_eq!(e.debt[0].status, mast_lang_ast::DebtStatus::Pending);
}

#[test]
fn edge_with_multiple_debt_tokens_parses() {
    let input = format!(
        "{}\nEdges\n  edge e7: A -[T]-> B !bypass !dup-path(resolved)\n",
        MARCH_HEADER
    );
    let (march, errs) = parse_march(&input);
    assert!(errs.is_empty(), "unexpected errors: {:?}", errs);
    let e = &march.edges[0];
    assert_eq!(e.debt.len(), 2);
    assert_eq!(e.debt[0].kind, mast_lang_ast::DebtType::Bypass);
    assert_eq!(e.debt[1].kind, mast_lang_ast::DebtType::DupPath);
    assert_eq!(e.debt[1].status, mast_lang_ast::DebtStatus::Resolved);
}

#[test]
fn edge_with_unknown_debt_token_parses_permissively() {
    // Parser stays permissive: an out-of-vocab `!frobnicate` is preserved in
    // `DebtType::Unknown` for the linter to reject, not a parse error.
    let input = format!(
        "{}\nEdges\n  edge e8: A -[T]-> B !frobnicate\n",
        MARCH_HEADER
    );
    let (march, errs) = parse_march(&input);
    assert!(errs.is_empty(), "unexpected parse errors: {:?}", errs);
    let e = &march.edges[0];
    assert_eq!(e.debt.len(), 1);
    assert_eq!(
        e.debt[0].kind,
        mast_lang_ast::DebtType::Unknown("frobnicate".to_string())
    );
}

// ── R24: uses { kind:name, ... } from <spec-id> ─────────────────────────────

#[test]
fn uses_statement_parses_in_march() {
    let input = format!(
        "{}\nuses {{ component:Schema, edge:e1 }} from lint\n",
        MARCH_HEADER
    );
    let (march, errs) = parse_march(&input);
    assert!(errs.is_empty(), "unexpected errors: {:?}", errs);
    assert_eq!(march.uses.len(), 1);
    let u = &march.uses[0];
    assert_eq!(u.from, "lint");
    assert_eq!(u.entries.len(), 2);
    assert_eq!(u.entries[0].kind, mast_lang_ast::UsesKind::Component);
    assert_eq!(u.entries[0].name, "Schema");
    assert_eq!(u.entries[1].kind, mast_lang_ast::UsesKind::Edge);
    assert_eq!(u.entries[1].name, "e1");
}

#[test]
fn multiple_uses_statements_parse() {
    let input = format!(
        "{}\nuses {{ component:Schema }} from lint\nuses {{ component:Linker }} from lint\n",
        MARCH_HEADER
    );
    let (march, errs) = parse_march(&input);
    assert!(errs.is_empty(), "unexpected errors: {:?}", errs);
    assert_eq!(march.uses.len(), 2);
}

#[test]
fn uses_without_from_is_parse_error() {
    let input = format!("{}\nuses {{ component:X }}\n", MARCH_HEADER);
    let (_march, errs) = parse_march(&input);
    assert!(!errs.is_empty(), "missing `from` should be a parse error");
}

// ── R9: EdgeTypes block ─────────────────────────────────────────────────────

#[test]
fn edge_types_block_minimal_parses() {
    // R9 `edge_types_block`: one `edge-type HTTP` entry with one attribute.
    let input = format!(
        "{}\nEdgeTypes\n  edge-type HTTP\n    transport: tcp\n",
        MTYPES_HEADER
    );
    let (mtypes, errs) = parse_mtypes(&input);
    assert!(errs.is_empty(), "unexpected errors: {:?}", errs);
    assert_eq!(mtypes.edge_types.len(), 1);
    let et = &mtypes.edge_types[0];
    assert_eq!(et.name, "HTTP");
    assert_eq!(et.attrs, vec![("transport".to_string(), "tcp".to_string())]);
}

#[test]
fn edge_types_two_entries_parse_in_order() {
    let input = format!(
        "{}\nEdgeTypes\n  edge-type HTTP\n    transport: tcp\n  edge-type GRPC\n    transport: tcp\n    framing: http2\n",
        MTYPES_HEADER
    );
    let (mtypes, errs) = parse_mtypes(&input);
    assert!(errs.is_empty(), "unexpected errors: {:?}", errs);
    assert_eq!(mtypes.edge_types.len(), 2);
    assert_eq!(mtypes.edge_types[0].name, "HTTP");
    assert_eq!(mtypes.edge_types[0].attrs.len(), 1);
    assert_eq!(mtypes.edge_types[1].name, "GRPC");
    assert_eq!(mtypes.edge_types[1].attrs.len(), 2);
    assert_eq!(
        mtypes.edge_types[1].attrs[1],
        ("framing".to_string(), "http2".to_string())
    );
}

#[test]
fn component_types_block_minimal_parses() {
    let input = format!(
        "{}\nComponentTypes\n  component-type repository\n    description: owns durable data\n",
        MTYPES_HEADER
    );
    let (mtypes, errs) = parse_mtypes(&input);
    assert!(errs.is_empty(), "unexpected errors: {:?}", errs);
    assert_eq!(mtypes.component_types.len(), 1);
    let ct = &mtypes.component_types[0];
    assert_eq!(ct.name.as_str(), "repository");
    assert_eq!(
        ct.attrs,
        vec![("description".to_string(), "owns durable data".to_string())]
    );
}

#[test]
fn edge_types_and_component_types_parse_in_order() {
    let input = format!(
        "{}\nEdgeTypes\n  edge-type HTTP\n    transport: tcp\n\nComponentTypes\n  component-type gateway\n    description: crosses a boundary\n",
        MTYPES_HEADER
    );
    let (mtypes, errs) = parse_mtypes(&input);
    assert!(errs.is_empty(), "unexpected errors: {:?}", errs);
    assert_eq!(mtypes.edge_types.len(), 1);
    assert_eq!(mtypes.component_types.len(), 1);
    assert_eq!(mtypes.component_types[0].name.as_str(), "gateway");
}

#[test]
fn edge_mixins_block_is_parse_error() {
    // R9 `NOT edge_mixins_block`: `EdgeMixins` is rejected in v1.
    let input = format!("{}\nEdgeMixins\n", MTYPES_HEADER);
    let (_mtypes, errs) = parse_mtypes(&input);
    assert!(!errs.is_empty(), "EdgeMixins block should be a parse error");
}

#[test]
fn default_edge_type_header_field_surfaces_in_header_fields() {
    // R9 `default_edge_type_field`: the `default-edge-type:` header field is
    // OPTIONAL. The header machinery accepts arbitrary `<key>: <value>`
    // pairs; the value lands in `MtypesFile.header_fields`.
    let input = "lang: march-types/1
spec: edges
title: x
status: pending
version: 1
default-edge-type: HTTP

EdgeTypes
  edge-type HTTP
    transport: tcp
";
    let (mtypes, errs) = parse_mtypes(input);
    assert!(errs.is_empty(), "unexpected errors: {:?}", errs);
    let found = mtypes
        .header_fields
        .iter()
        .find(|f| f.key == "default-edge-type");
    assert!(
        found.is_some(),
        "default-edge-type field must surface in header_fields: {:?}",
        mtypes.header_fields
    );
    assert_eq!(found.unwrap().value, "HTTP");
}

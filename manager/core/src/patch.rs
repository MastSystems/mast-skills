#![forbid(unsafe_code)]

use thiserror::Error;

// Re-export the typed AST values a `Patch` is built from so callers (the serve
// `patchSpec` resolver) can construct patches without a direct dependency edge
// on `mast-lang-ast` (build-topology: serve depends on manager, not lang).
pub use mast_lang_ast::{
    Direction as PatchDirection, Lifecycle as PatchLifecycle, RuleId as PatchRuleId,
};

// P2-T9 (intentional build-topology amendment to the *re-export contract*, NOT the
// dependency graph): the mask resolvers in `mast-schema-write` must NAME the parent AST
// node (`SpecFile`) and the leaf bodies the parse helpers return (`Rule`, `BoundaryEntry`)
// to write `impl MaskField<SpecFile>` and the upsert/remove closures.  The write crate's
// import allowlist (`build-topology` `allowed_schema_write_imports`) stays exactly
// `{mast-schema-export, mast-manager-core}` — no new `mast-lang-ast` edge — so these reach
// the schema tree the same way `PatchDirection`/`PatchRuleId` already do: re-exported here.
// Names are kept plain (no `Patch*` prefix) because they are carried as `MaskField`
// parent/leaf types, not as `Patch` constructor arguments.  This file ALSO uses these
// names internally (the `Patch` ADT, the `apply_*` helpers, the parse fns).
pub use mast_lang_ast::{BoundaryEntry, Direction, HeaderField, Rule, RuleId, SpecFile};

// P2-T10: re-export InvariantId so the mask resolvers can reference it without
// a direct mast-lang-ast dep (same build-topology rationale as above).
// Also re-export the compliance ADT types so ComplianceField in schema-write
// can pattern-match on the existing block state for the forward-only ratchet check.
pub use mast_lang_ast::InvariantId as PatchInvariantId;
pub use mast_lang_ast::{ComplianceAttr, ComplianceBlock, MspecCert};

// P2-T11: re-export Invariant and DefineEntry so the mask's keyed-leaf
// collections for invariants/defines can name the leaf body types without
// a direct mast-lang-ast edge from schema-write.
pub use mast_lang_ast::{DefineEntry, Invariant};

// P5-T3: re-export MarchFile/MtypesFile and their body element types so
// the schema-write mask registries for MarchPatchInput/MtypesPatchInput can
// name the parent and leaf types without a direct mast-lang-ast edge from
// schema-write (same build-topology rationale as the SpecFile re-exports).
pub use mast_lang_ast::{
    Component, ComponentKind, ComponentTypeDecl, EdgeDecl, EdgeTypeDecl, MarchFile, MtypesFile,
};

// Narrow-waist relocation: `Patch`, `PatchError`, and the pure `apply_*`
// mutation helpers (`apply_rule_add`/`apply_rule_update`/`apply_rule_remove`,
// `upsert_header_field`, `validate_header_set`, `maybe_flip_spec_status`) now
// live in `mast-lang-ast` (`mast_lang_ast::patch`) because they depend only on
// lang-ast value types. They are re-exported here so existing importers
// (`mast-schema-write`, the `mast-cli` patch surface, this crate's `write.rs`
// and `pipeline.rs` via `crate::patch::{...}`) keep working through the same
// path. The `apply_*` helpers stay `pub` so the `mast-schema-write` rule
// resolver can delegate to these existence-checked helpers directly, keeping
// existence checks in ONE place (I4 DRY).
pub use mast_lang_ast::patch::{
    apply_rule_add, apply_rule_remove, apply_rule_update, maybe_flip_spec_status,
    upsert_header_field, validate_header_set, Patch, PatchError,
};

/// Error parsing a single rule or boundary entry from source text into the
/// typed payload a `Patch` carries. Used by text-driven constructors (the CLI
/// stdin path and the serve `patchSpec` resolver) so neither caller needs a
/// direct dependency on the lang parser.
#[derive(Debug, Error)]
pub enum PatchParseError {
    #[error("non-ascii-content: {0}")]
    NonAscii(String),
    #[error("parse: {0}")]
    Parse(String),
    #[error("input MUST contain exactly one {expected} (got {got})")]
    WrongCount { expected: &'static str, got: usize },
}

/// Parse exactly one `Rule` from source text (mirrors the CLI
/// `parse_stdin_rule` contract). Carries no I/O — the caller supplies the text.
///
/// Returns a targeted [`PatchParseError::Parse`] if the text smuggles header
/// fields or a spec-id alongside the rule (e.g. `"title: x\nRule R1 ..."`),
/// because ruleText MUST contain exactly one rule and nothing else.
pub fn parse_single_rule(raw: &str) -> Result<Rule, PatchParseError> {
    let buf = mast_lang_ast::AsciiBuffer::parse(raw.to_string())
        .map_err(|e| PatchParseError::NonAscii(e.to_string()))?;
    let (mut sf, parse_errs) = mast_lang_parser::parse(&buf);
    // Smuggle diagnostic: ruleText must be exactly one rule and nothing else.
    // Check BEFORE generic parse errors so callers get a targeted message when
    // they include a spec header or title alongside the rule body.
    // The parser populates header_fields and spec_id even on a partial parse, so
    // this fires ahead of the rule-structure error that would otherwise surface.
    if !sf.header_fields.is_empty() || !sf.spec_id.is_empty() {
        return Err(PatchParseError::Parse(
            "ruleText must contain exactly one rule and nothing else \
             (found a header or extra content)"
                .to_string(),
        ));
    }
    if !parse_errs.is_empty() {
        return Err(PatchParseError::Parse(parse_errs[0].to_string()));
    }
    if sf.rules.len() != 1 {
        return Err(PatchParseError::WrongCount {
            expected: "rule",
            got: sf.rules.len(),
        });
    }
    Ok(sf.rules.remove(0))
}

/// Parse exactly one `BoundaryEntry` from source text (mirrors the CLI
/// `parse_stdin_boundary_entry` contract).
pub fn parse_single_boundary(raw: &str) -> Result<BoundaryEntry, PatchParseError> {
    let buf = mast_lang_ast::AsciiBuffer::parse(raw.to_string())
        .map_err(|e| PatchParseError::NonAscii(e.to_string()))?;
    let (mut sf, parse_errs) = mast_lang_parser::parse(&buf);
    if !parse_errs.is_empty() {
        return Err(PatchParseError::Parse(parse_errs[0].to_string()));
    }
    if sf.boundary.len() != 1 {
        return Err(PatchParseError::WrongCount {
            expected: "boundary entry",
            got: sf.boundary.len(),
        });
    }
    Ok(sf.boundary.remove(0))
}

/// Parse exactly one `Invariant` from source text (mirrors `parse_single_rule`).
///
/// P2-T11: required by `KeyedLeafCollection` for the `invariants` field.
/// The raw text must contain exactly one invariant entry in an `Invariants` block
/// and nothing else (no spec headers, no rules).
pub fn parse_single_invariant(raw: &str) -> Result<Invariant, PatchParseError> {
    let buf = mast_lang_ast::AsciiBuffer::parse(raw.to_string())
        .map_err(|e| PatchParseError::NonAscii(e.to_string()))?;
    let (mut sf, parse_errs) = mast_lang_parser::parse(&buf);
    if !sf.header_fields.is_empty() || !sf.spec_id.is_empty() {
        return Err(PatchParseError::Parse(
            "invariantText must contain exactly one invariant and nothing else \
             (found a header or extra content)"
                .to_string(),
        ));
    }
    if !parse_errs.is_empty() {
        return Err(PatchParseError::Parse(parse_errs[0].to_string()));
    }
    if sf.invariant_entries.len() != 1 {
        return Err(PatchParseError::WrongCount {
            expected: "invariant",
            got: sf.invariant_entries.len(),
        });
    }
    Ok(sf.invariant_entries.remove(0))
}

/// Parse exactly one `Component` from `.march` body text (mirrors `parse_single_rule`).
///
/// P5-T3: required by `KeyedLeafCollection` for the `components` field of `MarchPatchInput`.
/// The raw text must contain exactly one component declaration in a `Components` block and
/// nothing else (no spec headers, no edges).
pub fn parse_single_component(raw: &str) -> Result<Component, PatchParseError> {
    let buf = mast_lang_ast::AsciiBuffer::parse(raw.to_string())
        .map_err(|e| PatchParseError::NonAscii(e.to_string()))?;
    let (ast, parse_errs) = mast_lang_parser::parse_str(&buf, mast_lang_ast::FileKind::March);
    let mf = match ast {
        mast_lang_ast::Ast::March(mf) => mf,
        _ => unreachable!("parse_str with FileKind::March must return Ast::March"),
    };
    if !parse_errs.is_empty() {
        return Err(PatchParseError::Parse(parse_errs[0].to_string()));
    }
    if mf.components.len() != 1 {
        return Err(PatchParseError::WrongCount {
            expected: "component",
            got: mf.components.len(),
        });
    }
    Ok(mf.components.into_iter().next().unwrap())
}

/// Parse exactly one `EdgeDecl` from `.march` body text (mirrors `parse_single_rule`).
///
/// P5-T3: required by `KeyedLeafCollection` for the `edges` field of `MarchPatchInput`.
/// The raw text must contain exactly one edge declaration in an `Edges` block and
/// nothing else (no spec headers, no components).
pub fn parse_single_edge(raw: &str) -> Result<EdgeDecl, PatchParseError> {
    let buf = mast_lang_ast::AsciiBuffer::parse(raw.to_string())
        .map_err(|e| PatchParseError::NonAscii(e.to_string()))?;
    let (ast, parse_errs) = mast_lang_parser::parse_str(&buf, mast_lang_ast::FileKind::March);
    let mf = match ast {
        mast_lang_ast::Ast::March(mf) => mf,
        _ => unreachable!("parse_str with FileKind::March must return Ast::March"),
    };
    if !parse_errs.is_empty() {
        return Err(PatchParseError::Parse(parse_errs[0].to_string()));
    }
    if mf.edges.len() != 1 {
        return Err(PatchParseError::WrongCount {
            expected: "edge",
            got: mf.edges.len(),
        });
    }
    Ok(mf.edges.into_iter().next().unwrap())
}

/// Parse exactly one `EdgeTypeDecl` from `.mtypes` body text (mirrors `parse_single_rule`).
///
/// P5-T3: required by `KeyedLeafCollection` for the `edge_types` field of `MtypesPatchInput`.
/// The raw text must contain exactly one edge-type declaration in an `EdgeTypes` block and
/// nothing else (no spec headers, no component-types).
pub fn parse_single_edge_type(raw: &str) -> Result<EdgeTypeDecl, PatchParseError> {
    let buf = mast_lang_ast::AsciiBuffer::parse(raw.to_string())
        .map_err(|e| PatchParseError::NonAscii(e.to_string()))?;
    let (ast, parse_errs) = mast_lang_parser::parse_str(&buf, mast_lang_ast::FileKind::MarchTypes);
    let mf = match ast {
        mast_lang_ast::Ast::MarchTypes(mf) => mf,
        _ => unreachable!("parse_str with FileKind::MarchTypes must return Ast::MarchTypes"),
    };
    if !parse_errs.is_empty() {
        return Err(PatchParseError::Parse(parse_errs[0].to_string()));
    }
    if mf.edge_types.len() != 1 {
        return Err(PatchParseError::WrongCount {
            expected: "edge type",
            got: mf.edge_types.len(),
        });
    }
    Ok(mf.edge_types.into_iter().next().unwrap())
}

/// Parse exactly one `ComponentTypeDecl` from `.mtypes` body text (mirrors `parse_single_rule`).
///
/// P5-T3: required by `KeyedLeafCollection` for the `component_types` field of `MtypesPatchInput`.
/// The raw text must contain exactly one component-type declaration in a `ComponentTypes` block and
/// nothing else (no spec headers, no edge-types).
pub fn parse_single_component_type(raw: &str) -> Result<ComponentTypeDecl, PatchParseError> {
    let buf = mast_lang_ast::AsciiBuffer::parse(raw.to_string())
        .map_err(|e| PatchParseError::NonAscii(e.to_string()))?;
    let (ast, parse_errs) = mast_lang_parser::parse_str(&buf, mast_lang_ast::FileKind::MarchTypes);
    let mf = match ast {
        mast_lang_ast::Ast::MarchTypes(mf) => mf,
        _ => unreachable!("parse_str with FileKind::MarchTypes must return Ast::MarchTypes"),
    };
    if !parse_errs.is_empty() {
        return Err(PatchParseError::Parse(parse_errs[0].to_string()));
    }
    if mf.component_types.len() != 1 {
        return Err(PatchParseError::WrongCount {
            expected: "component type",
            got: mf.component_types.len(),
        });
    }
    Ok(mf.component_types.into_iter().next().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_single_rule_rejects_smuggled_header() {
        // ruleText that contains a header line before the rule body — smuggle attempt.
        // The parser sees "title: x" as a header, then "Rule R1" as the rule.
        // parse_single_rule must detect the non-empty spec_id or header_fields and return
        // a targeted PatchParseError::Parse mentioning "header" or "extra content".
        let raw = "title: x\nRule R1 [pending]\n  Given something\n";
        let err = parse_single_rule(raw).unwrap_err();
        match err {
            PatchParseError::Parse(msg) => {
                assert!(
                    msg.contains("header")
                        || msg.contains("extra content")
                        || msg.contains("ruleText"),
                    "error message must mention smuggled content; got: {msg:?}"
                );
            }
            other => panic!("expected PatchParseError::Parse, got {other:?}"),
        }
    }

    #[test]
    fn parse_single_rule_rejects_two_rules() {
        // Two fully-formed rule blocks — WrongCount must fire (got: 2).
        // Both rules must have Given+Then so the parser can parse both before
        // the WrongCount check fires.
        let raw = concat!(
            "Rule R1 [pending]\n",
            "  Given one\n",
            "  Then it works\n",
            "Rule R2 [pending]\n",
            "  Given two\n",
            "  Then it also works\n",
        );
        let err = parse_single_rule(raw).unwrap_err();
        assert!(
            matches!(
                err,
                PatchParseError::WrongCount {
                    expected: "rule",
                    got: 2
                }
            ),
            "expected WrongCount{{rule, 2}}, got {err:?}"
        );
    }
}

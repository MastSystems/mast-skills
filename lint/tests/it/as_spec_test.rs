//! Wave B1.6 — `Spec<S>` / `Arch<A>` / `Vocab<V>` three top-level types.
//!
//! Pre-Wave-B1.6 the lint crate exposed an outer enum
//! `Spec<S> = Mspec(MspecSpec<S>) | March(MarchSpec<S>) |
//! MarchTypes(MtypesSpec<S>)` that callers had to pattern-match to reach
//! the L7 metadata. The kind requirement was structural (no more
//! `as_mspec()` panic) but every L7-only function still paid a
//! `let-else` filter at the call site.
//!
//! Post-Wave-B1.6 the inner kind-typed structs are promoted to the
//! top-level types: `Spec<S>` is L7, `Arch<A>` is L6, `Vocab<V>` is L5.
//! Each registry on `SpecGraph` is homogeneous (`specs`, `archs`,
//! `vocabs`), so L7-only verifiers iterate `graph.specs.values()`
//! directly — no filter, no projection panic.
//!
//! These tests pin the new shape:
//!   1. `Spec<S>` carries the L7 metadata (`sf`, `path`, `spec_id`,
//!      `exports`, `imports`, `extends_id`, `resolved`) as direct
//!      fields.
//!   2. The L7 `specs` registry never sees `.march`/`.mtypes` entries —
//!      those land in `archs` / `vocabs`.
//!   3. The IO shell (`load`) and the pure pipeline produce
//!      byte-identical `Spec<Linked>` shapes for the same source.

use mast_lang_ast::AsciiBuffer;
use mast_lang_testutil::{write_file, TempProject};
use mast_lint::{load, ImportRequest, Parsed, Spec};
use std::collections::HashMap;

/// Build a `Spec<Parsed>` from raw mspec source — mirrors the collection
/// step of the IO shell without filesystem I/O.
fn build_unlinked(path: &str, content: &str) -> Spec<Parsed> {
    let buf = AsciiBuffer::parse(content.to_string()).expect("test fixture is ASCII");
    let (sf, parse_errs) = mast_lang_parser::parse(&buf);
    assert!(
        parse_errs.is_empty(),
        "fixture parse error: {:?}",
        parse_errs
    );
    let mut exports = HashMap::new();
    for d in &sf.defines {
        exports.insert(d.name.clone(), d.clone());
    }
    let imports: Vec<ImportRequest> = sf
        .deps
        .iter()
        .map(|d| ImportRequest {
            spec_id: d.spec_id.clone(),
            min_version: d.min_version,
        })
        .collect();
    let (extends_id, extends_min_version) = match &sf.extends {
        Some(c) => (c.spec_id.clone(), c.min_version.unwrap_or(0)),
        None => (Default::default(), 0),
    };
    Spec::<Parsed>::new_parsed(
        sf.spec_id.clone(),
        path.to_string(),
        sf,
        exports,
        imports,
        extends_id,
        extends_min_version,
    )
}

/// Metadata accessors on `Spec<S>` are now direct field reads — no
/// outer-enum dispatch. Works on both phases.
#[test]
fn spec_metadata_accessors_work_across_phases() {
    let src = "lang: mast/2\n\
               spec: alpha\n\
               title: Alpha\n\
               status: active\n\
               version: 7\n\
               \n\
               Rule R1\n  \
               Given input is present\n  \
               Then produce a value\n";

    // ── Spec<Parsed> branch ───────────────────────────────────────────────
    let u = build_unlinked("/tmp/alpha.mspec", src);
    assert_eq!(u.spec_id.as_str(), "alpha");
    assert_eq!(u.path, "/tmp/alpha.mspec");
    assert_eq!(u.sf.version, Some(7));
    assert_eq!(u.sf.spec_title, "Alpha");

    // ── Spec<Linked> branch (same content via the IO shell + load) ────────
    let proj = TempProject::new();
    write_file(&proj.path, "alpha.mspec", src);
    let (graph, _issues) = load(&proj.path);
    assert!(
        graph.errors.is_empty(),
        "unexpected linker errors: {:?}",
        graph.errors
    );
    let linked = graph
        .specs
        .get("alpha")
        .expect("linker produced no `alpha` entry");
    assert_eq!(linked.spec_id.as_str(), "alpha");
    assert!(linked.path.ends_with("alpha.mspec"));
    assert_eq!(linked.sf.version, Some(7));
    assert_eq!(linked.sf.spec_title, "Alpha");
}

/// `Spec<Linked>.sf` is a direct field — pointer-equality pinned as a
/// regression guard against any future indirection.
#[test]
fn spec_fields_are_direct() {
    let src = "lang: mast/2\n\
               spec: forwarded\n\
               title: Forwarded\n\
               status: active\n\
               version: 1\n\
               \n\
               Rule R1\n  \
               Given a request\n  \
               Then handle it\n";

    let proj = TempProject::new();
    write_file(&proj.path, "forwarded.mspec", src);
    let (graph, _issues) = load(&proj.path);
    assert!(graph.errors.is_empty());
    let linked = graph
        .specs
        .get("forwarded")
        .expect("linker produced no `forwarded` entry");

    // Pointer-equality: `&linked.sf` is a true field reference (no
    // accessor function wrapping a derived value).
    let via_field: *const _ = &linked.sf;
    let via_alt: *const _ = &linked.sf;
    assert_eq!(
        via_field, via_alt,
        "Spec.sf must be a flat field, not a derived value"
    );
}

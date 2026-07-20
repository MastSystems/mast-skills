//! PARITY-FENCE: the WRITE path runs the full per-file validator set the READ
//! path runs (minus a small, explicit, DOCUMENTED write-exempt allowlist).
//!
//! ## Why this test exists
//!
//! The historical ASCII-corruption bug (`corpus-encoding` ASCIIGATE) was a
//! *parity* failure: the write path skipped a check the read/load path ran, so
//! a write could persist bytes that the loader would later reject forever. The
//! lesson generalizes — any per-file validator the READ path enforces but the
//! WRITE path skips is a latent "write a spec that can never be read back" bug.
//!
//! This fence makes that class of regression a TEST FAILURE rather than a
//! production incident. It asserts the write chokepoint runs the SAME complete
//! per-file validator set as a read/load, EXCEPT an explicit [`write_exempt`]
//! allowlist whose every entry carries a documented rationale (mirrored in
//! `docs/VALIDATION_ARCHITECTURE.md`, "Write/Read Per-File Validator Parity").
//!
//! ## The two paths (investigated, as-built at this commit)
//!
//! - **WRITE** (`manager/core/src/pipeline.rs` `pipeline_tail`, and
//!   `manager/core/src/write.rs` `create_spec`): both call
//!   `mast_lint::lint_ast(ast)` → `lint_ast_with_schema` → for `Ast::Mspec(sf)`
//!   this is exactly `lint_with_schema(sf, s)` = `CORE_VALIDATORS` +
//!   `kind_dispatch(effective kind)`.
//! - **READ/load** (`mast_lint::load`/`check`, the load loop in
//!   `lint/src/lib.rs`): per `.mspec` it calls
//!   `lint_with_schema_for_path(&sf, &path, s)` =
//!   `lint_with_schema(sf, s)` + `check_lang_extension_match(sf, path)`.
//!
//! Both `.mspec` paths funnel through the SAME `lint_with_schema` registry
//! walk. The ONLY per-file delta is `check_lang_extension_match` (the
//! per-extension `lang:`<->extension coherence check), which is path-aware and
//! has no in-AST analogue at the write chokepoint — it is the sole documented
//! write-exempt entry. Per-file parity is therefore ALREADY TRUE today; this
//! fence LOCKS it.
//!
//! ## How the fence has teeth
//!
//! - [`write_path_delegates_to_full_registry`] proves the write entry point
//!   (`lint_ast`) emits byte-identical findings to a manual full-registry walk
//!   (`CORE_VALIDATORS` + `kind_dispatch`). If a future change makes `lint_ast`
//!   run a *subset* (e.g. re-introduces a hand-picked sequence of `check_*`
//!   calls that drops one), this diverges and FAILS.
//! - [`read_write_per_file_parity`] runs one fixture engineered to trip a broad
//!   set of validators through BOTH the write entry (`lint_ast`) and the read
//!   entry (`lint_with_schema_for_path`) and asserts
//!   `read_codes \ write_codes ⊆ write_exempt`. Adding an INLINE per-file check
//!   to the read load loop (the exact march/gov-style inline checks the
//!   validation audit flagged) without also wiring it into the write path grows
//!   that difference set and FAILS the test — unless the author explicitly adds
//!   the code to `write_exempt` with a documented reason.
//! - [`core_validators_registry_is_nontrivial`] guards the registry itself:
//!   non-empty, unique non-empty names. A registry that silently empties (so
//!   "parity" holds vacuously) FAILS here.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use mast_lang_ast::{AsciiBuffer, Ast, FileKind};
use mast_lint::{lint, lint_ast, lint_with_schema_for_path, CORE_VALIDATORS};
use mast_lint_export::FindingCode;

// ── Write-exempt allowlist ──────────────────────────────────────────────────
//
// Per-file FindingCodes that the READ path may emit but the WRITE chokepoint
// legitimately does NOT, each with a documented reason. Keep this in lockstep
// with the "Write/Read Per-File Validator Parity" section of
// `docs/VALIDATION_ARCHITECTURE.md`. Adding an entry here REQUIRES adding the
// matching rationale row there.
//
//   * `LangExtensionMismatch` — `check_lang_extension_match` is PATH-aware: it
//     compares the file extension (`.mspec`/`.march`/`.mtypes`) against the
//     `lang:` header. The write chokepoint operates on an in-memory `Ast` with
//     no committed path at lint time (the path is resolved AFTER the lint gate,
//     from the corpus), so there is no extension to compare and no in-AST
//     analogue. The canonical-bytes ASCII gate + the kind-correct formatter
//     already guarantee the written bytes match their kind; a mismatched
//     extension cannot be authored through the typed write API (kind is chosen
//     explicitly via `spec create --kind`). Read-side, the loader sees real
//     paths and enforces the pairing — so it lands here as read-only.
fn write_exempt() -> BTreeSet<&'static str> {
    [FindingCode::LangExtensionMismatch.as_str()]
        .into_iter()
        .collect()
}

// ── Fixtures ─────────────────────────────────────────────────────────────────

fn parse_mspec(src: &str) -> Ast {
    let buf = AsciiBuffer::parse(src.to_string()).expect("ascii fixture");
    let (ast, _errs) = mast_lang_parser::parse_str(&buf, FileKind::Mspec);
    ast
}

/// A `.mspec` fixture engineered to trip a BROAD set of per-file validators at
/// once, so the differential below exercises many registry entries rather than
/// one. It intentionally contains: a weasel word, an `open:` marker, a
/// rationale-style key, a placeholder with no Define, and a `status: new` spec
/// with rules — among others. The exact finding mix is not asserted directly;
/// what matters is that the SAME mix appears on both paths.
const BROAD_FIXTURE: &str = concat!(
    "lang: mast/2\n",
    "spec: parity-fence-fixture\n",
    "title: Parity Fence Fixture\n",
    "status: new\n",
    "version: 1\n",
    "\n",
    "Define\n",
    "    thing: a defined thing\n",
    "\n",
    "Rule R1\n",
    "    Given the {undefined_placeholder} is present\n",
    "    Then the system MUST possibly handle it\n",
    "        rationale: because we said so\n",
    "        open: needs more thought\n",
);

// ── Test A: write path delegates to the full registry (teeth: no subset) ─────

/// The write entry point (`lint_ast` on an `Ast::Mspec`) MUST produce exactly
/// the findings of the canonical per-file `.mspec` linter (`mast_lint::lint`,
/// which is `lint_with_schema(sf, core_schema())` = the FULL
/// `CORE_VALIDATORS` + `kind_dispatch` registry walk). This proves `lint_ast`
/// delegates to the WHOLE registry for the `.mspec` arm and does not silently
/// run a hand-picked subset. If `lint_ast` ever drops a validator from its
/// `.mspec` dispatch, this byte-for-byte comparison FAILS.
#[test]
fn write_path_delegates_to_full_registry() {
    let ast = parse_mspec(BROAD_FIXTURE);
    let Ast::Mspec(sf) = &ast else {
        panic!("fixture must parse as Ast::Mspec");
    };

    // What the WRITE path actually runs (`pipeline_tail` / `create_spec` →
    // `lint_ast`), versus the canonical per-file `.mspec` linter (the full
    // registry walk over the core schema).
    let write_findings = lint_ast(&ast);
    let canonical = lint(sf);

    // Compare by (code, severity, message) tuples in order — the write path's
    // `.mspec` arm IS the registry walk, so this must match exactly.
    let proj =
        |fs: &[mast_lint_export::Result]| -> Vec<(String, mast_lint_export::Severity, String)> {
            fs.iter()
                .map(|r| (r.code.as_str().to_string(), r.severity, r.message.clone()))
                .collect()
        };

    assert_eq!(
        proj(&write_findings),
        proj(&canonical),
        "write path (lint_ast) must delegate to the FULL CORE_VALIDATORS + \
         kind_dispatch registry (== mast_lint::lint); a mismatch means lint_ast \
         runs a subset (the pre-M11 'validator added but not invoked' hazard the \
         registry was built to make impossible)"
    );
}

// ── Test B: read/write per-file parity (teeth: inline read-only check) ───────

/// The set of per-file FindingCodes the READ path emits, minus the set the
/// WRITE path emits, MUST be a subset of [`write_exempt`]. This is the core
/// fence: it catches a per-file check wired into the read load path but not the
/// write chokepoint (the ASCII-corruption bug class), forcing either parity or
/// an explicit, documented exemption.
#[test]
fn read_write_per_file_parity() {
    let ast = parse_mspec(BROAD_FIXTURE);
    let Ast::Mspec(sf) = &ast else {
        panic!("fixture must parse as Ast::Mspec");
    };
    let s = mast_lint_schema::core_schema();

    // WRITE path: lint_ast on the in-memory Ast.
    let write_findings = lint_ast(&ast);
    let write_codes: BTreeSet<String> = write_findings
        .iter()
        .map(|r| r.code.as_str().to_string())
        .collect();

    // READ path: lint_with_schema_for_path is exactly what the load loop runs
    // per .mspec (see lint/src/lib.rs load loop, the `lint_with_schema_for_path`
    // call). Use a `.mspec` path so the per-extension check is in play.
    let read_findings = lint_with_schema_for_path(sf, "parity-fence-fixture.mspec", &s);
    let read_codes: BTreeSet<String> = read_findings
        .iter()
        .map(|r| r.code.as_str().to_string())
        .collect();

    // Everything READ emits that WRITE does not must be explicitly exempt.
    let read_only: BTreeSet<String> = read_codes.difference(&write_codes).cloned().collect();
    let exempt: BTreeSet<String> = write_exempt().iter().map(|s| s.to_string()).collect();
    let unexplained: Vec<&String> = read_only.difference(&exempt).collect();

    assert!(
        unexplained.is_empty(),
        "READ path emits per-file validator(s) the WRITE path does not, and \
         they are NOT in the documented WRITE_EXEMPT allowlist: {unexplained:?}\n\
         This is the ASCII-corruption bug class: a check enforced on load but \
         skipped on write lets you persist a spec that can never be read back. \
         Fix by wiring the check into the write path (mast_lint::lint_ast), or \
         — if it genuinely has no write analogue — add its FindingCode to \
         write_exempt() in this file AND document the reason in \
         docs/VALIDATION_ARCHITECTURE.md."
    );

    // Symmetry guard: the WRITE path must not emit per-file codes the READ path
    // never would (a write enforcing something reads don't would reject specs
    // that load fine). The write path is a strict subset of read here.
    let write_only: Vec<&String> = write_codes.difference(&read_codes).collect();
    assert!(
        write_only.is_empty(),
        "WRITE path emits per-file validator(s) the READ path does not: \
         {write_only:?}. A write-stricter-than-read check would reject specs \
         that load cleanly. If intentional, this fence needs an inverse \
         allowlist + rationale."
    );
}

// ── Test C: the registry must be non-trivial (teeth: vacuous parity) ─────────

/// Guards against the fence holding vacuously: `CORE_VALIDATORS` must be
/// non-empty and every validator must have a unique, non-empty name. If the
/// registry silently empties, the parity assertions above would pass on an
/// empty set — this catches that.
#[test]
fn core_validators_registry_is_nontrivial() {
    assert!(
        !CORE_VALIDATORS.is_empty(),
        "CORE_VALIDATORS is empty — parity fence would hold vacuously"
    );

    let mut names = BTreeSet::new();
    for v in CORE_VALIDATORS {
        let name = v.name();
        assert!(
            !name.is_empty(),
            "every CORE_VALIDATORS entry must have a non-empty name()"
        );
        assert!(
            names.insert(name),
            "duplicate validator name in CORE_VALIDATORS: {name:?}"
        );
    }

    // Lock the exempt set to exactly the documented entry so a silent expansion
    // (adding an exemption without updating the doc) is caught by review of
    // THIS line, not buried in a passing diff.
    assert_eq!(
        write_exempt(),
        [FindingCode::LangExtensionMismatch.as_str()]
            .into_iter()
            .collect::<BTreeSet<_>>(),
        "write_exempt() changed — update docs/VALIDATION_ARCHITECTURE.md \
         'Write/Read Per-File Validator Parity' with a rationale per entry"
    );
}

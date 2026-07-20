//! Closure + doctor-only archtests for the `DOCTOR_CHECKS` advisory catalog
//! (doctor R8 `advisory-check-catalog`).
//!
//! The catalog static is `pub(crate)` in `cli/src/doctor_checks.rs`, so it is
//! invisible to integration tests. Closure is therefore enforced by a
//! SOURCE-TEXT scan — exactly the strategy
//! `schema/tests/it/catalog_registry_totality.rs` uses for the
//! `register_catalog_entries!` bijection: scan for every `impl DoctorCheck for
//! X` and assert each `X` appears in the `DOCTOR_CHECKS = &[...]` slice literal.
//! A struct that implements the trait but is omitted from the slice MUST fail.

use mast_lang_testutil::introspect_source;

/// `cli/src/doctor_checks.rs` source text, or `None` when the checkout is not
/// mounted (hermetic bazel sandbox) -- callers skip in that case.
fn doctor_checks_src() -> Option<String> {
    introspect_source("cli/src/doctor_checks.rs")
}

/// Extract the body of the `DOCTOR_CHECKS = &[ ... ]` slice literal so we can
/// assert each implementor is registered. Returns the text between the first
/// `&[` after `DOCTOR_CHECKS` and its matching `]`.
fn doctor_checks_slice_body(src: &str) -> String {
    let anchor = src
        .find("DOCTOR_CHECKS")
        .expect("DOCTOR_CHECKS static must be present in doctor_checks.rs");
    let after = &src[anchor..];
    // Anchor on the initializer `= &[`, not the type annotation `&[&dyn ...]`.
    let open = after
        .find("= &[")
        .expect("DOCTOR_CHECKS must be initialized with a `= &[...]` slice literal");
    let from_open = &after[open + 4..];
    let close = from_open
        .find(']')
        .expect("DOCTOR_CHECKS slice literal must be closed with `]`");
    from_open[..close].to_string()
}

/// Every `impl DoctorCheck for <Ident>` in `doctor_checks.rs` MUST also appear
/// in the `DOCTOR_CHECKS` slice literal. Modeled on
/// `schema/tests/it/catalog_registry_totality.rs` (source scan, not symbol
/// reference) because the catalog is `pub(crate)`. Removing an entry from the
/// slice while leaving its `impl` in place MUST fail this test (R8
/// `closed_catalog`).
#[test]
fn doctor_catalog_totality() {
    let Some(src) = doctor_checks_src() else {
        return;
    };
    let slice_body = doctor_checks_slice_body(&src);

    // Find every real `impl DoctorCheck for <Ident>` — only block-leading impls
    // (line starts with `impl`), so doc-comment mentions like
    // `// impl DoctorCheck for X` do not count.
    let needle = "impl DoctorCheck for ";
    let mut implementors: Vec<String> = Vec::new();
    for line in src.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix(needle) {
            let ident: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            assert!(
                !ident.is_empty(),
                "malformed `impl DoctorCheck for` with no type name in doctor_checks.rs"
            );
            implementors.push(ident);
        }
    }

    assert!(
        !implementors.is_empty(),
        "expected at least one `impl DoctorCheck for X` in doctor_checks.rs"
    );

    let mut missing: Vec<String> = Vec::new();
    for ident in &implementors {
        // Match as a `&Ident` element of the slice (word-boundary check via the
        // `&` prefix and a following non-identifier char).
        let registered = slice_body
            .split(|c: char| c == ',' || c.is_whitespace())
            .any(|tok| {
                let t = tok.trim().trim_start_matches('&');
                t == ident
            });
        if !registered {
            missing.push(ident.clone());
        }
    }

    assert!(
        missing.is_empty(),
        "doctor R8 `closed_catalog` VIOLATION: the following types `impl DoctorCheck` \
         but are absent from the `DOCTOR_CHECKS` slice:\n  - {}\n\nAdd each to the \
         `DOCTOR_CHECKS = &[...]` static in cli/src/doctor_checks.rs.",
        missing.join("\n  - ")
    );
}

/// R8 `doctor_only`: the advisory catalog is doctor-owned and MUST NOT be wired
/// into `lint/`'s per-file or linker pipelines. A negative archtest: the lint
/// crate root references neither the `DoctorCheck` trait nor `DOCTOR_CHECKS`, so
/// `mast lint` can never emit these advisory findings.
#[test]
fn doctor_checks_not_in_lint_pipeline() {
    let Some(src) = introspect_source("lint/src/lib.rs") else {
        return;
    };
    assert!(
        !src.contains("DoctorCheck"),
        "R8 `doctor_only` VIOLATION: lint/src/lib.rs references `DoctorCheck`; the advisory \
         catalog must stay doctor-owned and out of the lint pipeline."
    );
    assert!(
        !src.contains("DOCTOR_CHECKS"),
        "R8 `doctor_only` VIOLATION: lint/src/lib.rs references `DOCTOR_CHECKS`; the advisory \
         catalog must not be registered in CORE_VALIDATORS / LINK_VERIFIERS."
    );
}

//! lang-march Phase 4 Wave 3 integration tests.
//!
//! Covers:
//! - Task 4.5: `attached_to:` declared in the schema as a valid extension field
//!   (lang-march R15 `attached_to_field_optional`).
//! - Task 4.3c: `mast describe attached <spec-id>` (lang-march R15
//!   `describe_subcommand`, R15 `explicit_wins`, R15 `implicit_fallback`,
//!   R21 `describe_json_object`, cli-api-contract R14 `describe_emits_object`,
//!   R7 `exit_user_error`).
//! - Task 4.4: `mast spec create --kind march|mspec|mtypes` (lang-march R14
//!   `spec_create_kind_flag`, R20 `core_fields_required`, R20 `lang_value_march`,
//!   cli-api-contract R3 `enumerated_flags`, R16 `scaffold_subcommand`,
//!   R21 `success.attribute_navigable`).

use mast_cli::{run_describe_attached, run_spec_create, SpecCreateKind};

const EXEC: &mast_cli::InProcessExec = &mast_executor::run_in_process;
use mast_lang_testutil::{write_file, TempProject};

// ── Helpers ───────────────────────────────────────────────────────────────────

fn empty_project() -> TempProject {
    TempProject::new()
}

/// A corpus with one L7 `.mspec` spec (no L6 files), so the implicit
/// cross-layer link set is always empty.
fn l7_only_corpus() -> TempProject {
    let p = TempProject::new();
    write_file(
        &p.path,
        "feature-x.mspec",
        "lang: mast/2\nspec: feature-x\ntitle: Feature X\nstatus: pending\nversion: 1\n",
    );
    p
}

/// A minimal arch.march fixture declaring the components referenced by the
/// attached_to test specs below. Required because `attached_to:` values
/// MUST resolve to a real Component in a real `.march` file (the resolver
/// emits an unknown-entity error otherwise).
fn write_arch_march(p: &TempProject) {
    write_file(
        &p.path,
        "arch.march",
        concat!(
            "lang: march/1\n",
            "spec: arch\n",
            "title: Architecture fixture\n",
            "status: pending\n",
            "version: 1\n",
            "\n",
            "component UserService\n",
            "  port: list_users\n",
        ),
    );
}

fn write_billing_march(p: &TempProject) {
    write_file(
        &p.path,
        "billing.march",
        concat!(
            "lang: march/1\n",
            "spec: billing\n",
            "title: Billing fixture\n",
            "status: pending\n",
            "version: 1\n",
            "\n",
            "component Payments\n",
            "  port: charge\n",
        ),
    );
}

/// A corpus where `feature-y` attaches to a Component via a
/// `uses { component:UserService } from arch` import (mast/3 Phase 4a).
fn l7_with_explicit_attached() -> TempProject {
    let p = TempProject::new();
    write_arch_march(&p);
    write_file(
        &p.path,
        "feature-y.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: feature-y\n",
            "title: Feature Y\n",
            "status: pending\n",
            "version: 1\n",
            "\n",
            "uses { component:UserService } from arch\n",
        ),
    );
    p
}

/// A corpus where `feature-z` attaches to two different domain Components
/// via `uses` imports (mast/3 Phase 4a).
fn l7_with_multi_attached() -> TempProject {
    let p = TempProject::new();
    write_arch_march(&p);
    write_billing_march(&p);
    write_file(
        &p.path,
        "feature-z.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: feature-z\n",
            "title: Feature Z\n",
            "status: pending\n",
            "version: 1\n",
            "\n",
            "uses { component:UserService } from arch\n",
            "uses { component:Payments } from billing\n",
        ),
    );
    p
}

// ── mast/3 Phase 4a: attached_to schema field retired ─────────────────────────

/// mast/3 Phase 4a: the built-in `attached_to` extension field is retired;
/// `core_schema()` no longer declares it.
#[test]
fn schema_has_no_attached_to_extension_field() {
    use mast_lint_schema::core_schema;
    let s = core_schema();
    assert!(
        s.extension.iter().all(|f| f.name != "attached_to"),
        "attached_to must NOT be a built-in extension field after retirement"
    );
}

/// A `uses`-based attachment fixture does not produce lint errors.
#[test]
fn uses_attachment_does_not_trigger_lint_error() {
    let p = l7_with_explicit_attached();
    let result = crate::load_corpus(&p.path);
    assert!(result.is_ok(), "corpus load must succeed");
    let (_, issues) = result.unwrap();
    let errors: Vec<_> = issues
        .iter()
        .filter(|i| i.severity == mast_lint::Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "no error-severity issues expected: {:?}",
        errors
    );
}

// ── Task 4.3c: mast describe attached ────────────────────────────────────────

/// R7 `exit_user_error`: unknown spec ID exits non-zero.
#[test]
fn describe_attached_unknown_spec_exits_one() {
    let p = empty_project();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_attached(&p.path, "nonexistent", &mut out, &mut err);
    assert_eq!(rc, 1, "must exit 1 for unknown spec");
    let stderr = String::from_utf8_lossy(&err);
    assert!(
        stderr.contains("nonexistent"),
        "stderr should mention spec id: {stderr}"
    );
}

/// R15 `implicit_fallback`: no explicit `attached_to:` and no cross-layer
/// links -> implicit path returns empty component list with exit 0.
#[test]
fn describe_attached_implicit_empty_exits_success() {
    let p = l7_only_corpus();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_attached(&p.path, "feature-x", &mut out, &mut err);
    assert_eq!(rc, 0, "empty attachment is still success");
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("source:     implicit"),
        "source must be implicit: {stdout}"
    );
    assert!(
        stdout.contains("components: "),
        "components field must be present: {stdout}"
    );
}

/// mast/3 Phase 4a: a `uses { component:X } from <domain>` import resolves
/// into the attachment set. With `attached_to:` retired, `source` is always
/// `implicit` (derived from imports), and the imported component appears.
#[test]
fn describe_attached_from_uses_import() {
    let p = l7_with_explicit_attached();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_attached(&p.path, "feature-y", &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("source:     implicit"),
        "source is implicit (uses-derived) after attached_to retirement: {stdout}"
    );
    assert!(
        stdout.contains("arch.UserService"),
        "must include the imported component: {stdout}"
    );
}

/// Multiple `uses` imports across domains are all captured in the
/// attachment set (mast/3 Phase 4a).
#[test]
fn describe_attached_multiple_uses_imports() {
    let p = l7_with_multi_attached();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_describe_attached(&p.path, "feature-z", &mut out, &mut err);
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("arch.UserService"),
        "first imported component present: {stdout}"
    );
    assert!(
        stdout.contains("billing.Payments"),
        "second imported component present: {stdout}"
    );
}

// ── Task 4.4: mast spec create --kind ────────────────────────────────────────

/// R16 `scaffold_subcommand`: `--kind mspec` (default) creates a `.mspec` file.
#[test]
fn spec_create_kind_mspec_creates_mspec_file() {
    let p = empty_project();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_spec_create(
        &p.path,
        "my-feature",
        "My Feature",
        "",
        SpecCreateKind::Mspec,
        &mut out,
        &mut err,
        EXEC,
    );
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let path = std::path::Path::new(&p.path).join("my-feature.mspec");
    assert!(path.exists(), ".mspec file must be created");
    let content = std::fs::read_to_string(&path).unwrap();
    // mast/3: no `lang:` header — kind is inferred from the .mspec extension.
    assert!(
        !content.contains("lang:"),
        "mast/3 scaffold must omit lang: header"
    );
    assert!(
        content.contains("spec: my-feature"),
        "spec field must be set"
    );
    assert!(content.contains("title: My Feature"), "title must be set");
    assert!(content.contains("version: 1"), "version must be 1");
}

/// R14 `spec_create_kind_flag` / R20 `lang_value_march`: `--kind march` creates
/// a `.march` file with `lang: march/1`.
#[test]
fn spec_create_kind_march_creates_march_file() {
    let p = empty_project();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_spec_create(
        &p.path,
        "my-arch",
        "My Arch",
        "pending",
        SpecCreateKind::March,
        &mut out,
        &mut err,
        EXEC,
    );
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let path = std::path::Path::new(&p.path).join("my-arch.march");
    assert!(path.exists(), ".march file must be created");
    let content = std::fs::read_to_string(&path).unwrap();
    // mast/3: no `lang:` header — kind is inferred from the .march extension.
    assert!(
        !content.contains("lang:"),
        "mast/3 scaffold must omit lang: header"
    );
    assert!(content.contains("spec: my-arch"), "spec field");
    assert!(content.contains("title: My Arch"), "title field");
    assert!(content.contains("status: pending"), "status field");
    assert!(content.contains("version: 1"), "version field");
    // BUGFIX-3: the canonical formatter emits NO `Components` or `Edges` block
    // headers for empty slices (`lang-format` R13 `empty_block_omission`).
    // A minimal scaffold must be parseable + lint-clean without those headers.
    assert!(
        !content.contains("Components"),
        "minimal .march scaffold must NOT contain `Components` header (empty_block_omission)"
    );
    assert!(
        !content.contains("Edges"),
        "minimal .march scaffold must NOT contain `Edges` header (empty_block_omission)"
    );
}

/// `--kind mtypes` creates a `.mtypes` file with `lang: march-types/1`.
#[test]
fn spec_create_kind_mtypes_creates_mtypes_file() {
    let p = empty_project();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_spec_create(
        &p.path,
        "my-types",
        "My Types",
        "",
        SpecCreateKind::Mtypes,
        &mut out,
        &mut err,
        EXEC,
    );
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let path = std::path::Path::new(&p.path).join("my-types.mtypes");
    assert!(path.exists(), ".mtypes file must be created");
    let content = std::fs::read_to_string(&path).unwrap();
    // mast/3: no `lang:` header — kind is inferred from the .mtypes extension.
    assert!(
        !content.contains("lang:"),
        "mast/3 scaffold must omit lang: header"
    );
    assert!(content.contains("spec: my-types"), "spec field");
    // BUGFIX-3: the canonical formatter emits nothing for empty `EdgeTypes` /
    // `ComponentTypes` slices (`lang-format` R13 `empty_block_omission`).
    // A minimal scaffold must be parseable + lint-clean without those headers.
    assert!(
        !content.contains("EdgeTypes"),
        "minimal .mtypes scaffold must NOT contain `EdgeTypes` header (empty_block_omission)"
    );
    assert!(
        !content.contains("ComponentTypes"),
        "minimal .mtypes scaffold must NOT contain `ComponentTypes` header (empty_block_omission)"
    );
}

/// `--kind march` refuses to overwrite an existing file.
#[test]
fn spec_create_kind_march_refuses_overwrite() {
    let p = empty_project();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_spec_create(
        &p.path,
        "dup-arch",
        "Dup",
        "",
        SpecCreateKind::March,
        &mut out,
        &mut err,
        EXEC,
    );
    assert_eq!(rc, 0, "first create must succeed");
    out.clear();
    err.clear();
    let rc2 = run_spec_create(
        &p.path,
        "dup-arch",
        "Dup",
        "",
        SpecCreateKind::March,
        &mut out,
        &mut err,
        EXEC,
    );
    assert_ne!(rc2, 0, "second create must fail");
    assert!(
        String::from_utf8_lossy(&err).contains("already exists"),
        "error mentions already exists"
    );
}

/// stdout from `spec create --kind march` includes the created file path.
#[test]
fn spec_create_kind_march_stdout_includes_path() {
    let p = empty_project();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let rc = run_spec_create(
        &p.path,
        "arch-path",
        "Arch Path",
        "",
        SpecCreateKind::March,
        &mut out,
        &mut err,
        EXEC,
    );
    assert_eq!(rc, 0, "stderr: {}", String::from_utf8_lossy(&err));
    let stdout = String::from_utf8_lossy(&out);
    assert!(
        stdout.contains("arch-path.march"),
        "stdout must include .march path: {stdout}"
    );
}

/// R21 `success.attribute_navigable`: `SpecCreateKind` is a `clap::ValueEnum`
/// with the three variants reachable as clap value strings.
#[test]
fn spec_create_kind_value_enum_variants_exist() {
    use clap::ValueEnum;
    let variants: Vec<SpecCreateKind> = SpecCreateKind::value_variants().to_vec();
    let names: Vec<String> = variants
        .iter()
        .map(|v| {
            v.to_possible_value()
                .expect("must have possible value")
                .get_name()
                .to_string()
        })
        .collect();
    assert!(
        names.contains(&"mspec".to_string()),
        "mspec variant must exist: {names:?}"
    );
    assert!(
        names.contains(&"march".to_string()),
        "march variant must exist: {names:?}"
    );
    assert!(
        names.contains(&"mtypes".to_string()),
        "mtypes variant must exist: {names:?}"
    );
}

// ── Validator coverage: edge endpoint resolution ─────────────────────────────

/// A `.march` edge endpoint that names a local component not declared in
/// the same file must emit an unknown-component error.
#[test]
fn march_edge_unknown_local_endpoint_errors() {
    let p = TempProject::new();
    write_file(
        &p.path,
        "domain-x.march",
        concat!(
            "lang: march/1\n",
            "spec: domain-x\n",
            "title: Domain X\n",
            "status: pending\n",
            "version: 1\n",
            "\n",
            "component Foo\n",
            "  port: bar\n",
            "\n",
            "Edges\n",
            "  edge e1: Foo -[Connects]-> NonExistent\n",
        ),
    );
    let (_, issues) = crate::load_corpus(&p.path).expect("corpus load must succeed");
    let errors: Vec<&str> = issues
        .iter()
        .filter(|i| i.severity == mast_lint::Severity::Error)
        .map(|i| i.message.as_str())
        .collect();
    assert!(
        errors
            .iter()
            .any(|m| m.contains("edge e1") && m.contains("NonExistent")),
        "expected edge endpoint unknown-component error, got: {errors:?}"
    );
}

#![forbid(unsafe_code)]
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use mast_lang_ast::{Rule, RuleSegment, SpecFile};
use proptest::prelude::*;

/// Absolute path to the workspace `specs/` directory.
///
/// Tests that walk the on-disk spec corpus (e.g. `corpus_no_parse_errors`,
/// `corpus_format_idempotency`) call this instead of `env!("CARGO_MANIFEST_DIR")
/// + "../../specs"` so the same call site works under both build systems:
///
/// - **Bazel**: locates `specs/` via the runfiles tree. The caller's
///   `rust_test` must declare `data = ["//specs:all"]`; without that, the
///   directory is not in the hermetic sandbox and resolution fails.
/// - **Cargo**: walks up from `CARGO_MANIFEST_DIR` looking for the workspace
///   marker (root `Cargo.toml` with a `[workspace]` table), then joins
///   `specs/`. Independent of how deep the calling crate sits.
pub fn corpus_dir() -> PathBuf {
    workspace_root().join("specs")
}

/// Absolute path to the `mast` release binary. Use this in integration
/// tests that shell out to `mast <args>` instead of hardcoding
/// `target/debug/mast` (cargo) or `bazel-bin/cmd/mast/mast` (bazel).
///
/// - **Bazel**: looks at `$TEST_SRCDIR/_main/cmd/mast/mast`. The calling
///   `rust_test` must declare `data = ["//cmd/mast:mast"]`.
/// - **Cargo**: walks up from `current_exe()` to find the per-target
///   directory (`target/debug/`), then joins `mast`.
pub fn mast_binary() -> PathBuf {
    if let Ok(srcdir) = std::env::var("TEST_SRCDIR") {
        let bazel_path = PathBuf::from(&srcdir).join("_main/cmd/mast/mast");
        if bazel_path.exists() {
            return bazel_path;
        }
    }

    let test_exe = std::env::current_exe().expect("current_exe");
    let mut p = test_exe.clone();
    p.pop();
    if p.file_name().and_then(|s| s.to_str()) == Some("deps") {
        p.pop();
    }
    p.push("mast");
    p
}

/// Absolute path to a workspace-relative crate directory (e.g. `"lang/debug"`,
/// `"persist"`). Use this for tests that read fixtures or source files from
/// their own crate (or another workspace crate), instead of hardcoding
/// `env!("CARGO_MANIFEST_DIR")` — which under bazel does not point at the
/// runfiles tree where `data = [...]` deps actually live.
///
/// The calling `rust_test` must declare `data = [...]` covering the files
/// the test reads from this directory; otherwise bazel won't mount them.
pub fn crate_path(workspace_relative: &str) -> PathBuf {
    workspace_root().join(workspace_relative)
}

/// Absolute path to the workspace root. Same dual-lookup contract as
/// [`corpus_dir`] — callers needing other top-level files (e.g.
/// `Cargo.toml`, `schema.graphql`) join from here.
pub fn workspace_root() -> PathBuf {
    // Bazel: every `rust_test` runs with TEST_SRCDIR pointing at the
    // runfiles tree root. Under bzlmod the root module is mounted as
    // `_main` (the canonical name). Any path declared via `data = [...]`
    // appears under `$TEST_SRCDIR/_main/<workspace-relative-path>`.
    if let Ok(srcdir) = std::env::var("TEST_SRCDIR") {
        let main = PathBuf::from(srcdir).join("_main");
        if main.exists() {
            return main;
        }
    }

    // Cargo: walk up from the calling crate's manifest dir looking for the
    // workspace root (the Cargo.toml containing the `[workspace]` table).
    let mut cur = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    loop {
        let cargo_toml = cur.join("Cargo.toml");
        if cargo_toml.is_file() {
            if let Ok(text) = std::fs::read_to_string(&cargo_toml) {
                if text.contains("[workspace]") {
                    return cur;
                }
            }
        }
        if !cur.pop() {
            panic!(
                "workspace_root: no [workspace] Cargo.toml found walking up from {}",
                env!("CARGO_MANIFEST_DIR")
            );
        }
    }
}

/// Read a workspace-relative source file for an introspection test, or `None`
/// when it is not present in the current environment.
///
/// This is the single seam for **workspace-introspection fitness functions** --
/// tests that read the live `Cargo.toml`s or crate source (via
/// [`workspace_root`]) to assert a cargo-layout convention: the build-topology
/// import allowlists, the doctor-check registry totality, and the like. Under
/// `cargo test` the checkout is present, so this returns `Some`. Under a
/// hermetic `bazel test` sandbox the file is absent unless its target declares
/// it in `data`, so this returns `None` and the caller skips -- the same
/// invariant is enforced there by the `visibility` package_groups (forbidden
/// dep edges fail at analysis time) and the `//parity/cargo-bazel:check`
/// dep-parity gate.
///
/// Callers stay agnostic about the runner: they ask for a resource with
/// `let Some(src) = introspect_source(..) else { return };` and assert only when
/// it is available. The environment branching lives here, not in the tests.
pub fn introspect_source(workspace_relative: &str) -> Option<String> {
    std::fs::read_to_string(workspace_root().join(workspace_relative)).ok()
}

/// Absolute path to the `mast-server` binary (the ADR-009 D2 full-server tier
/// the thin `mast` client stubs `serve` for). Resolved the same dual way as
/// [`mast_binary`], so a test that spawns the daemon stays agnostic about the
/// runner.
///
/// - **Bazel**: `$TEST_SRCDIR/_main/cmd/mast-server/mast-server`; the calling
///   `rust_test` must declare `data = ["//cmd/mast-server:mast-server"]`.
/// - **Cargo**: the sibling of [`mast_binary`] in the shared target dir, built
///   on demand (`cargo build -p mast-server`) for an isolated single-crate run
///   -- the workspace run and bazel both produce it ahead of time.
pub fn mast_server_binary() -> PathBuf {
    if let Ok(srcdir) = std::env::var("TEST_SRCDIR") {
        let bazel_path = PathBuf::from(&srcdir).join("_main/cmd/mast-server/mast-server");
        if bazel_path.exists() {
            return bazel_path;
        }
    }

    let mast = mast_binary();
    let dir = mast.parent().expect("mast binary has a parent dir");
    let candidate = dir.join(if cfg!(windows) {
        "mast-server.exe"
    } else {
        "mast-server"
    });
    if !candidate.exists() {
        // `CARGO` is set under cargo but not bazel; the bazel branch above
        // already returned, so this only runs under cargo.
        let cargo = option_env!("CARGO").unwrap_or("cargo");
        let status = std::process::Command::new(cargo)
            .args(["build", "-p", "mast-server"])
            .status()
            .expect("cargo build -p mast-server");
        assert!(
            status.success(),
            "failed to build mast-server for a parity test"
        );
    }
    candidate
}

static PROJECT_COUNTER: AtomicU64 = AtomicU64::new(0);

fn text_seg(s: &str) -> RuleSegment {
    RuleSegment::text(s, 0)
}

fn arb_word_sequence() -> impl Strategy<Value = String> {
    "[a-z][a-z ]{0,18}[a-z]"
}

prop_compose! {
    pub fn arb_spec_file()(
        spec_id in "[a-z][a-z0-9]{0,8}",
        spec_title in "[A-Z][a-zA-Z0-9 ]{2,19}[a-zA-Z0-9]",
        version in 1u32..=9u32,
        rule_pairs in prop::collection::vec(
            (arb_word_sequence(), arb_word_sequence()),
            0usize..=3usize,
        ),
    ) -> SpecFile {
        let rules = rule_pairs
            .into_iter()
            .enumerate()
            .map(|(i, (given, then))| Rule {
                rule_id: mast_lang_ast::RuleId::new((i + 1) as u32),
                given: vec![text_seg(&given)],
                then: vec![text_seg(&then)],
                ..Default::default()
            })
            .collect();
        SpecFile {
            lang: "mast/2".to_string(),
            spec_id: mast_lang_ast::SpecId::new(spec_id),
            spec_title,
            status: mast_lang_ast::Lifecycle::Active,
            version: Some(version),
            rules,
            ..Default::default()
        }
    }
}

/// RAII guard for an isolated temporary project root.
/// On drop, removes the directory tree, mirroring Go's `t.TempDir()` lifecycle.
pub struct TempProject {
    /// Absolute path to the project root.
    pub path: String,
}

impl TempProject {
    /// Creates an isolated project root seeded with a minimal `mast.toml`.
    pub fn new() -> Self {
        let n = PROJECT_COUNTER.fetch_add(1, Ordering::SeqCst);
        let pid = std::process::id();
        let dir = std::env::temp_dir().join(format!("mast-testproject-{}-{}", pid, n));
        std::fs::create_dir_all(&dir).expect("TempProject: create dir");
        // Canonicalize so the path matches what `write_file` returns for
        // children (it also canonicalizes). Without this, on macOS the
        // tempdir is `/var/folders/...` while child paths come back as
        // `/private/var/folders/...`, and lexical containment checks like
        // `ensure_within_root` reject the children as escaping root.
        let dir = std::fs::canonicalize(&dir).expect("TempProject: canonicalize");
        let toml_path = dir.join("mast.toml");
        std::fs::write(&toml_path, "specs_dir = \".\"\n").expect("TempProject: write mast.toml");
        TempProject {
            path: dir.to_string_lossy().into_owned(),
        }
    }
}

impl Default for TempProject {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for TempProject {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Creates `name` under `dir` (creating intermediate directories as needed)
/// and returns the canonicalised absolute path.
/// Mirrors Go's `testutil.WriteFile(t, dir, name, content)`.
pub fn write_file(dir: &str, name: &str, content: &str) -> String {
    let path = Path::new(dir).join(name);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("write_file: create parent dirs");
    }
    std::fs::write(&path, content).expect("write_file: write");
    std::fs::canonicalize(&path)
        .expect("write_file: canonicalize")
        .to_string_lossy()
        .into_owned()
}

/// Returns the contents of an embedded testdata fixture.
/// `path` is relative to `testdata/`, e.g. `"valid/minimal.mspec"`.
/// Panics if `path` is not a known fixture.
/// Mirrors Go's `testutil.ReadFixture(t, path)`.
pub fn read_fixture(path: &str) -> &'static str {
    match path {
        "valid/minimal.mspec" => {
            include_str!("../testdata/valid/minimal.mspec")
        }
        "valid/constitution.mspec" => {
            include_str!("../testdata/valid/constitution.mspec")
        }
        "valid/full.mspec" => {
            include_str!("../testdata/valid/full.mspec")
        }
        "valid/minimal.march" => {
            include_str!("../testdata/valid/minimal.march")
        }
        "valid/full.march" => {
            include_str!("../testdata/valid/full.march")
        }
        "valid/minimal.mtypes" => {
            include_str!("../testdata/valid/minimal.mtypes")
        }
        "valid/full.mtypes" => {
            include_str!("../testdata/valid/full.mtypes")
        }
        "valid/goldens/email-validation.mspec" => {
            include_str!("../testdata/valid/goldens/email-validation.mspec")
        }
        "valid/goldens/game-of-life.mspec" => {
            include_str!("../testdata/valid/goldens/game-of-life.mspec")
        }
        "valid/goldens/grammar-parser.mspec" => {
            include_str!("../testdata/valid/goldens/grammar-parser.mspec")
        }
        "valid/goldens/huffman.mspec" => {
            include_str!("../testdata/valid/goldens/huffman.mspec")
        }
        "valid/goldens/invariants-example.mspec" => {
            include_str!("../testdata/valid/goldens/invariants-example.mspec")
        }
        "valid/goldens/kafka.mspec" => {
            include_str!("../testdata/valid/goldens/kafka.mspec")
        }
        "valid/goldens/keyword-conflicts.mspec" => {
            include_str!("../testdata/valid/goldens/keyword-conflicts.mspec")
        }
        "valid/goldens/lru-cache.mspec" => {
            include_str!("../testdata/valid/goldens/lru-cache.mspec")
        }
        "valid/goldens/markdown-to-html.mspec" => {
            include_str!("../testdata/valid/goldens/markdown-to-html.mspec")
        }
        "valid/goldens/rate-limiter.mspec" => {
            include_str!("../testdata/valid/goldens/rate-limiter.mspec")
        }
        "valid/goldens/spec-linter.mspec" => {
            include_str!("../testdata/valid/goldens/spec-linter.mspec")
        }
        "valid/goldens/sudoku.mspec" => {
            include_str!("../testdata/valid/goldens/sudoku.mspec")
        }
        "valid/goldens/table-driven-parser.mspec" => {
            include_str!("../testdata/valid/goldens/table-driven-parser.mspec")
        }
        "valid/goldens/tic-tac-toe.mspec" => {
            include_str!("../testdata/valid/goldens/tic-tac-toe.mspec")
        }
        "invalid/active_no_rules.mspec" => {
            include_str!("../testdata/invalid/active_no_rules.mspec")
        }
        "invalid/duplicate_blocks.mspec" => {
            include_str!("../testdata/invalid/duplicate_blocks.mspec")
        }
        "invalid/duplicate_rule_id.mspec" => {
            include_str!("../testdata/invalid/duplicate_rule_id.mspec")
        }
        "invalid/empty_file.mspec" => {
            include_str!("../testdata/invalid/empty_file.mspec")
        }
        "invalid/empty_references.mspec" => {
            include_str!("../testdata/invalid/empty_references.mspec")
        }
        "invalid/exports_unknown_term.mspec" => {
            include_str!("../testdata/invalid/exports_unknown_term.mspec")
        }
        "invalid/missing_fields.mspec" => {
            include_str!("../testdata/invalid/missing_fields.mspec")
        }
        "invalid/missing_lang.mspec" => {
            include_str!("../testdata/invalid/missing_lang.mspec")
        }
        "invalid/missing_rule_header.mspec" => {
            include_str!("../testdata/invalid/missing_rule_header.mspec")
        }
        "invalid/no_version.mspec" => {
            include_str!("../testdata/invalid/no_version.mspec")
        }
        "invalid/unknown_status.mspec" => {
            include_str!("../testdata/invalid/unknown_status.mspec")
        }
        "invalid/weasel_words.mspec" => {
            include_str!("../testdata/invalid/weasel_words.mspec")
        }
        _ => panic!("unknown fixture: {path}"),
    }
}

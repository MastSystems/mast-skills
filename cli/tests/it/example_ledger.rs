//! Example-corpus drift guard.
//!
//! `examples/ledger` is the worked corpus the mast skills (`mine`, `check`,
//! `orient`, `dag-plan`) point at. `examples/grammar-tour` is its explicitly
//! synthetic companion for the small set of live grammar productions that do
//! not fit the mined example. Because `examples/` is excluded from the repo-root
//! `mast lint ci .` via `.mastignore`, nothing else guards these corpora -- this
//! test does. It fails if either example stops linting clean, or drops any
//! language construct its README still claims it demonstrates.
//!
//! These tests read committed files from the source tree, so they run under
//! `cargo test` (locally and in the pre-push `mast ci` gate) but skip cleanly
//! under a hermetic build sandbox (e.g. Bazel) where the worked example and the
//! skill files are not staged as runfiles. `repo_root()` returns `None` there
//! and every test short-circuits to a no-op rather than failing.

use std::path::{Path, PathBuf};

/// Locate the repository root by walking up from `CARGO_MANIFEST_DIR` until we
/// find the worked example. Resolved at runtime (not via `env!`) so this
/// compiles and runs under build systems that do not set the variable, and
/// returns `None` when the example is not reachable (hermetic sandbox).
fn repo_root() -> Option<PathBuf> {
    let start = std::env::var("CARGO_MANIFEST_DIR").ok()?;
    let mut dir: &Path = Path::new(&start);
    loop {
        if dir.join("examples/ledger/mast.toml").exists() {
            return Some(dir.to_path_buf());
        }
        dir = dir.parent()?;
    }
}

/// Run `body` with the repo root, or skip (no-op) when it is not reachable.
fn with_repo_root(body: impl FnOnce(&Path)) {
    match repo_root() {
        Some(root) => body(&root),
        None => eprintln!(
            "skipping example-ledger drift check: source tree not reachable \
             (hermetic sandbox); this guard runs under `cargo test`"
        ),
    }
}

/// All `.mspec` / `.march` / `.mtypes` bytes under an example's specs dir,
/// concatenated in a stable order.
fn specs_text(root: &Path, example: &str) -> String {
    let dir = root.join("examples").join(example).join("specs");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
        .filter_map(std::result::Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            matches!(
                p.extension().and_then(|x| x.to_str()),
                Some("mspec") | Some("march") | Some("mtypes")
            )
        })
        .collect();
    paths.sort();
    let mut buf = String::new();
    for p in paths {
        buf.push_str(
            &std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {e}", p.display())),
        );
        buf.push('\n');
    }
    buf
}

fn lint_clean_example(root: &Path, example: &str) {
    let path = root.join("examples").join(example);
    let findings = mast_lint::check(path.to_str().unwrap(), None);
    let errors: Vec<&mast_lint::Result> = findings
        .iter()
        .filter(|r| matches!(r.severity, mast_lint::Severity::Error))
        .collect();
    let detail: String = errors
        .iter()
        .map(|r| format!("\n  - {}", r.message))
        .collect();
    assert!(
        errors.is_empty(),
        "examples/{example} must lint clean (it is excluded from root `mast lint ci .`). {} error(s):{detail}",
        errors.len()
    );
}

/// The worked example must keep linking clean -- it is excluded from the
/// repo-root lint gate, so this is its only CI coverage.
#[test]
fn example_ledger_lints_clean() {
    with_repo_root(|root| {
        lint_clean_example(root, "ledger");
    });
}

/// The synthetic companion corpus is also excluded from the repo-root lint
/// gate, so it needs its own explicit coverage.
#[test]
fn example_grammar_tour_lints_clean() {
    with_repo_root(|root| {
        lint_clean_example(root, "grammar-tour");
    });
}

/// Drift guard: every language construct the skills/README advertise must still
/// appear in the corpus. Removing one (e.g. simplifying the example) fails here.
#[test]
fn example_ledger_demonstrates_every_construct() {
    with_repo_root(|root| {
        let text = specs_text(root, "ledger");
        let line_eq = |needle: &str| text.lines().any(|l| l == needle);
        let line_starts = |needle: &str| text.lines().any(|l| l.trim_start().starts_with(needle));

        let checks: &[(&str, bool)] = &[
            ("MUST", text.contains("MUST ")),
            ("MUST NOT", text.contains("MUST NOT")),
            ("SHOULD", text.contains("SHOULD ")),
            ("SHOULD NOT", text.contains("SHOULD NOT")),
            ("MAY", text.contains("MAY ")),
            ("When clause", line_starts("When ")),
            ("success.<name> oracle", text.contains("success.")),
            ("invariant.<name> oracle", text.contains("invariant.")),
            ("Invariant I<n> entry", text.contains("Invariant I")),
            ("open: marker", line_starts("open:")),
            ("Cites", line_starts("Cites ")),
            ("Define block", line_eq("Define")),
            ("Exports block", line_eq("Exports")),
            ("Boundary block", line_eq("Boundary")),
            ("References block", line_eq("References")),
            ("Targets block", line_eq("Targets")),
            ("Depends on", line_eq("Depends on")),
            ("extends header", line_starts("extends:")),
            ("pipe-block | body", line_starts("| ")),
            ("composes:", text.contains("composes:")),
            ("Compliance block", line_starts("Compliance ")),
            ("Tiers block", line_eq("Tiers")),
            ("kind: constitution", text.contains("kind: constitution")),
            ("roots:", text.contains("roots:")),
            ("default-edge-type", text.contains("default-edge-type")),
            ("empty-bracket edge -[]->", text.contains("-[]->")),
            (
                "edge debt annotation",
                text.contains("!overreach") || text.contains("!debt") || text.contains("!bypass"),
            ),
            ("Design anchor", text.contains("-design.md")),
            ("Plan anchor", text.contains("-plan.md")),
            ("non-active status", text.contains("status: pending")),
        ];

        let missing: Vec<&str> = checks
            .iter()
            .filter(|(_, ok)| !ok)
            .map(|(label, _)| *label)
            .collect();
        assert!(
            missing.is_empty(),
            "examples/ledger drifted -- these language constructs are no longer demonstrated, \
             but the skills/README still reference them: {missing:?}"
        );
    });
}

#[test]
fn example_grammar_tour_hosts_synthetic_only_constructs() {
    with_repo_root(|root| {
        let text = specs_text(root, "grammar-tour");
        assert!(
            text.lines()
                .map(str::trim_start)
                .any(|line| line.starts_with("component ") && line.contains(" extends ")),
            "examples/grammar-tour must keep hosting component `extends`"
        );
        assert!(
            text.contains("status: retired"),
            "examples/grammar-tour must keep hosting a fully retired spec"
        );
    });
}

/// The architecture shape the skills' "Worked example" sections describe.
#[test]
fn example_ledger_has_expected_shape() {
    with_repo_root(|root| {
        let ledger = root.join("examples/ledger");
        let (corpus, _issues) = crate::load_corpus(ledger.to_str().unwrap())
            .expect("examples/ledger loads as a corpus");
        assert!(
            corpus.domains().len() >= 3,
            "expected >= 3 domains (accounts, ledger, api), got {}",
            corpus.domains().len()
        );
        assert!(
            !corpus.constitutions().is_empty(),
            "expected a governance constitution (ledger-governance)"
        );
        assert!(
            corpus.specs(&mast_store::FacetSel::All).len() >= 6,
            "expected >= 6 feature/governance specs, got {}",
            corpus.specs(&mast_store::FacetSel::All).len()
        );
    });
}

/// The wiring must stay in place: each example-starved skill keeps its pointer
/// at the worked example.
#[test]
fn skills_point_at_the_example() {
    with_repo_root(|root| {
        let skills_dir = root.join("plugins/mast/skills");
        for skill in ["mine", "check", "orient", "dag-plan"] {
            let path = skills_dir.join(skill).join("SKILL.md");
            let body = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
            assert!(
                body.contains("examples/ledger"),
                "skill `{skill}` no longer references examples/ledger -- the worked-example \
                 pointer was removed"
            );
        }
    });
}

/// Tests for cli-api-contract#R2:
/// Five global flags on top-level Cli, never redeclared on any subcommand.
/// Constraints: flag_set, no_redeclaration, color_auto, root_alias, root_env.
use clap::Parser;
use mast_cli::{Cli, ColorChoice};
use mast_lang_testutil::{write_file, TempProject};
use std::process::Command;

// ─── flag_set: all five global flags parse correctly ─────────────────────────

#[test]
fn global_root_accepted_before_subcommand() {
    let cli = Cli::try_parse_from(["mast", "--root", "/some/path", "lint", "check"]).unwrap();
    assert_eq!(cli.root, "/some/path");
}

#[test]
fn global_root_defaults_to_dot() {
    let cli = Cli::try_parse_from(["mast", "lint", "check"]).unwrap();
    assert_eq!(cli.root, ".");
}

#[test]
fn global_quiet_accepted() {
    let cli = Cli::try_parse_from(["mast", "--quiet", "lint", "check"]).unwrap();
    assert!(cli.quiet);
}

#[test]
fn global_verbose_accepted() {
    let cli = Cli::try_parse_from(["mast", "--verbose", "lint", "check"]).unwrap();
    assert!(cli.verbose);
}

#[test]
fn global_strict_accepted() {
    let cli = Cli::try_parse_from(["mast", "--strict", "lint", "check"]).unwrap();
    assert!(cli.strict);
}

// ─── color_auto: --color value_enum with auto default and NO_COLOR support ───

#[test]
fn global_color_defaults_to_auto() {
    let cli = Cli::try_parse_from(["mast", "lint", "check"]).unwrap();
    assert!(matches!(cli.color, ColorChoice::Auto));
}

#[test]
fn global_color_accepts_always() {
    let cli = Cli::try_parse_from(["mast", "--color", "always", "lint", "check"]).unwrap();
    assert!(matches!(cli.color, ColorChoice::Always));
}

#[test]
fn global_color_accepts_never() {
    let cli = Cli::try_parse_from(["mast", "--color", "never", "lint", "check"]).unwrap();
    assert!(matches!(cli.color, ColorChoice::Never));
}

#[test]
fn global_color_accepts_auto_explicitly() {
    let cli = Cli::try_parse_from(["mast", "--color", "auto", "lint", "check"]).unwrap();
    assert!(matches!(cli.color, ColorChoice::Auto));
}

#[test]
fn global_color_rejects_invalid_value() {
    let result = Cli::try_parse_from(["mast", "--color", "rainbow", "lint", "check"]);
    assert!(
        result.is_err(),
        "--color rainbow must be rejected at parse time"
    );
}

#[test]
fn global_color_accepted_after_subcommand() {
    let cli = Cli::try_parse_from(["mast", "lint", "check", "--color", "never"]).unwrap();
    assert!(matches!(cli.color, ColorChoice::Never));
}

// ─── NO_COLOR env-var resolution ─────────────────────────────────────────────

#[test]
fn color_auto_resolves_never_when_no_color_set() {
    let resolved = ColorChoice::Auto.resolve_with_env(true);
    assert!(
        matches!(resolved, ColorChoice::Never),
        "NO_COLOR=1 must resolve Auto to Never"
    );
}

#[test]
fn color_auto_resolves_auto_when_no_color_absent() {
    let resolved = ColorChoice::Auto.resolve_with_env(false);
    assert!(
        matches!(resolved, ColorChoice::Auto),
        "without NO_COLOR, Auto must resolve to Auto"
    );
}

#[test]
fn color_always_ignores_no_color() {
    let resolved = ColorChoice::Always.resolve_with_env(true);
    assert!(
        matches!(resolved, ColorChoice::Always),
        "explicit --color always must not be overridden by NO_COLOR"
    );
}

#[test]
fn color_never_unaffected_by_no_color() {
    let resolved = ColorChoice::Never.resolve_with_env(true);
    assert!(matches!(resolved, ColorChoice::Never));
}

// ─── no_redeclaration: confirm global flags propagate to subcommands ─────────

#[test]
fn global_flags_propagate_to_list_subcommand() {
    let cli = Cli::try_parse_from(["mast", "--root", "/corpus", "list", "pending"]).unwrap();
    assert_eq!(cli.root, "/corpus");
}

#[test]
fn global_flags_propagate_to_list_specs_subcommand() {
    let cli = Cli::try_parse_from(["mast", "--root", "/corpus", "list", "specs"]).unwrap();
    assert_eq!(cli.root, "/corpus");
}

#[test]
fn global_flags_propagate_to_spec_subcommand() {
    let cli = Cli::try_parse_from(["mast", "--root", "/corpus", "spec", "read", "myspec"]).unwrap();
    assert_eq!(cli.root, "/corpus");
}

// ─── root_alias: -C is a short alias for --root ───────────────────────────────

#[test]
fn short_c_alias_sets_root() {
    let cli = Cli::try_parse_from(["mast", "-C", "/some/path", "lint", "check"]).unwrap();
    assert_eq!(cli.root, "/some/path");
}

#[test]
fn short_c_alias_propagates_to_subcommands() {
    let cli = Cli::try_parse_from(["mast", "-C", "/corpus", "list", "specs"]).unwrap();
    assert_eq!(cli.root, "/corpus");
}

// ─── root_env: MAST_ROOT env var sets root when flag is absent ────────────────

fn mast_bin() -> std::path::PathBuf {
    let p = mast_lang_testutil::mast_binary();
    if !p.exists() {
        let cargo = option_env!("CARGO").unwrap_or("cargo");
        let status = Command::new(cargo)
            .args(["build", "-p", "mast"])
            .status()
            .expect("failed to execute `cargo build -p mast`");
        assert!(
            status.success(),
            "failed to build mast binary for CLI env tests"
        );
    }
    assert!(
        p.exists(),
        "mast binary not at {p:?} — build with `cargo build` (cargo) \
         or declare `data = [\"//cmd/mast:mast\"]` on the rust_test (bazel)"
    );
    p
}

fn run_mast_with_env(args: &[&str], root: &str) -> std::process::Output {
    Command::new(mast_bin())
        .args(args)
        .env("MAST_ROOT", root)
        .output()
        .expect("failed to run mast process and capture output")
}

fn make_spec(proj: &TempProject, id: &str) {
    write_file(
        &proj.path,
        &format!("{id}.mspec"),
        &format!(
            "lang: mast/2\nspec: {id}\ntitle: {}\nstatus: draft\nversion: 1\n",
            id.to_ascii_uppercase()
        ),
    );
}

fn make_corpus(proj: &TempProject, spec_ids: &[&str]) {
    for id in spec_ids {
        make_spec(proj, id);
    }
}

#[test]
fn mast_root_env_sets_root() {
    let proj = TempProject::new();
    make_corpus(&proj, &["env-only"]);
    let out = run_mast_with_env(&["list", "specs", "--count"], &proj.path);
    assert!(
        out.status.success(),
        "list specs --count with MAST_ROOT must succeed; stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "1",
        "MAST_ROOT must set root when --root is absent"
    );
}

#[test]
fn explicit_root_flag_overrides_mast_root_env() {
    let env_proj = TempProject::new();
    make_corpus(&env_proj, &["env-only"]);
    let flag_proj = TempProject::new();
    make_corpus(&flag_proj, &["flag-one", "flag-two"]);
    let out = run_mast_with_env(
        &["--root", &flag_proj.path, "list", "specs", "--count"],
        &env_proj.path,
    );
    assert!(
        out.status.success(),
        "list specs with both --root and MAST_ROOT must succeed; stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "2",
        "--root/-C must override MAST_ROOT when both are set"
    );
}

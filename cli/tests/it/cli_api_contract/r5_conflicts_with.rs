//! Tests for cli-api-contract#R5:
//! Mutually exclusive flags MUST be declared with conflicts_with so the help
//! renderer surfaces the conflict. Runtime-only enforcement is forbidden.
//! Constraints: no_runtime_only_enforcement, fmt_three_way, symbols_three_way.

use clap::Parser;
use mast_cli::{Cli, Commands, LintCommand, ListCommand};

// ─── lint fmt pairwise exclusion ─────────────────────────────────────────────

/// R5 / fmt_three_way: --check and --diff must conflict at clap parse time.
#[test]
fn lint_fmt_check_and_diff_rejected_at_parse_time() {
    let result = Cli::try_parse_from(["mast", "lint", "fmt", "--check", "--diff"]);
    assert!(
        result.is_err(),
        "--check and --diff must be declared with conflicts_with so clap rejects them"
    );
}

/// R5 / fmt_three_way: --check and --stdout must conflict at clap parse time.
#[test]
fn lint_fmt_check_and_stdout_rejected_at_parse_time() {
    let result = Cli::try_parse_from(["mast", "lint", "fmt", "--check", "--stdout"]);
    assert!(
        result.is_err(),
        "--check and --stdout must be declared with conflicts_with"
    );
}

/// R5 / fmt_three_way: --diff and --stdout must conflict at clap parse time.
#[test]
fn lint_fmt_diff_and_stdout_rejected_at_parse_time() {
    let result = Cli::try_parse_from(["mast", "lint", "fmt", "--diff", "--stdout"]);
    assert!(
        result.is_err(),
        "--diff and --stdout must be declared with conflicts_with"
    );
}

/// R5 / no_runtime_only_enforcement: --write and --check must also conflict at
/// clap parse time (previously enforced only in the dispatcher body).
#[test]
fn lint_fmt_write_and_check_rejected_at_parse_time() {
    let result = Cli::try_parse_from(["mast", "lint", "fmt", "--write", "--check"]);
    assert!(
        result.is_err(),
        "--write and --check must be declared with conflicts_with, not checked at runtime"
    );
}

/// R5 / fmt_three_way: single flags are accepted (sanity check for each new flag).
#[test]
fn lint_fmt_diff_flag_accepted_alone() {
    let cli = Cli::try_parse_from(["mast", "lint", "fmt", "--diff"]).unwrap();
    match cli.command {
        Commands::Lint(a) => match a.subcommand {
            LintCommand::Fmt { diff, .. } => assert!(diff, "--diff should be set"),
            _ => panic!("expected Fmt"),
        },
        _ => panic!("expected Lint"),
    }
}

#[test]
fn lint_fmt_stdout_flag_accepted_alone() {
    let cli = Cli::try_parse_from(["mast", "lint", "fmt", "--stdout"]).unwrap();
    match cli.command {
        Commands::Lint(a) => match a.subcommand {
            LintCommand::Fmt { stdout, .. } => assert!(stdout, "--stdout should be set"),
            _ => panic!("expected Fmt"),
        },
        _ => panic!("expected Lint"),
    }
}

// ─── list symbols pairwise exclusion ─────────────────────────────────────────

/// R5 / symbols_three_way: --name and --prefix must conflict at clap parse time.
#[test]
fn list_symbols_name_and_prefix_rejected_at_parse_time() {
    let result = Cli::try_parse_from([
        "mast", "list", "symbols", "--name", "foo", "--prefix", "bar",
    ]);
    assert!(
        result.is_err(),
        "--name and --prefix must be declared with conflicts_with"
    );
}

/// R5 / symbols_three_way: --name and --search must conflict at clap parse time.
#[test]
fn list_symbols_name_and_search_rejected_at_parse_time() {
    let result = Cli::try_parse_from([
        "mast", "list", "symbols", "--name", "foo", "--search", "bar",
    ]);
    assert!(
        result.is_err(),
        "--name and --search must be declared with conflicts_with"
    );
}

/// R5 / symbols_three_way: --prefix and --search must conflict at clap parse time.
#[test]
fn list_symbols_prefix_and_search_rejected_at_parse_time() {
    let result = Cli::try_parse_from([
        "mast", "list", "symbols", "--prefix", "foo", "--search", "bar",
    ]);
    assert!(
        result.is_err(),
        "--prefix and --search must be declared with conflicts_with"
    );
}

/// Sanity check: each symbol filter is accepted alone.
#[test]
fn list_symbols_each_filter_accepted_alone() {
    Cli::try_parse_from(["mast", "list", "symbols", "--name", "foo"]).unwrap();
    Cli::try_parse_from(["mast", "list", "symbols", "--prefix", "bar"]).unwrap();
    Cli::try_parse_from(["mast", "list", "symbols", "--search", "baz"]).unwrap();
}

/// Sanity check: list symbols with no filter is accepted.
#[test]
fn list_symbols_no_filter_accepted() {
    let cli = Cli::try_parse_from(["mast", "list", "symbols"]).unwrap();
    match cli.command {
        Commands::List(a) => match a.subcommand {
            ListCommand::Symbols {
                name,
                prefix,
                search,
                ..
            } => {
                assert!(name.is_none());
                assert!(prefix.is_none());
                assert!(search.is_none());
            }
            _ => panic!("expected Symbols"),
        },
        _ => panic!("expected List"),
    }
}

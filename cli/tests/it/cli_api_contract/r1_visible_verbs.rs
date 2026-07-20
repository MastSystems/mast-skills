/// Tests for cli-api-contract#R1:
/// Visible verbs are exactly lint, spec, list, graph, describe, agent, cite, context.
/// The `internal` namespace is parsed but hidden from --help.
/// The retired namespaces inspect, query, init, hook do not exist at the top level.
use clap::Parser;
use mast_cli::Cli;
use std::process::Command;

fn mast_bin() -> std::path::PathBuf {
    let p = mast_lang_testutil::mast_binary();
    assert!(
        p.exists(),
        "mast binary not at {p:?} — build with `cargo build` (cargo) \
         or declare `data = [\"//cmd/mast:mast\"]` on the rust_test (bazel)"
    );
    p
}

fn run_mast(args: &[&str]) -> std::process::Output {
    Command::new(mast_bin())
        .args(args)
        .output()
        .expect("spawn mast")
}

// ─── no_inspect: inspect does not exist at top level ──────────────────────────

#[test]
fn inspect_is_not_a_top_level_command() {
    let result = Cli::try_parse_from(["mast", "inspect", "pending"]);
    assert!(
        result.is_err(),
        "mast inspect must not parse — inspect is retired"
    );
}

// ─── no_query: query does not exist at top level ──────────────────────────────

#[test]
fn query_is_not_a_top_level_command() {
    let result = Cli::try_parse_from(["mast", "query", "specs"]);
    assert!(
        result.is_err(),
        "mast query must not parse — query is retired"
    );
}

// ─── no_top_level_init_or_hook: init and hook do not exist at top level ───────

#[test]
fn init_is_not_a_top_level_command() {
    let result = Cli::try_parse_from(["mast", "init", "claude"]);
    assert!(
        result.is_err(),
        "mast init must not parse — init is retired; use mast agent init"
    );
}

#[test]
fn hook_is_not_a_top_level_command() {
    let result = Cli::try_parse_from(["mast", "hook", "block-mspec", "--op", "read"]);
    assert!(
        result.is_err(),
        "mast hook must not parse — hook is retired; use mast agent hook"
    );
}

// ─── visible verbs: exactly lint, spec, list, graph, describe, agent, cite ────

#[test]
fn all_visible_verbs_parse_correctly() {
    Cli::try_parse_from(["mast", "lint", "check"]).expect("lint must parse");
    Cli::try_parse_from(["mast", "spec", "read", "foo"]).expect("spec must parse");
    Cli::try_parse_from(["mast", "list", "specs"]).expect("list must parse");
    Cli::try_parse_from(["mast", "graph", "some-spec", "--edge", "deps"])
        .expect("graph must parse");
    Cli::try_parse_from(["mast", "describe", "stats"]).expect("describe must parse");
    Cli::try_parse_from(["mast", "agent", "init"]).expect("agent must parse");
    Cli::try_parse_from(["mast", "cite", "list"]).expect("cite must parse");
    Cli::try_parse_from(["mast", "context", "import"]).expect("context must parse");
    Cli::try_parse_from(["mast", "ci", "fmt"]).expect("ci must parse");
}

#[test]
fn context_import_and_onboard_subcommands_parse() {
    Cli::try_parse_from(["mast", "context", "import"]).expect("context import must parse");
    Cli::try_parse_from(["mast", "context", "import", "lang"])
        .expect("context import <path> must parse");
    Cli::try_parse_from(["mast", "context", "import", "--check"])
        .expect("context import --check must parse");
    Cli::try_parse_from(["mast", "context", "onboard"]).expect("context onboard must parse");
    Cli::try_parse_from(["mast", "context", "onboard", "lang", "--check"])
        .expect("context onboard <path> --check must parse");
}

// ─── internal_hidden: internal is parsed but absent from --help ───────────────

#[test]
fn internal_parses_but_is_hidden_from_help() {
    let parse_result = Cli::try_parse_from(["mast", "internal", "debug", "/dev/null"]);
    assert!(
        parse_result.is_ok(),
        "mast internal must be parseable even though it is hidden"
    );

    let out = run_mast(&["--help"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains("internal"),
        "mast --help must NOT show 'internal'; got:\n{stdout}"
    );
}

// ─── retired namespaces absent from --help ────────────────────────────────────

#[test]
fn help_does_not_mention_retired_namespaces() {
    let out = run_mast(&["--help"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    for retired in &["inspect", "query"] {
        assert!(
            !stdout.contains(retired),
            "mast --help must not mention retired namespace '{retired}'; got:\n{stdout}"
        );
    }
}

// ─── agent init and agent hook route correctly ────────────────────────────────

#[test]
fn agent_init_subcommand_parses() {
    let cli = Cli::try_parse_from(["mast", "agent", "init"]).unwrap();
    assert!(
        matches!(cli.command, mast_cli::Commands::Agent(_)),
        "agent init must route to Commands::Agent"
    );
}

#[test]
fn agent_hook_read_subcommand_parses() {
    Cli::try_parse_from(["mast", "agent", "hook", "read"])
        .expect("mast agent hook read must parse");
}

#[test]
fn agent_hook_edit_subcommand_parses() {
    Cli::try_parse_from(["mast", "agent", "hook", "edit"])
        .expect("mast agent hook edit must parse");
}

// ─── cli-api-contract R1 success.help_lists_verbs ─────────────────────────────

#[test]
fn help_lists_visible_verbs() {
    let out = run_mast(&["--help"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    for verb in &[
        "lint", "spec", "list", "graph", "describe", "agent", "cite", "context", "ci",
    ] {
        assert!(
            stdout.contains(verb),
            "mast --help must mention '{verb}'; got:\n{stdout}"
        );
    }
}

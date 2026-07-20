/// Tests for cli-api-contract#R15:
/// CLI is implemented via clap derive macros — no builder API, no hand-rolled argv,
/// no custom --help replacement; ArgAction::Append and SetTrue used correctly.
use clap::{error::ErrorKind, Parser};
use mast_cli::{Cli, Commands, DescribeCommand, ListCommand, StatusFilter};

// ─── derive_macros: all command trees parseable via derive API ────────────────

#[test]
fn all_top_level_verbs_parse_via_derive() {
    // Every visible top-level verb must parse correctly without any builder API.
    // `try_parse_from` relies entirely on the derive-generated `Parser` impl.
    assert!(Cli::try_parse_from(["mast", "lint", "check"]).is_ok());
    assert!(Cli::try_parse_from(["mast", "lint", "ci"]).is_ok());
    assert!(Cli::try_parse_from(["mast", "spec", "read", "foo"]).is_ok());
    assert!(Cli::try_parse_from(["mast", "list", "specs"]).is_ok());
    assert!(Cli::try_parse_from(["mast", "graph", "foo", "--edge", "deps"]).is_ok());
    assert!(Cli::try_parse_from(["mast", "describe", "stats"]).is_ok());
    assert!(Cli::try_parse_from(["mast", "agent", "init"]).is_ok());
}

// ─── arg_action_correctness: Append for repeated Vec<String> flags ────────────

#[test]
fn scope_file_flag_append_accumulates_multiple_values() {
    // `list scope --file a --file b` must accumulate both values via ArgAction::Append.
    let cli = Cli::try_parse_from([
        "mast", "list", "scope", "--file", "a.mspec", "--file", "b.mspec",
    ])
    .expect("scope with two --file flags must parse");
    let Commands::List(list) = cli.command else {
        panic!("expected List command");
    };
    let ListCommand::Scope { files, .. } = list.subcommand else {
        panic!("expected Scope subcommand");
    };
    assert_eq!(
        files,
        vec!["a.mspec", "b.mspec"],
        "ArgAction::Append must accumulate all --file values in order"
    );
}

#[test]
fn graduate_anchor_flag_append_accumulates_multiple_values() {
    // `describe graduate foo --anchor R1 --anchor R2` must accumulate via ArgAction::Append.
    let cli = Cli::try_parse_from([
        "mast", "describe", "graduate", "myspec", "--anchor", "R1", "--anchor", "R2",
    ])
    .expect("graduate with two --anchor flags must parse");
    let Commands::Describe(desc) = cli.command else {
        panic!("expected Describe command");
    };
    let DescribeCommand::Graduate { anchors, .. } = desc.subcommand else {
        panic!("expected Graduate subcommand");
    };
    assert_eq!(
        anchors,
        vec!["R1", "R2"],
        "ArgAction::Append must accumulate all --anchor values in order"
    );
}

// ─── no_custom_help: clap owns --help, not a hand-rolled handler ──────────────

#[test]
fn top_level_help_flag_returns_clap_display_help_error() {
    // If the CLI had replaced clap's --help, this would return a custom error or panic.
    // clap's derive macro yields ErrorKind::DisplayHelp.
    let err = match Cli::try_parse_from(["mast", "--help"]) {
        Err(e) => e,
        Ok(_) => panic!("--help must produce a clap error"),
    };
    assert_eq!(
        err.kind(),
        ErrorKind::DisplayHelp,
        "--help must be handled by clap's derive machinery, not a custom handler"
    );
}

#[test]
fn subcommand_help_flag_returns_clap_display_help_error() {
    let err = match Cli::try_parse_from(["mast", "list", "specs", "--help"]) {
        Err(e) => e,
        Ok(_) => panic!("subcommand --help must produce a clap error"),
    };
    assert_eq!(
        err.kind(),
        ErrorKind::DisplayHelp,
        "subcommand --help must be handled by clap's derive machinery"
    );
}

// ─── success.attribute_navigable: --status resolves to typed enum ─────────────

#[test]
fn status_flag_resolves_to_typed_enum_not_string() {
    // `list rules --status active` must arrive in dispatch as StatusFilter::Active,
    // proving the flag is an attribute on a derived field, not a runtime string match.
    let cli = Cli::try_parse_from(["mast", "list", "rules", "--status", "active"])
        .expect("--status active must parse");
    let Commands::List(list) = cli.command else {
        panic!("expected List command");
    };
    let ListCommand::Rules { status, .. } = list.subcommand else {
        panic!("expected Rules subcommand");
    };
    let s = status.expect("status must be Some after --status active");
    assert!(
        matches!(s, StatusFilter::Active),
        "--status active must parse to StatusFilter::Active, found {:?}",
        s
    );
}

#[test]
fn unknown_status_value_rejected_by_clap_not_dispatch() {
    // An unknown --status value must be rejected at clap parse time (derive validation),
    // never reaching the dispatcher body.
    let err = match Cli::try_parse_from(["mast", "list", "rules", "--status", "bogus"]) {
        Err(e) => e,
        Ok(_) => panic!("unknown --status value must fail at parse time"),
    };
    assert_eq!(
        err.kind(),
        ErrorKind::InvalidValue,
        "--status bogus must be rejected by clap's ValueEnum, not the dispatch body"
    );
}

// ─── declarative_first: subcommand hiding is a clap attribute, not runtime ────

#[test]
fn internal_subcommand_parses_but_is_hidden_from_help() {
    // The `internal` subcommand is hidden via `#[command(hide = true)]` — a clap attribute.
    // It must still parse (declarative hiding ≠ parse rejection).
    assert!(
        Cli::try_parse_from(["mast", "internal", "debug", "some/path.mspec"]).is_ok(),
        "hidden `internal` subcommand must still parse"
    );
    // And `agent hook read` is hidden similarly and must parse.
    assert!(
        Cli::try_parse_from(["mast", "agent", "hook", "read"]).is_ok(),
        "hidden `agent hook read` must still parse"
    );
}

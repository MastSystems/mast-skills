//! Tests for cli-api-contract#R3:
//! Every closed-set flag is a clap `ValueEnum` — accepted values declared at parse time,
//! invalid values rejected before dispatcher runs.
//! Constraints: enumerated_flags, no_string_match.

use clap::Parser;
use mast_cli::{Cli, Commands, ListCommand, StatusFilter, SymbolKind};

// ─── --status (enumerated_flags, no_string_match) ─────────────────────────────

#[test]
fn status_draft_accepted_on_list_specs() {
    let cli = Cli::try_parse_from(["mast", "list", "specs", "--status", "draft"]).unwrap();
    match cli.command {
        Commands::List(a) => match a.subcommand {
            ListCommand::Specs { status, .. } => {
                assert!(matches!(status, Some(StatusFilter::Draft)));
            }
            _ => panic!("expected Specs"),
        },
        _ => panic!("expected List"),
    }
}

#[test]
fn status_active_accepted_on_list_rules() {
    let cli = Cli::try_parse_from(["mast", "list", "rules", "--status", "active"]).unwrap();
    match cli.command {
        Commands::List(a) => match a.subcommand {
            ListCommand::Rules { status, .. } => {
                assert!(matches!(status, Some(StatusFilter::Active)));
            }
            _ => panic!("expected Rules"),
        },
        _ => panic!("expected List"),
    }
}

#[test]
fn status_all_variants_accepted() {
    for (val, expected) in [
        ("draft", StatusFilter::Draft),
        ("pending", StatusFilter::Pending),
        ("active", StatusFilter::Active),
        ("amended", StatusFilter::Amended),
        ("retired", StatusFilter::Retired),
    ] {
        let cli = Cli::try_parse_from(["mast", "list", "specs", "--status", val]).unwrap();
        match cli.command {
            Commands::List(a) => match a.subcommand {
                ListCommand::Specs { status, .. } => {
                    let s = status.expect("status should be Some");
                    assert_eq!(s.as_str(), expected.as_str(), "variant mismatch for {val}");
                }
                _ => panic!("expected Specs"),
            },
            _ => panic!("expected List"),
        }
    }
}

#[test]
fn status_invalid_rejected_at_parse_time() {
    let result = Cli::try_parse_from(["mast", "list", "specs", "--status", "garbage"]);
    assert!(
        result.is_err(),
        "--status garbage must be rejected at parse time"
    );
}

#[test]
fn status_absent_yields_none_not_empty_string() {
    let cli = Cli::try_parse_from(["mast", "list", "specs"]).unwrap();
    match cli.command {
        Commands::List(a) => match a.subcommand {
            ListCommand::Specs { status, .. } => {
                assert!(status.is_none(), "absent --status must parse as None");
            }
            _ => panic!("expected Specs"),
        },
        _ => panic!("expected List"),
    }
}

// ─── --kind on list symbols (enumerated_flags) ────────────────────────────────

#[test]
fn kind_all_is_default_on_list_symbols() {
    let cli = Cli::try_parse_from(["mast", "list", "symbols"]).unwrap();
    match cli.command {
        Commands::List(a) => match a.subcommand {
            ListCommand::Symbols { kind, .. } => {
                assert!(matches!(kind, SymbolKind::All));
            }
            _ => panic!("expected Symbols"),
        },
        _ => panic!("expected List"),
    }
}

#[test]
fn kind_ref_accepted_on_list_symbols() {
    let cli = Cli::try_parse_from(["mast", "list", "symbols", "--kind", "ref"]).unwrap();
    match cli.command {
        Commands::List(a) => match a.subcommand {
            ListCommand::Symbols { kind, .. } => {
                assert!(matches!(kind, SymbolKind::Ref));
            }
            _ => panic!("expected Symbols"),
        },
        _ => panic!("expected List"),
    }
}

#[test]
fn kind_target_accepted_on_list_symbols() {
    let cli = Cli::try_parse_from(["mast", "list", "symbols", "--kind", "target"]).unwrap();
    match cli.command {
        Commands::List(a) => match a.subcommand {
            ListCommand::Symbols { kind, .. } => {
                assert!(matches!(kind, SymbolKind::Target));
            }
            _ => panic!("expected Symbols"),
        },
        _ => panic!("expected List"),
    }
}

#[test]
fn kind_invalid_rejected_at_parse_time() {
    let result = Cli::try_parse_from(["mast", "list", "symbols", "--kind", "both"]);
    assert!(
        result.is_err(),
        "--kind both must be rejected at parse time"
    );
}

// ─── --direction (already ValueEnum since R11; confirmed here for R3) ─────────

#[test]
fn direction_invalid_rejected_at_parse_time() {
    let result = Cli::try_parse_from([
        "mast",
        "graph",
        "some-spec",
        "--edge",
        "deps",
        "--direction",
        "sideways",
    ]);
    assert!(
        result.is_err(),
        "--direction sideways must be rejected at parse time"
    );
}

// ─── --edge (already ValueEnum since R11; confirmed here for R3) ──────────────

#[test]
fn edge_invalid_rejected_at_parse_time() {
    let result = Cli::try_parse_from(["mast", "graph", "some-spec", "--edge", "both"]);
    assert!(
        result.is_err(),
        "--edge both must be rejected at parse time"
    );
}

// ─── --color (already ValueEnum since R2; confirmed here for R3) ──────────────

#[test]
fn color_invalid_rejected_at_parse_time() {
    let result = Cli::try_parse_from(["mast", "--color", "yellow", "lint", "check"]);
    assert!(
        result.is_err(),
        "--color yellow must be rejected at parse time"
    );
}

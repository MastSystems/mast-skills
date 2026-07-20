//! Tests for cli-api-contract#R4:
//! Every optional filter is `Option<T>` with no empty-string default sentinel.
//! Passing `--search=` (or any empty filter) errors at parse time.
//! Constraints: no_empty_default, parse_time_rejection.

use clap::Parser;
use mast_cli::{Cli, Commands, ListCommand};

// ─── absent filter yields None, not Some("") ──────────────────────────────────

#[test]
fn list_specs_absent_search_is_none() {
    let cli = Cli::try_parse_from(["mast", "list", "specs"]).unwrap();
    match cli.command {
        Commands::List(a) => match a.subcommand {
            ListCommand::Specs { search, .. } => {
                assert!(
                    search.is_none(),
                    "absent --search must parse as None, not Some(\"\")"
                );
            }
            _ => panic!("expected Specs"),
        },
        _ => panic!("expected List"),
    }
}

#[test]
fn list_specs_absent_file_is_none() {
    let cli = Cli::try_parse_from(["mast", "list", "specs"]).unwrap();
    match cli.command {
        Commands::List(a) => match a.subcommand {
            ListCommand::Specs { file, .. } => {
                assert!(file.is_none(), "absent --file must parse as None");
            }
            _ => panic!("expected Specs"),
        },
        _ => panic!("expected List"),
    }
}

#[test]
fn list_specs_absent_file_prefix_is_none() {
    let cli = Cli::try_parse_from(["mast", "list", "specs"]).unwrap();
    match cli.command {
        Commands::List(a) => match a.subcommand {
            ListCommand::Specs { file_prefix, .. } => {
                assert!(
                    file_prefix.is_none(),
                    "absent --file-prefix must parse as None"
                );
            }
            _ => panic!("expected Specs"),
        },
        _ => panic!("expected List"),
    }
}

#[test]
fn list_rules_absent_spec_is_none() {
    let cli = Cli::try_parse_from(["mast", "list", "rules"]).unwrap();
    match cli.command {
        Commands::List(a) => match a.subcommand {
            ListCommand::Rules { spec, .. } => {
                assert!(spec.is_none(), "absent --spec must parse as None");
            }
            _ => panic!("expected Rules"),
        },
        _ => panic!("expected List"),
    }
}

#[test]
fn list_refs_absent_spec_is_none() {
    let cli = Cli::try_parse_from(["mast", "list", "refs"]).unwrap();
    match cli.command {
        Commands::List(a) => match a.subcommand {
            ListCommand::Refs { spec, .. } => {
                assert!(spec.is_none(), "absent --spec must parse as None");
            }
            _ => panic!("expected Refs"),
        },
        _ => panic!("expected List"),
    }
}

#[test]
fn list_symbols_absent_name_prefix_search_are_none() {
    let cli = Cli::try_parse_from(["mast", "list", "symbols"]).unwrap();
    match cli.command {
        Commands::List(a) => match a.subcommand {
            ListCommand::Symbols {
                name,
                prefix,
                search,
                ..
            } => {
                assert!(name.is_none(), "absent --name must parse as None");
                assert!(prefix.is_none(), "absent --prefix must parse as None");
                assert!(search.is_none(), "absent --search must parse as None");
            }
            _ => panic!("expected Symbols"),
        },
        _ => panic!("expected List"),
    }
}

// ─── non-empty value accepted ──────────────────────────────────────────────────

#[test]
fn list_specs_search_with_value_accepted() {
    let cli = Cli::try_parse_from(["mast", "list", "specs", "--search", "foo"]).unwrap();
    match cli.command {
        Commands::List(a) => match a.subcommand {
            ListCommand::Specs { search, .. } => {
                assert_eq!(search.as_deref(), Some("foo"));
            }
            _ => panic!("expected Specs"),
        },
        _ => panic!("expected List"),
    }
}

#[test]
fn list_rules_spec_with_value_accepted() {
    let cli = Cli::try_parse_from(["mast", "list", "rules", "--spec", "core"]).unwrap();
    match cli.command {
        Commands::List(a) => match a.subcommand {
            ListCommand::Rules { spec, .. } => {
                assert_eq!(spec.as_deref(), Some("core"));
            }
            _ => panic!("expected Rules"),
        },
        _ => panic!("expected List"),
    }
}

// ─── empty string rejected at parse time ──────────────────────────────────────

#[test]
fn list_specs_empty_search_rejected_at_parse_time() {
    let result = Cli::try_parse_from(["mast", "list", "specs", "--search="]);
    assert!(
        result.is_err(),
        "--search= must be rejected at parse time, not silently match all"
    );
}

#[test]
fn list_specs_empty_file_rejected_at_parse_time() {
    let result = Cli::try_parse_from(["mast", "list", "specs", "--file="]);
    assert!(result.is_err(), "--file= must be rejected at parse time");
}

#[test]
fn list_specs_empty_file_prefix_rejected_at_parse_time() {
    let result = Cli::try_parse_from(["mast", "list", "specs", "--file-prefix="]);
    assert!(
        result.is_err(),
        "--file-prefix= must be rejected at parse time"
    );
}

#[test]
fn list_rules_empty_spec_rejected_at_parse_time() {
    let result = Cli::try_parse_from(["mast", "list", "rules", "--spec="]);
    assert!(result.is_err(), "--spec= must be rejected at parse time");
}

#[test]
fn list_refs_empty_spec_rejected_at_parse_time() {
    let result = Cli::try_parse_from(["mast", "list", "refs", "--spec="]);
    assert!(result.is_err(), "--spec= must be rejected at parse time");
}

#[test]
fn list_refs_empty_search_rejected_at_parse_time() {
    let result = Cli::try_parse_from(["mast", "list", "refs", "--search="]);
    assert!(result.is_err(), "--search= must be rejected at parse time");
}

#[test]
fn list_targets_empty_search_rejected_at_parse_time() {
    let result = Cli::try_parse_from(["mast", "list", "targets", "--search="]);
    assert!(result.is_err(), "--search= must be rejected at parse time");
}

#[test]
fn list_defines_empty_name_rejected_at_parse_time() {
    let result = Cli::try_parse_from(["mast", "list", "defines", "--name="]);
    assert!(result.is_err(), "--name= must be rejected at parse time");
}

#[test]
fn list_symbols_empty_name_rejected_at_parse_time() {
    let result = Cli::try_parse_from(["mast", "list", "symbols", "--name="]);
    assert!(result.is_err(), "--name= must be rejected at parse time");
}

#[test]
fn list_symbols_empty_prefix_rejected_at_parse_time() {
    let result = Cli::try_parse_from(["mast", "list", "symbols", "--prefix="]);
    assert!(result.is_err(), "--prefix= must be rejected at parse time");
}

#[test]
fn list_symbols_empty_search_rejected_at_parse_time() {
    let result = Cli::try_parse_from(["mast", "list", "symbols", "--search="]);
    assert!(result.is_err(), "--search= must be rejected at parse time");
}

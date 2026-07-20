//! Filter-flag parsing for `mast query` subcommands.
//!
//! **Per §6.1 Move 9 / §6.2 C1:** consolidates the 6 copies of
//! `count_nonempty(&[...]) > 1` mutual-exclusion checks and 5-arm `if/else`
//! decision trees that used to live across `cli/src/query.rs` (~90 LoC).
//! Each `run_query_*` runner now calls [`select_or_exit`] once and dispatches
//! to one of the seven generic [`mast_store::Corpus`] facet methods.

use mast_lang_ast::{Lifecycle, SpecId};
use mast_store::{FacetSel, FilterError};
use std::io::Write;

/// Builds a [`FacetSel`] from the at-most-one mutually-exclusive flag set
/// permitted on a given subcommand. Caller passes `(flag_name, value)`
/// pairs in the order Go's stderr lists them so [`FilterError`]'s `Display`
/// byte-matches Go's wording exactly.
pub(crate) fn parse_filter_flags(
    subcommand: &'static str,
    flags: &[(&'static str, &str)],
) -> Result<FacetSel, FilterError> {
    let mut chosen: Option<(&'static str, &str)> = None;
    let mut count = 0usize;
    for (name, value) in flags {
        if !value.is_empty() {
            count += 1;
            chosen = Some((name, value));
        }
    }
    if count > 1 {
        return Err(FilterError::MutuallyExclusive {
            subcommand,
            flags: flags.iter().map(|(n, _)| *n).collect(),
        });
    }
    Ok(match chosen {
        None => FacetSel::All,
        Some((name, value)) => match name {
            "--spec" => FacetSel::BySpec(SpecId::from(value)),
            "--status" => FacetSel::ByStatus(Lifecycle::from_literal(value)),
            "--file" => FacetSel::ByFile(value.to_string()),
            "--file-prefix" => FacetSel::ByFilePrefix(value.to_string()),
            "--name" => FacetSel::ByName(value.to_string()),
            "--search" => FacetSel::Search(value.to_string()),
            _ => FacetSel::All, // unreachable: every call site uses static literals.
        },
    })
}

/// Wraps [`parse_filter_flags`] with the stderr-write-on-error path so each
/// runner becomes one `let Some(sel) = ... else { return 1; };` line instead
/// of an 11-line match block. Returning `Option` (rather than `Result<_, i32>`)
/// lets the call site use `let-else` to early-return; the helper has already
/// written the error message to stderr.
pub(crate) fn select_or_exit(
    subcommand: &'static str,
    flags: &[(&'static str, &str)],
    err: &mut dyn Write,
) -> Option<FacetSel> {
    match parse_filter_flags(subcommand, flags) {
        Ok(sel) => Some(sel),
        Err(e) => {
            writeln!(err, "{}", e).ok();
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_filter_flags_returns_all_when_no_flags_set() {
        let sel = parse_filter_flags("query specs", &[("--status", ""), ("--search", "")])
            .expect("no flags must succeed");
        assert!(matches!(sel, FacetSel::All));
    }

    #[test]
    fn parse_filter_flags_returns_error_on_mutually_exclusive() {
        let err = parse_filter_flags("query rules", &[("--spec", "core"), ("--status", "active")])
            .expect_err("two flags must error");
        assert_eq!(
            err.to_string(),
            "query rules: --spec and --status are mutually exclusive"
        );
    }

    #[test]
    fn parse_filter_flags_returns_error_with_oxford_comma_for_three_flags() {
        let err = parse_filter_flags(
            "query defines",
            &[("--spec", "a"), ("--name", "b"), ("--search", "c")],
        )
        .expect_err("three flags must error");
        assert_eq!(
            err.to_string(),
            "query defines: --spec, --name, and --search are mutually exclusive"
        );
    }

    #[test]
    fn parse_filter_flags_returns_error_with_oxford_comma_for_four_flags() {
        let err = parse_filter_flags(
            "query specs",
            &[
                ("--status", "active"),
                ("--file", "f"),
                ("--file-prefix", "p"),
                ("--search", "s"),
            ],
        )
        .expect_err("four flags must error");
        assert_eq!(
            err.to_string(),
            "query specs: --status, --file, --file-prefix, and --search are mutually exclusive"
        );
    }

    #[test]
    fn parse_filter_flags_constructs_typed_variant_per_flag_name() {
        let s = parse_filter_flags("query specs", &[("--status", "active"), ("--file", "")])
            .expect("ok");
        match s {
            FacetSel::ByStatus(Lifecycle::Active) => {}
            other => panic!("expected ByStatus(Active), got {:?}", other),
        }

        let s = parse_filter_flags("query defines", &[("--name", "greeting")]).expect("ok");
        match s {
            FacetSel::ByName(n) => assert_eq!(n, "greeting"),
            other => panic!("expected ByName, got {:?}", other),
        }

        let s = parse_filter_flags("query refs", &[("--search", "Lint")]).expect("ok");
        match s {
            FacetSel::Search(q) => assert_eq!(q, "Lint"),
            other => panic!("expected Search, got {:?}", other),
        }
    }
}

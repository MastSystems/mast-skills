#![forbid(unsafe_code)]

//! `mast-parity-cargo-bazel` gate binary.
//!
//! Walks the workspace and asserts that first-party (workspace-internal)
//! dependency edges match between every crate's `Cargo.toml` and its
//! `BUILD.bazel`. Exit code: `0` = parity, `1` = drift, `2` = internal error.
//!
//! Root resolution order:
//!   1. `--root <path>` flag,
//!   2. `$BUILD_WORKSPACE_DIRECTORY` (set by `bazel run`),
//!   3. walk up from the current directory for the `[workspace]` Cargo.toml.

use std::path::PathBuf;
use std::process::ExitCode;

use mast_parity_cargo_bazel::{check_workspace, find_workspace_root};

fn main() -> ExitCode {
    let mut json = false;
    let mut root_arg: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--format" => {
                json = matches!(args.next().as_deref(), Some("json"));
            }
            "--root" => {
                root_arg = args.next().map(PathBuf::from);
            }
            "-h" | "--help" => {
                eprintln!(
                    "mast-parity-cargo-bazel: check cargo<->bazel first-party dep parity\n\n\
                     usage: check [--root <dir>] [--format text|json]"
                );
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("unknown argument: {other}");
                return ExitCode::from(2);
            }
        }
    }

    let root = match root_arg
        .or_else(|| std::env::var_os("BUILD_WORKSPACE_DIRECTORY").map(PathBuf::from))
    {
        Some(r) => r,
        None => {
            let cwd = match std::env::current_dir() {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("error: cannot read current dir: {e}");
                    return ExitCode::from(2);
                }
            };
            match find_workspace_root(&cwd) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("error: {e}");
                    return ExitCode::from(2);
                }
            }
        }
    };

    let report = match check_workspace(&root) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::from(2);
        }
    };

    if json {
        match serde_json::to_string_pretty(&report) {
            Ok(s) => println!("{s}"),
            Err(e) => {
                eprintln!("error: serializing report: {e}");
                return ExitCode::from(2);
            }
        }
    } else {
        println!("{}", report.render());
    }

    if report.has_drift() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

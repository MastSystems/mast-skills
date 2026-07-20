#![forbid(unsafe_code)]

//! `gen-mise` — generate the workspace `mise.toml` from its source-of-truth pins.
//!
//!   gen-mise --emit <MODULE.bazel> <package.json>   print mise.toml to stdout
//!                                                    (used by the //tools/gen-mise
//!                                                    genrule that feeds the
//!                                                    `mise_check` diff_test)
//!   gen-mise --write [--root <dir>]                  write mise.toml into the tree
//!
//! The pure generation logic lives in the library; this is the imperative shell
//! that does filesystem I/O. The freshness gate is the `diff_test` (rides
//! `bazel test //...`), so there is no `--check` here.
//!
//! Exit codes: `0` = ok, `2` = usage / I-O / parse error.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use mast_tools_gen_mise::generate;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--emit") => emit(&args[1..]),
        Some("--write") => write_cmd(&args[1..]),
        None | Some("-h") | Some("--help") => {
            usage();
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("unknown argument: {other}\n");
            usage();
            ExitCode::from(2)
        }
    }
}

fn usage() {
    eprintln!(
        "gen-mise: generate the workspace mise.toml from its source-of-truth pins\n\n\
         usage:\n  \
           gen-mise --emit <MODULE.bazel> <package.json>   # print to stdout\n  \
           gen-mise --write [--root <dir>]                 # write <root>/mise.toml"
    );
}

/// `--emit <module> <pkgjson>`: read the two named files and print mise.toml.
fn emit(rest: &[String]) -> ExitCode {
    let [module_path, pkg_path] = rest else {
        eprintln!("error: --emit takes exactly <MODULE.bazel> <package.json>");
        return ExitCode::from(2);
    };
    let text = match render_from_files(Path::new(module_path), Path::new(pkg_path)) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::from(2);
        }
    };
    print!("{text}");
    ExitCode::SUCCESS
}

/// `--write [--root <dir>]`: regenerate <root>/mise.toml in place.
fn write_cmd(rest: &[String]) -> ExitCode {
    let mut root_arg: Option<PathBuf> = None;
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--root" => root_arg = it.next().map(PathBuf::from),
            other => {
                eprintln!("unknown argument: {other}");
                return ExitCode::from(2);
            }
        }
    }
    let root = match resolve_root(root_arg) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::from(2);
        }
    };
    let text = match render_from_files(&root.join("MODULE.bazel"), &root.join("web/package.json")) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::from(2);
        }
    };
    let mise_path = root.join("mise.toml");
    if let Err(e) = std::fs::write(&mise_path, &text) {
        eprintln!("error: writing {}: {e}", mise_path.display());
        return ExitCode::from(2);
    }
    println!("wrote {}", mise_path.display());
    ExitCode::SUCCESS
}

fn render_from_files(module: &Path, pkg: &Path) -> Result<String, Box<dyn std::error::Error>> {
    let module_text = std::fs::read_to_string(module)?;
    let pkg_text = std::fs::read_to_string(pkg)?;
    Ok(generate(&module_text, &pkg_text)?)
}

fn resolve_root(root_arg: Option<PathBuf>) -> Result<PathBuf, String> {
    if let Some(r) = root_arg {
        return Ok(r);
    }
    if let Some(r) = std::env::var_os("BUILD_WORKSPACE_DIRECTORY") {
        return Ok(PathBuf::from(r));
    }
    let cwd = std::env::current_dir().map_err(|e| format!("cannot read current dir: {e}"))?;
    let mut dir = cwd.as_path();
    loop {
        if dir.join("MODULE.bazel").is_file() {
            return Ok(dir.to_path_buf());
        }
        match dir.parent() {
            Some(p) => dir = p,
            None => return Err("could not find MODULE.bazel walking up from cwd".to_string()),
        }
    }
}

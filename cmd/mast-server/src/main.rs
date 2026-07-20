#![forbid(unsafe_code)]
//! `mast-server` — the PURE GraphQL daemon (ADR-009 D2, serve-daemon v4).
//!
//! After the two-binary split this binary is a daemon-only counterpart of the
//! thin `mast` client at `cmd/mast`. It links ONLY `{mast-serve, mast-lsp, clap}`
//! (the corpus read/write surface, GraphQL projection, in-process executor, and
//! schema-dump are all the client's job) and parses ONLY its own closed verb set
//! `{serve, lsp}` (cli-api-contract v5 R26) via [`cli::ServerCli`] — it does NOT
//! use the shared `mast_cli::Cli` and does NOT go through
//! `mast_cli::run_with_handlers`.
//!
//! Operationally: `mast-server serve …` starts the HTTP daemon and
//! `mast-server lsp` starts the editor transport. Corpus/dev verbs are
//! unparseable here (clap unknown-subcommand, exit 2) — run them on `mast`.

use clap::Parser;

use crate::cli::{ServerCli, ServerCommand};

mod cli;
mod lsp;
mod serve;

fn main() {
    let cli = ServerCli::parse();
    let root = cli.root;
    let mut err = std::io::stderr();
    let code = match cli.command {
        ServerCommand::Serve(args) => serve::run_serve(args, &root, &mut err),
        ServerCommand::Lsp(args) => lsp::run_lsp(args, &mut err),
    };
    std::process::exit(code);
}

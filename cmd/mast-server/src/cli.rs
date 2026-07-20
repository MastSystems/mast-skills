#![forbid(unsafe_code)]
//! `mast-server` CLI surface (serve-daemon v4 R1/R2, cli-api-contract v5 R26).
//!
//! After the ADR-009 D2 two-binary split, `mast-server` is a PURE GraphQL
//! daemon: its closed verb set is exactly `{serve, lsp}`. It owns its own clap
//! surface (`ServerCli`) rather than re-using the shared `mast_cli::Cli`, so the
//! daemon links only `{mast-serve, mast-lsp, clap}` — never the corpus read/write
//! stack. The corpus verbs (`list`, `describe`, `graph`, `spec`, `lint`, …) live
//! on the thin `mast` client at `cmd/mast` and are *unparseable* here (a clap
//! unknown-subcommand error, exit 2 — cli-api-contract v5 R26).
//!
//! The `ServeArgs`/`LspArgs` definitions live here (not in `mast-serve`/`mast-lsp`)
//! so the daemon library crates stay clap-free; the binary is the single place
//! that owns the argument-parsing surface. The nine `ServeArgs` fields are copied
//! verbatim from the pre-split `mast_cli::ServeArgs` (serve-daemon R2) and mapped
//! byte-identically into `mast_serve::Config` by [`crate::serve::run_serve`].

use clap::{Parser, Subcommand};

/// Top-level `mast-server` CLI. `name = "mast-server"` so `--version` prints
/// `mast-server <ver>` and `--help` is headed by the daemon program name.
#[derive(Parser)]
#[command(
    name = "mast-server",
    about = "GraphQL daemon and language server for the mast spec corpus",
    version
)]
pub struct ServerCli {
    /// Spec discovery root. The global default; `serve`'s own `--root` overrides
    /// per-invocation (serve-daemon R2 / cli-api-contract R2 `no_redeclaration`).
    #[arg(long, global = true, default_value = ".")]
    pub root: String,
    #[command(subcommand)]
    pub command: ServerCommand,
}

/// The closed `mast-server` verb set: exactly `serve` and `lsp`
/// (cli-api-contract v5 R26 `server_closed_verbs`).
#[derive(Subcommand)]
pub enum ServerCommand {
    /// Run the HTTP daemon serving the projection-schema GraphQL endpoint (and
    /// the embedded web frontend assets).
    Serve(ServeArgs),
    /// Run the Language Server Protocol adapter on stdio. The workspace root is
    /// resolved exclusively from the LSP initialize handshake
    /// (`workspaceFolders[0]`, then `rootUri`) per `lsp-adapter` R7
    /// `workspace_root_from_lsp` — this subcommand accepts no positional
    /// argument and no `--root` flag.
    Lsp(LspArgs),
}

/// Per `lsp-adapter` R7 `workspace_root_from_lsp` the `lsp` subcommand takes no
/// positional argument and no `--root` flag. The workspace root is resolved
/// exclusively from the LSP initialize handshake.
#[derive(Parser)]
pub struct LspArgs {}

/// Per `serve-daemon` R2 the `serve` subcommand accepts nine arguments:
/// `--port` (default 3030), `--bind` (default 127.0.0.1), `--socket`, `--root`
/// (default `.`), `--db`, `--open`, `--cors-origin` (repeatable), `--dev`, and
/// `--idle-timeout`.
///
/// These fields are copied VERBATIM from the pre-split `mast_cli::ServeArgs`;
/// the field set and defaults must stay byte-identical or the auto-start socket
/// path and the parity tests break.
#[derive(Parser)]
pub struct ServeArgs {
    /// TCP port to bind on (default 3030 per R2 `defaults`)
    #[arg(long, default_value_t = 3030)]
    pub port: u16,
    /// IP / hostname to bind on (default 127.0.0.1 per R2 `defaults`
    /// and `cors_localhost_only`). A security warning is emitted when this is
    /// overridden to a non-loopback address.
    #[arg(long, default_value = "127.0.0.1")]
    pub bind: String,
    /// Unix socket path. When set, the daemon listens on this socket instead of
    /// the TCP port. Used by the auto-start path (`--endpoint auto`).
    #[arg(long)]
    pub socket: Option<String>,
    /// Spec discovery root (defaults to the global `--root`; pass to override
    /// per-invocation).
    #[arg(long, default_value = ".")]
    pub root: String,
    /// Path to the redb database file. When set, the daemon reads the corpus
    /// from the database instead of re-parsing .mspec files. Omit to auto-detect
    /// `<root>/mast.redb` or fall back to live parsing.
    #[arg(long)]
    pub db: Option<String>,
    /// Open the daemon's URL in the default browser on startup.
    #[arg(long, default_value_t = false)]
    pub open: bool,
    /// Allowed CORS Origin header value. Repeatable. Wildcards are rejected per
    /// R5 `no_wildcard_cors`.
    #[arg(long = "cors-origin", action = clap::ArgAction::Append)]
    pub cors_origin: Vec<String>,
    /// Enable GraphiQL on GET /graphql per R3 `get_introspection_dev_only`.
    #[arg(long, default_value_t = false)]
    pub dev: bool,
    /// Self-terminate after this many seconds without a served request
    /// (serve-daemon R9 `idle_flag`). 0 runs until signalled — the default for
    /// an explicitly started `mast serve`; the auto-start path passes a non-zero
    /// TTL per R9 `auto_start_ttl`.
    #[arg(long = "idle-timeout", default_value_t = 0)]
    pub idle_timeout: u64,
}

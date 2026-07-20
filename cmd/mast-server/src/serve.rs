//! `mast serve` subcommand body.
//!
//! Per `serve-daemon` R2, `mast serve` launches the HTTP daemon that
//! exposes the projection-schema GraphQL surface. The body translates
//! the clap-parsed [`ServeArgs`] into a [`mast_serve::Config`] and
//! delegates to [`mast_serve::run`], mapping the typed
//! [`mast_serve::Error`] surface to the exit codes documented in
//! `cli-api-contract` R7:
//!
//! * 0 — clean SIGINT / SIGTERM shutdown.
//! * 1 — user error (bad bind, port in use, `--cors-origin '*'`,
//!   invalid CORS Origin header value).
//! * 3 — internal error (corpus load, server panic).
//!
//! This file lives in the `mast-server` daemon binary crate so the HTTP
//! daemon dependency closure (`axum`, `tokio`, `tower-http`, `rust-embed`,
//! etc.) stays entirely off the `mast` client. `cmd/mast-server/src/main.rs`
//! dispatches the clap-parsed `ServerCommand::Serve(args)` here directly.

#![forbid(unsafe_code)]

use std::io::Write;

use crate::cli::ServeArgs;

/// Body of `mast serve`. Returns the process exit code per
/// `cli-api-contract` R7.
pub fn run_serve(args: ServeArgs, root: &str, err: &mut dyn Write) -> i32 {
    // The global `--root` is the documented default; if the subcommand
    // explicitly overrides via `--root` on `mast serve` itself we'd
    // surface it here, but per R2 the global flag is the source of
    // truth (`cli-api-contract` R2 `no_redeclaration`).
    let effective_root = if !args.root.is_empty() && args.root != "." {
        args.root.clone()
    } else {
        root.to_string()
    };

    let config = mast_serve::Config {
        port: args.port,
        bind: args.bind,
        socket: args.socket,
        root: effective_root,
        db: args.db,
        open: args.open,
        cors_origin: args.cors_origin,
        dev: args.dev,
        // R9 `idle_flag`: 0 means run until signalled.
        idle_timeout: (args.idle_timeout > 0)
            .then(|| std::time::Duration::from_secs(args.idle_timeout)),
    };

    match mast_serve::run(config) {
        Ok(()) => 0,
        Err(mast_serve::Error::UserError(msg)) => {
            let _ = writeln!(err, "mast serve: {msg}");
            1
        }
        Err(mast_serve::Error::Bind { addr, source }) => {
            let _ = writeln!(err, "mast serve: bind {addr} failed: {source}");
            1
        }
        Err(mast_serve::Error::CorpusLoad(msg)) => {
            let _ = writeln!(err, "mast serve: corpus load failed: {msg}");
            3
        }
        Err(mast_serve::Error::Serve(source)) => {
            let _ = writeln!(err, "mast serve: server error: {source}");
            3
        }
        Err(mast_serve::Error::Cors(cors_err)) => {
            // R5 `no_wildcard_cors`: a wildcard `--cors-origin` value
            // (or any otherwise-invalid origin) is a user error.
            let _ = writeln!(err, "mast serve: {cors_err}");
            1
        }
        Err(mast_serve::Error::Db(db_err)) => {
            let _ = writeln!(err, "mast serve: database: {db_err}");
            3
        }
    }
}

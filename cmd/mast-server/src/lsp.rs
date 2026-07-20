//! `mast lsp` binary-side dispatcher.
//!
//! Maps `mast_lsp::Error` to the cli-api-contract R7 exit-code set:
//!
//! * Clean `shutdown` -> `exit` sequence -> code 0 (R7 `success_path`).
//! * `exit` without prior `shutdown` -> code 1 (R7 `user_error_path`,
//!   matches `lsp-adapter` R1 `shutdown_then_exit`).
//! * Any other lifecycle / transport error -> code 3 (R7 `internal_path`).
//! * Panic during `initialize` -> code 3 (R6 `no_panic_in_initialize`).
//!
//! `mast-lsp`'s own `main_loop` already wraps per-handler dispatch in
//! `catch_unwind`; this binding only needs to guard the pre-initialized
//! window (the `initialize` handshake plus io-thread startup).

#![forbid(unsafe_code)]

use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};

use mast_lsp::{Error, LifecycleError};

use crate::cli::LspArgs;

pub fn run_lsp(_args: LspArgs, err: &mut dyn Write) -> i32 {
    match catch_unwind(AssertUnwindSafe(mast_lsp::run)) {
        Ok(Ok(())) => 0,
        Ok(Err(Error::Lifecycle(LifecycleError::ExitWithoutShutdown))) => 1,
        Ok(Err(e)) => {
            let _ = writeln!(err, "mast lsp: {e}");
            3
        }
        Err(_) => {
            let _ = writeln!(
                err,
                "mast lsp: internal error during initialize; see CLI logs"
            );
            3
        }
    }
}

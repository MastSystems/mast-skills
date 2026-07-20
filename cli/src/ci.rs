#![forbid(unsafe_code)]
//! `mast ci` — the unified CI gate. Single source of truth for what counts
//! as "ci passing" across .github/workflows/, lefthook.yml, and local dev.
//!
//! Per cli-api-contract R22 ci_gate_unified: every workflow and lefthook
//! command delegates here. Adding or removing a gate is a one-line edit in
//! the [`GATES`] table; CI parallelism is preserved because each workflow
//! job and lefthook pre-push command invokes `mast ci <gate>` for its
//! single slot, while local devs invoke `mast ci` to run every gate
//! sequentially with fail-fast.
//!
//! The `specs` gate is the only one that runs in-process (calls
//! `run_lint_ci` directly); the others spawn subprocesses (`cargo fmt`,
//! `cargo clippy`, `cargo test`, `cargo machete`, `keep-sorted`). Per
//! ci-gates R6 ci_subprocess_scoped, subprocess spawning is *permitted*
//! inside `mast ci` even though several merged specs (agents-import,
//! context-onboard, context-render) forbid it in their own ops — those
//! invariants are scoped to those specific operations, not to `mast`
//! globally.

use std::io::Write;
use std::process::Command;

/// The full ordered gate set. Sequential execution order. Adding or
/// removing a gate is a one-line edit here.
pub(crate) const GATES: &[&str] = &[
    "fmt",
    "clippy",
    "test",
    "machete",
    "keep-sorted",
    "specs",
    "perf",
];

/// Public entry point for `mast ci [gate] [--phase <p>]`. Returns the
/// maximum exit code across all gates run (per cli-api-contract R7
/// max-severity-wins). `phase` is forwarded only to the `test` gate; it
/// is silently ignored for every other gate so a single workflow step
/// can pass `--phase` unconditionally.
#[allow(clippy::too_many_arguments)]
pub fn run_ci(
    root: &str,
    gate: Option<&str>,
    phase: Option<&str>,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
    in_process_exec: &crate::read_transport::InProcessExec,
    stateless_exec: &crate::read_transport::StatelessExec,
) -> i32 {
    let gates: Vec<&str> = match gate {
        None => GATES.to_vec(),
        Some("all") => GATES.to_vec(),
        Some(g) if GATES.contains(&g) => vec![g],
        Some(g) => {
            writeln!(stderr, "mast ci: unknown gate: {}", g).ok();
            writeln!(stderr, "available gates: {}", GATES.join(", ")).ok();
            return 1;
        }
    };

    let mut worst: i32 = 0;
    for g in &gates {
        let code = run_gate(
            g,
            root,
            phase,
            stdout,
            stderr,
            in_process_exec,
            stateless_exec,
        );
        worst = worst.max(code);
        // Fail-fast when running all gates per CI ergonomics: a developer
        // wants the first failure surface, not a 10-minute wait for every
        // gate to fail in turn. CI workflows call one gate per job so
        // fail-fast is a no-op there.
        if code != 0 && gates.len() > 1 {
            break;
        }
    }
    worst
}

#[allow(clippy::too_many_arguments)]
fn run_gate(
    name: &str,
    root: &str,
    phase: Option<&str>,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
    in_process_exec: &crate::read_transport::InProcessExec,
    stateless_exec: &crate::read_transport::StatelessExec,
) -> i32 {
    writeln!(stderr, "\n+++ mast ci {}", name).ok();
    match name {
        "fmt" => spawn(&["cargo", "fmt", "--check"]),
        "clippy" => spawn(&[
            "cargo",
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ]),
        "test" => run_test_gate(phase),
        // `cargo machete --skip-target-dir` works in a shell because Cargo
        // exec's `cargo-machete machete --skip-target-dir` and cargo-machete
        // is supposed to ignore the subcommand-name argv slot. In practice
        // cargo-machete 0.9.x treats every positional as a directory path,
        // so the "machete" slot becomes a phantom path arg and the run
        // errors with "No such file or directory: machete". Spawning the
        // `cargo-machete` binary directly bypasses the dispatch and matches
        // the historical CI invocation byte-for-byte.
        "machete" => spawn(&["cargo-machete", "--skip-target-dir"]),
        "keep-sorted" => {
            // `git ls-files` substitution requires a shell to expand;
            // spawn /bin/sh -c so the substitution and the keep-sorted
            // invocation are byte-equivalent to the historical command.
            //
            // `git ls-files --stage` prefixes each entry with its mode;
            // mode `120000` is a symlink. Filtering those out keeps
            // keep-sorted from trying to read a symlink whose target is
            // a directory (the `.claude/skills/*` entries introduced by
            // PR #61 point at `plugins/mast/skills/<name>/` directories
            // — keep-sorted follows the symlink and errors with
            // "is a directory"). Regular files all surface; submodules
            // (mode `160000`) are also dropped since keep-sorted has
            // nothing to lint about a submodule pointer.
            let status = Command::new("sh")
                .arg("-c")
                .arg(
                    "keep-sorted --mode lint $(git ls-files --stage | \
                     awk '$1 == \"100644\" || $1 == \"100755\" { print $4 }')",
                )
                .status();
            exit_code_from(status)
        }
        "specs" => {
            // The `specs` gate runs in-process: it's the cli-ci v2
            // three-phase pipeline (fmt-check + cross-spec linker +
            // AGENTS.md context-drift) and `run_lint_ci` is already in
            // this crate, so spawning a subprocess to reach our own
            // function would be silly.
            crate::lint::run_lint_ci(root, stdout, stderr, in_process_exec, stateless_exec)
        }
        // ci-gates R10: perf gate. Runs criterion benches + `cargo
        // bloat`, diffs against the `perf-baselines` branch snapshot,
        // emits markdown + JSON reports, and exits non-zero on
        // threshold trip. In-process orchestration (subprocess for
        // `cargo bench` / `cargo bloat` itself); reachable via
        // `mast ci perf` from CI or locally.
        "perf" => crate::ci_perf::run_perf_gate(root, stdout, stderr),
        _ => 1,
    }
}

/// Dispatch the `test` gate. With no phase (the default surface), runs
/// `cargo test --workspace` exactly as before — one combined invocation
/// of build + unit + integration + doc. With `--phase <p>`, scopes the
/// cargo invocation to a single phase so CI workflows can measure each
/// phase independently. The phase set (`build`, `unit`, `integration`,
/// `doc`) is closed; `CiArgs::phase` is clap-validated upstream so we
/// reach this point with a known value.
fn run_test_gate(phase: Option<&str>) -> i32 {
    match phase {
        None => spawn(&["cargo", "test", "--workspace"]),
        Some("build") => spawn(&["cargo", "test", "--workspace", "--no-run"]),
        Some("unit") => spawn(&["cargo", "test", "--workspace", "--lib", "--bins"]),
        Some("integration") => spawn(&["cargo", "test", "--workspace", "--tests"]),
        Some("doc") => spawn(&["cargo", "test", "--workspace", "--doc"]),
        Some(_) => 1,
    }
}

fn spawn(argv: &[&str]) -> i32 {
    let (cmd, args) = argv.split_first().expect("non-empty argv");
    let status = Command::new(cmd).args(args).status();
    exit_code_from(status)
}

fn exit_code_from(status: std::io::Result<std::process::ExitStatus>) -> i32 {
    match status {
        Ok(s) => s.code().unwrap_or(1),
        Err(_) => 3, // cli-api-contract R7 internal_path
    }
}

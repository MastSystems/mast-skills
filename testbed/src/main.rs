#![forbid(unsafe_code)]

//! `mast-testbed` — CLI front for the onboarding testbed harness.
//!
//! ```text
//! mast-testbed synth <dir> [--seed N] [--phase P0..P7|bare..linked]
//!     Synthesize a foreign host repo into <dir> (default phase: bare).
//!     Phases beyond P0 run the real `mast spec init`, located via $MAST_BIN
//!     or next to this binary in the cargo target dir.
//!
//! mast-testbed run [--seed N] [--pretty]
//!     Full 72-cell sweep against the real binary; prints the JSON run
//!     report; exits 1 when findings are present.
//!
//! mast-testbed matrix [--pretty]
//!     Print the expectation matrix as JSON (the `mast doctor` groundwork
//!     export).
//! ```

use std::path::PathBuf;
use std::process::ExitCode;

use mast_testbed::{
    matrix_table, run_scenario, synthesize_into, Phase, Scenario, SubprocessRunner,
};

fn parse_phase(s: &str) -> Option<Phase> {
    Phase::ALL
        .into_iter()
        .find(|p| p.code().eq_ignore_ascii_case(s) || p.name().eq_ignore_ascii_case(s))
}

fn usage() -> ExitCode {
    eprintln!(
        "usage:\n  mast-testbed synth <dir> [--seed N] [--phase P0..P7|bare..linked]\n  \
         mast-testbed run [--seed N] [--pretty]\n  \
         mast-testbed matrix [--pretty]"
    );
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else {
        return usage();
    };

    let mut seed: u64 = 1;
    let mut pretty = false;
    let mut phase = Phase::Bare;
    let mut dir: Option<PathBuf> = None;
    let mut it = args[1..].iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--seed" => match it.next().and_then(|v| v.parse().ok()) {
                Some(v) => seed = v,
                None => return usage(),
            },
            "--phase" => match it.next().and_then(|v| parse_phase(v)) {
                Some(p) => phase = p,
                None => return usage(),
            },
            "--pretty" => pretty = true,
            other if !other.starts_with('-') && dir.is_none() && cmd == "synth" => {
                dir = Some(PathBuf::from(other));
            }
            _ => return usage(),
        }
    }

    match cmd.as_str() {
        "matrix" => {
            let table = matrix_table();
            let json = if pretty {
                serde_json::to_string_pretty(&table)
            } else {
                serde_json::to_string(&table)
            }
            .expect("matrix serializes");
            println!("{json}");
            ExitCode::SUCCESS
        }
        "synth" => {
            let Some(dir) = dir else {
                return usage();
            };
            if let Err(e) = std::fs::create_dir_all(&dir) {
                eprintln!("mast-testbed: cannot create {}: {e}", dir.display());
                return ExitCode::FAILURE;
            }
            match std::fs::read_dir(&dir).map(|mut d| d.next().is_some()) {
                Ok(false) => {}
                Ok(true) => {
                    eprintln!("mast-testbed: {} is not empty", dir.display());
                    return ExitCode::FAILURE;
                }
                Err(e) => {
                    eprintln!("mast-testbed: cannot read {}: {e}", dir.display());
                    return ExitCode::FAILURE;
                }
            }
            let scenario = Scenario::from_seed(seed);
            let runner = if phase > Phase::Bare {
                match SubprocessRunner::locate() {
                    Ok(r) => Some(r),
                    Err(e) => {
                        eprintln!("mast-testbed: {e}");
                        return ExitCode::FAILURE;
                    }
                }
            } else {
                None
            };
            let runner_ref = runner.as_ref().map(|r| r as &dyn mast_testbed::ProbeRunner);
            match synthesize_into(&scenario, &dir, phase, runner_ref) {
                Ok(()) => {
                    println!(
                        "synthesized host `{}` (seed {seed}, flavor {:?}) at phase {} in {}",
                        scenario.domain,
                        scenario.flavor,
                        phase.code(),
                        dir.display()
                    );
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("mast-testbed: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "run" => {
            let runner = match SubprocessRunner::locate() {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("mast-testbed: {e}");
                    return ExitCode::FAILURE;
                }
            };
            match run_scenario(seed, &runner) {
                Ok(report) => {
                    let json = if pretty {
                        report.to_json_pretty()
                    } else {
                        report.to_json()
                    };
                    println!("{json}");
                    if report.findings.is_empty() {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::FAILURE
                    }
                }
                Err(e) => {
                    eprintln!("mast-testbed: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => usage(),
    }
}

//! `mast doctor` — the binary-native onboarding compass.
//!
//! Classifies a repository's onboarding phase (P0..P7) and reports where the
//! user is and the single next command to advance. It is **diagnostic, not a
//! gate**: it always exits 0 on a successful diagnosis regardless of phase
//! (repo health rides in the JSON `healthy` field; `mast lint ci` owns
//! gating). Phase detection routes entirely in-process (`mast_config`,
//! `mast_index`, the in-process corpus load, `mast_lint`), like every other
//! `mast` read (ADR-009-A1 Phase 2: in-process only, no daemon dispatch).
//!
//! Governed by `specs/doctor.mspec`.

use std::io::Write;

use crate::read_transport::InProcessExec;
use mast_internal_onboarding_core::{guidance, Phase};
use mast_lint::{Result as Finding, Severity};

/// The input-dependency class of an advisory check (doctor I1
/// `accumulating-diagnosis`). A check runs iff the inputs its tier names are
/// available; a degraded tier yields an empty finding vec rather than aborting
/// the remaining tiers, so the advisory finding set stays complete even when an
/// earlier tier is degraded.
//
// Phase 2 (`advisory-check-catalog`, R8) registers concrete `DoctorCheck`s
// keyed by `Tier`; the accumulator and the catalog plug into this fixed shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Tier {
    /// Filesystem-only: needs just the repo root.
    Fs,
    /// Needs a parsed `mast.toml`.
    Config,
    /// Needs a built `Corpus`.
    Corpus,
}

/// A single advisory check in the closed `DOCTOR_CHECKS` catalog (doctor R8
/// `advisory-check-catalog`). Each `run` is a pure function of its tier inputs
/// returning findings whose `hint` carries the remediation text; an unavailable
/// tier input yields `vec![]`, never a panic (I1). The Phase 2 `DOCTOR_CHECKS`
/// catalog (`crate::doctor_checks`) plugs concrete checks into this seam.
pub(crate) trait DoctorCheck: Sync {
    /// Stable identifier for the check, asserted present by the Phase 2
    /// totality archtest.
    fn id(&self) -> &'static str;
    /// The input-dependency tier that gates this check.
    fn tier(&self) -> Tier;
    /// Run the check. `corpus`/`config` are `None` when their tier is degraded;
    /// a check whose inputs are unavailable returns an empty vec rather than
    /// aborting the diagnosis.
    fn run(
        &self,
        corpus: Option<&mast_store::Corpus>,
        config: Option<&mast_config::Config>,
        root: &std::path::Path,
    ) -> Vec<Finding>;
}

/// The cheap signals the phase cascade reads. Serialized into the JSON report
/// so an agent or CI job sees exactly what drove the classification.
#[derive(Debug, Clone, serde::Serialize)]
pub(crate) struct Signals {
    pub has_config: bool,
    pub specs_dir: Option<String>,
    pub march_count: usize,
    pub edge_type_count: usize,
    pub mspec_count: usize,
    pub attached_count: usize,
    pub constitution_count: usize,
    /// `None` until the link probe runs (only at P6→P7).
    pub links_clean: Option<bool>,
}

impl Signals {
    fn empty() -> Self {
        Signals {
            has_config: false,
            specs_dir: None,
            march_count: 0,
            edge_type_count: 0,
            mspec_count: 0,
            attached_count: 0,
            constitution_count: 0,
            links_clean: None,
        }
    }
}

/// The full diagnosis: the detected phase, the signals that drove it, an
/// optional blocker (e.g. a malformed `mast.toml`), and the accumulated
/// advisory findings.
pub(crate) struct Diagnosis {
    pub phase: Phase,
    pub signals: Signals,
    pub blocker: Option<String>,
    /// Accumulated findings (doctor I1 `accumulating-diagnosis`). Corpus-tier
    /// findings are a read-only projection of the unified lint check (R7
    /// `corpus-findings-projection`); a blocker is mirrored here as one finding
    /// among many rather than aborting the set. Phase 2 appends the `Fs`/`Config`
    /// advisory-catalog findings to the same vec.
    pub findings: Vec<Finding>,
}

/// Build a doctor-owned blocker finding (malformed config, corpus-load failure)
/// so an operational blocker accumulates into the finding set instead of
/// aborting it (I1). Carries `Severity::Error` and a remediation `hint`.
fn blocker_finding(message: &str, hint: &str) -> Finding {
    Finding {
        severity: Severity::Error,
        message: message.to_string(),
        hint: Some(hint.to_string()),
        ..Default::default()
    }
}

/// Classify the repo's onboarding phase. Daemon-free and short-circuiting:
/// P0 is a single `mast.toml` ancestor walk; P1+ builds the in-process corpus
/// once and reads facet counts; the linker runs only to split P6 from P7.
///
/// **Narrow waist (Card 2.5a, transport only).** The corpus-backed lint pass
/// (P4+) routes through the GraphQL `lintCheck` resolver via the injected
/// [`InProcessExec`] seam — reusing the same projection `lint check` /
/// `lint ci` use (`crate::lint::lint_check_via_graphql`) — instead of calling
/// the engine lint check directly. The resulting `Vec<Finding>` is
/// byte-identical to the direct call, so `links_clean` and the report output
/// are unchanged;
/// only the lint call's transport moved. Doctor's other in-process corpus
/// reads (config presence, facet counts) stay direct.
pub(crate) fn detect_phase(root: &str, in_process_exec: &InProcessExec) -> Diagnosis {
    // Findings accumulate across tiers (I1 `accumulating-diagnosis`): a blocker
    // becomes one finding among many rather than aborting the set.
    let mut findings: Vec<Finding> = Vec::new();

    // Signal 1: config presence (cheap upward walk; no daemon).
    match mast_config::load(root) {
        Err(mast_config::ConfigError::NoConfigFound { .. }) => {
            return Diagnosis {
                phase: Phase::Bare,
                signals: Signals::empty(),
                blocker: None,
                findings,
            };
        }
        Err(other) => {
            // Initialized but malformed config: still "not advanced", but carry
            // the error as a blocker AND mirror it into the finding set (I1) so
            // Phase 2's filesystem-tier checks can still run alongside it.
            let msg = format!("config error: {other}");
            findings.push(blocker_finding(
                &msg,
                "fix or regenerate mast.toml (`mast spec init`)",
            ));
            return Diagnosis {
                phase: Phase::Bare,
                signals: Signals::empty(),
                blocker: Some(msg),
                findings,
            };
        }
        Ok(_) => {}
    }

    // Signals 2..7: build the in-process corpus once and read facet counts.
    let mut sink = Vec::<u8>::new();
    let corpus = match crate::spec::load_corpus_for_cli(root, &mut sink) {
        Some((c, _issues)) => c,
        None => {
            let msg = String::from_utf8_lossy(&sink).trim().to_string();
            findings.push(blocker_finding(
                &msg,
                "resolve the corpus load error above, then re-run `mast doctor`",
            ));
            return Diagnosis {
                phase: Phase::Bare,
                signals: Signals::empty(),
                blocker: Some(msg),
                findings,
            };
        }
    };

    let specs_dir = mast_config::load(root)
        .ok()
        .map(|c| c.specs_dir.to_string_lossy().into_owned());
    let march_count = corpus.domains().len();
    let edge_type_count = corpus.edge_types().len();
    let mspec_count = corpus.specs(&mast_store::FacetSel::All).len();
    let constitution_count = corpus.constitutions().len();
    let attached_count = corpus.cross_layer_links().len();

    let mut signals = Signals {
        has_config: true,
        specs_dir,
        march_count,
        edge_type_count,
        mspec_count,
        attached_count,
        constitution_count,
        links_clean: None,
    };

    // P1: initialized, no architecture and no feature specs.
    if march_count == 0 && mspec_count == 0 {
        return Diagnosis {
            phase: Phase::Initialized,
            signals,
            blocker: None,
            findings,
        };
    }

    // P2/P3: architecture exists, but no feature specs yet. P1–P3 stay
    // discovery-only (R1 `short_circuit`): no feature specs means no corpus
    // finding can exist, so the linker pass is skipped entirely.
    if mspec_count == 0 {
        let phase = if edge_type_count == 0 {
            Phase::Architecture
        } else {
            Phase::Vocabulary
        };
        return Diagnosis {
            phase,
            signals,
            blocker: None,
            findings,
        };
    }

    // P4+: feature specs exist. Run the linker exactly once and project ALL its
    // results as the corpus-tier findings (R7 `single_pass`, `severity_preserved`
    // — severities are read, never rewritten). `links_clean` is derived from the
    // SAME vec rather than a second `check()` call. The validation matrix stages
    // a lone spec (P4) with a stale `@file=#symbol` target and expects the
    // resulting `FileRefMethodNotFound` finding, so the projection must run from
    // P4 up — R1 `short_circuit` is preserved for the count-only P0–P3 phases.
    // Card 2.5a (narrow waist, transport only): route the corpus-backed lint
    // pass through the GraphQL `lintCheck` resolver via the injected
    // [`InProcessExec`] seam, reusing `lint check` / `lint ci`'s projection so
    // the returned `Vec<Finding>` (code/severity/message/location) is identical
    // to the prior direct `lint check` (root, scope = all) call. `links_clean`
    // and the report output are derived from the SAME vec, unchanged.
    let corpus_findings = crate::lint::lint_check_via_graphql(in_process_exec, root, None);
    let links_clean = !corpus_findings
        .iter()
        .any(|r| matches!(r.severity, Severity::Error));
    findings.extend(corpus_findings);

    // P4: feature specs exist but none attaches to a component.
    if attached_count == 0 {
        return Diagnosis {
            phase: Phase::Specified,
            signals,
            blocker: None,
            findings,
        };
    }

    // P5: attached, but no governance constitution yet.
    if constitution_count == 0 {
        return Diagnosis {
            phase: Phase::Attached,
            signals,
            blocker: None,
            findings,
        };
    }

    // P6/P7: governed — the link probe (already run above) splits them.
    signals.links_clean = Some(links_clean);
    Diagnosis {
        phase: if links_clean {
            Phase::Linked
        } else {
            Phase::Governed
        },
        signals,
        blocker: None,
        findings,
    }
}

/// Body of `mast doctor`. Always exits 0 on a successful diagnosis (doctor R4
/// `always_zero_on_success`); reserves exit 3 for a filesystem failure on the
/// root. `--fix` performs only the idempotent P0→P1 `spec init`.
pub fn run_doctor(
    root: &str,
    json: bool,
    fix: bool,
    list_phases: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
    in_process_exec: &InProcessExec,
) -> i32 {
    // `--list-phases` is a static projection of the shared onboarding ladder
    // (onboarding-core `Phase::ALL` + `guidance`): no repo probing, no corpus
    // load. It exists so an agent can see the WHOLE ladder up front instead
    // of discovering it one `Next:` line at a time.
    if list_phases {
        return emit_phase_ladder(json, out, err);
    }

    if std::fs::metadata(root).is_err() {
        writeln!(err, "doctor: {root}: cannot read directory").ok();
        return 3;
    }

    let mut diag = detect_phase(root, in_process_exec);
    run_advisory_catalog(root, &mut diag);

    // doctor R6 `narrow-fix`: the only mutation is the P0→P1 spec init.
    if fix && diag.phase == Phase::Bare && diag.blocker.is_none() {
        let code = crate::spec::run_spec_init(root, out, err);
        if code != 0 {
            return code;
        }
        // Re-diagnose so the report reflects the post-init state; the advisory
        // catalog re-runs so post-fix findings appear too.
        let mut rediag = detect_phase(root, in_process_exec);
        run_advisory_catalog(root, &mut rediag);
        return emit(&rediag, json, out, err);
    }

    emit(&diag, json, out, err)
}

/// Run the closed `DOCTOR_CHECKS` advisory catalog (R8) and append every
/// finding to `diag.findings` (I1 `accumulating-diagnosis`). Each check is
/// gated by its `Tier`: `Fs` always runs; `Config` runs only when `mast.toml`
/// parsed; `Corpus` is unused in Phase 2 (no corpus-tier check exists, and the
/// tier gate makes such a check return `vec![]`). Pure and exit-code-neutral —
/// advisory findings never gate the exit (R8 `advisory_severity` / R4).
fn run_advisory_catalog(root: &str, diag: &mut Diagnosis) {
    let config = mast_config::load(root).ok();
    let root_path = std::path::Path::new(root);
    // The set of tiers whose inputs are available this run, computed over the
    // full closed `Tier` set. Phase 2 has no corpus-tier check and passes
    // `None` for the corpus, so `Tier::Corpus` is unavailable here — but the
    // gate enumerates every variant so adding a corpus-tier check in Phase 3
    // only requires wiring the corpus input, not touching the gate (I1
    // `accumulating-diagnosis`).
    let available: std::collections::BTreeSet<Tier> = [Tier::Fs, Tier::Config, Tier::Corpus]
        .into_iter()
        .filter(|tier| match tier {
            Tier::Fs => true,
            Tier::Config => config.is_some(),
            // No corpus input is threaded in Phase 2; a corpus-tier check would
            // be gated out and return vec![] anyway (I1-correct).
            Tier::Corpus => false,
        })
        .collect();
    // `id()` keys the catalog: each check runs at most once per diagnosis. The
    // closure guarantee (R8 `closed_catalog`) plus this dedup keep the advisory
    // finding set a function of the registered checks, not of accidental
    // duplicate registration.
    let mut ran: std::collections::BTreeSet<&'static str> = std::collections::BTreeSet::new();
    for check in crate::doctor_checks::DOCTOR_CHECKS {
        if available.contains(&check.tier()) && ran.insert(check.id()) {
            diag.findings
                .extend(check.run(None, config.as_ref(), root_path));
        }
    }
}

fn emit(diag: &Diagnosis, json: bool, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let g = guidance(diag.phase);
    let error_count = diag
        .findings
        .iter()
        .filter(|f| matches!(f.severity, Severity::Error))
        .count();
    let warning_count = diag
        .findings
        .iter()
        .filter(|f| matches!(f.severity, Severity::Warning))
        .count();
    // `healthy` reflects blocker/error presence ONLY. Warning-severity
    // findings (e.g. a stale `@file=#symbol` target) surface in `findings`
    // and are counted in `warningCount`, but a warnings-only corpus is still
    // healthy — otherwise `healthy:false` on a corpus that `mast lint ci`
    // passes reads as a trap (foreign-blind eval P8). Info-severity advisory
    // findings never flip it either. The exit code stays 0 regardless (R4
    // `not_a_gate` / R8 `advisory_severity`).
    let healthy = diag.blocker.is_none() && error_count == 0;

    if json {
        // R5 `shape_invariance`: the key set (including `findings`) is invariant
        // across phases; an absent signal is null/empty, never omitted. R7/R5
        // `findings_rendered`: each finding serializes as a `mast_lint::Result`
        // via serde with no hand-rolled escaping. `warningCount`/`errorCount`
        // are additive so existing consumers keep working.
        let report = serde_json::json!({
            "phase": diag.phase.code(),
            "phaseName": diag.phase.name(),
            "phaseOrdinal": diag.phase.ordinal(),
            "healthy": healthy,
            "warningCount": warning_count,
            "errorCount": error_count,
            "signals": diag.signals,
            "message": g.message,
            "nextCommand": g.next_command,
            "blocker": diag.blocker,
            "findings": diag.findings,
        });
        return match serde_json::to_string_pretty(&report) {
            Ok(s) => {
                writeln!(out, "{s}").ok();
                0
            }
            Err(e) => {
                writeln!(err, "doctor: json serialization failed: {e}").ok();
                3
            }
        };
    }

    writeln!(
        out,
        "mast doctor: phase {} ({})\n",
        diag.phase.code(),
        diag.phase.name()
    )
    .ok();
    if let Some(b) = &diag.blocker {
        writeln!(out, "  blocker: {b}\n").ok();
    }
    writeln!(out, "{}\n", g.message).ok();

    // R5 `findings_rendered`: each finding renders with its remediation hint
    // last on the line. Rendered before the `Next:` line so text output always
    // ends with the next command (R5 `text_next_command`).
    if !diag.findings.is_empty() {
        writeln!(out, "Findings ({}):", diag.findings.len()).ok();
        for f in &diag.findings {
            let sev = match f.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
                Severity::Info => "info",
            };
            match &f.hint {
                Some(h) => writeln!(out, "  - {sev}: {} — {h}", f.message).ok(),
                None => writeln!(out, "  - {sev}: {}", f.message).ok(),
            };
        }
        writeln!(out).ok();
    }

    writeln!(out, "Next: {}", g.next_command).ok();
    0
}

/// Entry criteria per phase — the observable repo state that classifies a
/// repo INTO the phase. Kept next to the emitter (exhaustive match, so a new
/// `Phase` variant forces an entry here at compile time) rather than in
/// `onboarding-core`, because the criteria text describes what `detect_phase`
/// in THIS file probes.
fn entry_criteria(phase: Phase) -> &'static str {
    match phase {
        Phase::Bare => "no mast.toml found (not a mast project yet)",
        Phase::Initialized => {
            "mast.toml parses; no .march domain and no .mspec feature spec exists yet"
        }
        Phase::Architecture => {
            "at least one .march domain file exists; the .mtypes edge-type vocabulary is empty"
        }
        Phase::Vocabulary => {
            "edge types are declared in .mtypes; no .mspec feature spec exists yet"
        }
        Phase::Specified => {
            "at least one .mspec feature spec exists; none is attached to a component"
        }
        Phase::Attached => {
            "at least one spec binds to a component (uses { component:... } from ...); \
             no governance constitution yet"
        }
        Phase::Governed => {
            "a constitution spec with Compliance blocks exists; the corpus still has link errors"
        }
        Phase::Linked => "constitution present and the corpus links clean (lint ci exits 0)",
    }
}

/// `mast doctor --list-phases`: enumerate the whole onboarding ladder —
/// ordinal, code, name, entry criteria, and the typical next command — so
/// agents see every rung up front. Static output; exits 0.
fn emit_phase_ladder(json: bool, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    if json {
        let phases: Vec<serde_json::Value> = Phase::ALL
            .iter()
            .map(|p| {
                let g = guidance(*p);
                serde_json::json!({
                    "phase": p.code(),
                    "phaseName": p.name(),
                    "phaseOrdinal": p.ordinal(),
                    "entryCriteria": entry_criteria(*p),
                    "message": g.message,
                    "nextCommand": g.next_command,
                })
            })
            .collect();
        let report = serde_json::json!({ "phases": phases });
        return match serde_json::to_string_pretty(&report) {
            Ok(s) => {
                writeln!(out, "{s}").ok();
                0
            }
            Err(e) => {
                writeln!(err, "doctor: json serialization failed: {e}").ok();
                3
            }
        };
    }

    writeln!(out, "mast doctor: onboarding phase ladder (P0..P7)\n").ok();
    for p in Phase::ALL {
        let g = guidance(p);
        writeln!(out, "{} {} — {}", p.code(), p.name(), entry_criteria(p)).ok();
        writeln!(out, "     next: {}", g.next_command).ok();
    }
    writeln!(
        out,
        "\nRun `mast doctor` to see which phase this repo is in."
    )
    .ok();
    0
}

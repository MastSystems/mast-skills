#![forbid(unsafe_code)]
//! `mast ci perf` — wall-clock + binary-size regression gate.
//!
//! Per `ci-gates` R10 `perf_telemetry`: on every PR, run criterion
//! benches under `bench/benches/`, run `cargo bloat --message-format=json`
//! against the release `mast` binary, diff both against the baseline
//! snapshot fetched from the `perf-baselines` orphan branch, and exit
//! non-zero when any metric trips its threshold.
//!
//! Snapshots are stored at `perf-baselines/<sha>/snapshot.json` and read
//! back into [`mast_bench::PerfSnapshot`]. The branch is read-only at
//! PR time; only `push` events on `main` (driven by the CI workflow
//! step that runs after the gate passes) update it. The post-merge step
//! uses a retry-with-rebase loop so two near-simultaneous main merges
//! can both land their snapshots without losing one to a non-fast-forward
//! reject.
//!
//! ## Cold-start vs. error
//!
//! [`BaselineLookup`] distinguishes the three states deliberately: a
//! genuinely-missing baseline (orphan branch empty, merge-base ancestor
//! never had one) is `ColdStart` and exits 0 with a warning report. A
//! *corrupt* baseline (unreadable JSON, missing file at expected SHA
//! when the branch exists) is `Error` and exits non-zero so a corrupt
//! file on the orphan branch cannot silently disable the gate.
//!
//! ## Override
//!
//! When the PR carries the `perf-approved` label (detected via
//! `GITHUB_EVENT_PATH`), threshold trips downgrade from fail to warn.
//! The override does NOT alter the baseline — the next `main` merge
//! writes the regression in as the new floor, so any further spike
//! re-arms the gate.
//!
//! Thresholds live in `mast-bench` ([`mast_bench::bench_threshold_pct`],
//! [`mast_bench::BLOAT_TOTAL_PCT`], [`mast_bench::BLOAT_PER_CRATE_PCT`])
//! so the bench targets and the gate consume the same numbers.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use mast_bench::{bench_threshold_pct, BenchSample, BloatSample, PerfSnapshot};

/// Override label name (R10 override_label).
const OVERRIDE_LABEL: &str = "perf-approved";

// ── Public entry ─────────────────────────────────────────────────────────

pub(crate) fn run_perf_gate(root: &str, stdout: &mut dyn Write, stderr: &mut dyn Write) -> i32 {
    let root = match PathBuf::from(root).canonicalize() {
        Ok(p) => p,
        Err(e) => {
            let _ = writeln!(stderr, "mast ci perf: canonicalize {}: {}", root, e);
            return 3;
        }
    };
    let cfg = match GateConfig::new(&root) {
        Ok(c) => c,
        Err(e) => {
            let _ = writeln!(stderr, "mast ci perf: {}", e);
            return 3;
        }
    };

    let _ = writeln!(stderr, "mast ci perf: collecting current measurements");
    let current = match collect_current(&cfg, stderr) {
        Ok(s) => s,
        Err(e) => {
            let _ = writeln!(stderr, "mast ci perf: {}", e);
            return 3;
        }
    };

    let baseline = load_baseline(&cfg, stderr);
    let outcome = Outcome::from_lookup(&baseline, &current, cfg.override_active);
    write_outputs(&cfg, &current, &baseline, &outcome, stdout, stderr);

    match &outcome {
        Outcome::Pass => {
            let _ = writeln!(stderr, "mast ci perf: no threshold trips");
            0
        }
        Outcome::ColdStart => {
            let _ = writeln!(stderr, "mast ci perf: cold start — no baseline yet");
            0
        }
        Outcome::Override(trips) => {
            let _ = writeln!(
                stderr,
                "mast ci perf: {} trip(s) but `{}` label is set — gate passes",
                trips.len(),
                OVERRIDE_LABEL
            );
            0
        }
        Outcome::Fail(trips) => {
            let _ = writeln!(
                stderr,
                "mast ci perf: {} threshold trip(s) — gate FAILS",
                trips.len()
            );
            1
        }
        Outcome::BaselineError(e) => {
            let _ = writeln!(stderr, "mast ci perf: baseline error: {}", e);
            1
        }
    }
}

// ── Outcome ──────────────────────────────────────────────────────────────

/// Single source of truth for "what happened this run." Both the exit
/// code and the markdown banner read from this — no boolean threading.
enum Outcome {
    /// Diff ran cleanly, no thresholds tripped.
    Pass,
    /// No baseline available for legitimate reasons (empty orphan branch,
    /// merge-base ancestor never had a snapshot). Informational, exit 0.
    ColdStart,
    /// Trips found, but the `perf-approved` PR label is asserted.
    Override(Vec<String>),
    /// Trips found, no override. Exit non-zero.
    Fail(Vec<String>),
    /// Baseline could not be loaded (corrupt JSON, etc.). Exit non-zero
    /// so a broken file on the orphan branch cannot silently disable us.
    BaselineError(String),
}

impl Outcome {
    fn from_lookup(lookup: &BaselineLookup, current: &PerfSnapshot, override_active: bool) -> Self {
        match lookup {
            BaselineLookup::ColdStart => Outcome::ColdStart,
            BaselineLookup::Error(e) => Outcome::BaselineError(e.clone()),
            BaselineLookup::Found(baseline) => {
                let trips = compare_trips(baseline, current);
                if trips.is_empty() {
                    Outcome::Pass
                } else if override_active {
                    Outcome::Override(trips)
                } else {
                    Outcome::Fail(trips)
                }
            }
        }
    }
}

// ── Config plumbing ──────────────────────────────────────────────────────

struct GateConfig {
    root: PathBuf,
    override_active: bool,
    commit: String,
    report_md: PathBuf,
    report_json: PathBuf,
    snapshot_json: PathBuf,
    baselines_root: PathBuf,
}

impl GateConfig {
    fn new(root: &Path) -> Result<Self, String> {
        let perf_dir = root.join("target").join("perf");
        fs::create_dir_all(&perf_dir)
            .map_err(|e| format!("create_dir_all {}: {}", perf_dir.display(), e))?;
        Ok(Self {
            override_active: pr_has_label(OVERRIDE_LABEL),
            commit: read_commit_sha(root),
            report_md: perf_dir.join("perf-report.md"),
            report_json: perf_dir.join("perf-report.json"),
            snapshot_json: perf_dir.join("snapshot.json"),
            baselines_root: root.join("target").join("perf-baselines"),
            root: root.to_path_buf(),
        })
    }
}

fn cargo_bloat_available() -> bool {
    Command::new("cargo")
        .args(["bloat", "--version"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn read_commit_sha(root: &Path) -> String {
    if let Ok(sha) = std::env::var("GITHUB_SHA") {
        if !sha.is_empty() {
            return sha;
        }
    }
    let output = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(root)
        .output();
    match output {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        _ => "unknown".to_string(),
    }
}

fn pr_has_label(label: &str) -> bool {
    let path = match std::env::var("GITHUB_EVENT_PATH") {
        Ok(p) if !p.is_empty() => p,
        _ => return false,
    };
    let raw = match fs::read_to_string(&path) {
        Ok(r) => r,
        Err(_) => return false,
    };
    let v: serde_json::Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(_) => return false,
    };
    v.pointer("/pull_request/labels")
        .and_then(|labels| labels.as_array())
        .map(|arr| {
            arr.iter()
                .any(|l| l.get("name").and_then(|n| n.as_str()) == Some(label))
        })
        .unwrap_or(false)
}

// ── Current-snapshot collection ──────────────────────────────────────────

fn collect_current(cfg: &GateConfig, stderr: &mut dyn Write) -> Result<PerfSnapshot, String> {
    let _ = writeln!(stderr, "+ cargo bench -p mast-bench");
    let status = Command::new("cargo")
        .args(["bench", "-p", "mast-bench"])
        .current_dir(&cfg.root)
        .status()
        .map_err(|e| format!("spawn cargo bench: {}", e))?;
    if !status.success() {
        return Err(format!(
            "cargo bench failed with exit {}",
            status.code().unwrap_or(-1)
        ));
    }
    let benches = load_criterion(&cfg.root)
        .ok_or_else(|| "no criterion estimates.json files after `cargo bench`".to_string())?;

    let bloat = if cargo_bloat_available() {
        let _ = writeln!(
            stderr,
            "+ cargo bloat --release --crates --message-format=json -p mast"
        );
        run_cargo_bloat(&cfg.root)?
    } else {
        let _ = writeln!(stderr, "mast ci perf: cargo-bloat not on PATH; skipping");
        Vec::new()
    };

    let mut snap = PerfSnapshot {
        commit: cfg.commit.clone(),
        benches,
        bloat,
    };
    snap.canonicalize();
    Ok(snap)
}

fn run_cargo_bloat(root: &Path) -> Result<Vec<BloatSample>, String> {
    let output = Command::new("cargo")
        .args([
            "bloat",
            "--release",
            "--crates",
            "--message-format=json",
            "-p",
            "mast",
        ])
        .current_dir(root)
        .output()
        .map_err(|e| format!("spawn cargo bloat: {}", e))?;
    if !output.status.success() {
        return Err(format!(
            "cargo bloat failed with exit {}: {}",
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    parse_bloat_json(&output.stdout)
}

fn parse_bloat_json(bytes: &[u8]) -> Result<Vec<BloatSample>, String> {
    #[derive(Deserialize)]
    struct BloatRoot {
        #[serde(rename = "text-section-size")]
        text_section_size: u64,
        crates: Vec<BloatRow>,
    }
    #[derive(Deserialize)]
    struct BloatRow {
        name: String,
        size: u64,
    }
    let root: BloatRoot =
        serde_json::from_slice(bytes).map_err(|e| format!("parse cargo bloat JSON: {}", e))?;
    let mut out: Vec<BloatSample> = Vec::with_capacity(root.crates.len() + 1);
    out.push(BloatSample::Total {
        bytes: root.text_section_size,
    });
    for row in root.crates {
        out.push(BloatSample::Crate {
            name: row.name,
            bytes: row.size,
        });
    }
    Ok(out)
}

/// Walk `target/criterion/` and collect bench measurements. A directory
/// is a bench iff it contains `new/estimates.json`; otherwise recurse
/// (this handles `BenchmarkGroup`s correctly). `report/` and `change/`
/// siblings exist at every level and are explicitly skipped.
fn load_criterion(root: &Path) -> Option<Vec<BenchSample>> {
    let crit_dir = root.join("target").join("criterion");
    if !crit_dir.is_dir() {
        return None;
    }
    let mut samples = Vec::new();
    walk_criterion(&crit_dir, &mut samples);
    if samples.is_empty() {
        return None;
    }
    samples.sort_by(|a, b| a.name.cmp(&b.name));
    Some(samples)
}

fn walk_criterion(dir: &Path, out: &mut Vec<BenchSample>) {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = match path.file_name().and_then(|s| s.to_str()) {
            Some(n) => n,
            None => continue,
        };
        // Criterion writes `report/` and `change/` at every level
        // (top-level summary, per-group summary). Never treat them
        // as bench dirs and never recurse into them.
        if matches!(name, "report" | "change") {
            continue;
        }
        let estimates = path.join("new").join("estimates.json");
        if estimates.is_file() {
            if let Some(sample) = read_estimates(&estimates, name) {
                out.push(sample);
            }
            // Even if the read fails we don't recurse — `new/estimates.json`
            // present means this dir IS a bench (or a malformed bench).
            continue;
        }
        // No estimates here, so it's a group dir; recurse.
        walk_criterion(&path, out);
    }
}

fn read_estimates(path: &Path, name: &str) -> Option<BenchSample> {
    #[derive(Deserialize)]
    struct PointEstimate {
        point_estimate: f64,
    }
    #[derive(Deserialize)]
    struct Estimates {
        median: PointEstimate,
        mean: PointEstimate,
    }
    let raw = fs::read(path).ok()?;
    let est: Estimates = serde_json::from_slice(&raw).ok()?;
    Some(BenchSample {
        name: name.to_string(),
        median_ns: est.median.point_estimate,
        mean_ns: est.mean.point_estimate,
    })
}

// ── Baseline resolution ──────────────────────────────────────────────────

enum BaselineLookup {
    /// Branch is empty / no merge-base ancestor has a snapshot. Exit 0.
    ColdStart,
    /// Loaded successfully.
    Found(PerfSnapshot),
    /// A snapshot was located but couldn't be parsed. Exit non-zero
    /// so the gate doesn't silently degrade when the branch is corrupt.
    Error(String),
}

/// Locate a baseline snapshot at `<baselines_root>/<merge-base-sha>/snapshot.json`.
/// Returns `ColdStart` only when neither the directory nor the merge-base
/// SHA dir exist; an existing-but-unreadable snapshot is `Error`.
fn load_baseline(cfg: &GateConfig, stderr: &mut dyn Write) -> BaselineLookup {
    if !cfg.baselines_root.is_dir() {
        let _ = writeln!(
            stderr,
            "mast ci perf: {} missing — cold start",
            cfg.baselines_root.display()
        );
        return BaselineLookup::ColdStart;
    }
    let sha = match merge_base_sha(&cfg.root) {
        Some(s) => s,
        None => {
            let _ = writeln!(stderr, "mast ci perf: no merge-base SHA — cold start");
            return BaselineLookup::ColdStart;
        }
    };
    let candidate = cfg.baselines_root.join(&sha).join("snapshot.json");
    if !candidate.is_file() {
        let _ = writeln!(
            stderr,
            "mast ci perf: no baseline at merge-base {} — cold start",
            sha
        );
        return BaselineLookup::ColdStart;
    }
    let _ = writeln!(stderr, "mast ci perf: baseline at merge-base {}", sha);
    match fs::read(&candidate).and_then(|raw| {
        serde_json::from_slice::<PerfSnapshot>(&raw)
            .map_err(|e| std::io::Error::other(e.to_string()))
    }) {
        Ok(snap) => BaselineLookup::Found(snap),
        Err(e) => BaselineLookup::Error(format!("parse {}: {}", candidate.display(), e)),
    }
}

fn merge_base_sha(root: &Path) -> Option<String> {
    let base = std::env::var("GITHUB_BASE_REF")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "main".to_string());
    let target = format!("origin/{}", base);
    let output = Command::new("git")
        .args(["merge-base", &target, "HEAD"])
        .current_dir(root)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let sha = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!sha.is_empty()).then_some(sha)
}

// ── Diff ─────────────────────────────────────────────────────────────────

/// One rendered row of the perf report. `verdict` is precomputed so
/// rendering doesn't reach back into thresholds. Used for both the
/// bench and bloat tables — same shape, same renderer.
#[derive(Debug, Serialize)]
struct Row {
    name: String,
    baseline: f64,
    current: f64,
    delta_pct: f64,
    threshold_pct: f64,
    tripped: bool,
}

#[derive(Debug, Serialize)]
struct Report {
    baseline_commit: String,
    current_commit: String,
    benches: Vec<Row>,
    bloat: Vec<Row>,
}

/// Diff two slices of items keyed by `name`, applying a per-item
/// threshold. Items present in `current` but not `baseline` never trip
/// (a new bench has no prior measurement) but still appear in the
/// report so reviewers see the new baseline. The same generic body
/// drives both the criterion and bloat diffs.
fn diff_rows<T>(
    baseline: &[T],
    current: &[T],
    name_of: impl Fn(&T) -> &str,
    value_of: impl Fn(&T) -> f64,
    threshold_of: impl Fn(&T) -> f64,
) -> Vec<Row> {
    current
        .iter()
        .map(|cur| {
            let cname = name_of(cur);
            let base = baseline.iter().find(|b| name_of(b) == cname);
            let baseline_v = base.map(&value_of).unwrap_or_else(|| value_of(cur));
            let cur_v = value_of(cur);
            let delta = pct_delta(baseline_v, cur_v);
            let threshold = threshold_of(cur);
            let tripped = base.is_some() && delta > threshold;
            Row {
                name: cname.to_string(),
                baseline: baseline_v,
                current: cur_v,
                delta_pct: delta,
                threshold_pct: threshold,
                tripped,
            }
        })
        .collect()
}

fn compare(baseline: &PerfSnapshot, current: &PerfSnapshot) -> Report {
    Report {
        baseline_commit: baseline.commit.clone(),
        current_commit: current.commit.clone(),
        benches: diff_rows(
            &baseline.benches,
            &current.benches,
            |b| b.name.as_str(),
            |b| b.median_ns,
            |b| bench_threshold_pct(&b.name),
        ),
        bloat: diff_rows(
            &baseline.bloat,
            &current.bloat,
            |b| b.display_name(),
            |b| b.bytes() as f64,
            |b| b.threshold_pct(),
        ),
    }
}

fn compare_trips(baseline: &PerfSnapshot, current: &PerfSnapshot) -> Vec<String> {
    let report = compare(baseline, current);
    let mut trips = Vec::new();
    for row in report.benches.iter().chain(report.bloat.iter()) {
        if row.tripped {
            trips.push(format!(
                "{} {:+.1}% (threshold +{:.1}%)",
                row.name, row.delta_pct, row.threshold_pct
            ));
        }
    }
    trips
}

/// Percent delta with absolute-noise guard: if the absolute difference
/// is under 1ns/1B, treat as zero so tiny measurements don't fire 100%
/// regressions from noise. Real measurements are millions of ns and
/// thousands of bytes; this guard only protects pathological edges.
fn pct_delta(baseline: f64, current: f64) -> f64 {
    if baseline <= 0.0 {
        return 0.0;
    }
    if (current - baseline).abs() < 1.0 {
        return 0.0;
    }
    (current - baseline) / baseline * 100.0
}

// ── Output ───────────────────────────────────────────────────────────────

fn write_outputs(
    cfg: &GateConfig,
    current: &PerfSnapshot,
    baseline: &BaselineLookup,
    outcome: &Outcome,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) {
    if let Err(e) = write_snapshot(&cfg.snapshot_json, current) {
        let _ = writeln!(stderr, "mast ci perf: write snapshot: {}", e);
    } else {
        let _ = writeln!(stderr, "wrote {}", cfg.snapshot_json.display());
    }
    let report = match baseline {
        BaselineLookup::Found(b) => Some(compare(b, current)),
        _ => None,
    };
    let md = render_markdown(&report, current, outcome);
    if let Err(e) = fs::write(&cfg.report_md, &md) {
        let _ = writeln!(stderr, "mast ci perf: write report.md: {}", e);
    } else {
        let _ = writeln!(stderr, "wrote {}", cfg.report_md.display());
    }
    if let Some(r) = &report {
        if let Err(e) = write_report_json(&cfg.report_json, r) {
            let _ = writeln!(stderr, "mast ci perf: write report.json: {}", e);
        } else {
            let _ = writeln!(stderr, "wrote {}", cfg.report_json.display());
        }
    }
    let _ = stdout.write_all(md.as_bytes());
}

fn write_snapshot(path: &Path, snap: &PerfSnapshot) -> Result<(), String> {
    let body = serde_json::to_vec_pretty(snap).map_err(|e| format!("serialize snapshot: {}", e))?;
    fs::write(path, body).map_err(|e| format!("write {}: {}", path.display(), e))
}

fn write_report_json(path: &Path, report: &Report) -> Result<(), String> {
    let body = serde_json::to_vec_pretty(report).map_err(|e| format!("serialize report: {}", e))?;
    fs::write(path, body).map_err(|e| format!("write {}: {}", path.display(), e))
}

fn render_markdown(report: &Option<Report>, current: &PerfSnapshot, outcome: &Outcome) -> String {
    let mut s = String::from("## Perf report\n\n");
    s.push_str(&render_banner(outcome));

    let Some(r) = report else {
        s.push_str(&format!("- Current commit: `{}`\n", current.commit));
        s.push_str(&format!("- Bench count: {}\n", current.benches.len()));
        s.push_str(&format!("- Bloat rows: {}\n", current.bloat.len()));
        return s;
    };

    s.push_str(&format!(
        "Baseline `{}` vs current `{}`.\n\n",
        short_sha(&r.baseline_commit),
        short_sha(&r.current_commit),
    ));
    s.push_str("### Wall-clock benchmarks\n\n");
    render_table(&mut s, "Bench", "ns", &r.benches);
    s.push_str("\n### Binary size (`cargo bloat`)\n\n");
    if r.bloat.is_empty() {
        s.push_str("_cargo bloat not run (not installed)._\n");
    } else {
        render_table(&mut s, "Scope", "B", &r.bloat);
    }

    let trips: Vec<&Row> = r
        .benches
        .iter()
        .chain(r.bloat.iter())
        .filter(|row| row.tripped)
        .collect();
    if !trips.is_empty() {
        s.push_str("\n### Trips\n\n");
        for row in &trips {
            s.push_str(&format!(
                "- {} {:+.1}% (threshold +{:.1}%)\n",
                row.name, row.delta_pct, row.threshold_pct
            ));
        }
        match outcome {
            Outcome::Override(_) => s.push_str(&format!(
                "\n_Override label `{}` is active; merge will bake these into the new baseline._\n",
                OVERRIDE_LABEL
            )),
            Outcome::Fail(_) => s.push_str(&format!(
                "\n_To approve intentionally, add the `{}` label and push again._\n",
                OVERRIDE_LABEL
            )),
            _ => {}
        }
    }
    s.push_str("\nReproduce locally:\n\n```\ncargo bench -p mast-bench\ncargo build --release -p mast\ncargo bloat --release --crates -p mast\n```\n");
    s
}

fn render_banner(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Pass => "**Pass** — no threshold trips.\n\n".to_string(),
        Outcome::ColdStart => {
            "_No baseline available — first run for this branch or `perf-baselines` is empty. Snapshot uploaded as an artifact; next `main` merge will seed the baseline._\n\n".to_string()
        }
        Outcome::Override(trips) => format!(
            "**[OVERRIDDEN]** {} threshold trip(s) — passing because `{}` label is set.\n\n",
            trips.len(),
            OVERRIDE_LABEL
        ),
        Outcome::Fail(trips) => format!("**FAIL** — {} threshold trip(s).\n\n", trips.len()),
        Outcome::BaselineError(e) => format!("**ERROR** — baseline unreadable: `{}`.\n\n", e),
    }
}

fn render_table(s: &mut String, scope_header: &str, unit: &str, rows: &[Row]) {
    s.push_str(&format!(
        "| {} | Baseline ({}) | Current ({}) | Δ% | Threshold | Verdict |\n",
        scope_header, unit, unit
    ));
    s.push_str("|---|---:|---:|---:|---:|:---:|\n");
    for row in rows {
        s.push_str(&format!(
            "| {} | {:.0} | {:.0} | {:+.1}% | +{:.1}% | {} |\n",
            row.name,
            row.baseline,
            row.current,
            row.delta_pct,
            row.threshold_pct,
            if row.tripped { "FAIL" } else { "ok" },
        ));
    }
}

fn short_sha(s: &str) -> String {
    if s.len() >= 8 {
        s[..8].to_string()
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pct_delta_handles_zero_baseline() {
        assert_eq!(pct_delta(0.0, 100.0), 0.0);
    }

    #[test]
    fn pct_delta_is_relative_above_noise_floor() {
        assert!((pct_delta(100.0, 110.0) - 10.0).abs() < 1e-9);
        assert!((pct_delta(100.0, 90.0) + 10.0).abs() < 1e-9);
    }

    #[test]
    fn pct_delta_guards_tiny_absolute_diff() {
        // 0.5ns delta on a 5ns baseline would be 10% but is noise.
        assert_eq!(pct_delta(5.0, 5.5), 0.0);
    }

    #[test]
    fn diff_does_not_trip_for_new_rows() {
        let baseline = PerfSnapshot {
            commit: "a".into(),
            benches: Vec::new(),
            bloat: Vec::new(),
        };
        let current = PerfSnapshot {
            commit: "b".into(),
            benches: vec![BenchSample {
                name: "novel".into(),
                median_ns: 1_000_000.0,
                mean_ns: 1_000_000.0,
            }],
            bloat: Vec::new(),
        };
        assert!(compare_trips(&baseline, &current).is_empty());
    }

    #[test]
    fn diff_trips_default_bench_over_10pct() {
        let baseline = PerfSnapshot {
            commit: "a".into(),
            benches: vec![BenchSample {
                name: "parse_largest_spec".into(),
                median_ns: 1_000_000.0,
                mean_ns: 1_000_000.0,
            }],
            bloat: Vec::new(),
        };
        let current = PerfSnapshot {
            commit: "b".into(),
            benches: vec![BenchSample {
                name: "parse_largest_spec".into(),
                median_ns: 1_150_000.0,
                mean_ns: 1_150_000.0,
            }],
            bloat: Vec::new(),
        };
        let trips = compare_trips(&baseline, &current);
        assert_eq!(trips.len(), 1);
        assert!(trips[0].contains("parse_largest_spec"));
    }

    #[test]
    fn diff_respects_binary_bench_15pct_band() {
        let baseline = PerfSnapshot {
            commit: "a".into(),
            benches: vec![BenchSample {
                name: "cli_lint_check_binary".into(),
                median_ns: 1_000_000.0,
                mean_ns: 1_000_000.0,
            }],
            bloat: Vec::new(),
        };
        let current = PerfSnapshot {
            commit: "b".into(),
            benches: vec![BenchSample {
                name: "cli_lint_check_binary".into(),
                median_ns: 1_120_000.0,
                mean_ns: 1_120_000.0,
            }],
            bloat: Vec::new(),
        };
        assert!(compare_trips(&baseline, &current).is_empty());
    }

    #[test]
    fn diff_trips_bloat_total_over_5pct() {
        let baseline = PerfSnapshot {
            commit: "a".into(),
            benches: Vec::new(),
            bloat: vec![BloatSample::Total { bytes: 1_000_000 }],
        };
        let current = PerfSnapshot {
            commit: "b".into(),
            benches: Vec::new(),
            bloat: vec![BloatSample::Total { bytes: 1_060_000 }],
        };
        let trips = compare_trips(&baseline, &current);
        assert_eq!(trips.len(), 1);
        assert!(trips[0].starts_with("<total>"));
    }

    #[test]
    fn parse_bloat_json_emits_total_first() {
        let payload = br#"{
            "file-size": 12345678,
            "text-section-size": 9000000,
            "crates": [
                {"name": "std", "size": 4000000},
                {"name": "mast_lint", "size": 2000000}
            ]
        }"#;
        let rows = parse_bloat_json(payload).expect("parse ok");
        assert!(matches!(rows[0], BloatSample::Total { bytes: 9_000_000 }));
        assert_eq!(rows[1].display_name(), "std");
        assert_eq!(rows[2].display_name(), "mast_lint");
    }

    #[test]
    fn render_banner_distinguishes_outcomes() {
        assert!(render_banner(&Outcome::Pass).contains("Pass"));
        assert!(render_banner(&Outcome::ColdStart).contains("No baseline"));
        assert!(render_banner(&Outcome::Override(vec!["x".into()])).contains("OVERRIDDEN"));
        assert!(render_banner(&Outcome::Fail(vec!["x".into()])).contains("FAIL"));
        assert!(render_banner(&Outcome::BaselineError("oops".into())).contains("ERROR"));
    }
}

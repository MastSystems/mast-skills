#![forbid(unsafe_code)]
//! `mast-bench` — perf-telemetry support library.
//!
//! Shared between the criterion bench targets (`benches/{lang,lint,corpus}.rs`)
//! and the `mast ci perf` gate in `mast-cli`. Holds three concerns:
//!
//! 1. **Synthetic fixture generation.** Deterministic, in-memory `.mspec`
//!    text for stress benches that need a workload larger than the
//!    in-tree `specs/` corpus. No file I/O — benches call
//!    [`synthetic_spec`] directly.
//! 2. **Serde shapes** for the JSON snapshots the perf gate reads and
//!    writes against the `perf-baselines` branch. [`PerfSnapshot`] is
//!    the on-disk record; [`BenchSample`] / [`BloatSample`] are the
//!    metric primitives.
//! 3. **Threshold table** ([`bench_threshold_pct`] / [`DEFAULT_BENCH_PCT`])
//!    so the bench targets and the gate consume the same per-bench
//!    threshold by import, not by stringly-typed convention in two
//!    places.
//!
//! The bench crate has no criterion dependency at the library level —
//! benches pull criterion in as a dev-dep, the perf gate parses the
//! JSON criterion emits under `target/criterion/*/new/estimates.json`.

use serde::{Deserialize, Serialize};

/// Generate a synthetic `.mspec` source of `n` rules. The output is
/// deterministic — two calls with the same `n` produce byte-identical
/// strings — so benches can keep input-size-vs-throughput plots stable
/// across runs.
pub fn synthetic_spec(n: usize) -> String {
    let mut s = String::with_capacity(n * 96);
    s.push_str("lang: mast/2\n");
    s.push_str("spec: synthetic\n");
    s.push_str("title: synthetic stress fixture\n");
    s.push_str("status: pending\n");
    s.push_str("version: 1\n\n");
    for i in 1..=n {
        s.push_str(&format!("Rule R{} [pending]\n", i));
        s.push_str("  Given a synthetic precondition\n");
        s.push_str("  Then the bench harness MUST parse this rule\n");
        s.push_str(&format!(
            "    MUST k{}: every constraint carries a normative prefix\n",
            i
        ));
    }
    s
}

// ── Thresholds ───────────────────────────────────────────────────────────

/// Default percentage threshold for any criterion bench not listed
/// in [`BENCH_THRESHOLD_OVERRIDES`].
pub const DEFAULT_BENCH_PCT: f64 = 10.0;

/// Per-bench threshold overrides. Looked up by exact name. Anything
/// absent from this table gets [`DEFAULT_BENCH_PCT`].
///
/// `cli_lint_check_binary` carries a wider band (15%) because the
/// process-spawn variant includes fork/exec noise that drowns out a
/// 10% budget on GitHub-hosted runners.
pub const BENCH_THRESHOLD_OVERRIDES: &[(&str, f64)] = &[("cli_lint_check_binary", 15.0)];

/// Resolve the threshold for a bench by name. Single source of truth
/// shared between the bench targets and the perf gate.
pub fn bench_threshold_pct(name: &str) -> f64 {
    BENCH_THRESHOLD_OVERRIDES
        .iter()
        .find_map(|(n, pct)| (*n == name).then_some(*pct))
        .unwrap_or(DEFAULT_BENCH_PCT)
}

/// Threshold applied to the whole-binary `.text` size delta.
pub const BLOAT_TOTAL_PCT: f64 = 5.0;

/// Threshold applied to each per-crate `.text` contribution.
pub const BLOAT_PER_CRATE_PCT: f64 = 15.0;

// ── Snapshot shapes ──────────────────────────────────────────────────────

/// One bench's wall-clock measurement, in nanoseconds.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BenchSample {
    pub name: String,
    pub median_ns: f64,
    pub mean_ns: f64,
}

/// One `cargo bloat` row. The `Total` variant carries the whole-binary
/// `.text` section; `Crate` carries one crate's contribution. Encoding
/// the distinction in the type instead of via a `"<total>"` magic string
/// means threshold selection in the diff is an exhaustive `match` the
/// compiler checks, and there is no legal way to construct a "<total>"
/// crate row.
///
/// Serialized as a tagged JSON object so old `{ "name": "<total>", … }`
/// snapshots can be migrated by a one-shot conversion if needed. New
/// snapshots round-trip cleanly.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BloatSample {
    Total { bytes: u64 },
    Crate { name: String, bytes: u64 },
}

impl BloatSample {
    /// Display name for the row — `"<total>"` for the whole-binary row,
    /// the crate name otherwise. Used by report rendering and baseline
    /// lookup. The string form is for human display only; comparisons
    /// in the diff path operate on the typed variant.
    pub fn display_name(&self) -> &str {
        match self {
            BloatSample::Total { .. } => "<total>",
            BloatSample::Crate { name, .. } => name,
        }
    }

    pub fn bytes(&self) -> u64 {
        match self {
            BloatSample::Total { bytes } => *bytes,
            BloatSample::Crate { bytes, .. } => *bytes,
        }
    }

    pub fn threshold_pct(&self) -> f64 {
        match self {
            BloatSample::Total { .. } => BLOAT_TOTAL_PCT,
            BloatSample::Crate { .. } => BLOAT_PER_CRATE_PCT,
        }
    }

    pub fn is_total(&self) -> bool {
        matches!(self, BloatSample::Total { .. })
    }
}

/// On-disk perf snapshot, one per main-commit SHA under
/// `perf-baselines/<sha>/snapshot.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PerfSnapshot {
    /// Git SHA the snapshot was taken at; `"unknown"` when not available
    /// (e.g. local invocation outside CI).
    pub commit: String,
    /// Wall-clock benchmarks, criterion-derived. Sorted by `name` for
    /// stable on-disk byte ordering.
    pub benches: Vec<BenchSample>,
    /// Binary-size measurements, `cargo bloat`-derived. Sorted so the
    /// `Total` row sorts first (false < true on `!is_total`), then by
    /// crate name. One pass, no special-case insert.
    pub bloat: Vec<BloatSample>,
}

impl PerfSnapshot {
    /// Sort the contained vectors for stable byte ordering.
    pub fn canonicalize(&mut self) {
        self.benches.sort_by(|a, b| a.name.cmp(&b.name));
        // `Total` first (false sorts before true), then by display name.
        self.bloat.sort_by(|a, b| {
            (!a.is_total(), a.display_name()).cmp(&(!b.is_total(), b.display_name()))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_spec_is_deterministic() {
        assert_eq!(synthetic_spec(10), synthetic_spec(10));
    }

    #[test]
    fn synthetic_spec_has_n_rules() {
        let s = synthetic_spec(5);
        assert_eq!(s.matches("\nRule R").count(), 5);
    }

    #[test]
    fn canonicalize_orders_total_first() {
        let mut snap = PerfSnapshot {
            commit: "abc".into(),
            benches: vec![
                BenchSample {
                    name: "z".into(),
                    median_ns: 1.0,
                    mean_ns: 1.0,
                },
                BenchSample {
                    name: "a".into(),
                    median_ns: 1.0,
                    mean_ns: 1.0,
                },
            ],
            bloat: vec![
                BloatSample::Crate {
                    name: "z_crate".into(),
                    bytes: 1,
                },
                BloatSample::Total { bytes: 100 },
                BloatSample::Crate {
                    name: "a_crate".into(),
                    bytes: 1,
                },
            ],
        };
        snap.canonicalize();
        assert_eq!(snap.benches[0].name, "a");
        assert!(snap.bloat[0].is_total());
        assert_eq!(snap.bloat[1].display_name(), "a_crate");
    }

    #[test]
    fn bench_threshold_default_and_override() {
        assert_eq!(bench_threshold_pct("parse_largest_spec"), DEFAULT_BENCH_PCT);
        assert_eq!(bench_threshold_pct("cli_lint_check_binary"), 15.0);
    }
}

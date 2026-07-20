//! The closed `DOCTOR_CHECKS` advisory catalog (doctor R8
//! `advisory-check-catalog`).
//!
//! Each entry is a unit struct implementing [`DoctorCheck`] (declared in
//! `crate::doctor`). Every `run` is a pure function of its tier inputs —
//! `(corpus, config, root)` — returning `Vec<mast_lint::Result>` whose `hint`
//! carries the remediation command (R8 `pure_checks`). An unavailable tier
//! input yields `vec![]`, never a panic (I1 `accumulating-diagnosis`).
//!
//! These checks are **doctor-owned** and are NOT registered in `lint/`'s
//! `CORE_VALIDATORS` / `LINK_VERIFIERS`, so `mast lint` never emits them (R8
//! `doctor_only`). Closure is guarded by the `doctor_catalog_totality`
//! archtest (R8 `closed_catalog`).

use std::path::Path;

use mast_lint::{Result as Finding, Severity};

use crate::doctor::{DoctorCheck, Tier};

/// Build an advisory finding (R8): `Info` severity so it never flips the
/// `healthy` flag or the exit code (R8 `advisory_severity` / R4), with the
/// remediation command in `hint`. Mirrors `doctor::blocker_finding`.
fn advisory(message: String, hint: &str) -> Finding {
    Finding {
        severity: Severity::Info,
        message,
        hint: Some(hint.to_string()),
        ..Default::default()
    }
}

/// The closed advisory-check catalog (doctor R8 `advisory-check-catalog`). The
/// `doctor_catalog_totality` archtest asserts every `impl DoctorCheck for X` in
/// this file appears in this slice. Do NOT rename — graduation anchors R8 here.
pub(crate) static DOCTOR_CHECKS: &[&dyn DoctorCheck] = &[
    &CheckSentinelZone,
    &CheckAgentsPresent,
    &CheckAgentsPaired,
    &CheckClaudeHooks,
    &CheckMastignorePresent,
    &CheckRequiredConfigKeys,
];

// ── Fs tier ─────────────────────────────────────────────────────────────────

/// Each present `AGENTS.md` should carry the mast-managed sentinel zone. Fires
/// only on the present-but-unmarked defect — a repo with no `AGENTS.md` emits
/// nothing (R8 `success.sentinel_missing_surfaced`).
pub(crate) struct CheckSentinelZone;

impl DoctorCheck for CheckSentinelZone {
    fn id(&self) -> &'static str {
        "sentinel-zone"
    }
    fn tier(&self) -> Tier {
        Tier::Fs
    }
    fn run(
        &self,
        _corpus: Option<&mast_store::Corpus>,
        _config: Option<&mast_config::Config>,
        root: &Path,
    ) -> Vec<Finding> {
        let root_str = root.to_string_lossy();
        let agents = match mast_index::discover_with_filter(&root_str, |name| name == "AGENTS.md") {
            Ok(v) => v,
            Err(_) => return vec![],
        };
        let mut out = Vec::new();
        for path in agents {
            let text = match std::fs::read_to_string(&path) {
                Ok(t) => t,
                Err(_) => continue,
            };
            if !text.contains(crate::context::SENTINEL_BEGIN) {
                out.push(advisory(
                    format!("{path} lacks the mast sentinel zone"),
                    "mast context onboard",
                ));
            }
        }
        out
    }
}

/// An initialized repo (P1+: `mast.toml` parses, hence `Config` tier) with NO
/// `AGENTS.md` anywhere leaves agents with zero onboarding context — the
/// definitional cold-start state the foreign-blind eval hit three times (P2).
/// `CheckSentinelZone` only fires on a present-but-unmarked file, so this
/// check owns the missing-file half; together they make "AGENTS.md missing or
/// lacking the sentinel zone" always visible past P1. Remediation is the same
/// command either way: `mast context onboard` (which scaffolds the file when
/// none exists).
pub(crate) struct CheckAgentsPresent;

impl DoctorCheck for CheckAgentsPresent {
    fn id(&self) -> &'static str {
        "agents-present"
    }
    fn tier(&self) -> Tier {
        Tier::Config
    }
    fn run(
        &self,
        _corpus: Option<&mast_store::Corpus>,
        config: Option<&mast_config::Config>,
        root: &Path,
    ) -> Vec<Finding> {
        // Degraded tier: no parsed config ⇒ empty, never a panic (I1). Also
        // gates the advisory to repos that are past P0 — recommending
        // `context onboard` on a bare directory would be premature.
        if config.is_none() {
            return vec![];
        }
        let root_str = root.to_string_lossy();
        match mast_index::discover_with_filter(&root_str, |name| name == "AGENTS.md") {
            Ok(found) if found.is_empty() => vec![advisory(
                "no AGENTS.md found; agents have no onboarding context in this repo".to_string(),
                "mast context onboard",
            )],
            _ => vec![],
        }
    }
}

/// Every `CLAUDE.md` should have a sibling `AGENTS.md` in the same directory.
/// Emits one finding per `CLAUDE.md` lacking its sibling.
pub(crate) struct CheckAgentsPaired;

impl DoctorCheck for CheckAgentsPaired {
    fn id(&self) -> &'static str {
        "agents-paired"
    }
    fn tier(&self) -> Tier {
        Tier::Fs
    }
    fn run(
        &self,
        _corpus: Option<&mast_store::Corpus>,
        _config: Option<&mast_config::Config>,
        root: &Path,
    ) -> Vec<Finding> {
        let root_str = root.to_string_lossy();
        let claudes = match mast_index::discover_with_filter(&root_str, |name| name == "CLAUDE.md")
        {
            Ok(v) => v,
            Err(_) => return vec![],
        };
        let mut out = Vec::new();
        for path in claudes {
            let sibling = Path::new(&path).with_file_name("AGENTS.md");
            if !sibling.exists() {
                out.push(advisory(
                    format!("{path} has no sibling AGENTS.md"),
                    "mast context import",
                ));
            }
        }
        out
    }
}

/// If `.claude/settings.json` exists, it should carry the PreToolUse hook block
/// that mediates `.mspec` access. A cheap substring check on the settings text
/// for the hook command strings is sufficient. No settings file ⇒ no finding.
pub(crate) struct CheckClaudeHooks;

impl DoctorCheck for CheckClaudeHooks {
    fn id(&self) -> &'static str {
        "claude-hooks"
    }
    fn tier(&self) -> Tier {
        Tier::Fs
    }
    fn run(
        &self,
        _corpus: Option<&mast_store::Corpus>,
        _config: Option<&mast_config::Config>,
        root: &Path,
    ) -> Vec<Finding> {
        let settings = root.join(".claude").join("settings.json");
        let text = match std::fs::read_to_string(&settings) {
            Ok(t) => t,
            // No settings.json ⇒ nothing to advise on.
            Err(_) => return vec![],
        };
        // The PreToolUse hook installs both the Read and Edit guard commands
        // (`cli/src/init.rs`). Present-but-missing the block is the defect.
        let has_hooks = text.contains("PreToolUse")
            && text.contains("mast agent hook read")
            && text.contains("mast agent hook edit");
        if has_hooks {
            vec![]
        } else {
            vec![advisory(
                format!(
                    "{} lacks the PreToolUse spec-access hook block",
                    settings.display()
                ),
                "mast agent init",
            )]
        }
    }
}

/// A `.mastignore` at the repo root is optional for discovery (an absent file
/// is not an error — `index-discovery`), but a present one lets consumer
/// codebases scope `mast spec` discovery. The advisory nudges repos that lack
/// one to create it. A repo that already has `.mastignore` emits nothing.
pub(crate) struct CheckMastignorePresent;

impl DoctorCheck for CheckMastignorePresent {
    fn id(&self) -> &'static str {
        "mastignore-present"
    }
    fn tier(&self) -> Tier {
        Tier::Fs
    }
    fn run(
        &self,
        _corpus: Option<&mast_store::Corpus>,
        _config: Option<&mast_config::Config>,
        root: &Path,
    ) -> Vec<Finding> {
        if root.join(".mastignore").exists() {
            vec![]
        } else {
            vec![advisory(
                "no .mastignore at the repo root; discovery scans the whole tree".to_string(),
                "run mast spec init (or create .mastignore)",
            )]
        }
    }
}

// ── Config tier ─────────────────────────────────────────────────────────────

/// The resolved `docs_dir` should exist on disk. `mast_config::load` resolves
/// and stat-verifies `specs_dir`, but `docs_dir` defaults to `<root>/docs`
/// WITHOUT a stat check — so a successful load can still leave `docs_dir`
/// pointing at a missing directory. This emits a Config-tier advisory when the
/// resolved `docs_dir` does not exist. A degraded config tier (`None`) yields
/// `vec![]` rather than a panic (I1).
pub(crate) struct CheckRequiredConfigKeys;

impl DoctorCheck for CheckRequiredConfigKeys {
    fn id(&self) -> &'static str {
        "required-config-keys"
    }
    fn tier(&self) -> Tier {
        Tier::Config
    }
    fn run(
        &self,
        _corpus: Option<&mast_store::Corpus>,
        config: Option<&mast_config::Config>,
        _root: &Path,
    ) -> Vec<Finding> {
        // Degraded tier: no parsed config ⇒ empty, never a panic (I1).
        let config = match config {
            Some(c) => c,
            None => return vec![],
        };
        let mut out = Vec::new();
        // `specs_dir` is stat-verified by `mast_config::load`; `docs_dir` is
        // not, so the implicit default `<root>/docs` may be missing.
        if !config.docs_dir.exists() {
            out.push(advisory(
                format!(
                    "docs directory does not exist: {}",
                    config.docs_dir.display()
                ),
                "create the docs directory or set docs_dir in mast.toml",
            ));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every catalog entry carries a stable, non-empty, unique `id` (R8). The
    /// integration archtest (`doctor_catalog_totality`) guarantees closure of
    /// the slice via a source scan; this in-crate test exercises the `id`/`tier`
    /// surface the `pub(crate)` slice exposes only inside the crate.
    #[test]
    fn catalog_ids_are_unique_and_nonempty() {
        let mut seen = std::collections::BTreeSet::new();
        for check in DOCTOR_CHECKS {
            let id = check.id();
            assert!(!id.is_empty(), "a DOCTOR_CHECKS entry has an empty id");
            assert!(seen.insert(id), "duplicate DOCTOR_CHECKS id: {id}");
        }
    }

    /// I1 `accumulating-diagnosis`: a degraded tier (input `None`) yields
    /// `vec![]`, never a panic. The `Config`-tier check with no config and the
    /// hypothetical `Corpus` tier both return empty under their gate.
    #[test]
    fn degraded_tier_yields_empty() {
        let root = std::path::Path::new(".");
        // Config tier with a degraded (None) config input.
        for check in DOCTOR_CHECKS {
            if check.tier() == Tier::Config {
                assert!(
                    check.run(None, None, root).is_empty(),
                    "config-tier check {} must return [] when config is None",
                    check.id()
                );
            }
        }
        // The catalog tiers are exactly the ones the accumulator gates on; the
        // `Corpus` tier is reserved for Phase 3 and gates to a skip today.
        let reserved = Tier::Corpus;
        assert_ne!(reserved, Tier::Fs);
        assert_ne!(reserved, Tier::Config);
    }
}

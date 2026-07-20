#![forbid(unsafe_code)]

//! Shared onboarding vocabulary: the closed `Phase` ADT of the mast
//! onboarding ladder plus the per-phase guidance table.
//!
//! This crate is the single home for the onboarding state machine
//! (`onboarding-testbed` R9 `single_source` / `doctor` R2 `shared_phase_type`).
//! `mast doctor` consumes [`guidance`] to tell a user where they are and what
//! to do next; the onboarding testbed will assert the same `Phase` ADT against
//! the real binary at every phase. Neither owns a private copy of the ladder.
//!
//! The crate is deliberately light — `serde` only — so both `mast-cli` (which
//! does the filesystem probing) and the test harness (which drives the
//! subprocess) can depend on it without pulling a heavy closure.

use serde::{Deserialize, Serialize};

/// The eight phases of mast onboarding, in ladder order. The ordering is
/// load-bearing: `Phase::Bare < Phase::Linked`, and a repo advances strictly
/// one step at a time. Modeled as a closed sum so every match over phases is
/// compiler-exhaustive (`doctor` R2 `exhaustive_guidance`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum Phase {
    /// P0 — source files only; no `mast.toml`, no specs. Not a mast project.
    Bare,
    /// P1 — `mast spec init` ran: `mast.toml` + specs dir + scaffolded
    /// `vocabulary.mtypes`. Initialized but no architecture or feature specs.
    Initialized,
    /// P2 — at least one `.march` domain file exists.
    Architecture,
    /// P3 — the `.mtypes` edge-type vocabulary is populated.
    Vocabulary,
    /// P4 — at least one `.mspec` feature spec exists, unattached.
    Specified,
    /// P5 — specs are bound to components via `uses { component:… } from …`.
    Attached,
    /// P6 — a governance constitution and `Compliance` blocks are present.
    Governed,
    /// P7 — the corpus links clean and `mast lint ci` passes.
    Linked,
}

impl Phase {
    /// Every phase in ladder order. `Phase::ALL.len() == 8`.
    pub const ALL: [Phase; 8] = [
        Phase::Bare,
        Phase::Initialized,
        Phase::Architecture,
        Phase::Vocabulary,
        Phase::Specified,
        Phase::Attached,
        Phase::Governed,
        Phase::Linked,
    ];

    /// The ladder ordinal, `0..=7` (P0..P7).
    pub fn ordinal(self) -> u8 {
        match self {
            Phase::Bare => 0,
            Phase::Initialized => 1,
            Phase::Architecture => 2,
            Phase::Vocabulary => 3,
            Phase::Specified => 4,
            Phase::Attached => 5,
            Phase::Governed => 6,
            Phase::Linked => 7,
        }
    }

    /// The short ladder code, `"P0"`..`"P7"`.
    pub fn code(self) -> &'static str {
        match self {
            Phase::Bare => "P0",
            Phase::Initialized => "P1",
            Phase::Architecture => "P2",
            Phase::Vocabulary => "P3",
            Phase::Specified => "P4",
            Phase::Attached => "P5",
            Phase::Governed => "P6",
            Phase::Linked => "P7",
        }
    }

    /// The human-readable phase name (matches the `Phase` variant).
    pub fn name(self) -> &'static str {
        match self {
            Phase::Bare => "Bare",
            Phase::Initialized => "Initialized",
            Phase::Architecture => "Architecture",
            Phase::Vocabulary => "Vocabulary",
            Phase::Specified => "Specified",
            Phase::Attached => "Attached",
            Phase::Governed => "Governed",
            Phase::Linked => "Linked",
        }
    }
}

/// What `mast doctor` tells a user at a given phase: a one-line situation
/// summary and the single concrete next command. The next command always names
/// a real binary verb (or `/mast:…` skill where a guided step genuinely needs
/// an agent), per the onboarding design's "binary floor" principle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guidance {
    /// One-line description of the repo's current onboarding state.
    pub message: &'static str,
    /// The single concrete next step to advance the ladder.
    pub next_command: &'static str,
}

/// The per-phase guidance map — an exhaustive match over [`Phase`], so adding a
/// phase forces a guidance entry at compile time (`doctor` R2
/// `exhaustive_guidance`). This is the text projection of the shared onboarding
/// state machine that `mast doctor` renders.
pub fn guidance(phase: Phase) -> Guidance {
    match phase {
        Phase::Bare => Guidance {
            message: "No mast.toml found. This repo is not a mast project yet.",
            next_command: "mast spec init",
        },
        Phase::Initialized => Guidance {
            message: "Initialized: mast.toml, specs dir, and a seeded vocabulary.mtypes. \
                      No architecture or feature specs yet.",
            next_command:
                "mast spec create <domain> --kind march   (or /mast:mine to draft from code)",
        },
        Phase::Architecture => Guidance {
            message: "At least one .march domain exists; the edge-type vocabulary is still empty.",
            next_command: "populate EdgeTypes in vocabulary.mtypes",
        },
        Phase::Vocabulary => Guidance {
            message: "Edge-types and component-types are declared. No feature specs yet.",
            next_command: "mast spec create <id>   (your first .mspec)",
        },
        Phase::Specified => Guidance {
            message: "Feature specs exist but none is attached to a component.",
            next_command:
                "add `uses { component:<name> } from <domain>` to bind a spec to architecture",
        },
        Phase::Attached => Guidance {
            message: "Specs are attached to components. No governance constitution yet.",
            next_command:
                "mast spec create <id> --kind mspec  (add `kind: constitution` + Compliance blocks)",
        },
        Phase::Governed => Guidance {
            message: "Constitution and Compliance blocks present. Confirm the corpus links clean.",
            next_command: "mast lint ci .",
        },
        Phase::Linked => Guidance {
            message: "Corpus links clean and `mast lint ci` passes. Onboarding complete.",
            next_command: "mast lint ci .   (in CI); /mast:check for periodic audits",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ladder_shape() {
        assert_eq!(Phase::ALL.len(), 8);
        assert!(Phase::Bare < Phase::Linked);
        // Strictly increasing ordinals in declaration order.
        for (i, p) in Phase::ALL.iter().enumerate() {
            assert_eq!(p.ordinal() as usize, i);
        }
    }

    #[test]
    fn every_phase_has_guidance_with_a_next_command() {
        for p in Phase::ALL {
            let g = guidance(p);
            assert!(!g.message.is_empty(), "{:?} has empty message", p);
            assert!(!g.next_command.is_empty(), "{:?} has empty next_command", p);
        }
    }

    #[test]
    fn codes_and_names_are_distinct() {
        let codes: Vec<_> = Phase::ALL.iter().map(|p| p.code()).collect();
        let names: Vec<_> = Phase::ALL.iter().map(|p| p.name()).collect();
        for i in 0..codes.len() {
            for j in (i + 1)..codes.len() {
                assert_ne!(codes[i], codes[j]);
                assert_ne!(names[i], names[j]);
            }
        }
    }
}

//! The onboarding phase ladder (R1 `phase-ladder`).
//!
//! The `Phase` ADT itself lives in `mast-internal-onboarding-core` — the
//! single home of the onboarding state machine shared with `mast doctor`
//! (`doctor` R2 `shared_phase_type`, `onboarding-testbed` R9 `single_source`).
//! This module re-exports it and adds the ladder-walking helper the
//! transition engine needs. Defining a second Phase enum here would be
//! exactly the parallel copy those rules forbid.

pub use mast_internal_onboarding_core::Phase;

/// The phase after `phase` in ladder order, or `None` for `Phase::Linked`.
///
/// Transitions advance strictly one step at a time (R5 `ordered`); the engine
/// rejects anything that is not `next_phase(current)`.
pub fn next_phase(phase: Phase) -> Option<Phase> {
    Phase::ALL.get(phase.ordinal() as usize + 1).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R1 `success.ladder_shape`.
    #[test]
    fn ladder_shape() {
        assert_eq!(Phase::ALL.len(), 8);
        assert!(Phase::Bare < Phase::Linked);
    }

    /// R1 `total_order`: the derived order matches the onboarding sequence.
    #[test]
    fn ladder_is_strictly_increasing() {
        for pair in Phase::ALL.windows(2) {
            assert!(pair[0] < pair[1], "{:?} !< {:?}", pair[0], pair[1]);
        }
    }

    #[test]
    fn next_phase_walks_the_whole_ladder_and_terminates() {
        let mut cur = Phase::Bare;
        let mut seen = vec![cur];
        while let Some(n) = next_phase(cur) {
            seen.push(n);
            cur = n;
        }
        assert_eq!(seen, Phase::ALL.to_vec());
        assert_eq!(next_phase(Phase::Linked), None);
    }
}

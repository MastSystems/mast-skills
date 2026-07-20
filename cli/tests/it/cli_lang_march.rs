//! Consolidated entry for `lang-march` Phase 4 integration test waves.
//!
//! See `cli/tests/r24_journey.rs` for the rationale behind collapsing
//! per-test files into one cargo binary. Each `mod <name>` corresponds
//! to a former standalone test file in `cli/tests/`; behavior is
//! unchanged.

#[path = "cli_lang_march/lang_march_phase4_wave1.rs"]
mod lang_march_phase4_wave1;
#[path = "cli_lang_march/lang_march_phase4_wave2.rs"]
mod lang_march_phase4_wave2;
#[path = "cli_lang_march/lang_march_phase4_wave3.rs"]
mod lang_march_phase4_wave3;

//! Consolidated entry for `diagnostic-surface` rule tests.
//!
//! See `cli/tests/r24_journey.rs` for the rationale behind collapsing
//! per-test files into one cargo binary. Each `mod <name>` corresponds
//! to a former standalone test file in `cli/tests/`; behavior is
//! unchanged.

#[path = "diagnostic_surface/r2_single_file.rs"]
mod r2_single_file;

#[path = "diagnostic_surface/r2_directory.rs"]
mod r2_directory;

#[path = "diagnostic_surface/non_ascii_content.rs"]
mod non_ascii_content;

#[path = "diagnostic_surface/fmt_root_discovery.rs"]
mod fmt_root_discovery;

#[path = "diagnostic_surface/fmt_stateless_seam.rs"]
mod fmt_stateless_seam;

#[path = "diagnostic_surface/fmt_drift_output.rs"]
mod fmt_drift_output;

#[path = "diagnostic_surface/parse_error_location.rs"]
mod parse_error_location;

//! Consolidated entry for `mast spec` CRUD and patch test suites.
//!
//! Each `mod <name>` corresponds to a former standalone test file in
//! `cli/tests/`; behavior is unchanged.

#[path = "cli_spec/cites_help.rs"]
mod cites_help;
#[path = "cli_spec/facade_routing.rs"]
mod facade_routing;
#[path = "cli_spec/mask_patch.rs"]
mod mask_patch;
#[path = "cli_spec/r16_spec_patch.rs"]
mod r16_spec_patch;
#[path = "cli_spec/spec.rs"]
mod spec;
#[path = "cli_spec/spec_patch.rs"]
mod spec_patch;

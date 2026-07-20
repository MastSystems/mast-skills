//! Consolidated integration-test entry point for `mast-lint`.
//!
//! Each `mod` below was previously its own `tests/*.rs` and therefore its
//! own test binary. Collapsing them into a single binary cuts the N×M
//! linker explosion. New tests: drop the file under `tests/it/` and add
//! one `#[path]` + `mod` pair here. Sibling files under `tests/` would
//! be picked up as extra binaries — the per-crate cap in
//! `internal/archtest/tests/test_binary_cap.rs` is set to 1.
#[path = "it/as_spec_test.rs"]
mod as_spec_test;
#[path = "it/check_test.rs"]
mod check_test;
#[path = "it/cite_verify_test.rs"]
mod cite_verify_test;
#[path = "it/default_exports_test.rs"]
mod default_exports_test;
#[path = "it/gov_compliance_test.rs"]
mod gov_compliance_test;
#[path = "it/gov_constitution_validator_test.rs"]
mod gov_constitution_validator_test;
#[path = "it/gov_domain_enforcement_test.rs"]
mod gov_domain_enforcement_test;
#[path = "it/gov_linker_verify_test.rs"]
mod gov_linker_verify_test;
#[path = "it/link_pure_test.rs"]
mod link_pure_test;
#[path = "it/link_test.rs"]
mod link_test;
#[path = "it/lint_test.rs"]
mod lint_test;
#[path = "it/load_test.rs"]
mod load_test;
#[path = "it/march_edge_debt_test.rs"]
mod march_edge_debt_test;
#[path = "it/march_validation_test.rs"]
mod march_validation_test;
#[path = "it/overrides_test.rs"]
mod overrides_test;
#[path = "it/quality_gate_test.rs"]
mod quality_gate_test;
#[path = "it/serde_test.rs"]
mod serde_test;

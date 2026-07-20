//! Consolidated entry for `cli-api-contract` rule tests plus the small
//! single-rule binaries that previously each compiled standalone
//! (`outcome`, `hook`, `init`).
//!
//! See `cli/tests/r24_journey.rs` for the rationale behind collapsing
//! per-test files into one cargo binary. Each `mod <name>` corresponds
//! to a former standalone test file in `cli/tests/`; behavior is
//! unchanged.

#[path = "cli_api_contract/hook.rs"]
mod hook;
#[path = "cli_api_contract/init.rs"]
mod init;
#[path = "cli_api_contract/outcome.rs"]
mod outcome;
#[path = "cli_api_contract/r12_agent_namespace.rs"]
mod r12_agent_namespace;
#[path = "cli_api_contract/r13_confirm_required.rs"]
mod r13_confirm_required;
#[path = "cli_api_contract/r15_clap_idiomatic.rs"]
mod r15_clap_idiomatic;
#[path = "cli_api_contract/r1_visible_verbs.rs"]
mod r1_visible_verbs;
#[path = "cli_api_contract/r2_global_flags.rs"]
mod r2_global_flags;
#[path = "cli_api_contract/r3_closed_set_flags.rs"]
mod r3_closed_set_flags;
#[path = "cli_api_contract/r4_optional_filter.rs"]
mod r4_optional_filter;
#[path = "cli_api_contract/r5_conflicts_with.rs"]
mod r5_conflicts_with;
#[path = "cli_api_contract/r7_exit_codes.rs"]
mod r7_exit_codes;
#[path = "cli_api_contract/r8_strict.rs"]
mod r8_strict;

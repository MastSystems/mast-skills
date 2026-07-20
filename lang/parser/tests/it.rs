//! Consolidated integration-test entry point for `mast-lang-parser`.
#[path = "it/compliance_block_test.rs"]
mod compliance_block_test;
#[path = "it/march_body_test.rs"]
mod march_body_test;
#[path = "it/optional_header_test.rs"]
mod optional_header_test;
#[path = "it/parse_error_test.rs"]
mod parse_error_test;
#[path = "it/parse_test.rs"]
mod parse_test;
#[path = "it/parse_tokens_test.rs"]
mod parse_tokens_test;
#[path = "it/parser_test.rs"]
mod parser_test;
#[path = "it/proptest_roundtrip.rs"]
mod proptest_roundtrip;
#[path = "it/strict_order_test.rs"]
mod strict_order_test;
#[path = "it/tiers_block_test.rs"]
mod tiers_block_test;

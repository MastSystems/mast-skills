//! Consolidated integration-test entry point for `mast-lint-export`.
//!
//! Each `mod` below is an integration test module under `tests/it/`.
//! Drop new test files there and add one `#[path]` + `mod` pair here.
//! Sibling files under `tests/` would be picked up as extra binaries —
//! keep the binary count to 1 to avoid N×M linker explosion.

#[path = "it/barrier_table.rs"]
mod barrier_table;
